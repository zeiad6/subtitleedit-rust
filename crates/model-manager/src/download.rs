//! The download path behind the [`crate::store::DownloadControl`] seam: resume,
//! pause, cancel and progress, with truncation caught while it happens.
//!
//! Three decisions shape this module:
//!
//! - **The download transfers; the store verifies.** A publisher states one
//!   digest for the whole file, not one per range, so there is nothing to check
//!   a partial transfer against mid-stream. The download therefore tracks
//!   bytes and *length* - a transfer that stops short of the publisher's stated
//!   size is a failed download, caught here - and the digest is verified by
//!   [`crate::store::ModelStore::install_staged`] before the file moves into
//!   place. Resuming does not re-hash what was already written.
//! - **The partial file is the resume state.** Its length is the offset the
//!   next attempt starts from, so a pause, a crash and a network failure leave
//!   exactly the same recoverable state.
//! - **A transfer has a ceiling.** A stated length can be a lie, and a source
//!   that states no length can send for as long as the connection holds; either
//!   way the bytes reach this disk before the digest ever sees them. A stated
//!   length over the ceiling is therefore refused before a byte moves, and a
//!   lengthless source is stopped the moment the received count passes it, so
//!   what a broken or hostile source can write is bounded by the ceiling rather
//!   than by its own honesty. A partial file past the ceiling is discarded
//!   rather than left behind: its length now fails every resume, so keeping it
//!   would wedge the download with no way out but a manual delete.
//!
//! A pause leaves the partial file; a cancel discards it. Neither can be
//! confused for the other, because the control's `Cancelled` state is final.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncWriteExt;

use crate::store::{DownloadControl, DownloadState};

/// How many bytes are read per chunk. Large enough for throughput, small
/// enough that a pause is noticed promptly.
const CHUNK_SIZE: usize = 64 * 1024;

/// How long one chunk may take before the transfer is treated as stalled.
///
/// A connection that is open but silent would otherwise hold a download - and
/// the task driving it - forever.
const DEFAULT_CHUNK_TIMEOUT: Duration = Duration::from_secs(60);

/// The transfer-size ceiling a download runs under when the caller states none.
///
/// The stall timeout bounds how long a silent connection is waited on; this
/// bounds what a talkative one can write to the disk. 8 GiB is far above the
/// largest model this build's catalogs carry and far below the disk it sits on,
/// so a caller that states no ceiling of its own still gets a bounded transfer
/// rather than whatever the publisher is willing to send.
pub const DEFAULT_MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// A boxed future, so the source trait stays dyn-compatible the way
/// [`ai_orchestrator::providers`] does it.
pub type SourceFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// One step of a byte stream: the stream to ask next time, and the chunk that
/// arrived.
pub type ChunkStep = (Box<dyn ByteChunks>, Option<Result<Vec<u8>, DownloadError>>);

/// What a download writes into, so the byte source is not tied to HTTP.
///
/// The real implementation speaks HTTP with a `Range` header; the test one
/// serves from memory. Both answer the same question: give me the bytes from
/// `offset` onward.
pub trait ByteSource: Send + Sync + 'static {
    /// The total length the publisher states, or `None` when it states none.
    fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>>;

    /// The bytes from `offset` onward, as they arrive.
    fn bytes_from(&self, offset: u64) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>>;
}

/// A byte stream, pulled one chunk at a time so a pause is noticed between
/// chunks rather than after the whole body has arrived.
///
/// `next` takes the box and hands it back: that is what lets the future own
/// the receiver (or the response) it is reading from, while the caller holds a
/// handle it can drop to stop the transfer.
pub trait ByteChunks: Send + 'static {
    /// The next chunk, the stream to ask next time, and `None` at the end.
    fn next(self: Box<Self>) -> SourceFuture<ChunkStep>;
}

/// What went wrong with a download.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DownloadError {
    #[error("the transfer stopped at {received} bytes but the publisher states {expected}")]
    Truncated { received: u64, expected: u64 },

    #[error("the source reported a length longer than the publisher's: {found} > {expected}")]
    TooLong { found: u64, expected: u64 },

    #[error("the transfer reached {found} bytes, over the {limit} byte ceiling")]
    TooLarge { limit: u64, found: u64 },

    #[error("the source did not answer")]
    Unavailable,

    #[error("the download was cancelled")]
    Cancelled,

    #[error("the source stopped sending for longer than the transfer's timeout")]
    Stalled,

    #[error("io: {0}")]
    Io(String),
}

/// Where a download stands, and how far it has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

impl Progress {
    /// The fraction done, when the total is known.
    pub fn fraction(&self) -> Option<f64> {
        self.total_bytes.map(|total| {
            if total == 0 {
                1.0
            } else {
                self.received_bytes as f64 / total as f64
            }
        })
    }
}

/// One download in flight.
pub struct Downloader {
    source: Arc<dyn ByteSource>,
    control: DownloadControl,
    partial_path: PathBuf,
    expected_length: Option<u64>,
    progress: Progress,
    chunk_timeout: Duration,
    max_bytes: u64,
}

impl Downloader {
    /// Start (or resume) a download into `partial_path`.
    ///
    /// A file already there is a resume: its length is the offset the first
    /// request starts from, and nothing already written is read back.
    ///
    /// The transfer runs under [`DEFAULT_MAX_DOWNLOAD_BYTES`]; a caller with its
    /// own bound - a user preference, a smaller disk - states it with
    /// [`Downloader::with_max_bytes`].
    pub fn new(
        source: Arc<dyn ByteSource>,
        control: DownloadControl,
        partial_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            source,
            control,
            partial_path: partial_path.into(),
            expected_length: None,
            progress: Progress::default(),
            chunk_timeout: DEFAULT_CHUNK_TIMEOUT,
            max_bytes: DEFAULT_MAX_DOWNLOAD_BYTES,
        }
    }

    /// Override how long a single chunk may take. The UI uses the default; a
    /// test uses a short bound rather than waiting a minute to see a stall.
    pub fn with_chunk_timeout(mut self, timeout: Duration) -> Self {
        self.chunk_timeout = timeout;
        self
    }

    /// Override how many bytes the transfer may write.
    ///
    /// The ceiling is enforced three ways: a stated length above it is refused
    /// before a byte moves, a source that states no length is stopped the
    /// moment the received count passes it, and a partial file already longer
    /// than it is refused rather than resumed. Stating a ceiling does not lift
    /// the partial file a previous attempt left behind: resume it, and the
    /// bytes already there are counted against the new ceiling.
    pub fn with_max_bytes(mut self, bytes: u64) -> Self {
        self.max_bytes = bytes;
        self
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn partial_path(&self) -> &Path {
        &self.partial_path
    }

    /// Run the download to completion, a pause, or a cancellation.
    ///
    /// Returns the progress at the moment it stopped, so a caller can tell a
    /// finished download from a paused one by asking the control.
    pub async fn run(&mut self) -> Result<Progress, DownloadError> {
        // The publisher's stated length comes first: it is what a truncated
        // transfer is measured against.
        self.expected_length = self.source.length().await?;
        if let Some(total) = self.expected_length {
            self.progress.total_bytes = Some(total);
            // A length over the ceiling is refused here, where the answer costs
            // one request, rather than after the transfer has written the whole
            // of it to be discarded.
            if total > self.max_bytes {
                return Err(DownloadError::TooLarge {
                    limit: self.max_bytes,
                    found: total,
                });
            }
        }

        let received = self.resume_offset().await;
        self.progress.received_bytes = received;
        if let Some(total) = self.expected_length
            && received > total
        {
            return Err(DownloadError::TooLong {
                found: received,
                expected: total,
            });
        }
        // A partial file already past the ceiling belongs to a transfer the
        // ceiling does not allow: it is refused rather than appended to, and
        // discarded rather than kept, because its length now fails every
        // resume and a wedged download with no escape is worse than starting
        // again.
        if received > self.max_bytes {
            self.discard_partial()?;
            return Err(DownloadError::TooLarge {
                limit: self.max_bytes,
                found: received,
            });
        }

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.partial_path)
            .await
            .map_err(io_error)?;

        let mut stream = self.source.bytes_from(received).await?;
        loop {
            // A pause, a cancel and a finish are all noticed between chunks.
            match self.control.state() {
                DownloadState::Cancelled => {
                    drop(stream);
                    drop(file);
                    self.discard_partial()?;
                    return Ok(self.progress);
                }
                DownloadState::Paused => {
                    return Ok(self.progress);
                }
                DownloadState::Finished => {
                    // A finish the caller set without running the transfer is
                    // not a completed download.
                    return Ok(self.progress);
                }
                DownloadState::Running => {}
            }

            // Cancellation is not only a state flag: it discards what was
            // transferred, because there is nothing to resume into.
            if self.control.state() == DownloadState::Cancelled {
                drop(stream);
                drop(file);
                self.discard_partial()?;
                return Ok(self.progress);
            }

            let (remaining, chunk) =
                match tokio::time::timeout(self.chunk_timeout, stream.next()).await {
                    Ok(step) => step,
                    Err(_elapsed) => return Err(DownloadError::Stalled),
                };
            stream = remaining;
            let Some(chunk) = chunk else {
                break;
            };
            // The pause or the cancel may have landed while this chunk was in
            // flight: a chunk fetched after the user pressed either is dropped,
            // not written, so stopping is prompt rather than one chunk late -
            // and a cancel discards what had already arrived.
            match self.control.state() {
                DownloadState::Cancelled => {
                    drop(stream);
                    drop(file);
                    self.discard_partial()?;
                    return Ok(self.progress);
                }
                DownloadState::Running => {}
                DownloadState::Paused | DownloadState::Finished => {
                    return Ok(self.progress);
                }
            }
            let chunk = chunk?;
            file.write_all(&chunk).await.map_err(io_error)?;
            // Tokio's file write completes when the bytes are accepted into
            // its internal buffer, not when the blocking write reaches the
            // file. The partial file is the resume state, so wait for the
            // write before counting the chunk: otherwise a pause can return
            // a length that is a chunk ahead of the file, and the resume can
            // append a duplicate range when the late write lands.
            file.flush().await.map_err(io_error)?;
            self.progress.received_bytes += chunk.len() as u64;

            if let (Some(total), received) = (self.expected_length, self.progress.received_bytes)
                && received > total
            {
                return Err(DownloadError::TooLong {
                    found: received,
                    expected: total,
                });
            }
            // The ceiling bounds a source that states no length as well: the
            // transfer stops the moment the count passes it, rather than
            // reading to the end of the body to find out how long the body is.
            // At most the chunk that crossed the ceiling is written past it,
            // and then the partial is discarded: a file past the ceiling
            // cannot be resumed under this ceiling, so a fresh attempt under a
            // larger one starts clean.
            if self.progress.received_bytes > self.max_bytes {
                drop(stream);
                drop(file);
                self.discard_partial()?;
                return Err(DownloadError::TooLarge {
                    limit: self.max_bytes,
                    found: self.progress.received_bytes,
                });
            }
        }

        // The stream ended: the transfer is complete only if the publisher's
        // stated length is met.
        if let Some(total) = self.expected_length
            && self.progress.received_bytes < total
        {
            return Err(DownloadError::Truncated {
                received: self.progress.received_bytes,
                expected: total,
            });
        }
        file.flush().await.map_err(io_error)?;
        self.control.finish();
        Ok(self.progress)
    }

    /// The offset a resume starts from: the partial file's length.
    async fn resume_offset(&self) -> u64 {
        tokio::fs::metadata(&self.partial_path)
            .await
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    }

    /// Discard the partial file a cancelled download leaves behind.
    pub fn discard_partial(&self) -> Result<(), DownloadError> {
        if self.partial_path.exists() {
            std::fs::remove_file(&self.partial_path).map_err(io_error)?;
        }
        Ok(())
    }
}

fn io_error(error: std::io::Error) -> DownloadError {
    DownloadError::Io(error.to_string())
}

/// A source that serves a fixed buffer, so the downloader is testable without
/// a network - and without a server that would have to cooperate about ranges.
pub struct MemorySource {
    bytes: Vec<u8>,
    /// The length the source *claims*, which the tests set to a lie when they
    /// need to.
    stated_length: Option<u64>,
}

impl MemorySource {
    pub fn new(bytes: Vec<u8>) -> Self {
        let stated_length = Some(bytes.len() as u64);
        Self {
            bytes,
            stated_length,
        }
    }

    /// A source that claims a length other than the bytes it holds.
    pub fn with_stated_length(bytes: Vec<u8>, stated_length: u64) -> Self {
        Self {
            bytes,
            stated_length: Some(stated_length),
        }
    }

    /// A source that states no length, like a server sending chunked.
    pub fn without_length(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            stated_length: None,
        }
    }
}

impl ByteSource for MemorySource {
    fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>> {
        let stated_length = self.stated_length;
        Box::pin(async move { Ok(stated_length) })
    }

    fn bytes_from(&self, offset: u64) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>> {
        let start = offset.min(self.bytes.len() as u64) as usize;
        let remaining = self.bytes[start..].to_vec();
        Box::pin(async move { Ok(Box::new(VecChunks { remaining }) as Box<dyn ByteChunks>) })
    }
}

/// An in-memory chunk iterator, so nothing has to be async to be a source.
struct VecChunks {
    remaining: Vec<u8>,
}

impl ByteChunks for VecChunks {
    fn next(self: Box<Self>) -> SourceFuture<ChunkStep> {
        let mut this = *self;
        if this.remaining.is_empty() {
            return Box::pin(async {
                (
                    Box::new(VecChunks {
                        remaining: Vec::new(),
                    }) as Box<dyn ByteChunks>,
                    None,
                )
            });
        }
        let take = this.remaining.len().min(CHUNK_SIZE);
        let chunk: Vec<u8> = this.remaining.drain(..take).collect();
        Box::pin(async move { (Box::new(this) as Box<dyn ByteChunks>, Some(Ok(chunk))) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::DownloadControl;
    use std::sync::Arc;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    /// Read a file the way the input policy requires: in bounded chunks, with
    /// a total cap, so a test can never become the unbounded read the policy
    /// forbids. The store's digest reads the same way.
    fn read_capped(path: &std::path::Path, cap: u64) -> Vec<u8> {
        use std::io::Read as _;
        let mut file = std::fs::File::open(path).expect("the file");
        let mut bytes = Vec::new();
        let mut remaining = cap;
        let mut chunk = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let want = remaining.min(chunk.len() as u64) as usize;
            let read = file.read(&mut chunk[..want]).expect("the capped read");
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read]);
            remaining -= read as u64;
        }
        bytes
    }

    fn source(bytes: Vec<u8>) -> Arc<dyn ByteSource> {
        Arc::new(MemorySource::new(bytes)) as Arc<dyn ByteSource>
    }

    #[test]
    fn a_full_download_writes_every_byte_and_finishes() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            let mut downloader =
                Downloader::new(source(vec![7u8; 200_000]), control.clone(), &partial);

            let progress = downloader.run().await.expect("the download completes");

            assert_eq!(progress.received_bytes, 200_000);
            assert_eq!(progress.total_bytes, Some(200_000));
            assert_eq!(progress.fraction(), Some(1.0));
            assert_eq!(control.state(), DownloadState::Finished);
            assert_eq!(
                std::fs::metadata(&partial).expect("the partial file").len(),
                200_000
            );
        });
    }

    #[test]
    fn a_pause_mid_download_keeps_the_partial_and_a_resume_completes_it() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            // A source that pauses itself after two chunks, so the pause lands
            // in the middle of the transfer rather than before it starts.
            let pausing = Arc::new(PausingSource {
                inner: MemorySource::new(vec![3u8; 200_000]),
                chunks_before_pause: 2,
                control: control.clone(),
            });

            let mut first = Downloader::new(pausing, control.clone(), &partial);
            let paused = first.run().await.expect("it stops at the pause");

            assert_eq!(control.state(), DownloadState::Paused);
            assert_eq!(
                paused.received_bytes,
                2 * CHUNK_SIZE as u64,
                "the pause lands between chunks, mid-transfer"
            );
            // Check the file, not just progress: tokio resolves a write
            // before the blocking write lands, and hosted CI caught the file
            // a chunk behind the count. The downloader now flushes each
            // chunk before counting it.
            assert_eq!(
                std::fs::metadata(&partial).expect("the partial file").len(),
                2 * CHUNK_SIZE as u64,
                "what arrived is kept for the resume"
            );

            // The partial file is the resume state: its length is the offset.
            control.resume();
            let mut resumed =
                Downloader::new(source(vec![3u8; 200_000]), control.clone(), &partial);
            let progress = resumed.run().await.expect("the resume completes");

            assert_eq!(progress.received_bytes, 200_000);
            assert_eq!(control.state(), DownloadState::Finished);
            assert_eq!(
                std::fs::metadata(&partial).expect("the file").len(),
                200_000
            );
        });
    }

    /// A source that asks the download's own control for a pause after a fixed
    /// number of chunks, which is what a real UI pause button does.
    struct PausingSource {
        inner: MemorySource,
        chunks_before_pause: usize,
        control: DownloadControl,
    }

    impl ByteSource for PausingSource {
        fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>> {
            self.inner.length()
        }

        fn bytes_from(
            &self,
            offset: u64,
        ) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>> {
            let inner = self.inner.bytes_from(offset);
            let chunks_before_pause = self.chunks_before_pause;
            let control = self.control.clone();
            Box::pin(async move {
                let chunks = inner.await?;
                Ok(Box::new(PausingChunks {
                    chunks,
                    chunks_before_pause,
                    control,
                }) as Box<dyn ByteChunks>)
            })
        }
    }

    struct PausingChunks {
        chunks: Box<dyn ByteChunks>,
        chunks_before_pause: usize,
        control: DownloadControl,
    }

    impl ByteChunks for PausingChunks {
        fn next(self: Box<Self>) -> SourceFuture<ChunkStep> {
            let mut this = *self;
            if this.chunks_before_pause == 0 {
                this.control.pause();
            } else {
                this.chunks_before_pause -= 1;
            }
            // The wrapper hands itself back each time: returning the inner
            // stream's box would drop the pause counter after one chunk.
            let inner = std::mem::replace(
                &mut this.chunks,
                Box::new(VecChunks {
                    remaining: Vec::new(),
                }),
            );
            Box::pin(async move {
                let (chunks, chunk) = inner.next().await;
                this.chunks = chunks;
                (Box::new(this) as Box<dyn ByteChunks>, chunk)
            })
        }
    }

    #[test]
    fn a_cancel_means_the_partial_is_discarded_not_kept() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            control.cancel();
            let mut downloader =
                Downloader::new(source(vec![1u8; 1000]), control.clone(), &partial);

            downloader.run().await.expect("it stops at the cancel");
            assert_eq!(control.state(), DownloadState::Cancelled);
            // `run` discards it, because a caller should not have to remember:
            // the module documents that a cancel leaves nothing to resume.
            assert!(
                !partial.exists(),
                "a cancelled download leaves nothing behind"
            );
        });
    }

    #[test]
    fn a_cancel_that_lands_mid_transfer_discards_what_arrived() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            // A source that cancels itself after two chunks, so the
            // cancellation lands after bytes are already on disk.
            let cancelling = Arc::new(CancellingSource {
                inner: MemorySource::new(vec![9u8; 200_000]),
                chunks_before_cancel: 2,
                control: control.clone(),
            });

            let mut downloader = Downloader::new(cancelling, control.clone(), &partial);
            downloader.run().await.expect("it stops at the cancel");

            assert_eq!(control.state(), DownloadState::Cancelled);
            assert!(
                !partial.exists(),
                "bytes that arrived before the cancel are discarded too"
            );
        });
    }

    /// A source that asks the download's own control to cancel after a fixed
    /// number of chunks.
    struct CancellingSource {
        inner: MemorySource,
        chunks_before_cancel: usize,
        control: DownloadControl,
    }

    impl ByteSource for CancellingSource {
        fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>> {
            self.inner.length()
        }

        fn bytes_from(
            &self,
            offset: u64,
        ) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>> {
            let inner = self.inner.bytes_from(offset);
            let chunks_before_cancel = self.chunks_before_cancel;
            let control = self.control.clone();
            Box::pin(async move {
                let chunks = inner.await?;
                Ok(Box::new(CancellingChunks {
                    chunks,
                    chunks_before_cancel,
                    control,
                }) as Box<dyn ByteChunks>)
            })
        }
    }

    struct CancellingChunks {
        chunks: Box<dyn ByteChunks>,
        chunks_before_cancel: usize,
        control: DownloadControl,
    }

    impl ByteChunks for CancellingChunks {
        fn next(self: Box<Self>) -> SourceFuture<ChunkStep> {
            let mut this = *self;
            if this.chunks_before_cancel == 0 {
                this.control.cancel();
            } else {
                this.chunks_before_cancel -= 1;
            }
            let inner = std::mem::replace(
                &mut this.chunks,
                Box::new(VecChunks {
                    remaining: Vec::new(),
                }),
            );
            Box::pin(async move {
                let (chunks, chunk) = inner.next().await;
                this.chunks = chunks;
                (Box::new(this) as Box<dyn ByteChunks>, chunk)
            })
        }
    }

    #[test]
    fn a_transfer_that_stops_short_of_the_stated_length_fails() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            // The source holds 100 bytes but states 200.
            let short = Arc::new(MemorySource::with_stated_length(vec![9u8; 100], 200));
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(short, control, &partial);

            let error = downloader.run().await.unwrap_err();
            assert_eq!(
                error,
                DownloadError::Truncated {
                    received: 100,
                    expected: 200
                }
            );
        });
    }

    #[test]
    fn a_partial_longer_than_the_stated_length_is_refused() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            std::fs::write(&partial, vec![4u8; 500]).expect("a partial file");
            // The source states 100 but the partial is already 500.
            let lying = Arc::new(MemorySource::with_stated_length(vec![4u8; 100], 100));
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(lying, control, &partial);

            let error = downloader.run().await.unwrap_err();
            assert_eq!(
                error,
                DownloadError::TooLong {
                    found: 500,
                    expected: 100
                }
            );
        });
    }

    /// A ceiling low enough for a test to reach, rather than the 8 GiB default.
    const CEILING: u64 = 100_000;

    #[test]
    fn a_stated_length_over_the_ceiling_is_refused_before_a_byte_moves() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            // The source holds and states 200_000, over a 100_000 ceiling.
            let mut downloader = Downloader::new(source(vec![6u8; 200_000]), control, &partial)
                .with_max_bytes(CEILING);

            let error = downloader.run().await.unwrap_err();

            assert_eq!(
                error,
                DownloadError::TooLarge {
                    limit: CEILING,
                    found: 200_000
                }
            );
            assert!(
                !partial.exists(),
                "an over-ceiling partial is discarded rather than left to fail every resume"
            );
            assert!(
                !partial.exists(),
                "no byte was transferred, so nothing was written"
            );
            assert_eq!(downloader.progress().received_bytes, 0);
        });
    }

    #[test]
    fn a_lengthless_source_over_the_ceiling_is_stopped_mid_stream() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(
                Arc::new(MemorySource::without_length(vec![8u8; 200_000])),
                control,
                &partial,
            )
            .with_max_bytes(CEILING);

            let error = downloader.run().await.unwrap_err();

            // Two 64 KiB chunks: the count passes the ceiling on the second,
            // which is where the transfer stops rather than at the end.
            assert_eq!(
                error,
                DownloadError::TooLarge {
                    limit: CEILING,
                    found: 2 * CHUNK_SIZE as u64
                }
            );
            // The chunk that crossed the ceiling is the last one written, and
            // the file is then discarded: a partial past the ceiling fails
            // every later resume, so keeping it would wedge the download.
            assert!(
                !partial.exists(),
                "an over-ceiling partial is discarded rather than left to fail every resume"
            );
        });
    }

    #[test]
    fn a_partial_file_past_the_ceiling_is_refused_on_resume() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            std::fs::write(&partial, vec![4u8; 200_000]).expect("a partial file");
            // The source states no length, so the ceiling is the only bound
            // this resume is measured against.
            let mut downloader = Downloader::new(
                Arc::new(MemorySource::without_length(vec![4u8; 200_000])),
                DownloadControl::new(),
                &partial,
            )
            .with_max_bytes(CEILING);

            let error = downloader.run().await.unwrap_err();

            assert_eq!(
                error,
                DownloadError::TooLarge {
                    limit: CEILING,
                    found: 200_000
                }
            );
            assert!(
                !partial.exists(),
                "an over-ceiling partial is discarded rather than left to fail every resume"
            );
            assert_eq!(
                downloader.progress().received_bytes,
                200_000,
                "the partial file's length is the offset it measured"
            );
        });
    }

    #[test]
    fn a_lengthless_source_under_the_ceiling_completes() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            // The same payload the test above is refused for, under a ceiling
            // that holds it: no false refusal.
            let mut downloader = Downloader::new(
                Arc::new(MemorySource::without_length(vec![2u8; 200_000])),
                control.clone(),
                &partial,
            )
            .with_max_bytes(300_000);

            let progress = downloader.run().await.expect("it completes");

            assert_eq!(progress.received_bytes, 200_000);
            assert_eq!(progress.total_bytes, None, "no length was stated");
            assert_eq!(control.state(), DownloadState::Finished);
            assert_eq!(
                std::fs::metadata(&partial).expect("the file").len(),
                200_000
            );
        });
    }

    #[test]
    fn progress_grows_and_is_reported_as_a_fraction() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            let mut downloader =
                Downloader::new(source(vec![5u8; 130_000]), control.clone(), &partial);

            let _ = downloader.run().await.expect("the download completes");
            let progress = downloader.progress();
            assert!(progress.fraction().expect("a known total") > 0.99);
            assert_eq!(progress.received_bytes, 130_000);
        });
    }

    #[test]
    fn a_source_with_no_stated_length_cannot_report_truncation() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(
                Arc::new(MemorySource::without_length(vec![2u8; 50])),
                control.clone(),
                &partial,
            );

            let progress = downloader.run().await.expect("it completes");
            assert_eq!(progress.received_bytes, 50);
            assert_eq!(progress.total_bytes, None, "no length was stated");
            assert_eq!(progress.fraction(), None);
        });
    }

    #[test]
    fn a_resume_does_not_reread_what_was_already_written() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            // Half the file is already on disk from an earlier attempt.
            let half = 100_000usize;
            let bytes: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            std::fs::write(&partial, &bytes[..half]).expect("the earlier partial");
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(source(bytes.clone()), control, &partial);

            let progress = downloader.run().await.expect("the resume completes");
            assert_eq!(progress.received_bytes, 200_000);
            // And the file is the whole model, not the resumed half twice.
            assert_eq!(read_capped(&partial, 4 * 1024 * 1024), bytes);
        });
    }

    #[test]
    fn a_silent_connection_stalls_instead_of_hanging_forever() {
        block_on(async {
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(Arc::new(PendingSource), control, &partial)
                .with_chunk_timeout(Duration::from_millis(10));

            let error = match downloader.run().await {
                Ok(progress) => panic!("the stream should stall, got {progress:?}"),
                Err(error) => error,
            };
            assert_eq!(error, DownloadError::Stalled);
        });
    }

    /// A source that opens a connection and then never sends a byte.
    struct PendingSource;

    impl ByteSource for PendingSource {
        fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>> {
            Box::pin(async { Ok(None) })
        }

        fn bytes_from(
            &self,
            _offset: u64,
        ) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>> {
            Box::pin(async { Ok(Box::new(PendingChunks) as Box<dyn ByteChunks>) })
        }
    }

    struct PendingChunks;

    impl ByteChunks for PendingChunks {
        fn next(self: Box<Self>) -> SourceFuture<ChunkStep> {
            Box::pin(async {
                std::future::pending::<()>().await;
                unreachable!("a pending future never resumes")
            })
        }
    }
}
