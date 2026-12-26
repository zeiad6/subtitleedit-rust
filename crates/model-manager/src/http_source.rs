//! An HTTP source for the downloader: `Range` requests against a publisher's
//! model file.
//!
//! Two things about this path are worth stating plainly.
//!
//! **A model download is not an AI task.** The privacy gate in
//! `ai-orchestrator::privacy` governs what an *inference* request may send;
//! a model download is a separate, user-initiated network action with its own
//! disclosure, and the user can always sideload a verified file instead. That
//! is why redirects are followed here: HuggingFace and every other model host
//! hand the bytes off to a CDN, and a download that could not follow a
//! redirect would be a download that did not work.
//!
//! **What makes the path safe is the digest, not the destination.** Even a
//! hostile redirect can only deliver bytes that fail the store's SHA-256
//! check. So this source follows redirects, and the store refuses anything
//! that does not match the publisher's stated digest.
//!
//! The source answers the downloader's one question - the bytes from `offset`
//! onward - with a `Range: bytes={offset}-` request, and states the length
//! from the response's `Content-Range` total, which is the only value that
//! accounts for a resumed transfer.
//!
//! **How much may be written is the downloader's decision, not this source's.**
//! The source reports the publisher's length, or `None` when the response states
//! none; the downloader's ceiling decides what happens next, refusing a stated
//! length above it before the body is requested and stopping a lengthless body
//! mid-stream. A source that could not be bounded by that ceiling would leave a
//! chunked response as the one path with no size limit at all.

use crate::download::{ByteChunks, ByteSource, ChunkStep, DownloadError, SourceFuture};

/// The HTTP source.
pub struct HttpRangeSource {
    client: reqwest::Client,
    url: String,
}

impl HttpRangeSource {
    /// A source for `url`. It reports the publisher's length and serves the
    /// bytes from any offset; how many bytes may be written is the
    /// [`crate::download::Downloader`]'s ceiling, which applies
    /// [`crate::download::DEFAULT_MAX_DOWNLOAD_BYTES`] unless the caller states
    /// another one.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                // A model download is bounded by the downloader's own
                // progress; this is a ceiling on a single stalled connection,
                // not on the transfer.
                .connect_timeout(std::time::Duration::from_secs(30))
                .read_timeout(std::time::Duration::from_secs(60))
                .build()
                .expect("an HTTP client builds"),
            url: url.into(),
        }
    }

    /// The `Range` header one request sends, as a pure function so it can be
    /// checked without a server.
    pub fn range_header(offset: u64) -> String {
        format!("bytes={offset}-")
    }
}

impl ByteSource for HttpRangeSource {
    fn length(&self) -> SourceFuture<Result<Option<u64>, DownloadError>> {
        let client = self.client.clone();
        let url = self.url.clone();
        Box::pin(async move {
            // A one-byte range request: the answer's `Content-Range` states
            // the total, which is the only length that accounts for a resumed
            // transfer.
            let response = client
                .get(&url)
                .header("Range", Self::range_header(0))
                .send()
                .await
                .map_err(unavailable)?;
            if let Some(total) = total_from_content_range(response.headers()) {
                return Ok(Some(total));
            }
            // `content_length()` is not a future in reqwest 0.12: the length
            // is a header, already in hand.
            Ok(response.content_length().filter(|length| *length > 0))
        })
    }

    fn bytes_from(&self, offset: u64) -> SourceFuture<Result<Box<dyn ByteChunks>, DownloadError>> {
        let client = self.client.clone();
        let url = self.url.clone();
        Box::pin(async move {
            let response = client
                .get(&url)
                .header("Range", Self::range_header(offset))
                .send()
                .await
                .map_err(unavailable)?;
            let status = response.status();
            if status.is_server_error() {
                return Err(DownloadError::Unavailable);
            }
            // 416 is "the range cannot be satisfied", which is what a
            // publisher that refuses a resume looks like.
            if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                return Err(DownloadError::Truncated {
                    received: offset,
                    expected: offset,
                });
            }
            // The body is pumped into a bounded channel by its own task: the
            // caller's stream owns the receiver, so dropping it stops the
            // transfer - which is what a pause and a cancel amount to. A full
            // channel slows the network read instead of buffering an entire
            // model in memory.
            let (sender, receiver) = tokio::sync::mpsc::channel(4);
            tokio::spawn(async move {
                let mut response = response;
                loop {
                    match response.chunk().await {
                        Ok(Some(chunk)) => {
                            if sender.send(Ok(chunk.to_vec())).await.is_err() {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(_) => {
                            let _ = sender.send(Err(DownloadError::Unavailable)).await;
                            break;
                        }
                    }
                }
            });
            Ok(Box::new(ChannelChunks { receiver }) as Box<dyn ByteChunks>)
        })
    }
}

/// The total length out of a `Content-Range: bytes 0-0/12345` header.
fn total_from_content_range(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let value = headers.get(reqwest::header::CONTENT_RANGE)?;
    let value = value.to_str().ok()?;
    let total = value.rsplit('/').next()?;
    if total == "*" {
        return None;
    }
    total.parse().ok()
}

/// A response body arriving over a channel, pulled one chunk at a time.
struct ChannelChunks {
    receiver: tokio::sync::mpsc::Receiver<Result<Vec<u8>, DownloadError>>,
}

impl ByteChunks for ChannelChunks {
    fn next(self: Box<Self>) -> SourceFuture<ChunkStep> {
        let mut this = *self;
        Box::pin(async move {
            let chunk = this.receiver.recv().await;
            (Box::new(this) as Box<dyn ByteChunks>, chunk)
        })
    }
}

fn unavailable(error: reqwest::Error) -> DownloadError {
    // A transport failure is the source's own problem; the downloader's
    // retry-and-resume logic is what recovers from it.
    let _ = error;
    DownloadError::Unavailable
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::{ByteSource, Downloader};
    use crate::store::DownloadControl;
    use std::io::Read as _;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    /// A loopback server that honours `Range`, so the downloader's resume is
    /// exercised over a real socket rather than a mock's call log.
    ///
    /// It serves one body for every request and answers `206` with the slice
    /// the range asks for, or `200` with the whole body when the range is
    /// absent or unsatisfiable-in-the-other-direction.
    struct RangeServer {
        base_url: String,
    }

    impl RangeServer {
        fn start(body: Vec<u8>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
            let port = listener.local_addr().expect("an address").port();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let mut buffer = [0u8; 2048];
                    let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                    // "bytes=100000-": the trailing dash is part of the header,
                    // not part of the number.
                    // Header names arrive lowercase on the wire, and the trailing
                    // dash is part of the header, not part of the number.
                    let offset = request
                        .lines()
                        .find_map(|line| {
                            let lowered = line.trim().to_ascii_lowercase();
                            lowered
                                .strip_prefix("range: bytes=")
                                .and_then(|value| value.trim_end_matches('-').parse::<u64>().ok())
                        })
                        .unwrap_or(0);

                    let served = offset.min(body.len() as u64) as usize;
                    let payload = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        served,
                        body.len().saturating_sub(1),
                        body.len(),
                        body.len() - served,
                    );
                    let mut response = payload.into_bytes();
                    response.extend_from_slice(&body[served..]);
                    let _ = std::io::Write::write_all(&mut stream, &response);
                    let _ = std::io::Write::flush(&mut stream);
                }
            });
            Self {
                base_url: format!("http://127.0.0.1:{port}"),
            }
        }
    }

    #[test]
    fn the_range_header_is_the_standard_form() {
        assert_eq!(HttpRangeSource::range_header(0), "bytes=0-");
        assert_eq!(HttpRangeSource::range_header(65536), "bytes=65536-");
    }

    #[test]
    fn a_full_download_over_http_writes_every_byte() {
        block_on(async {
            let body: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            let server = RangeServer::start(body.clone());
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();

            let mut downloader = Downloader::new(
                Arc::new(HttpRangeSource::new(&server.base_url)) as Arc<dyn ByteSource>,
                control.clone(),
                &partial,
            );
            let progress = downloader.run().await.expect("the download completes");

            assert_eq!(progress.received_bytes, body.len() as u64);
            assert_eq!(progress.total_bytes, Some(body.len() as u64));
            assert_eq!(control.state(), crate::store::DownloadState::Finished);
        });
    }

    #[test]
    fn a_body_over_the_ceiling_is_refused_before_the_body_is_requested() {
        block_on(async {
            let body: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            let server = RangeServer::start(body.clone());
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");

            let mut downloader = Downloader::new(
                Arc::new(HttpRangeSource::new(&server.base_url)) as Arc<dyn ByteSource>,
                DownloadControl::new(),
                &partial,
            )
            .with_max_bytes(100_000);

            let error = downloader.run().await.unwrap_err();

            assert_eq!(
                error,
                crate::download::DownloadError::TooLarge {
                    limit: 100_000,
                    found: body.len() as u64,
                }
            );
            assert!(
                !partial.exists(),
                "the length is refused before the body is asked for"
            );
        });
    }

    #[test]
    fn a_resume_over_http_starts_from_the_partial_files_length() {
        block_on(async {
            let body: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            let server = RangeServer::start(body.clone());
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let half = 100_000usize;
            std::fs::write(&partial, &body[..half]).expect("the earlier partial");

            let mut downloader = Downloader::new(
                Arc::new(HttpRangeSource::new(&server.base_url)) as Arc<dyn ByteSource>,
                DownloadControl::new(),
                &partial,
            );
            let progress = downloader.run().await.expect("the resume completes");

            assert_eq!(progress.received_bytes, body.len() as u64);
            // The file is the whole model, not the resumed half twice. Read
            // the way the input policy requires: bounded chunks, capped total.
            let mut file = std::fs::File::open(&partial).expect("the file");
            let mut written = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let read = file.read(&mut chunk).expect("the capped read");
                if read == 0 {
                    break;
                }
                written.extend_from_slice(&chunk[..read]);
            }
            assert_eq!(written, body);
        });
    }

    #[test]
    fn the_total_length_comes_from_the_content_range() {
        // "bytes 0-2047/1048576" states a total of 1048576.
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::CONTENT_RANGE,
            reqwest::header::HeaderValue::from_static("bytes 0-2047/1048576"),
        );
        assert_eq!(total_from_content_range(&headers), Some(1048576));

        // A star means the server does not state a total.
        let mut unknown = reqwest::header::HeaderMap::new();
        unknown.insert(
            reqwest::header::CONTENT_RANGE,
            reqwest::header::HeaderValue::from_static("bytes 0-2047/*"),
        );
        assert_eq!(total_from_content_range(&unknown), None);
    }

    //======================================================================
    // Live HTTPS tests: a loopback TLS listener with a test certificate.
    //======================================================================

    /// The test certificate and key under `tests/fixtures/` are valid for
    /// 127.0.0.1 and localhost. They are test-only material and never used by
    /// production code.
    const TEST_CA_PEM: &str = include_str!("../tests/fixtures/ca-cert.pem");
    const TEST_CERT_PEM: &str = include_str!("../tests/fixtures/test-cert.pem");
    const TEST_KEY_PEM: &str = include_str!("../tests/fixtures/test-key.pem");

    /// Decode the base64 body of one PEM block without adding a dependency.
    fn pem_der(pem: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buffer: u32 = 0;
        let mut bits: u32 = 0;
        let body: String = pem
            .lines()
            .filter(|line| !line.trim_start().starts_with("-----"))
            .collect();
        for byte in body.bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => continue,
            };
            buffer = (buffer << 6) | u32::from(value);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buffer >> bits) as u8);
                buffer &= (1u32 << bits) - 1;
            }
        }
        out
    }

    /// A loopback HTTPS server that honours `Range` and records the requests
    /// it actually received, so a test can prove the TLS path was exercised.
    struct TlsRangeServer {
        base_url: String,
        requests: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl TlsRangeServer {
        fn start(body: Vec<u8>) -> Self {
            use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

            let certificate = CertificateDer::from(pem_der(TEST_CERT_PEM));
            let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pem_der(TEST_KEY_PEM)));
            // rustls deprecates the ring provider because it lacks post-quantum
            // key exchange. ring is the workspace's only rustls provider and
            // post-quantum resistance is irrelevant to a loopback test handshake.
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("the ring provider supports the default protocol versions")
                .with_no_client_auth()
                .with_single_cert(vec![certificate], key)
                .expect("the test certificate and key form a valid server config");
            let config = Arc::new(config);

            let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
            listener
                .set_nonblocking(true)
                .expect("the listener can be polled");
            let port = listener.local_addr().expect("an address").port();
            let stop = Arc::new(AtomicBool::new(false));
            let requests = Arc::new(AtomicUsize::new(0));
            let stop_thread = Arc::clone(&stop);
            let requests_thread = Arc::clone(&requests);
            let thread = std::thread::spawn(move || {
                loop {
                    if stop_thread.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    match listener.accept() {
                        Ok((stream, _)) => {
                            // macOS and Windows inherit the listener's
                            // non-blocking flag on accepted sockets; the TLS
                            // handler reads and writes expect blocking I/O.
                            if stream.set_nonblocking(false).is_err() {
                                continue;
                            }
                            let config = Arc::clone(&config);
                            let body = body.clone();
                            let requests = Arc::clone(&requests_thread);
                            std::thread::spawn(move || {
                                let _ = serve_tls_request(stream, config, body, requests);
                            });
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                base_url: format!("https://127.0.0.1:{port}"),
                requests,
                stop,
                thread: Some(thread),
            }
        }

        fn served_requests(&self) -> usize {
            self.requests.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    impl Drop for TlsRangeServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// Read one HTTP request from a TLS stream and answer it with `206` for
    /// the requested byte range (or `416` past the end).
    fn serve_tls_request(
        stream: std::net::TcpStream,
        config: Arc<rustls::ServerConfig>,
        body: Vec<u8>,
        requests: Arc<AtomicUsize>,
    ) -> std::io::Result<()> {
        let connection = rustls::ServerConnection::new(config).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
        })?;
        let mut tls = rustls::StreamOwned::new(connection, stream);
        let mut request = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            let read = std::io::Read::read(&mut tls, &mut buffer)?;
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if request.windows(4).any(|window| window == b"\r\n\r\n") || request.len() > 16 * 1024 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&request);
        let offset = text
            .lines()
            .find_map(|line| {
                line.trim()
                    .to_ascii_lowercase()
                    .strip_prefix("range: bytes=")
                    .and_then(|value| {
                        value
                            .split('-')
                            .next()
                            .and_then(|start| start.parse::<usize>().ok())
                    })
            })
            .unwrap_or(0);
        requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let total = body.len();
        let response = if offset >= total {
            format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .into_bytes()
        } else {
            let served = &body[offset..];
            let mut response = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                offset,
                total - 1,
                total,
                served.len()
            )
            .into_bytes();
            response.extend_from_slice(served);
            response
        };
        std::io::Write::write_all(&mut tls, &response)?;
        std::io::Write::flush(&mut tls)?;
        Ok(())
    }

    /// A client that trusts exactly the test certificate, leaving production
    /// certificate validation untouched.
    fn trusted_client() -> reqwest::Client {
        let certificate =
            reqwest::Certificate::from_pem(TEST_CA_PEM.as_bytes()).expect("the test CA parses");
        reqwest::Client::builder()
            .add_root_certificate(certificate)
            .build()
            .expect("a client with the test root builds")
    }

    /// Construct the source with an injected client for the test only. The
    /// production constructor keeps using the default, fully validating client.
    fn source_with_client(url: &str, client: reqwest::Client) -> HttpRangeSource {
        HttpRangeSource {
            client,
            url: url.to_string(),
        }
    }

    #[test]
    fn an_https_download_writes_every_byte_over_a_real_tls_connection() {
        block_on(async {
            let body: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            let server = TlsRangeServer::start(body.clone());
            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("model.partial");
            let control = DownloadControl::new();

            let source = source_with_client(&server.base_url, trusted_client());
            let mut downloader = Downloader::new(
                Arc::new(source) as Arc<dyn ByteSource>,
                control.clone(),
                &partial,
            );
            let progress = downloader
                .run()
                .await
                .expect("the HTTPS download completes");

            assert_eq!(progress.received_bytes, body.len() as u64);
            assert_eq!(progress.total_bytes, Some(body.len() as u64));
            assert_eq!(control.state(), crate::store::DownloadState::Finished);
            assert!(
                server.served_requests() > 0,
                "the TLS listener served the request"
            );
            let mut file = std::fs::File::open(&partial).expect("the downloaded file");
            let mut written = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let read = file.read(&mut chunk).expect("the capped read");
                if read == 0 {
                    break;
                }
                written.extend_from_slice(&chunk[..read]);
            }
            assert_eq!(written, body);
        });
    }

    #[test]
    fn an_https_range_request_returns_the_requested_slice() {
        block_on(async {
            let body: Vec<u8> = (0..200_000u32).map(|index| index as u8).collect();
            let server = TlsRangeServer::start(body.clone());
            let source = source_with_client(&server.base_url, trusted_client());

            assert_eq!(source.length().await.expect("length"), Some(200_000));

            let mut stream = source
                .bytes_from(100_000)
                .await
                .expect("the range request succeeds");
            let mut received = Vec::new();
            loop {
                let (next, chunk) = stream.next().await;
                stream = next;
                match chunk {
                    Some(Ok(bytes)) => received.extend_from_slice(&bytes),
                    Some(Err(error)) => panic!("the range stream failed: {error}"),
                    None => break,
                }
            }
            assert_eq!(received, body[100_000..]);
            assert!(server.served_requests() >= 2, "both requests crossed TLS");
        });
    }

    #[test]
    fn the_default_client_refuses_the_self_signed_test_certificate() {
        block_on(async {
            let body: Vec<u8> = (0..8_192u32).map(|index| index as u8).collect();
            let server = TlsRangeServer::start(body);

            // Production construction: the default client, with normal root
            // validation and no test trust anchor.
            let source = HttpRangeSource::new(&server.base_url);
            let error = source
                .length()
                .await
                .expect_err("an untrusted certificate is refused");

            assert_eq!(error, DownloadError::Unavailable);
            assert_eq!(
                server.served_requests(),
                0,
                "the TLS handshake failed before any HTTP request was sent"
            );
        });
    }

    /// Exercises the production client against a real, publicly trusted HTTPS
    /// publisher. Off by default so unit tests stay offline; set
    /// `SUBTITLE_RUST_EXTERNAL_HTTPS_URL` to a byte-range-capable `https://`
    /// fixture to run it (D-028).
    #[test]
    fn an_external_https_download_works_when_configured() {
        let Ok(url) = std::env::var("SUBTITLE_RUST_EXTERNAL_HTTPS_URL") else {
            eprintln!(
                "external HTTPS model download test not run: set SUBTITLE_RUST_EXTERNAL_HTTPS_URL to a byte-range-capable https URL"
            );
            return;
        };
        assert!(
            url.starts_with("https://"),
            "the external fixture must use https"
        );
        block_on(async {
            let source = Arc::new(HttpRangeSource::new(&url));
            let total = source
                .length()
                .await
                .expect("the publisher answers over TLS")
                .expect("the publisher states a total length");
            assert!(total > 0, "the external fixture is non-empty");

            let dir = tempfile::tempdir().expect("a temp dir");
            let partial = dir.path().join("external.partial");
            let control = DownloadControl::new();
            let mut downloader = Downloader::new(
                Arc::clone(&source) as Arc<dyn ByteSource>,
                control.clone(),
                &partial,
            );
            let progress = downloader
                .run()
                .await
                .expect("the external HTTPS download completes");
            assert_eq!(progress.received_bytes, total);
            assert_eq!(control.state(), crate::store::DownloadState::Finished);
            let mut file = std::fs::File::open(&partial).expect("the downloaded file");
            let mut written = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let read = file.read(&mut chunk).expect("the capped read");
                if read == 0 {
                    break;
                }
                written.extend_from_slice(&chunk[..read]);
            }
            assert_eq!(written.len() as u64, total);

            let half = total / 2;
            let mut stream = source
                .bytes_from(half)
                .await
                .expect("the external range request succeeds");
            let mut tail = Vec::new();
            loop {
                let (next, chunk) = stream.next().await;
                stream = next;
                match chunk {
                    Some(Ok(bytes)) => tail.extend_from_slice(&bytes),
                    Some(Err(error)) => panic!("the external range stream failed: {error}"),
                    None => break,
                }
            }
            assert_eq!(
                tail,
                written[half as usize..],
                "the resumed range matches the downloaded bytes"
            );
        });
    }
}
