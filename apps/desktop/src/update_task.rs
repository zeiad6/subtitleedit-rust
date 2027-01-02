//! Streaming update transport and transaction orchestration for the desktop
//! shell.
//!
//! Manifest checks stay bounded by the updater crate's manifest ceiling. The
//! artifact download streams network chunks directly into a resumable `.part`
//! file through `updater::download::DownloadWriter`, so the shell never holds
//! a complete artifact in memory. Every request is cancellable, and a paused
//! download persists its exact prefix, validators and manifest identity before
//! reporting a pause.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

use updater::download::{CancellationToken, DownloadWriter};

use crate::app::{
    UpdateCheckResult, UpdateDownloadOutcome, UpdateFlowError, UpdateOffer, UpdateResource,
    blocking_task_error,
};

/// Download phase: bytes are still arriving.
pub(crate) const UPDATE_PHASE_DOWNLOAD: u8 = 0;
/// Install phase: bytes are verified, staged and swapped into place.
pub(crate) const UPDATE_PHASE_INSTALL: u8 = 1;

/// How long a single wait on a response body or request may idle before the
/// cancellation and pause flags are re-checked.
const FLAG_POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Maximum time a single socket read may stall before the transfer fails.
const READ_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time to establish a TLS connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Redirect cap for the production client.
const MAX_REDIRECTS: usize = 3;

/// The resumable partial artifact path beside the install target.
pub(crate) fn update_part_path(target: &Path) -> PathBuf {
    let mut name = target
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("subtitle-edit-desktop"));
    name.push(".update.part");
    target.with_file_name(name)
}

/// Builder for the production HTTPS client. Production callers must use
/// [`https_client`]; tests inject isolated test roots through this builder.
pub(crate) fn https_client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .read_timeout(READ_IDLE_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
}

/// An HTTPS-only HTTP client with bounded redirects and idle timeouts.
pub(crate) fn https_client() -> Result<reqwest::Client, UpdateFlowError> {
    https_client_builder()
        .build()
        .map_err(|error| UpdateFlowError::Client(error.to_string()))
}

/// Fetch the signed manifest envelope from an HTTPS URL with cancellation and
/// a hard ceiling of [`updater::MAX_MANIFEST_BYTES`].
async fn fetch_manifest_bytes(
    client: &reqwest::Client,
    url: &str,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, UpdateFlowError> {
    cancel.check().map_err(UpdateFlowError::from)?;
    let request = client.get(url).send();
    tokio::pin!(request);
    let mut response = loop {
        cancel.check().map_err(UpdateFlowError::from)?;
        match tokio::time::timeout(FLAG_POLL_INTERVAL, &mut request).await {
            Ok(Ok(response)) => break response,
            Ok(Err(error)) => return Err(UpdateFlowError::Body(error.to_string())),
            Err(_) => continue,
        }
    };
    if !response.status().is_success() {
        return Err(UpdateFlowError::Request {
            resource: UpdateResource::Manifest,
            status: response.status().as_u16(),
        });
    }
    let limit = updater::MAX_MANIFEST_BYTES as u64;
    if let Some(length) = response.content_length()
        && length > limit
    {
        return Err(UpdateFlowError::DeclaredTooLarge {
            resource: UpdateResource::Manifest,
            size: length,
            limit,
        });
    }
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        cancel.check().map_err(UpdateFlowError::from)?;
        let chunk = match tokio::time::timeout(FLAG_POLL_INTERVAL, response.chunk()).await {
            Ok(Ok(Some(chunk))) => chunk,
            Ok(Ok(None)) => break,
            Ok(Err(error)) => return Err(UpdateFlowError::Body(error.to_string())),
            Err(_) => continue,
        };
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Err(UpdateFlowError::BodyTooLarge {
                resource: UpdateResource::Manifest,
                limit,
            });
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Fetch, verify and compare the signed update manifest.
pub(crate) async fn check_update(
    url: String,
    anchor: String,
    current_version: String,
    channel: updater::Channel,
    platform: updater::Platform,
    arch: updater::Arch,
    cancel: CancellationToken,
) -> UpdateCheckResult {
    let client = https_client()?;
    check_update_with_client(
        &client,
        url,
        anchor,
        current_version,
        channel,
        platform,
        arch,
        cancel,
    )
    .await
}

/// [`check_update`] with an injected client, so E2E tests can use a loopback
/// TLS server with an isolated test root.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn check_update_with_client(
    client: &reqwest::Client,
    url: String,
    anchor: String,
    current_version: String,
    channel: updater::Channel,
    platform: updater::Platform,
    arch: updater::Arch,
    cancel: CancellationToken,
) -> UpdateCheckResult {
    let bytes = fetch_manifest_bytes(client, &url, &cancel).await?;
    cancel.check().map_err(UpdateFlowError::from)?;
    let verified = updater::verify_manifest(&bytes, &anchor)?;
    cancel.check().map_err(UpdateFlowError::from)?;
    let notes = verified.manifest.notes.clone();
    match updater::check_for_update(
        &verified.manifest,
        &current_version,
        channel,
        platform,
        arch,
    )? {
        updater::CheckOutcome::UpdateAvailable {
            version,
            artifact,
            mandatory,
        } => Ok(Some(UpdateOffer {
            version,
            notes,
            artifact,
            mandatory,
        })),
        updater::CheckOutcome::UpToDate { .. } => Ok(None),
    }
}

/// Inputs for one signed-feed manifest check against a verified trust root
/// with persisted replay protection.
///
/// The desktop update center is wired to the pinned-anchor path until the
/// owner activates a production feed; the signed-feed E2E suite drives this
/// trust-root path directly, so it is compiled into test builds only.
#[cfg(test)]
pub(crate) struct TrustCheckContext<'a> {
    /// HTTPS URL of the signed manifest envelope.
    pub(crate) url: String,
    /// Bootstrapped or rotated trust root verified by the caller.
    pub(crate) root: &'a updater::trust::VerifiedRoot,
    /// Path of the persisted replay-protection state for this feed.
    pub(crate) replay_state_path: &'a Path,
    /// Running client version.
    pub(crate) current_version: String,
    /// Channel the client follows.
    pub(crate) channel: updater::Channel,
    /// Target platform.
    pub(crate) platform: updater::Platform,
    /// Target architecture.
    pub(crate) arch: updater::Arch,
    /// Authoritative clock for freshness, key validity and replay checks.
    pub(crate) now_unix: i64,
}

/// Fetch, verify against a trust root, enforce freshness/replay/channel/
/// target rules, persist the accepted manifest identity and compare versions.
///
/// Unlike [`check_update_with_client`], which verifies against one pinned
/// public key, this path enforces the full TUF-style trust root: online key
/// role, validity window, revocation, threshold signatures and replay
/// protection. A manifest is recorded in replay state only after every check
/// has accepted it.
#[cfg(test)]
pub(crate) async fn check_update_with_trust(
    client: &reqwest::Client,
    context: TrustCheckContext<'_>,
    cancel: CancellationToken,
) -> UpdateCheckResult {
    let bytes = fetch_manifest_bytes(client, &context.url, &cancel).await?;
    cancel.check().map_err(UpdateFlowError::from)?;
    let verified =
        updater::trust::verify_manifest_with_root(&bytes, context.root, context.now_unix)?;
    let outcome = updater::check_for_update_at(
        &verified.manifest,
        &context.current_version,
        context.channel,
        context.platform,
        context.arch,
        context.now_unix,
    )?;
    let previous = updater::trust::load_replay_state(context.replay_state_path)?;
    let next = updater::trust::observe_manifest_for_replay(previous.as_ref(), &verified)?;
    updater::trust::save_replay_state(context.replay_state_path, &next)?;
    cancel.check().map_err(UpdateFlowError::from)?;
    let notes = verified.manifest.notes.clone();
    match outcome {
        updater::CheckOutcome::UpdateAvailable {
            version,
            artifact,
            mandatory,
        } => Ok(Some(UpdateOffer {
            version,
            notes,
            artifact,
            mandatory,
        })),
        updater::CheckOutcome::UpToDate { .. } => Ok(None),
    }
}

/// All inputs for one background download/install task.
pub(crate) struct DownloadTask {
    pub(crate) target: PathBuf,
    pub(crate) version: String,
    pub(crate) artifact: updater::Artifact,
    pub(crate) generation: u64,
    pub(crate) cancel: CancellationToken,
    pub(crate) pause: Arc<AtomicBool>,
    pub(crate) progress: Arc<AtomicU64>,
    pub(crate) phase: Arc<AtomicU8>,
    pub(crate) task_error: String,
}

/// Download, verify and transactionally install the offered update using the
/// production HTTPS client.
pub(crate) async fn download_and_install(task: DownloadTask) -> UpdateDownloadOutcome {
    let client = match https_client() {
        Ok(client) => client,
        Err(error) => {
            return UpdateDownloadOutcome::Failed {
                error,
                resumable_bytes: 0,
            };
        }
    };
    download_and_install_with_client(&client, task).await
}

/// [`download_and_install`] with an injected client for E2E tests.
pub(crate) async fn download_and_install_with_client(
    client: &reqwest::Client,
    task: DownloadTask,
) -> UpdateDownloadOutcome {
    let DownloadTask {
        target,
        version,
        artifact,
        generation,
        cancel,
        pause,
        progress,
        phase,
        task_error,
    } = task;
    let part = update_part_path(&target);
    let streamed = download_artifact_to_file(
        client, &part, &version, &artifact, &cancel, &pause, &progress,
    )
    .await;
    let part_file = match streamed {
        StreamResult::Complete(part_file) => part_file,
        StreamResult::Paused { downloaded } => return UpdateDownloadOutcome::Paused { downloaded },
        StreamResult::Cancelled => return UpdateDownloadOutcome::Cancelled,
        StreamResult::Failed {
            error,
            resumable_bytes,
        } => {
            return UpdateDownloadOutcome::Failed {
                error,
                resumable_bytes,
            };
        }
    };
    phase.store(UPDATE_PHASE_INSTALL, Ordering::Relaxed);
    let install_part = part_file.clone();
    let install_target = target.clone();
    let install_version = version.clone();
    let install_artifact = artifact.clone();
    let install_cancel = cancel.clone();
    let joined = tokio::task::spawn_blocking(move || {
        updater::transaction::install_transactional(
            &install_target,
            &install_part,
            &install_artifact,
            &install_version,
            generation,
            &install_cancel,
            &updater::transaction::InstallOptions::default(),
        )
    })
    .await;
    let _ = updater::download::discard_download(&part);
    match joined {
        Ok(Ok(journal)) => UpdateDownloadOutcome::Installed(PathBuf::from(journal.backup)),
        Ok(Err(updater::UpdateError::Cancelled)) => UpdateDownloadOutcome::Cancelled,
        Ok(Err(error)) => UpdateDownloadOutcome::Failed {
            error: error.into(),
            resumable_bytes: 0,
        },
        Err(join_error) => UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::Task(blocking_task_error(&task_error, join_error)),
            resumable_bytes: 0,
        },
    }
}

/// Outcome of one streaming artifact transfer attempt.
enum StreamResult {
    /// The verified artifact is complete at this path.
    Complete(PathBuf),
    /// Partial bytes and resumable metadata are persisted on disk.
    Paused { downloaded: u64 },
    /// The transfer was cancelled and its partial data removed.
    Cancelled,
    /// The transfer failed; `resumable_bytes` is non-zero when the prefix was
    /// persisted for a later resume.
    Failed {
        error: UpdateFlowError,
        resumable_bytes: u64,
    },
}

/// Why one attempt to start a transfer finished early.
enum SendOutcome {
    Response(reqwest::Response),
    Cancelled,
    Failed(UpdateFlowError),
}

/// How the response body reading loop ended before verification.
enum BodyStop {
    Completed,
    Paused,
    Cancelled,
    Failed(UpdateFlowError),
}

/// Download the artifact into `part` with Range resumption and safe fallback
/// to a fresh transfer when the server cannot honour a partial range.
async fn download_artifact_to_file(
    client: &reqwest::Client,
    part: &Path,
    version: &str,
    artifact: &updater::Artifact,
    cancel: &CancellationToken,
    pause: &AtomicBool,
    progress: &AtomicU64,
) -> StreamResult {
    if artifact.size == 0 || artifact.size > updater::MAX_ARTIFACT_BYTES {
        return StreamResult::Failed {
            error: UpdateFlowError::DeclaredTooLarge {
                resource: UpdateResource::Artifact,
                size: artifact.size,
                limit: updater::MAX_ARTIFACT_BYTES,
            },
            resumable_bytes: 0,
        };
    }
    let (mut writer, _, _) =
        match DownloadWriter::open_or_restart(part, version, artifact, cancel.clone()) {
            Ok(opened) => opened,
            Err(updater::UpdateError::Cancelled) => return StreamResult::Cancelled,
            Err(error) => {
                return StreamResult::Failed {
                    error: error.into(),
                    resumable_bytes: 0,
                };
            }
        };
    progress.store(writer.downloaded(), Ordering::Relaxed);
    let mut restart_used = false;
    let mut next_response: Option<reqwest::Response> = None;

    loop {
        if cancel.is_cancelled() {
            let _ = writer.cancel();
            return StreamResult::Cancelled;
        }
        let offset = writer.downloaded();
        let response = match next_response.take() {
            Some(response) => response,
            None => match send_artifact_request(client, &artifact.url, &writer, cancel).await {
                SendOutcome::Response(response) => response,
                SendOutcome::Cancelled => {
                    let _ = writer.cancel();
                    return StreamResult::Cancelled;
                }
                SendOutcome::Failed(error) => {
                    return persist_failure(writer, part, error, cancel);
                }
            },
        };
        let status = response.status();
        let (etag, last_modified) = response_validators(&response);
        let content_length = response.content_length();
        let content_range = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);

        if offset > 0 {
            if status == reqwest::StatusCode::PARTIAL_CONTENT {
                let range = content_range.as_deref().and_then(parse_content_range);
                let valid = range.is_some_and(|(start, end, total)| {
                    start == offset
                        && start <= end
                        && end < total
                        && end + 1 == total
                        && total == artifact.size
                        && content_length.is_none_or(|length| length == total - offset)
                });
                if !valid {
                    if !restart_used {
                        drop(response);
                        match restart_writer(writer, part, version, artifact, cancel, progress) {
                            Ok(fresh) => writer = fresh,
                            Err(result) => return result,
                        }
                        restart_used = true;
                        continue;
                    }
                    return persist_failure(
                        writer,
                        part,
                        UpdateFlowError::Body(
                            "the server returned an unusable partial range".to_string(),
                        ),
                        cancel,
                    );
                }
                apply_validators(&mut writer, etag, last_modified);
                let stop = run_body(response, &mut writer, cancel, pause, progress).await;
                return conclude_body(writer, part, stop, cancel);
            }
            if status == reqwest::StatusCode::OK {
                // The server ignored the range request or its validator did
                // not match: discard the partial prefix and stream this full
                // representation from byte zero in the same response.
                match restart_writer(writer, part, version, artifact, cancel, progress) {
                    Ok(fresh) => writer = fresh,
                    Err(result) => return result,
                }
                if let Some(length) = content_length
                    && length != artifact.size
                {
                    let error = UpdateFlowError::UnexpectedArtifactLength {
                        declared: length,
                        expected: artifact.size,
                    };
                    let _ = writer.cancel();
                    return StreamResult::Failed {
                        error,
                        resumable_bytes: 0,
                    };
                }
                apply_validators(&mut writer, etag, last_modified);
                let stop = run_body(response, &mut writer, cancel, pause, progress).await;
                return conclude_body(writer, part, stop, cancel);
            }
            if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                if !restart_used {
                    drop(response);
                    match restart_writer(writer, part, version, artifact, cancel, progress) {
                        Ok(fresh) => writer = fresh,
                        Err(result) => return result,
                    }
                    restart_used = true;
                    continue;
                }
                return persist_failure(
                    writer,
                    part,
                    UpdateFlowError::Request {
                        resource: UpdateResource::Artifact,
                        status: status.as_u16(),
                    },
                    cancel,
                );
            }
            if !status.is_success() {
                return persist_failure(
                    writer,
                    part,
                    UpdateFlowError::Request {
                        resource: UpdateResource::Artifact,
                        status: status.as_u16(),
                    },
                    cancel,
                );
            }
            if !restart_used {
                drop(response);
                match restart_writer(writer, part, version, artifact, cancel, progress) {
                    Ok(fresh) => writer = fresh,
                    Err(result) => return result,
                }
                restart_used = true;
                continue;
            }
            return persist_failure(
                writer,
                part,
                UpdateFlowError::Body("the server returned an unexpected status".to_string()),
                cancel,
            );
        }

        if status != reqwest::StatusCode::OK {
            if !status.is_success() {
                return persist_failure(
                    writer,
                    part,
                    UpdateFlowError::Request {
                        resource: UpdateResource::Artifact,
                        status: status.as_u16(),
                    },
                    cancel,
                );
            }
            return persist_failure(
                writer,
                part,
                UpdateFlowError::Body(format!(
                    "the artifact response used unexpected status {}",
                    status.as_u16()
                )),
                cancel,
            );
        }
        if let Some(length) = content_length
            && length != artifact.size
        {
            let error = UpdateFlowError::UnexpectedArtifactLength {
                declared: length,
                expected: artifact.size,
            };
            let _ = writer.cancel();
            return StreamResult::Failed {
                error,
                resumable_bytes: 0,
            };
        }
        apply_validators(&mut writer, etag, last_modified);
        let stop = run_body(response, &mut writer, cancel, pause, progress).await;
        return conclude_body(writer, part, stop, cancel);
    }
}

/// Reset the transfer to a fresh `.part` file after a server refused or
/// invalidated the resume range. Cancellation removes all partial data and
/// returns a terminal stream result.
fn restart_writer(
    old: DownloadWriter,
    part: &Path,
    version: &str,
    artifact: &updater::Artifact,
    cancel: &CancellationToken,
    progress: &AtomicU64,
) -> Result<DownloadWriter, StreamResult> {
    let _ = old.cancel();
    if cancel.is_cancelled() {
        return Err(StreamResult::Cancelled);
    }
    match DownloadWriter::fresh(part, version, artifact, cancel.clone()) {
        Ok(fresh) => {
            progress.store(0, Ordering::Relaxed);
            Ok(fresh)
        }
        Err(updater::UpdateError::Cancelled) => Err(StreamResult::Cancelled),
        Err(error) => Err(StreamResult::Failed {
            error: error.into(),
            resumable_bytes: 0,
        }),
    }
}

/// Persist validators from a response so a later resume can send `If-Range`.
fn apply_validators(
    writer: &mut DownloadWriter,
    etag: Option<String>,
    last_modified: Option<String>,
) {
    if etag.is_none() && last_modified.is_none() {
        return;
    }
    let (old_etag, old_last_modified) = writer.validators();
    let old_etag = old_etag.map(str::to_string);
    let old_last_modified = old_last_modified.map(str::to_string);
    writer.set_validators(etag.or(old_etag), last_modified.or(old_last_modified));
}

fn response_validators(response: &reqwest::Response) -> (Option<String>, Option<String>) {
    let etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let last_modified = response
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    (etag, last_modified)
}

/// Parse `Content-Range: bytes start-end/total`.
fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.trim();
    let (unit, rest) = value.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = rest.trim().split_once('/')?;
    let (start, end) = range.trim().split_once('-')?;
    let start = start.trim().parse::<u64>().ok()?;
    let end = end.trim().parse::<u64>().ok()?;
    let total = total.trim().parse::<u64>().ok()?;
    if start > end || end >= total {
        return None;
    }
    Some((start, end, total))
}

/// Send the artifact request, adding a validated Range/If-Range header when
/// resuming and polling the cancellation token while waiting for headers.
async fn send_artifact_request(
    client: &reqwest::Client,
    url: &str,
    writer: &DownloadWriter,
    cancel: &CancellationToken,
) -> SendOutcome {
    if cancel.is_cancelled() {
        return SendOutcome::Cancelled;
    }
    let mut request = client.get(url);
    let offset = writer.downloaded();
    if offset > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        let (etag, last_modified) = writer.validators();
        if let Some(etag) = etag {
            request = request.header(reqwest::header::IF_RANGE, etag.to_string());
        } else if let Some(last_modified) = last_modified {
            request = request.header(reqwest::header::IF_RANGE, last_modified.to_string());
        }
    }
    let send = request.send();
    tokio::pin!(send);
    loop {
        if cancel.is_cancelled() {
            return SendOutcome::Cancelled;
        }
        match tokio::time::timeout(FLAG_POLL_INTERVAL, &mut send).await {
            Ok(Ok(response)) => return SendOutcome::Response(response),
            Ok(Err(error)) => return SendOutcome::Failed(UpdateFlowError::Body(error.to_string())),
            Err(_) => continue,
        }
    }
}

/// Stream one response body into the writer, checking cancellation and pause
/// before every chunk wait. Each `append` is bounded and applies backpressure
/// because the next chunk is requested only after the previous write.
async fn run_body(
    mut response: reqwest::Response,
    writer: &mut DownloadWriter,
    cancel: &CancellationToken,
    pause: &AtomicBool,
    progress: &AtomicU64,
) -> BodyStop {
    loop {
        if cancel.is_cancelled() {
            return BodyStop::Cancelled;
        }
        if pause.load(Ordering::Relaxed) {
            return BodyStop::Paused;
        }
        let chunk = match tokio::time::timeout(FLAG_POLL_INTERVAL, response.chunk()).await {
            Ok(Ok(Some(chunk))) => chunk,
            Ok(Ok(None)) => return BodyStop::Completed,
            Ok(Err(error)) => {
                if cancel.is_cancelled() {
                    return BodyStop::Cancelled;
                }
                if pause.load(Ordering::Relaxed) {
                    return BodyStop::Paused;
                }
                return BodyStop::Failed(UpdateFlowError::Body(error.to_string()));
            }
            Err(_) => continue,
        };
        if cancel.is_cancelled() {
            return BodyStop::Cancelled;
        }
        if let Err(error) = writer.append(&chunk) {
            return match error {
                updater::UpdateError::Cancelled => BodyStop::Cancelled,
                other => BodyStop::Failed(other.into()),
            };
        }
        progress.store(writer.downloaded(), Ordering::Relaxed);
    }
}

/// Turn the end of one body stream into a terminal stream result.
fn conclude_body(
    writer: DownloadWriter,
    part: &Path,
    stop: BodyStop,
    cancel: &CancellationToken,
) -> StreamResult {
    match stop {
        BodyStop::Completed => finish_writer(writer, part, cancel),
        BodyStop::Paused => pause_writer(writer, part, cancel),
        BodyStop::Cancelled => {
            let _ = writer.cancel();
            StreamResult::Cancelled
        }
        BodyStop::Failed(error) => persist_failure(writer, part, error, cancel),
    }
}

fn finish_writer(writer: DownloadWriter, part: &Path, cancel: &CancellationToken) -> StreamResult {
    if cancel.is_cancelled() {
        let _ = writer.cancel();
        return StreamResult::Cancelled;
    }
    match writer.finish() {
        Ok(path) => StreamResult::Complete(path),
        Err(updater::UpdateError::Cancelled) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Cancelled
        }
        Err(error) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Failed {
                error: error.into(),
                resumable_bytes: 0,
            }
        }
    }
}

fn pause_writer(writer: DownloadWriter, part: &Path, cancel: &CancellationToken) -> StreamResult {
    if cancel.is_cancelled() {
        let _ = writer.cancel();
        return StreamResult::Cancelled;
    }
    if writer.downloaded() == 0 {
        // Nothing useful to persist; resuming restarts from byte zero.
        let _ = writer.cancel();
        return StreamResult::Paused { downloaded: 0 };
    }
    match writer.pause() {
        Ok(metadata) => StreamResult::Paused {
            downloaded: metadata.downloaded,
        },
        Err(updater::UpdateError::Cancelled) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Cancelled
        }
        Err(error) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Failed {
                error: error.into(),
                resumable_bytes: 0,
            }
        }
    }
}

/// Persist any bytes already received when a transfer fails, so an interrupted
/// connection can resume later. Cancellation always removes partial data.
fn persist_failure(
    writer: DownloadWriter,
    part: &Path,
    error: UpdateFlowError,
    cancel: &CancellationToken,
) -> StreamResult {
    if cancel.is_cancelled() {
        let _ = writer.cancel();
        return StreamResult::Cancelled;
    }
    if writer.downloaded() == 0 {
        let _ = writer.cancel();
        return StreamResult::Failed {
            error,
            resumable_bytes: 0,
        };
    }
    match writer.pause() {
        Ok(metadata) => StreamResult::Failed {
            error,
            resumable_bytes: metadata.downloaded,
        },
        Err(updater::UpdateError::Cancelled) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Cancelled
        }
        Err(_) => {
            let _ = updater::download::discard_download(part);
            StreamResult::Failed {
                error,
                resumable_bytes: 0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_range_parser_is_strict() {
        assert_eq!(parse_content_range("bytes 10-19/20"), Some((10, 19, 20)));
        assert_eq!(parse_content_range("Bytes 0-0/1"), Some((0, 0, 1)));
        assert_eq!(parse_content_range("bytes */20"), None);
        assert_eq!(parse_content_range("bytes 10-19/19"), None);
        assert_eq!(parse_content_range("bytes 20-19/20"), None);
        assert_eq!(parse_content_range("items 0-1/2"), None);
        assert_eq!(parse_content_range("garbage"), None);
    }

    #[test]
    fn part_path_sits_beside_the_installed_executable() {
        let target = Path::new("/opt/portable/subtitle-edit-desktop");
        assert_eq!(
            update_part_path(target),
            PathBuf::from("/opt/portable/subtitle-edit-desktop.update.part")
        );
    }
}
