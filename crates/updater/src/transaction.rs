//! Transactional update journal, single-install lock, startup crash recovery
//! and post-install binary health checks.
//!
//! The journal is written beside the target executable with an atomic
//! temp-file + rename before every irreversible filesystem step. A crash
//! between the two renames that replace the executable, or before the pending
//! marker is written, therefore leaves enough state for the next launch to
//! restore the previous verified binary. The journal never contains signing
//! keys, tokens or user document content.

use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::download::{CancellationToken, copy_streaming_verified, verify_file_against_artifact};
use crate::{Artifact, UpdateError};

/// Version of the durable update journal format.
pub const UPDATE_JOURNAL_SCHEMA: u32 = 1;
/// Maximum size of a durable update journal file.
pub const MAX_UPDATE_JOURNAL_BYTES: u64 = 16 * 1024;
/// How long an automatic retry of a version that failed its health check is
/// refused before an explicit retry is allowed again.
pub const FAILED_INSTALL_RETRY_SECS: i64 = 60 * 60;
/// Default bounded timeout for the post-install executable health probe.
pub const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Durable phase of an update installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalPhase {
    /// Journal created; the artifact is being staged.
    Prepared,
    /// Verified artifact staged beside the target and fsynced.
    Staged,
    /// Critical replacement section started (backup and target renames).
    Applying,
    /// Replacement finished and the pending health marker was written.
    AwaitingHealth,
    /// New version confirmed healthy; backup cleanup may be finished.
    Committed,
    /// Rollback started, possibly interrupted.
    RollingBack,
    /// Previous binary restored and verified.
    RolledBack,
    /// Install failed before completion or health check; diagnostics kept.
    Failed,
}

impl JournalPhase {
    /// Stable machine-readable phase name for diagnostics and logs.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::Staged => "staged",
            Self::Applying => "applying",
            Self::AwaitingHealth => "awaiting_health",
            Self::Committed => "committed",
            Self::RollingBack => "rolling_back",
            Self::RolledBack => "rolled_back",
            Self::Failed => "failed",
        }
    }
}

/// One recorded journal phase transition for structured diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalTransition {
    /// Unix seconds of the transition.
    pub at_unix: i64,
    /// Phase entered.
    pub phase: JournalPhase,
    /// Optional short detail (never contains secrets).
    #[serde(default)]
    pub detail: Option<String>,
}

/// Maximum retained journal transition history entries.
pub const MAX_JOURNAL_TRANSITIONS: usize = 32;

/// Durable record of one update transaction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateJournal {
    /// Must equal [`UPDATE_JOURNAL_SCHEMA`].
    pub schema: u32,
    /// Unique operation identifier for diagnostics.
    pub operation_id: String,
    /// UI/lifecycle generation that started this transaction.
    pub generation: u64,
    /// Target executable path as a lossy string.
    pub target: String,
    /// Rollback backup path as a lossy string.
    pub backup: String,
    /// Staged artifact path as a lossy string.
    pub staged: String,
    /// Version being installed.
    pub version: String,
    /// SHA-256 of the installed artifact.
    pub artifact_sha256: String,
    /// Exact size of the installed artifact.
    pub artifact_size: u64,
    /// SHA-256 of the previous executable, when one existed.
    #[serde(default)]
    pub previous_sha256: Option<String>,
    /// SHA-256 of the rollback backup, when one was created.
    #[serde(default)]
    pub backup_sha256: Option<String>,
    /// Current transaction phase.
    pub phase: JournalPhase,
    /// Unix seconds when the transaction started.
    pub started_at_unix: i64,
    /// Unix seconds of the last journal transition.
    pub updated_at_unix: i64,
    /// Error category/message for a failed or rolled-back transaction.
    #[serde(default)]
    pub error: Option<String>,
    /// Recovery action taken at startup, if any.
    #[serde(default)]
    pub recovery_action: Option<String>,
    /// Outcome of rollback, if one ran (`ok` or an error summary).
    #[serde(default)]
    pub rollback_result: Option<String>,
    /// Most recent version that failed health checks.
    #[serde(default)]
    pub failed_version: Option<String>,
    /// Unix seconds when that version last failed health checks.
    #[serde(default)]
    pub failed_at_unix: Option<i64>,
    /// Unix seconds before which the failed version is not retried.
    #[serde(default)]
    pub retry_after_unix: Option<i64>,
    /// Host platform identifier, for example `windows-x86_64`.
    #[serde(default)]
    pub platform: String,
    /// Stable error category of the last failure (never a secret).
    #[serde(default)]
    pub error_category: Option<String>,
    /// Bounded phase-transition history for structured diagnostics.
    #[serde(default)]
    pub transitions: Vec<JournalTransition>,
}

impl UpdateJournal {
    /// True when `version` is temporarily blocked after a health failure.
    pub fn retry_blocked(&self, version: &str, now_unix: i64) -> Option<i64> {
        if self.failed_version.as_deref() == Some(version)
            && let Some(retry_after) = self.retry_after_unix
            && now_unix < retry_after
        {
            return Some(retry_after);
        }
        None
    }

    /// Record entering `phase`, keeping bounded history and the updated time.
    pub fn transition(&mut self, phase: JournalPhase, at_unix: i64, detail: Option<String>) {
        self.phase = phase;
        self.updated_at_unix = at_unix;
        self.transitions.push(JournalTransition {
            at_unix,
            phase,
            detail,
        });
        if self.transitions.len() > MAX_JOURNAL_TRANSITIONS {
            let excess = self.transitions.len() - MAX_JOURNAL_TRANSITIONS;
            self.transitions.drain(0..excess);
        }
    }
}

/// Result of checking durable state at application start-up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryOutcome {
    /// No interrupted transaction was found.
    NoAction,
    /// Partial staging was cleaned; the installed executable was untouched.
    CleanedIncomplete,
    /// The previous executable was restored and verified.
    RolledBack {
        /// Version whose installation was reverted.
        version: String,
        /// Why the recovery happened.
        reason: String,
    },
    /// A healthy trial marker is still active; normal launch handling applies.
    AwaitingHealth,
}

/// The sidecar path of the durable update journal.
pub fn update_journal_path(target: &Path) -> PathBuf {
    crate::sibling_with_suffix(target, ".update-journal.json")
}

/// The single-installation / single-recovery lock path.
pub fn update_lock_path(target: &Path) -> PathBuf {
    crate::sibling_with_suffix(target, ".update.lock")
}

/// A held lock file removed on drop.
#[derive(Debug)]
pub struct UpdateLock {
    path: PathBuf,
}

impl UpdateLock {
    /// Acquire an exclusive lock file. A stale lock owned by a dead process is
    /// removed once and retried; a live owner makes this fail closed.
    pub fn acquire(path: &Path) -> Result<Self, UpdateError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| UpdateError::io("create", parent, error))?;
        }
        for _attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let record = format!("{}\n{}\n", std::process::id(), crate::now_unix_seconds());
                    file.write_all(record.as_bytes())
                        .map_err(|error| UpdateError::io("write", path, error))?;
                    file.sync_all()
                        .map_err(|error| UpdateError::io("sync", path, error))?;
                    return Ok(Self {
                        path: path.to_path_buf(),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if lock_is_stale(path) {
                        match fs::remove_file(path) {
                            Ok(()) => continue,
                            Err(remove_error)
                                if remove_error.kind() == std::io::ErrorKind::NotFound =>
                            {
                                continue;
                            }
                            Err(remove_error) => {
                                return Err(UpdateError::io("remove", path, remove_error));
                            }
                        }
                    }
                    return Err(UpdateError::UpdateInProgress(path.to_path_buf()));
                }
                Err(error) => return Err(UpdateError::io("create", path, error)),
            }
        }
        Err(UpdateError::UpdateInProgress(path.to_path_buf()))
    }

    /// Path of the held lock.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[allow(clippy::disallowed_methods)] // Lock files are capped at 128 bytes by the reader below.
fn lock_is_stale(path: &Path) -> bool {
    let bytes = match File::open(path).and_then(|file| {
        let mut bytes = Vec::with_capacity(32);
        file.take(129).read_to_end(&mut bytes)?;
        Ok(bytes)
    }) {
        Ok(bytes) if bytes.len() <= 128 => bytes,
        Ok(_) => return false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
        Err(_) => return false,
    };
    let text = String::from_utf8_lossy(&bytes);
    let Some(pid) = text
        .lines()
        .next()
        .and_then(|line| line.trim().parse::<u32>().ok())
    else {
        return lock_old_enough(path, 60);
    };
    if pid == std::process::id() {
        return false;
    }
    if process_is_alive(pid) {
        return false;
    }
    true
}

fn lock_old_enough(path: &Path, seconds: u64) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age >= Duration::from_secs(seconds))
}

fn process_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(true)
    }
    #[cfg(windows)]
    {
        let filter = format!("PID eq {pid}");
        let output = Command::new("tasklist")
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match output {
            Ok(output) => {
                let text = String::from_utf8_lossy(&output.stdout);
                text.lines()
                    .any(|line| line.contains(&format!("\"{pid}\"")))
            }
            // If the probe cannot run, fail safe and treat the owner as alive
            // rather than deleting a lock another process may hold.
            Err(_) => true,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        true
    }
}

/// Acquire the process-wide single-instance lock beside the executable.
pub fn acquire_instance_lock(target: &Path) -> Result<UpdateLock, UpdateError> {
    UpdateLock::acquire(&crate::sibling_with_suffix(target, ".instance.lock"))
}

fn encode_journal(journal: &UpdateJournal) -> Result<Vec<u8>, UpdateError> {
    let bytes = serde_json::to_vec_pretty(journal)
        .map_err(|error| UpdateError::InvalidJournal(error.to_string()))?;
    if bytes.len() as u64 > MAX_UPDATE_JOURNAL_BYTES {
        return Err(UpdateError::InvalidJournal(format!(
            "the update journal exceeds {MAX_UPDATE_JOURNAL_BYTES} bytes"
        )));
    }
    Ok(bytes)
}

/// Write the journal atomically (temp file, fsync, rename).
pub fn write_update_journal(target: &Path, journal: &UpdateJournal) -> Result<(), UpdateError> {
    if journal.schema != UPDATE_JOURNAL_SCHEMA {
        return Err(UpdateError::InvalidJournal(format!(
            "unsupported update journal schema {}",
            journal.schema
        )));
    }
    let path = update_journal_path(target);
    let bytes = encode_journal(journal)?;
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let mut file =
        File::create(&temporary).map_err(|error| UpdateError::io("create", &temporary, error))?;
    file.write_all(&bytes)
        .map_err(|error| UpdateError::io("write", &temporary, error))?;
    file.sync_all()
        .map_err(|error| UpdateError::io("sync", &temporary, error))?;
    drop(file);
    if let Err(error) = fs::rename(&temporary, &path) {
        if path.exists() {
            fs::remove_file(&path).map_err(|remove| UpdateError::io("replace", &path, remove))?;
            fs::rename(&temporary, &path)
                .map_err(|second| UpdateError::io("replace", &path, second))?;
        } else {
            let _ = fs::remove_file(&temporary);
            return Err(UpdateError::io("replace", &path, error));
        }
    }
    Ok(())
}

/// Read and validate the durable update journal beside `target`.
#[allow(clippy::disallowed_methods)] // Bounded by take(MAX_UPDATE_JOURNAL_BYTES + 1).
pub fn read_update_journal(target: &Path) -> Result<Option<UpdateJournal>, UpdateError> {
    let path = update_journal_path(target);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(UpdateError::io("open", &path, error)),
    };
    let declared = file
        .metadata()
        .map_err(|error| UpdateError::io("stat", &path, error))?
        .len();
    if declared > MAX_UPDATE_JOURNAL_BYTES {
        return Err(UpdateError::InvalidJournal(format!(
            "the update journal exceeds {MAX_UPDATE_JOURNAL_BYTES} bytes"
        )));
    }
    let mut bytes = Vec::with_capacity(declared as usize);
    file.take(MAX_UPDATE_JOURNAL_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| UpdateError::io("read", &path, error))?;
    if bytes.len() as u64 > MAX_UPDATE_JOURNAL_BYTES {
        return Err(UpdateError::InvalidJournal(format!(
            "the update journal exceeds {MAX_UPDATE_JOURNAL_BYTES} bytes"
        )));
    }
    let journal: UpdateJournal = serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::InvalidJournal(error.to_string()))?;
    if journal.schema != UPDATE_JOURNAL_SCHEMA {
        return Err(UpdateError::InvalidJournal(format!(
            "unsupported update journal schema {}",
            journal.schema
        )));
    }
    if journal.target != target.to_string_lossy() {
        return Err(UpdateError::InvalidJournal(
            "the update journal names a different executable".to_string(),
        ));
    }
    if journal.backup != crate::rollback_backup_path(target).to_string_lossy() {
        return Err(UpdateError::InvalidJournal(
            "the update journal names an unexpected backup path".to_string(),
        ));
    }
    if journal.staged.is_empty() || Path::new(&journal.staged).file_name().is_none() {
        return Err(UpdateError::InvalidJournal(
            "the update journal has no valid staged path".to_string(),
        ));
    }
    if journal.operation_id.is_empty() || journal.version.trim().is_empty() {
        return Err(UpdateError::InvalidJournal(
            "the update journal is missing its operation or version".to_string(),
        ));
    }
    Ok(Some(journal))
}

fn file_sha256(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path).map_err(|error| UpdateError::io("open", path, error))?;
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest as _;
    let mut buffer = [0u8; crate::download::DOWNLOAD_BUFFER_BYTES];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| UpdateError::io("read", path, error))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn cleanup_staged(path: &str) {
    let staged = Path::new(path);
    if staged.is_file() {
        let _ = fs::remove_file(staged);
    }
}

fn restore_backup_checked(
    target: &Path,
    backup: &Path,
    expected_sha256: Option<&str>,
) -> Result<(), UpdateError> {
    if !backup.is_file() {
        return Err(UpdateError::NoBackup(backup.to_path_buf()));
    }
    if let Some(expected) = expected_sha256
        && file_sha256(backup)? != expected
    {
        return Err(UpdateError::BackupCorrupt(backup.to_path_buf()));
    }
    crate::rollback(target, backup)
}

/// Recover an interrupted update transaction at start-up.
///
/// The call is idempotent. It validates every journal field and the backup
/// digest before touching the target, cleans abandoned staging files, and
/// completes an interrupted rollback. An unhealthy trial that only has a
/// pending marker is left to [`crate::begin_pending_update_launch`].
pub fn recover_interrupted_update(target: &Path) -> Result<RecoveryOutcome, UpdateError> {
    let Some(mut journal) = read_update_journal(target)? else {
        return Ok(RecoveryOutcome::NoAction);
    };
    let backup = crate::rollback_backup_path(target);
    match journal.phase {
        JournalPhase::Prepared | JournalPhase::Staged | JournalPhase::Failed => {
            cleanup_staged(&journal.staged);
            journal.recovery_action =
                Some("cleaned incomplete staging before any replacement".to_string());
            journal.updated_at_unix = crate::now_unix_seconds();
            journal.phase = JournalPhase::Failed;
            write_update_journal(target, &journal)?;
            Ok(RecoveryOutcome::CleanedIncomplete)
        }
        JournalPhase::Applying | JournalPhase::RollingBack => {
            let reason = journal
                .error
                .clone()
                .unwrap_or_else(|| "interrupted replacement or rollback".to_string());
            let target_hash = if target.is_file() {
                Some(file_sha256(target)?)
            } else {
                None
            };
            let backup_hash = if backup.is_file() {
                Some(file_sha256(&backup)?)
            } else {
                None
            };
            let already_old = journal.previous_sha256.is_some()
                && target_hash == journal.previous_sha256
                && backup_hash.is_none();
            let already_new = journal.artifact_sha256 == target_hash.clone().unwrap_or_default();
            if already_old {
                cleanup_staged(&journal.staged);
                journal.phase = JournalPhase::RolledBack;
                journal.recovery_action = Some("previous executable already restored".to_string());
                journal.rollback_result = Some("ok".to_string());
                journal.updated_at_unix = crate::now_unix_seconds();
                write_update_journal(target, &journal)?;
                return Ok(RecoveryOutcome::CleanedIncomplete);
            }
            if backup_hash.is_some() {
                restore_backup_checked(target, &backup, journal.backup_sha256.as_deref())?;
                let restored = file_sha256(target)?;
                if let Some(previous) = &journal.previous_sha256
                    && &restored != previous
                {
                    return Err(UpdateError::BackupCorrupt(target.to_path_buf()));
                }
                cleanup_staged(&journal.staged);
                journal.phase = JournalPhase::RolledBack;
                journal.recovery_action =
                    Some("restored verified backup after interrupted transaction".to_string());
                journal.rollback_result = Some("ok".to_string());
                journal.updated_at_unix = crate::now_unix_seconds();
                write_update_journal(target, &journal)?;
                return Ok(RecoveryOutcome::RolledBack {
                    version: journal.version.clone(),
                    reason,
                });
            }
            if already_new {
                cleanup_staged(&journal.staged);
                journal.phase = JournalPhase::Failed;
                journal.recovery_action = Some(
                    "replacement completed without a recoverable backup; left for diagnostics"
                        .to_string(),
                );
                journal.updated_at_unix = crate::now_unix_seconds();
                write_update_journal(target, &journal)?;
                return Err(UpdateError::BackupMissing(target.to_path_buf()));
            }
            if target_hash.is_none() && backup_hash.is_none() {
                return Err(UpdateError::RecoveryFailed(format!(
                    "target {} and backup {} are both missing",
                    target.display(),
                    backup.display()
                )));
            }
            // Crash after backup rename but before target rename is impossible
            // to confuse with an unrelated file because the backup digest is
            // validated whenever it exists; reaching here with a target means
            // the journal digest did not match. Fail closed and keep the files.
            cleanup_staged(&journal.staged);
            Err(UpdateError::RecoveryFailed(
                "interrupted transaction state does not match the recorded digests".to_string(),
            ))
        }
        JournalPhase::AwaitingHealth => {
            cleanup_staged(&journal.staged);
            if crate::pending_update_path(target).exists() {
                Ok(RecoveryOutcome::AwaitingHealth)
            } else {
                // A marker is written before `AwaitingHealth`; if it is missing
                // the new binary was never registered as a trial. Restore the
                // verified backup rather than run an untracked executable.
                if backup.is_file() {
                    restore_backup_checked(target, &backup, journal.backup_sha256.as_deref())?;
                    journal.phase = JournalPhase::RolledBack;
                    journal.recovery_action =
                        Some("restored backup because the pending marker was missing".to_string());
                    journal.rollback_result = Some("ok".to_string());
                    journal.updated_at_unix = crate::now_unix_seconds();
                    write_update_journal(target, &journal)?;
                    Ok(RecoveryOutcome::RolledBack {
                        version: journal.version.clone(),
                        reason: "pending marker missing".to_string(),
                    })
                } else {
                    Err(UpdateError::RecoveryFailed(
                        "pending update marker and backup are both missing".to_string(),
                    ))
                }
            }
        }
        JournalPhase::Committed => {
            cleanup_staged(&journal.staged);
            let _ = crate::clear_pending_update(target);
            let mut action = "finished committed-update cleanup".to_string();
            if backup.is_file() {
                let matches = journal.backup_sha256.as_deref().is_some_and(|expected| {
                    file_sha256(&backup).is_ok_and(|actual| actual == expected)
                });
                if matches {
                    let _ = fs::remove_file(&backup);
                } else {
                    // Never delete a file at the backup path that does not match
                    // the recorded digest; leave it for the user/owner to inspect.
                    action = "left an unrecognised backup file untouched".to_string();
                }
            }
            journal.recovery_action = Some(action);
            journal.updated_at_unix = crate::now_unix_seconds();
            write_update_journal(target, &journal)?;
            Ok(RecoveryOutcome::CleanedIncomplete)
        }
        JournalPhase::RolledBack => {
            cleanup_staged(&journal.staged);
            journal.recovery_action = Some("recovery is already complete".to_string());
            journal.updated_at_unix = crate::now_unix_seconds();
            write_update_journal(target, &journal)?;
            Ok(RecoveryOutcome::CleanedIncomplete)
        }
    }
}

/// A parsed report printed by `subtitle-edit-desktop --update-health-check`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct HealthReport {
    /// Must be `"ok"`.
    pub status: String,
    /// Version the running binary reports.
    pub version: String,
    /// Whether the executable could load its configuration.
    pub config_loaded: bool,
}

/// Parse and validate the JSON health report.
pub fn parse_health_report(
    text: &str,
    expected_version: &str,
) -> Result<HealthReport, UpdateError> {
    let report: HealthReport = serde_json::from_str(text.trim()).map_err(|error| {
        UpdateError::HealthCheckFailed(format!("the health report is not valid JSON: {error}"))
    })?;
    if report.status != "ok" {
        return Err(UpdateError::HealthCheckFailed(format!(
            "the binary reported status {}",
            report.status
        )));
    }
    if report.version != expected_version {
        return Err(UpdateError::HealthCheckFailed(format!(
            "the binary reported version {}, expected {expected_version}",
            report.version
        )));
    }
    if !report.config_loaded {
        return Err(UpdateError::HealthCheckFailed(
            "the binary could not load its configuration".to_string(),
        ));
    }
    Ok(report)
}

/// Execute `binary --update-health-check` with a bounded timeout and validate
/// its structured report. A timeout kills and reaps the failed process.
pub fn run_binary_health_check(
    binary: &Path,
    expected_version: &str,
    timeout: Duration,
) -> Result<HealthReport, UpdateError> {
    if !binary.is_file() {
        return Err(UpdateError::HealthCheckFailed(format!(
            "installed executable {} does not exist",
            binary.display()
        )));
    }
    let metadata = fs::metadata(binary).map_err(|error| UpdateError::io("stat", binary, error))?;
    if metadata.len() == 0 {
        return Err(UpdateError::HealthCheckFailed(
            "installed executable is empty".to_string(),
        ));
    }
    #[cfg(windows)]
    let mut command = if binary.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat")
    }) {
        let mut command = Command::new("cmd");
        command.arg("/C").arg(binary);
        command
    } else {
        Command::new(binary)
    };
    #[cfg(not(windows))]
    let mut command = { Command::new(binary) };
    command
        .arg("--update-health-check")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|error| {
        UpdateError::HealthCheckFailed(format!("could not start installed executable: {error}"))
    })?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(UpdateError::HealthCheckFailed(format!(
                        "health check timed out after {} ms",
                        timeout.as_millis()
                    )));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(UpdateError::HealthCheckFailed(format!(
                    "could not observe installed executable: {error}"
                )));
            }
        }
    };
    let mut stdout = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        let _ = pipe.read_to_string(&mut stdout);
    }
    if !status.success() {
        return Err(UpdateError::HealthCheckFailed(format!(
            "health check exited with {}",
            status
        )));
    }
    parse_health_report(&stdout, expected_version)
}

/// Verify the installed file's size/digest and run its bounded health check.
pub fn verify_installed_update(
    target: &Path,
    artifact: &Artifact,
    expected_version: &str,
    timeout: Duration,
) -> Result<HealthReport, UpdateError> {
    verify_file_against_artifact(target, artifact)?;
    run_binary_health_check(target, expected_version, timeout)
}

/// Probe a directory for writability and required free bytes.
pub fn check_install_disk_space(directory: &Path, required_bytes: u64) -> Result<u64, UpdateError> {
    fs::create_dir_all(directory).map_err(|error| UpdateError::io("create", directory, error))?;
    let probe_name = format!(
        ".subtitle-edit-write-probe-{}-{}",
        std::process::id(),
        crate::now_unix_seconds()
    );
    let probe = directory.join(probe_name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|error| UpdateError::io("create", &probe, error))?;
    file.write_all(b"probe")
        .map_err(|error| UpdateError::io("write", &probe, error))?;
    file.sync_all()
        .map_err(|error| UpdateError::io("sync", &probe, error))?;
    drop(file);
    let _ = fs::remove_file(&probe);
    let available = available_space(directory)?;
    if available < required_bytes {
        return Err(UpdateError::InsufficientDiskSpace {
            required: required_bytes,
            available,
        });
    }
    Ok(available)
}

fn available_space(directory: &Path) -> Result<u64, UpdateError> {
    #[cfg(unix)]
    {
        let output = Command::new("df")
            .args(["-Pk", "--"])
            .arg(directory)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| UpdateError::io("stat filesystem", directory, error))?;
        if !output.status.success() {
            return Err(UpdateError::io(
                "stat filesystem",
                directory,
                std::io::Error::new(std::io::ErrorKind::Other, "df failed"),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text.lines().nth(1).ok_or_else(|| {
            UpdateError::io(
                "stat filesystem",
                directory,
                std::io::Error::new(std::io::ErrorKind::Other, "df returned no data"),
            )
        })?;
        let available_kb = line
            .split_whitespace()
            .nth(3)
            .and_then(|value| value.parse::<u64>().ok())
            .ok_or_else(|| {
                UpdateError::io(
                    "stat filesystem",
                    directory,
                    std::io::Error::new(std::io::ErrorKind::Other, "df output is unreadable"),
                )
            })?;
        Ok(available_kb.saturating_mul(1024))
    }
    #[cfg(windows)]
    {
        let resolved = directory
            .canonicalize()
            .unwrap_or_else(|_| directory.to_path_buf());
        let display = resolved.display().to_string();
        let unescaped = display.strip_prefix(r"\\?\").unwrap_or(&display);
        let script = format!(
            "(New-Object System.IO.DriveInfo([System.IO.Path]::GetPathRoot('{}'))).AvailableFreeSpace",
            unescaped.replace('\'', "''")
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| UpdateError::io("stat filesystem", directory, error))?;
        if !output.status.success() {
            return Err(UpdateError::io(
                "stat filesystem",
                directory,
                std::io::Error::other("PowerShell free-space probe failed"),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let available = text
            .lines()
            .rev()
            .find_map(|line| line.trim().parse::<u64>().ok())
            .ok_or_else(|| {
                UpdateError::io(
                    "stat filesystem",
                    directory,
                    std::io::Error::other("free-space probe was unreadable"),
                )
            })?;
        Ok(available)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = directory;
        Ok(u64::MAX)
    }
}

/// Testable disk-space comparison used by failure-injection tests.
pub fn ensure_disk_space(required: u64, available: u64) -> Result<(), UpdateError> {
    if available < required {
        Err(UpdateError::InsufficientDiskSpace {
            required,
            available,
        })
    } else {
        Ok(())
    }
}

/// Record a health-check failure and keep the failed version temporarily blocked.
pub fn record_health_failure(
    target: &Path,
    mut journal: UpdateJournal,
    reason: &str,
    now_unix: i64,
) -> Result<(), UpdateError> {
    journal.phase = JournalPhase::Failed;
    journal.error = Some(reason.to_string());
    journal.rollback_result = Some("ok".to_string());
    journal.failed_version = Some(journal.version.clone());
    journal.failed_at_unix = Some(now_unix);
    journal.retry_after_unix = Some(now_unix.saturating_add(FAILED_INSTALL_RETRY_SECS));
    journal.updated_at_unix = now_unix;
    journal.recovery_action = Some("rolled back after post-install health failure".to_string());
    write_update_journal(target, &journal)
}

/// Verify the staged file and that cancellation was not requested before the
/// non-interruptible replacement section starts.
pub fn checkpoint_before_replace(cancel: &CancellationToken) -> Result<(), UpdateError> {
    cancel.check()
}

/// Stable error categories stored in the update journal for diagnostics.
pub mod error_category {
    /// Cancelled before any replacement started.
    pub const CANCELLED: &str = "cancelled";
    /// A cancel arrived during the non-interruptible atomic replacement and was
    /// resolved by rolling back the completed replacement.
    pub const CANCELLED_DEFERRED: &str = "cancelled_deferred";
    /// The artifact could not be verified.
    pub const VERIFICATION: &str = "verification";
    /// Copying the verified artifact into the staging file failed.
    pub const STAGE_FAILED: &str = "stage_failed";
    /// The atomic replacement or pending marker write failed.
    pub const INSTALL_FAILED: &str = "install_failed";
    /// The installed executable failed its bounded health check.
    pub const HEALTH_CHECK_FAILED: &str = "health_check_failed";
    /// Rolling back a replacement failed.
    pub const ROLLBACK_FAILED: &str = "rollback_failed";
    /// An explicit rollback was requested through [`super::rollback_transactional`].
    pub const ROLLBACK_REQUESTED: &str = "rollback_requested";
}

/// Options for [`install_transactional`].
#[derive(Clone)]
pub struct InstallOptions {
    /// Bounded timeout for the post-install executable health probe.
    pub health_check_timeout: Duration,
    /// Unix seconds recorded in journal timestamps and retry windows.
    pub now_unix: i64,
    /// Whether the installed executable is probed before reporting success.
    /// Production callers leave this `true`; deterministic tests that replace
    /// non-executable fixtures may disable it.
    pub verify_health: bool,
    /// Deterministic failure-injection hook invoked after the staging file is
    /// durable and before the last cancellation checkpoint. Tests use it to
    /// cancel at a precise point without timing races.
    #[doc(hidden)]
    pub on_staged: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    /// Deterministic failure-injection hook invoked after the atomic
    /// replacement and pending marker are durable, before the deferred-cancel
    /// check and health probe.
    #[doc(hidden)]
    pub on_replaced: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
}

impl std::fmt::Debug for InstallOptions {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("InstallOptions")
            .field("health_check_timeout", &self.health_check_timeout)
            .field("now_unix", &self.now_unix)
            .field("verify_health", &self.verify_health)
            .field("on_staged", &self.on_staged.is_some())
            .field("on_replaced", &self.on_replaced.is_some())
            .finish()
    }
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            health_check_timeout: HEALTH_CHECK_TIMEOUT,
            now_unix: crate::now_unix_seconds(),
            verify_health: true,
            on_staged: None,
            on_replaced: None,
        }
    }
}

/// Structured, secret-free diagnostics for the most recent update transaction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDiagnostics {
    /// Unique operation identifier.
    pub operation_id: String,
    /// UI/lifecycle generation that started the transaction.
    pub generation: u64,
    /// Current journal phase.
    pub phase: JournalPhase,
    /// Host platform identifier.
    pub platform: String,
    /// Version being installed.
    pub version: String,
    /// Unix seconds when the transaction started.
    pub started_at_unix: i64,
    /// Unix seconds of the last transition.
    pub updated_at_unix: i64,
    /// Stable error category, if any.
    pub error_category: Option<String>,
    /// Human-readable error detail, if any.
    pub error: Option<String>,
    /// Recovery action taken, if any.
    pub recovery_action: Option<String>,
    /// Rollback outcome, if a rollback ran.
    pub rollback_result: Option<String>,
    /// Unix seconds before which automatic retries are blocked.
    pub retry_after_unix: Option<i64>,
    /// Bounded transition history.
    pub transitions: Vec<JournalTransition>,
}

impl UpdateDiagnostics {
    /// Render one structured, secret-free diagnostic line for logs.
    pub fn to_log_line(&self) -> String {
        format!(
            "update op={} generation={} phase={} platform={} version={} started={} updated={} error_category={} error={} recovery={} rollback={} retry_after={} transitions={}",
            self.operation_id,
            self.generation,
            self.phase.as_str(),
            self.platform,
            self.version,
            self.started_at_unix,
            self.updated_at_unix,
            self.error_category.as_deref().unwrap_or("-"),
            self.error.as_deref().unwrap_or("-"),
            self.recovery_action.as_deref().unwrap_or("-"),
            self.rollback_result.as_deref().unwrap_or("-"),
            self.retry_after_unix
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string()),
            self.transitions.len(),
        )
    }
}

fn host_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

#[allow(clippy::too_many_arguments)] // Internal rollback helper; callers pass journal fields explicitly.
fn rollback_after_apply(
    target: &Path,
    journal: &mut UpdateJournal,
    at_unix: i64,
    final_phase: JournalPhase,
    reason: &str,
    category: &str,
    detail: &str,
    record_retry: bool,
) -> Result<(), UpdateError> {
    let backup = PathBuf::from(&journal.backup);
    let restore = if journal.previous_sha256.is_some() {
        restore_backup_checked(target, &backup, journal.backup_sha256.as_deref())
    } else if target.exists() {
        fs::remove_file(target).map_err(|error| UpdateError::io("remove", target, error))
    } else {
        Ok(())
    };
    let _ = crate::clear_pending_update(target);
    cleanup_staged(&journal.staged);
    journal.error = Some(reason.to_string());
    journal.error_category = Some(category.to_string());
    match restore {
        Ok(()) => {
            journal.rollback_result = Some("ok".to_string());
            journal.recovery_action = Some(detail.to_string());
            if record_retry {
                journal.failed_version = Some(journal.version.clone());
                journal.failed_at_unix = Some(at_unix);
                journal.retry_after_unix = Some(at_unix.saturating_add(FAILED_INSTALL_RETRY_SECS));
            }
            journal.transition(final_phase, at_unix, Some(detail.to_string()));
            write_update_journal(target, journal)?;
            Ok(())
        }
        Err(error) => {
            journal.rollback_result = Some(format!("failed: {error}"));
            journal.recovery_action =
                Some("rollback failed; files retained for startup recovery".to_string());
            journal.transition(
                JournalPhase::RollingBack,
                at_unix,
                Some(format!("rollback failed: {error}")),
            );
            let _ = write_update_journal(target, journal);
            Err(UpdateError::RecoveryFailed(format!(
                "{reason}; rollback failed: {error}"
            )))
        }
    }
}

/// Install a verified artifact transactionally with journaling, locking,
/// bounded health checks and idempotent automatic rollback.
///
/// `source` is a fully downloaded file that must match `artifact` exactly; it
/// is streamed into a staging file beside `target` with bounded buffers (never
/// loaded whole into memory). The call:
///
/// 1. refuses package-manager/installer-owned targets;
/// 2. takes the exclusive update lock and recovers any interrupted journal;
/// 3. refuses a version still inside its post-health-failure retry window;
/// 4. cleans a stale backup only when its digest matches a terminal journal;
/// 5. verifies writability and free disk space, then streams the staging copy;
/// 6. atomically replaces the target after the last cancellation checkpoint;
/// 7. writes the pending-launch marker and runs the bounded health probe;
/// 8. rolls back to the verified previous binary when the health probe fails,
///    the marker cannot be written, or cancellation arrived during the
///    non-interruptible replacement (deferred cancel).
///
/// A cancellation before the replacement checkpoint is reported as
/// [`UpdateError::Cancelled`] with the journal left in `failed`/`cancelled`.
pub fn install_transactional(
    target: &Path,
    source: &Path,
    artifact: &Artifact,
    version: &str,
    generation: u64,
    cancel: &CancellationToken,
    options: &InstallOptions,
) -> Result<UpdateJournal, UpdateError> {
    let version = crate::validated_pending_version(version)?;
    crate::ensure_raw_executable_artifact(artifact)?;
    if crate::package::detect_package_manager(target).is_package_managed() {
        return Err(UpdateError::PackageManaged(target.to_path_buf()));
    }
    cancel.check()?;
    let _lock = UpdateLock::acquire(&update_lock_path(target))?;
    let _recovery = recover_interrupted_update(target)?;
    let marker = crate::pending_update_path(target);
    if marker.exists() {
        return Err(UpdateError::PendingUpdateExists(marker));
    }
    let backup = crate::rollback_backup_path(target);
    let previous_journal = read_update_journal(target)?;
    if let Some(existing) = &previous_journal {
        if let Some(retry_after_unix) = existing.retry_blocked(&version, options.now_unix) {
            return Err(UpdateError::RetryBlocked {
                version,
                retry_after_unix,
            });
        }
        if backup.exists() {
            let digest_matches = existing.backup_sha256.as_deref().is_some_and(|expected| {
                file_sha256(&backup).is_ok_and(|actual| actual == expected)
            });
            if digest_matches
                && matches!(
                    existing.phase,
                    JournalPhase::Committed | JournalPhase::RolledBack
                )
            {
                fs::remove_file(&backup)
                    .map_err(|error| UpdateError::io("remove", &backup, error))?;
            } else {
                return Err(UpdateError::BackupExists(backup));
            }
        }
    } else if backup.exists() {
        return Err(UpdateError::BackupExists(backup));
    }
    if let Err(error) = verify_file_against_artifact(source, artifact) {
        let mut journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: format!(
                "upd-{}-{}-{generation}",
                options.now_unix,
                std::process::id()
            ),
            generation,
            target: target.to_string_lossy().to_string(),
            backup: backup.to_string_lossy().to_string(),
            staged: crate::sibling_with_suffix(target, ".update-staged")
                .to_string_lossy()
                .to_string(),
            version,
            artifact_sha256: artifact.sha256.clone(),
            artifact_size: artifact.size,
            previous_sha256: None,
            backup_sha256: None,
            phase: JournalPhase::Failed,
            started_at_unix: options.now_unix,
            updated_at_unix: options.now_unix,
            error: Some(error.to_string()),
            recovery_action: Some("verification failed before any file was changed".to_string()),
            rollback_result: None,
            failed_version: None,
            failed_at_unix: None,
            retry_after_unix: None,
            platform: host_platform(),
            error_category: Some(error_category::VERIFICATION.to_string()),
            transitions: vec![JournalTransition {
                at_unix: options.now_unix,
                phase: JournalPhase::Failed,
                detail: Some("artifact verification failed".to_string()),
            }],
        };
        if matches!(error, UpdateError::Cancelled) {
            journal.error_category = Some(error_category::CANCELLED.to_string());
            journal.transitions[0].phase = JournalPhase::Failed;
        }
        let _ = write_update_journal(target, &journal);
        return Err(error);
    }
    cancel.check()?;
    let parent = match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let required = artifact.size.saturating_add(1024 * 1024);
    check_install_disk_space(parent, required)?;
    let previous_sha256 = if target.is_file() {
        Some(file_sha256(target)?)
    } else {
        None
    };
    let staged = crate::sibling_with_suffix(target, ".update-staged");
    if staged.exists() {
        fs::remove_file(&staged).map_err(|error| UpdateError::io("remove", &staged, error))?;
    }
    let mut journal = UpdateJournal {
        schema: UPDATE_JOURNAL_SCHEMA,
        operation_id: format!(
            "upd-{}-{}-{generation}",
            options.now_unix,
            std::process::id()
        ),
        generation,
        target: target.to_string_lossy().to_string(),
        backup: backup.to_string_lossy().to_string(),
        staged: staged.to_string_lossy().to_string(),
        version: version.clone(),
        artifact_sha256: artifact.sha256.clone(),
        artifact_size: artifact.size,
        previous_sha256: previous_sha256.clone(),
        backup_sha256: previous_sha256.clone(),
        phase: JournalPhase::Prepared,
        started_at_unix: options.now_unix,
        updated_at_unix: options.now_unix,
        error: None,
        recovery_action: None,
        rollback_result: None,
        failed_version: None,
        failed_at_unix: None,
        retry_after_unix: None,
        platform: host_platform(),
        error_category: None,
        transitions: Vec::new(),
    };
    journal.transition(
        JournalPhase::Prepared,
        options.now_unix,
        Some("staging verified artifact".to_string()),
    );
    write_update_journal(target, &journal)?;

    if let Err(error) = copy_streaming_verified(source, &staged, artifact, cancel) {
        cleanup_staged(&journal.staged);
        journal.error = Some(error.to_string());
        journal.error_category = Some(
            if matches!(error, UpdateError::Cancelled) {
                error_category::CANCELLED
            } else {
                error_category::STAGE_FAILED
            }
            .to_string(),
        );
        journal.recovery_action = Some("staging aborted; target was not modified".to_string());
        journal.transition(
            JournalPhase::Failed,
            options.now_unix,
            Some("staging failed".to_string()),
        );
        let _ = write_update_journal(target, &journal);
        return Err(error);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(target)
            .map(|metadata| metadata.permissions().mode())
            .unwrap_or(0o755);
        fs::set_permissions(&staged, fs::Permissions::from_mode(mode))
            .map_err(|error| UpdateError::io("chmod", &staged, error))?;
    }
    journal.transition(
        JournalPhase::Staged,
        options.now_unix,
        Some("staging copy verified and fsynced".to_string()),
    );
    write_update_journal(target, &journal)?;
    if let Some(hook) = &options.on_staged {
        hook();
    }

    if let Err(error) = checkpoint_before_replace(cancel) {
        cleanup_staged(&journal.staged);
        journal.error = Some(error.to_string());
        journal.error_category = Some(error_category::CANCELLED.to_string());
        journal.recovery_action = Some("cancelled before the atomic replacement".to_string());
        journal.transition(
            JournalPhase::Failed,
            options.now_unix,
            Some("cancelled before replacement".to_string()),
        );
        let _ = write_update_journal(target, &journal);
        return Err(error);
    }

    journal.transition(
        JournalPhase::Applying,
        options.now_unix,
        Some("replacing target atomically".to_string()),
    );
    write_update_journal(target, &journal)?;
    if let Err(error) = crate::apply_staged(&staged, target, &backup) {
        cleanup_staged(&journal.staged);
        journal.error = Some(error.to_string());
        journal.error_category = Some(error_category::INSTALL_FAILED.to_string());
        journal.recovery_action =
            Some("replacement failed; previous executable left in place".to_string());
        journal.transition(
            JournalPhase::Failed,
            options.now_unix,
            Some("atomic replacement failed".to_string()),
        );
        let _ = write_update_journal(target, &journal);
        return Err(error);
    }
    if let Err(error) = crate::write_pending_update_at(target, &version, options.now_unix) {
        let restore = if previous_sha256.is_some() {
            restore_backup_checked(target, &backup, journal.backup_sha256.as_deref())
        } else {
            fs::remove_file(target).map_err(|remove| UpdateError::io("remove", target, remove))
        };
        let _ = crate::clear_pending_update(target);
        cleanup_staged(&journal.staged);
        journal.error = Some(error.to_string());
        journal.error_category = Some(error_category::INSTALL_FAILED.to_string());
        journal.rollback_result = Some(match &restore {
            Ok(()) => "ok".to_string(),
            Err(rollback_error) => format!("failed: {rollback_error}"),
        });
        journal.recovery_action =
            Some("pending marker failed; replacement rolled back".to_string());
        journal.transition(
            if restore.is_ok() {
                JournalPhase::RolledBack
            } else {
                JournalPhase::RollingBack
            },
            options.now_unix,
            Some("pending update marker could not be written".to_string()),
        );
        let _ = write_update_journal(target, &journal);
        return match restore {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(UpdateError::RecoveryFailed(format!(
                "{error}; rollback failed: {rollback_error}"
            ))),
        };
    }
    journal.transition(
        JournalPhase::AwaitingHealth,
        options.now_unix,
        Some("replacement complete; pending marker written".to_string()),
    );
    write_update_journal(target, &journal)?;
    if let Some(hook) = &options.on_replaced {
        hook();
    }

    if cancel.is_cancelled() {
        rollback_after_apply(
            target,
            &mut journal,
            options.now_unix,
            JournalPhase::RolledBack,
            "cancellation requested during the atomic replacement",
            error_category::CANCELLED_DEFERRED,
            "deferred cancellation rolled back the completed replacement",
            false,
        )?;
        return Err(UpdateError::Cancelled);
    }

    if options.verify_health
        && let Err(error) =
            verify_installed_update(target, artifact, &version, options.health_check_timeout)
    {
        rollback_after_apply(
            target,
            &mut journal,
            options.now_unix,
            JournalPhase::Failed,
            &error.to_string(),
            error_category::HEALTH_CHECK_FAILED,
            "rolled back after post-install health failure",
            true,
        )?;
        return Err(error);
    }
    Ok(journal)
}

/// Confirm a trial-launched update: verify the installed executable still
/// matches the journal digest, then discard the rollback backup and marker and
/// mark the journal `committed`.
///
/// Idempotent: calling it again on a committed journal returns the journal
/// without touching files. Returns `None` when neither a journal nor a pending
/// marker exists.
pub fn confirm_transactional(
    target: &Path,
    now_unix: i64,
) -> Result<Option<UpdateJournal>, UpdateError> {
    let _lock = UpdateLock::acquire(&update_lock_path(target))?;
    let Some(mut journal) = read_update_journal(target)? else {
        if crate::pending_update_path(target).exists() {
            let _ = crate::confirm_pending_update(target)?;
        }
        return Ok(None);
    };
    match journal.phase {
        JournalPhase::Committed => {
            cleanup_staged(&journal.staged);
            let _ = crate::clear_pending_update(target);
            Ok(Some(journal))
        }
        JournalPhase::AwaitingHealth => {
            if !target.is_file() {
                return Err(UpdateError::HealthCheckFailed(
                    "installed executable is missing at confirmation".to_string(),
                ));
            }
            let actual = file_sha256(target)?;
            if actual != journal.artifact_sha256 {
                return Err(UpdateError::HealthCheckFailed(
                    "installed executable changed after installation; refusing to discard the backup"
                        .to_string(),
                ));
            }
            let _ = crate::confirm_pending_update(target)?;
            cleanup_staged(&journal.staged);
            journal.recovery_action = Some("installed update confirmed healthy".to_string());
            journal.transition(
                JournalPhase::Committed,
                now_unix,
                Some("trial launch confirmed; backup discarded".to_string()),
            );
            write_update_journal(target, &journal)?;
            Ok(Some(journal))
        }
        _ => Ok(Some(journal)),
    }
}

/// Roll back an installed or failed update to the verified previous binary.
///
/// Idempotent: a journal already in `rolled_back` with a successful rollback
/// result is returned unchanged. A missing backup or a corrupt backup digest
/// fails without deleting any files.
pub fn rollback_transactional(
    target: &Path,
    generation: u64,
    reason: &str,
    now_unix: i64,
) -> Result<UpdateJournal, UpdateError> {
    let _lock = UpdateLock::acquire(&update_lock_path(target))?;
    let mut journal = read_update_journal(target)?.ok_or_else(|| {
        UpdateError::RecoveryFailed("no update journal is available for rollback".to_string())
    })?;
    match journal.phase {
        JournalPhase::RolledBack => return Ok(journal),
        JournalPhase::AwaitingHealth => {}
        JournalPhase::Failed if journal.rollback_result.as_deref() == Some("ok") => {
            return Ok(journal);
        }
        JournalPhase::Failed => {}
        phase => {
            return Err(UpdateError::RecoveryFailed(format!(
                "cannot roll back from journal phase {}",
                phase.as_str()
            )));
        }
    }
    let backup = crate::rollback_backup_path(target);
    if !backup.is_file() {
        if journal.previous_sha256.is_none() {
            journal.rollback_result = Some("ok".to_string());
            journal.error = Some(reason.to_string());
            journal.recovery_action =
                Some("no previous executable existed; nothing to restore".to_string());
            journal.transition(
                JournalPhase::RolledBack,
                now_unix,
                Some("rollback completed without a backup".to_string()),
            );
            write_update_journal(target, &journal)?;
            return Ok(journal);
        }
        journal.error = Some(reason.to_string());
        journal.error_category = Some(error_category::ROLLBACK_FAILED.to_string());
        journal.rollback_result = Some("failed: backup missing".to_string());
        journal.transition(
            JournalPhase::RollingBack,
            now_unix,
            Some("rollback requested but backup is missing".to_string()),
        );
        let _ = write_update_journal(target, &journal);
        return Err(UpdateError::BackupMissing(backup));
    }
    journal.transition(
        JournalPhase::RollingBack,
        now_unix,
        Some(format!(
            "rollback requested (generation {generation}): {reason}"
        )),
    );
    write_update_journal(target, &journal)?;
    let restored = restore_backup_checked(target, &backup, journal.backup_sha256.as_deref());
    cleanup_staged(&journal.staged);
    match restored {
        Ok(()) => {
            let _ = crate::clear_pending_update(target);
            journal.error = Some(reason.to_string());
            journal.error_category = Some(error_category::ROLLBACK_REQUESTED.to_string());
            journal.rollback_result = Some("ok".to_string());
            journal.recovery_action =
                Some("restored previous executable on explicit rollback".to_string());
            journal.transition(
                JournalPhase::RolledBack,
                now_unix,
                Some("backup restored and verified".to_string()),
            );
            write_update_journal(target, &journal)?;
            Ok(journal)
        }
        Err(error) => {
            journal.error = Some(format!("{reason}; rollback failed: {error}"));
            journal.error_category = Some(error_category::ROLLBACK_FAILED.to_string());
            journal.rollback_result = Some(format!("failed: {error}"));
            journal.transition(
                JournalPhase::RollingBack,
                now_unix,
                Some("rollback restore failed".to_string()),
            );
            let _ = write_update_journal(target, &journal);
            Err(error)
        }
    }
}

/// Read structured diagnostics for the most recent transaction beside `target`.
pub fn collect_diagnostics(target: &Path) -> Result<Option<UpdateDiagnostics>, UpdateError> {
    Ok(
        read_update_journal(target)?.map(|journal| UpdateDiagnostics {
            operation_id: journal.operation_id,
            generation: journal.generation,
            phase: journal.phase,
            platform: journal.platform,
            version: journal.version,
            started_at_unix: journal.started_at_unix,
            updated_at_unix: journal.updated_at_unix,
            error_category: journal.error_category,
            error: journal.error,
            recovery_action: journal.recovery_action,
            rollback_result: journal.rollback_result,
            retry_after_unix: journal.retry_after_unix,
            transitions: journal.transitions,
        }),
    )
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // Tests write and re-read small fixture files they create.
mod tests {
    use super::*;
    use crate::{Arch, Platform, sha256_hex};

    fn artifact(payload: &[u8]) -> Artifact {
        Artifact {
            platform: Platform::Linux,
            arch: Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: sha256_hex(payload),
            size: payload.len() as u64,
            archive: String::new(),
        }
    }

    #[test]
    fn locks_are_exclusive_and_stale_locks_are_recovered() {
        let directory = tempfile::tempdir().unwrap();
        let lock_path = directory.path().join("app.update.lock");
        let first = UpdateLock::acquire(&lock_path).unwrap();
        assert!(lock_path.exists());
        assert!(matches!(
            UpdateLock::acquire(&lock_path),
            Err(UpdateError::UpdateInProgress(_))
        ));
        drop(first);
        assert!(!lock_path.exists());
        fs::write(&lock_path, "4294967295\n0\n").unwrap();
        let second = UpdateLock::acquire(&lock_path).unwrap();
        assert_eq!(second.path(), lock_path);
    }

    #[test]
    fn journal_round_trips_validates_target_and_bounds() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: "op-1".to_string(),
            generation: 1,
            target: target.to_string_lossy().to_string(),
            backup: crate::rollback_backup_path(&target)
                .to_string_lossy()
                .to_string(),
            staged: directory
                .path()
                .join("staged")
                .to_string_lossy()
                .to_string(),
            version: "0.2.0".to_string(),
            artifact_sha256: "a".repeat(64),
            artifact_size: 10,
            previous_sha256: None,
            backup_sha256: None,
            phase: JournalPhase::Staged,
            started_at_unix: 1,
            updated_at_unix: 2,
            error: None,
            recovery_action: None,
            rollback_result: None,
            failed_version: None,
            failed_at_unix: None,
            retry_after_unix: None,
            platform: String::new(),
            error_category: None,
            transitions: Vec::new(),
        };
        write_update_journal(&target, &journal).unwrap();
        assert_eq!(read_update_journal(&target).unwrap(), Some(journal.clone()));
        let other = directory.path().join("other");
        assert!(matches!(read_update_journal(&other), Ok(None)));
        fs::write(update_journal_path(&target), b"not json").unwrap();
        assert!(matches!(
            read_update_journal(&target),
            Err(UpdateError::InvalidJournal(_))
        ));
        fs::write(
            update_journal_path(&target),
            vec![b' '; MAX_UPDATE_JOURNAL_BYTES as usize + 1],
        )
        .unwrap();
        assert!(matches!(
            read_update_journal(&target),
            Err(UpdateError::InvalidJournal(_))
        ));
    }

    #[test]
    fn crash_between_renames_is_recovered_from_the_journal() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let backup = crate::rollback_backup_path(&target);
        let staged = directory.path().join("staged.tmp");
        fs::write(&target, b"old binary").unwrap();
        let payload = b"new binary";
        let old_hash = sha256_hex(b"old binary");
        let new_hash = sha256_hex(payload);
        // Simulate crash after target -> backup but before staged -> target.
        fs::rename(&target, &backup).unwrap();
        fs::write(&staged, payload).unwrap();
        let journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: "op-crash".to_string(),
            generation: 3,
            target: target.to_string_lossy().to_string(),
            backup: backup.to_string_lossy().to_string(),
            staged: staged.to_string_lossy().to_string(),
            version: "0.2.0".to_string(),
            artifact_sha256: new_hash.clone(),
            artifact_size: payload.len() as u64,
            previous_sha256: Some(old_hash.clone()),
            backup_sha256: Some(old_hash.clone()),
            phase: JournalPhase::Applying,
            started_at_unix: 1,
            updated_at_unix: 2,
            error: None,
            recovery_action: None,
            rollback_result: None,
            failed_version: None,
            failed_at_unix: None,
            retry_after_unix: None,
            platform: String::new(),
            error_category: None,
            transitions: Vec::new(),
        };
        write_update_journal(&target, &journal).unwrap();
        let outcome = recover_interrupted_update(&target).unwrap();
        assert!(matches!(outcome, RecoveryOutcome::RolledBack { .. }));
        assert_eq!(fs::read(&target).unwrap(), b"old binary");
        assert!(!backup.exists());
        assert!(!staged.exists());
        let updated = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(updated.phase, JournalPhase::RolledBack);
        assert!(!updated.operation_id.is_empty());
        // Recovery is idempotent.
        assert_eq!(
            recover_interrupted_update(&target).unwrap(),
            RecoveryOutcome::CleanedIncomplete
        );
        assert_eq!(fs::read(&target).unwrap(), b"old binary");
    }

    #[test]
    fn corrupt_backup_digest_blocks_rollback_without_deleting_it() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let backup = crate::rollback_backup_path(&target);
        fs::write(&target, b"new binary").unwrap();
        fs::write(&backup, b"corrupted backup").unwrap();
        let journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: "op-corrupt".to_string(),
            generation: 1,
            target: target.to_string_lossy().to_string(),
            backup: backup.to_string_lossy().to_string(),
            staged: directory
                .path()
                .join("staged")
                .to_string_lossy()
                .to_string(),
            version: "0.2.0".to_string(),
            artifact_sha256: sha256_hex(b"new binary"),
            artifact_size: 10,
            previous_sha256: Some(sha256_hex(b"old binary")),
            backup_sha256: Some(sha256_hex(b"old binary")),
            phase: JournalPhase::Applying,
            started_at_unix: 1,
            updated_at_unix: 2,
            error: None,
            recovery_action: None,
            rollback_result: None,
            failed_version: None,
            failed_at_unix: None,
            retry_after_unix: None,
            platform: String::new(),
            error_category: None,
            transitions: Vec::new(),
        };
        write_update_journal(&target, &journal).unwrap();
        assert!(matches!(
            recover_interrupted_update(&target),
            Err(UpdateError::BackupCorrupt(_))
        ));
        assert!(backup.exists(), "corrupt backup is retained for diagnosis");
    }

    #[test]
    fn disk_space_check_is_injectable_and_probe_is_writable() {
        assert!(ensure_disk_space(100, 100).is_ok());
        assert!(matches!(
            ensure_disk_space(101, 100),
            Err(UpdateError::InsufficientDiskSpace { .. })
        ));
        let directory = tempfile::tempdir().unwrap();
        let available = check_install_disk_space(directory.path(), 1).unwrap();
        assert!(available >= 1);
        let entries: Vec<_> = fs::read_dir(directory.path()).unwrap().collect();
        assert!(entries.is_empty(), "write probe is cleaned up");
    }

    #[test]
    fn health_report_parsing_enforces_status_version_and_config() {
        let report = parse_health_report(
            r#"{"status":"ok","version":"0.2.0","config_loaded":true}"#,
            "0.2.0",
        )
        .unwrap();
        assert!(report.config_loaded);
        assert!(matches!(
            parse_health_report(
                r#"{"status":"ok","version":"0.2.1","config_loaded":true}"#,
                "0.2.0"
            ),
            Err(UpdateError::HealthCheckFailed(_))
        ));
        assert!(matches!(
            parse_health_report(
                r#"{"status":"ok","version":"0.2.0","config_loaded":false}"#,
                "0.2.0"
            ),
            Err(UpdateError::HealthCheckFailed(_))
        ));
        assert!(matches!(
            parse_health_report("not json", "0.2.0"),
            Err(UpdateError::HealthCheckFailed(_))
        ));
    }

    #[cfg(not(windows))]
    #[test]
    fn executable_health_check_passes_fails_and_times_out() {
        use std::os::unix::fs::PermissionsExt as _;
        let directory = tempfile::tempdir().unwrap();
        let good = directory.path().join("good.sh");
        fs::write(
            &good,
            "#!/bin/sh\necho '{\"status\":\"ok\",\"version\":\"0.2.0\",\"config_loaded\":true}'\n",
        )
        .unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();
        let report = run_binary_health_check(&good, "0.2.0", Duration::from_secs(2)).unwrap();
        assert_eq!(report.version, "0.2.0");

        let bad = directory.path().join("bad.sh");
        fs::write(&bad, "#!/bin/sh\nexit 3\n").unwrap();
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            run_binary_health_check(&bad, "0.2.0", Duration::from_secs(2)),
            Err(UpdateError::HealthCheckFailed(_))
        ));

        let slow = directory.path().join("slow.sh");
        fs::write(&slow, "#!/bin/sh\nsleep 5\n").unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            run_binary_health_check(&slow, "0.2.0", Duration::from_millis(100)),
            Err(UpdateError::HealthCheckFailed(_))
        ));
    }

    #[test]
    fn failed_version_retry_window_is_enforced() {
        let journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: "op".to_string(),
            generation: 1,
            target: "app".to_string(),
            backup: "app.previous".to_string(),
            staged: "staged".to_string(),
            version: "0.2.0".to_string(),
            artifact_sha256: "a".repeat(64),
            artifact_size: 1,
            previous_sha256: None,
            backup_sha256: None,
            phase: JournalPhase::Failed,
            started_at_unix: 1,
            updated_at_unix: 1,
            error: None,
            recovery_action: None,
            rollback_result: None,
            failed_version: Some("0.2.0".to_string()),
            failed_at_unix: Some(100),
            retry_after_unix: Some(100 + FAILED_INSTALL_RETRY_SECS),
            platform: String::new(),
            error_category: None,
            transitions: Vec::new(),
        };
        assert_eq!(
            journal.retry_blocked("0.2.0", 101),
            Some(100 + FAILED_INSTALL_RETRY_SECS)
        );
        assert_eq!(
            journal.retry_blocked("0.2.0", 100 + FAILED_INSTALL_RETRY_SECS),
            None
        );
        assert_eq!(journal.retry_blocked("0.2.1", 101), None);
        let _ = artifact(b"x");
    }

    fn write_executable(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn install_fixture(
        directory: &tempfile::TempDir,
        old: &[u8],
        new: &[u8],
    ) -> (PathBuf, PathBuf, Artifact) {
        let target = directory.path().join("app.bin");
        write_executable(&target, old);
        let source = directory.path().join("download.part");
        fs::write(&source, new).unwrap();
        (target, source, artifact(new))
    }

    fn quiet_options(now_unix: i64) -> InstallOptions {
        InstallOptions {
            now_unix,
            verify_health: false,
            ..InstallOptions::default()
        }
    }

    #[cfg(unix)]
    #[test]
    fn transactional_install_health_checks_confirms_and_reports_diagnostics() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app.sh");
        let old = b"#!/bin/sh\necho old\n";
        let new =
            b"#!/bin/sh\necho '{\"status\":\"ok\",\"version\":\"0.2.0\",\"config_loaded\":true}'\n";
        write_executable(&target, old);
        let source = directory.path().join("download.part");
        fs::write(&source, new).unwrap();
        let entry = artifact(new);
        let token = CancellationToken::new();
        let journal = install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            7,
            &token,
            &InstallOptions {
                now_unix: 1_000,
                verify_health: true,
                ..InstallOptions::default()
            },
        )
        .unwrap();
        assert_eq!(journal.phase, JournalPhase::AwaitingHealth);
        assert_eq!(journal.generation, 7);
        assert_eq!(journal.platform, host_platform());
        assert_eq!(
            journal.previous_sha256.as_deref(),
            Some(sha256_hex(old).as_str())
        );
        assert_eq!(journal.backup_sha256, journal.previous_sha256);
        assert_eq!(fs::read(&target).unwrap(), new);
        let backup = crate::rollback_backup_path(&target);
        assert_eq!(fs::read(&backup).unwrap(), old);
        assert!(crate::pending_update_path(&target).exists());
        let phases: Vec<_> = journal
            .transitions
            .iter()
            .map(|entry| entry.phase)
            .collect();
        assert_eq!(
            phases,
            vec![
                JournalPhase::Prepared,
                JournalPhase::Staged,
                JournalPhase::Applying,
                JournalPhase::AwaitingHealth
            ]
        );
        assert!(!directory.path().join("app.sh.update-staged").exists());
        let diagnostics = collect_diagnostics(&target).unwrap().unwrap();
        assert_eq!(diagnostics.operation_id, journal.operation_id);
        assert_eq!(diagnostics.phase, JournalPhase::AwaitingHealth);
        assert_eq!(diagnostics.version, "0.2.0");
        assert_eq!(diagnostics.platform, host_platform());
        assert_eq!(diagnostics.transitions.len(), 4);
        let line = diagnostics.to_log_line();
        assert!(line.contains("phase=awaiting_health"));
        assert!(line.contains("generation=7"));
        assert!(line.contains(&journal.operation_id));

        let confirmed = confirm_transactional(&target, 2_000).unwrap().unwrap();
        assert_eq!(confirmed.phase, JournalPhase::Committed);
        assert_eq!(fs::read(&target).unwrap(), new);
        assert!(!backup.exists(), "confirm discards the rollback backup");
        assert!(!crate::pending_update_path(&target).exists());
        let transitions = confirmed.transitions.len();
        let again = confirm_transactional(&target, 2_001).unwrap().unwrap();
        assert_eq!(again.phase, JournalPhase::Committed);
        assert_eq!(again.transitions.len(), transitions);
    }

    #[cfg(unix)]
    #[test]
    fn failed_health_check_rolls_back_and_blocks_automatic_retry() {
        let directory = tempfile::tempdir().unwrap();
        let old = b"#!/bin/sh\necho old\n";
        let bad = b"#!/bin/sh\nexit 5\n";
        let (target, source, entry) = install_fixture(&directory, old, bad);
        let token = CancellationToken::new();
        let result = install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            2,
            &token,
            &InstallOptions {
                now_unix: 1_000,
                verify_health: true,
                ..InstallOptions::default()
            },
        );
        assert!(matches!(result, Err(UpdateError::HealthCheckFailed(_))));
        assert_eq!(
            fs::read(&target).unwrap(),
            old,
            "automatic rollback restored old bytes"
        );
        let backup = crate::rollback_backup_path(&target);
        assert!(!backup.exists());
        assert!(!crate::pending_update_path(&target).exists());
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::Failed);
        assert_eq!(
            journal.error_category.as_deref(),
            Some(error_category::HEALTH_CHECK_FAILED)
        );
        assert_eq!(journal.rollback_result.as_deref(), Some("ok"));
        assert_eq!(journal.failed_version.as_deref(), Some("0.2.0"));
        assert_eq!(journal.failed_at_unix, Some(1_000));
        assert_eq!(
            journal.retry_after_unix,
            Some(1_000 + FAILED_INSTALL_RETRY_SECS)
        );
        let diagnostics = collect_diagnostics(&target).unwrap().unwrap();
        assert_eq!(diagnostics.phase, JournalPhase::Failed);
        assert!(diagnostics.error.unwrap().contains("health check failed"));
        assert_eq!(diagnostics.rollback_result.as_deref(), Some("ok"));

        // The same version is refused inside the retry window even with a
        // healthy artifact, and the target stays on the old bytes.
        let healthy =
            b"#!/bin/sh\necho '{\"status\":\"ok\",\"version\":\"0.2.0\",\"config_loaded\":true}'\n";
        fs::write(&source, healthy).unwrap();
        let healthy_entry = artifact(healthy);
        let blocked = install_transactional(
            &target,
            &source,
            &healthy_entry,
            "0.2.0",
            3,
            &token,
            &InstallOptions {
                now_unix: 1_001,
                verify_health: true,
                ..InstallOptions::default()
            },
        );
        assert!(matches!(
            blocked,
            Err(UpdateError::RetryBlocked { ref version, retry_after_unix })
                if version == "0.2.0" && retry_after_unix == 1_000 + FAILED_INSTALL_RETRY_SECS
        ));
        assert_eq!(fs::read(&target).unwrap(), old);

        // Once the retry window has elapsed an explicit retry succeeds.
        let retried = install_transactional(
            &target,
            &source,
            &healthy_entry,
            "0.2.0",
            4,
            &token,
            &InstallOptions {
                now_unix: 1_000 + FAILED_INSTALL_RETRY_SECS,
                verify_health: true,
                ..InstallOptions::default()
            },
        )
        .unwrap();
        assert_eq!(retried.phase, JournalPhase::AwaitingHealth);
        assert_eq!(fs::read(&target).unwrap(), healthy);
    }

    #[test]
    fn cancellation_before_replace_and_deferred_cancel_are_distinct_and_safe() {
        let directory = tempfile::tempdir().unwrap();
        let old = b"old executable bytes";
        let new = b"new executable bytes";
        let (target, source, entry) = install_fixture(&directory, old, new);
        let backup = crate::rollback_backup_path(&target);

        // Pre-cancelled: distinct Cancelled result, no journal, target untouched.
        let pre = CancellationToken::new();
        pre.cancel();
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                1,
                &pre,
                &quiet_options(100)
            ),
            Err(UpdateError::Cancelled)
        ));
        assert_eq!(fs::read(&target).unwrap(), old);
        assert!(read_update_journal(&target).unwrap().is_none());

        // Cancelled after staging but before the atomic replacement.
        let before = CancellationToken::new();
        let hook_token = before.clone();
        let before_options = InstallOptions {
            now_unix: 200,
            on_staged: Some(std::sync::Arc::new(move || hook_token.cancel())),
            ..quiet_options(200)
        };
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                2,
                &before,
                &before_options
            ),
            Err(UpdateError::Cancelled)
        ));
        assert_eq!(fs::read(&target).unwrap(), old);
        assert!(!backup.exists());
        assert!(!crate::pending_update_path(&target).exists());
        assert!(!directory.path().join("app.bin.update-staged").exists());
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::Failed);
        assert_eq!(
            journal.error_category.as_deref(),
            Some(error_category::CANCELLED)
        );
        assert_eq!(
            journal.transitions.last().unwrap().phase,
            JournalPhase::Failed
        );

        // Cancelled during the non-interruptible replacement: the replacement
        // completes, then deferred cancellation rolls it back and reports
        // Cancelled with a journal recording the deferred cancellation.
        let during = CancellationToken::new();
        let hook_token = during.clone();
        let during_options = InstallOptions {
            now_unix: 300,
            on_replaced: Some(std::sync::Arc::new(move || hook_token.cancel())),
            ..quiet_options(300)
        };
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                3,
                &during,
                &during_options
            ),
            Err(UpdateError::Cancelled)
        ));
        assert_eq!(
            fs::read(&target).unwrap(),
            old,
            "deferred cancel rolled back"
        );
        assert!(!backup.exists());
        assert!(!crate::pending_update_path(&target).exists());
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::RolledBack);
        assert_eq!(
            journal.error_category.as_deref(),
            Some(error_category::CANCELLED_DEFERRED)
        );
        assert_eq!(journal.rollback_result.as_deref(), Some("ok"));
        assert!(
            journal.failed_version.is_none(),
            "cancellation is not a health failure"
        );
        let phases: Vec<_> = journal
            .transitions
            .iter()
            .map(|entry| entry.phase)
            .collect();
        assert!(phases.contains(&JournalPhase::Applying));
        assert!(phases.contains(&JournalPhase::AwaitingHealth));
        assert_eq!(phases.last(), Some(&JournalPhase::RolledBack));

        // A restart after cancellation succeeds with a fresh generation.
        let ok = install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            4,
            &CancellationToken::new(),
            &quiet_options(400),
        )
        .unwrap();
        assert_eq!(ok.phase, JournalPhase::AwaitingHealth);
        assert_eq!(fs::read(&target).unwrap(), new);
    }

    #[test]
    fn explicit_rollback_is_idempotent_and_corrupt_backup_is_never_deleted() {
        let directory = tempfile::tempdir().unwrap();
        let old = b"old executable bytes";
        let new = b"new executable bytes";
        let (target, source, entry) = install_fixture(&directory, old, new);
        install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            1,
            &CancellationToken::new(),
            &quiet_options(500),
        )
        .unwrap();
        let rolled = rollback_transactional(&target, 9, "owner requested rollback", 600).unwrap();
        assert_eq!(rolled.phase, JournalPhase::RolledBack);
        assert_eq!(
            rolled.error_category.as_deref(),
            Some(error_category::ROLLBACK_REQUESTED)
        );
        assert_eq!(rolled.rollback_result.as_deref(), Some("ok"));
        assert_eq!(fs::read(&target).unwrap(), old);
        assert!(!crate::rollback_backup_path(&target).exists());
        assert!(!crate::pending_update_path(&target).exists());
        let again = rollback_transactional(&target, 10, "duplicate rollback", 601).unwrap();
        assert_eq!(again, rolled, "explicit rollback is idempotent");

        // A corrupt backup blocks rollback and is retained untouched.
        let directory = tempfile::tempdir().unwrap();
        let (target, source, entry) = install_fixture(&directory, old, new);
        install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            1,
            &CancellationToken::new(),
            &quiet_options(500),
        )
        .unwrap();
        let backup = crate::rollback_backup_path(&target);
        fs::write(&backup, b"tampered backup").unwrap();
        assert!(matches!(
            rollback_transactional(&target, 2, "rollback", 700),
            Err(UpdateError::BackupCorrupt(_))
        ));
        assert_eq!(fs::read(&backup).unwrap(), b"tampered backup");
        assert_eq!(fs::read(&target).unwrap(), new);
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::RollingBack);
        assert!(
            journal
                .rollback_result
                .as_deref()
                .unwrap()
                .starts_with("failed")
        );
        assert!(matches!(
            recover_interrupted_update(&target),
            Err(UpdateError::BackupCorrupt(_))
        ));
    }

    #[test]
    fn lock_contention_and_package_managed_targets_fail_closed() {
        let directory = tempfile::tempdir().unwrap();
        let old = b"old executable bytes";
        let new = b"new executable bytes";
        let (target, source, entry) = install_fixture(&directory, old, new);
        let held = UpdateLock::acquire(&update_lock_path(&target)).unwrap();
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                1,
                &CancellationToken::new(),
                &quiet_options(100)
            ),
            Err(UpdateError::UpdateInProgress(_))
        ));
        assert_eq!(fs::read(&target).unwrap(), old);
        assert!(read_update_journal(&target).unwrap().is_none());
        drop(held);

        let managed_target = Path::new("/usr/bin/subtitle-edit-desktop");
        assert!(matches!(
            install_transactional(
                managed_target,
                &source,
                &entry,
                "0.2.0",
                2,
                &CancellationToken::new(),
                &quiet_options(100)
            ),
            Err(UpdateError::PackageManaged(_))
        ));
        assert!(read_update_journal(managed_target).unwrap().is_none());
    }

    #[test]
    fn verification_failure_is_journaled_without_touching_the_target() {
        let directory = tempfile::tempdir().unwrap();
        let old = b"old executable bytes";
        let expected = b"expected new executable bytes";
        let (target, source, _) = install_fixture(&directory, old, b"tampered payload bytes");
        let entry = artifact(expected);
        let result = install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            1,
            &CancellationToken::new(),
            &quiet_options(100),
        );
        assert!(matches!(
            result,
            Err(UpdateError::DigestMismatch { .. }) | Err(UpdateError::SizeMismatch { .. })
        ));
        assert_eq!(fs::read(&target).unwrap(), old);
        assert!(!crate::rollback_backup_path(&target).exists());
        assert!(!crate::pending_update_path(&target).exists());
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::Failed);
        assert_eq!(
            journal.error_category.as_deref(),
            Some(error_category::VERIFICATION)
        );
        assert_eq!(journal.artifact_sha256, entry.sha256);
        assert!(journal.previous_sha256.is_none());
        assert_eq!(
            journal.recovery_action.as_deref(),
            Some("verification failed before any file was changed")
        );
    }

    #[test]
    fn stale_and_unrecognised_backups_are_handled_safely() {
        // An unowned file at the backup path is refused and preserved.
        let directory = tempfile::tempdir().unwrap();
        let old = b"old executable bytes";
        let new = b"new executable bytes";
        let (target, source, entry) = install_fixture(&directory, old, new);
        let backup = crate::rollback_backup_path(&target);
        fs::write(&backup, b"unrelated file").unwrap();
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                1,
                &CancellationToken::new(),
                &quiet_options(100)
            ),
            Err(UpdateError::BackupExists(_))
        ));
        assert_eq!(fs::read(&backup).unwrap(), b"unrelated file");
        fs::remove_file(&backup).unwrap();

        // A stale backup whose digest matches a terminal journal is cleaned up.
        install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            2,
            &CancellationToken::new(),
            &quiet_options(200),
        )
        .unwrap();
        rollback_transactional(&target, 3, "rollback", 300).unwrap();
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(journal.phase, JournalPhase::RolledBack);
        // Recreate a leftover backup with the recorded digest.
        fs::write(&backup, old).unwrap();
        let new2 = b"newer executable bytes";
        fs::write(&source, new2).unwrap();
        let entry2 = artifact(new2);
        let installed = install_transactional(
            &target,
            &source,
            &entry2,
            "0.3.0",
            4,
            &CancellationToken::new(),
            &quiet_options(400),
        )
        .unwrap();
        assert_eq!(installed.phase, JournalPhase::AwaitingHealth);
        assert_eq!(fs::read(&target).unwrap(), new2);
        assert_eq!(
            fs::read(&backup).unwrap(),
            old,
            "stale backup was replaced by the current target"
        );

        // An unrecognised leftover backup beside a committed journal is left
        // untouched by recovery, and a new install fails closed.
        let directory = tempfile::tempdir().unwrap();
        let (target, source, entry) = install_fixture(&directory, old, new);
        install_transactional(
            &target,
            &source,
            &entry,
            "0.2.0",
            1,
            &CancellationToken::new(),
            &quiet_options(500),
        )
        .unwrap();
        confirm_transactional(&target, 600).unwrap().unwrap();
        let backup = crate::rollback_backup_path(&target);
        fs::write(&backup, b"foreign bytes").unwrap();
        let outcome = recover_interrupted_update(&target).unwrap();
        assert_eq!(outcome, RecoveryOutcome::CleanedIncomplete);
        assert_eq!(fs::read(&backup).unwrap(), b"foreign bytes");
        let journal = read_update_journal(&target).unwrap().unwrap();
        assert_eq!(
            journal.recovery_action.as_deref(),
            Some("left an unrecognised backup file untouched")
        );
        assert!(matches!(
            install_transactional(
                &target,
                &source,
                &entry,
                "0.2.0",
                2,
                &CancellationToken::new(),
                &quiet_options(700)
            ),
            Err(UpdateError::BackupExists(_))
        ));
    }

    #[test]
    fn journal_tampering_and_transition_history_bounds_are_enforced() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("app");
        let mut journal = UpdateJournal {
            schema: UPDATE_JOURNAL_SCHEMA,
            operation_id: "op-1".to_string(),
            generation: 1,
            target: target.to_string_lossy().to_string(),
            backup: crate::rollback_backup_path(&target)
                .to_string_lossy()
                .to_string(),
            staged: directory
                .path()
                .join("staged")
                .to_string_lossy()
                .to_string(),
            version: "0.2.0".to_string(),
            artifact_sha256: "a".repeat(64),
            artifact_size: 10,
            previous_sha256: None,
            backup_sha256: None,
            phase: JournalPhase::Staged,
            started_at_unix: 1,
            updated_at_unix: 2,
            error: None,
            recovery_action: None,
            rollback_result: None,
            failed_version: None,
            failed_at_unix: None,
            retry_after_unix: None,
            platform: "test".to_string(),
            error_category: None,
            transitions: Vec::new(),
        };
        for step in 0..50 {
            journal.transition(JournalPhase::Staged, step, Some(format!("step {step}")));
        }
        assert_eq!(journal.transitions.len(), MAX_JOURNAL_TRANSITIONS);
        assert_eq!(
            journal.transitions.first().unwrap().at_unix,
            50 - MAX_JOURNAL_TRANSITIONS as i64
        );
        assert_eq!(journal.updated_at_unix, 49);
        write_update_journal(&target, &journal).unwrap();

        let mut wrong_backup = journal.clone();
        wrong_backup.backup = directory
            .path()
            .join("other.previous")
            .to_string_lossy()
            .to_string();
        write_update_journal(&target, &wrong_backup).unwrap();
        assert!(matches!(
            read_update_journal(&target),
            Err(UpdateError::InvalidJournal(_))
        ));

        let mut empty_version = journal.clone();
        empty_version.version.clear();
        write_update_journal(&target, &empty_version).unwrap();
        assert!(matches!(
            read_update_journal(&target),
            Err(UpdateError::InvalidJournal(_))
        ));

        let mut wrong_schema = journal.clone();
        wrong_schema.schema = 99;
        assert!(matches!(
            write_update_journal(&target, &wrong_schema),
            Err(UpdateError::InvalidJournal(_))
        ));

        // Older journals without the new diagnostic fields still parse.
        let mut value = serde_json::to_value(&journal).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("platform");
        object.remove("error_category");
        object.remove("transitions");
        fs::write(
            update_journal_path(&target),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        let parsed = read_update_journal(&target).unwrap().unwrap();
        assert!(parsed.platform.is_empty());
        assert!(parsed.transitions.is_empty());
    }
}
