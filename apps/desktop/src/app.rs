//! The desktop shell: one window with the main editing layout.
//!
//! The layout is the mission's §3 main-window list, in the priority order a
//! subtitle editor actually uses: menu bar, toolbar, the subtitle grid, the
//! text editor for the selected row, and a status bar. Video preview, waveform
//! and the AI panel are the next workstreams; the shell reserves their space in
//! the layout so they land without a rewrite.
//!
//! Every control here does something real: open, save, new, insert, delete,
//! split, undo, redo and the text editor all go through [`Document`], which is
//! tested without a window.

use core::Cancel;

// Import accessibility helpers for keyboard navigation
use crate::a11y::{self, FocusTarget, PanelStates, WhichPanel, dismissal_target};
use crate::workspace;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Canvas, Frame as CanvasFrame, Geometry};
use iced::widget::image::Handle as ImageHandle;
use iced::widget::scrollable::Viewport;
use iced::widget::space;
use iced::widget::{
    Column, Row, Space, button, checkbox, column, container, image as image_widget, mouse_area,
    opaque, pick_list, row, scrollable, slider, stack, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, Point, Size, Subscription, Task, Theme};

use crate::batch::{
    self, BatchError, BatchFailure, BatchOutcome, BatchReport, BatchSkip, BatchTarget,
};
use crate::burn::{self, BurnReport};
use crate::commands::{self, Command, CommandCategory};
use crate::document::{Document, DocumentError};
use crate::media::{self, MediaAsset};
use crate::ocr::{self, OcrAsset};
use crate::preferences::{
    self, CredentialSourceKind, Preferences, TranslationProviderKind, ValidationFields,
    ValidationSettings,
};
use crate::recent::{RecentFiles, recent_path};
use crate::recovery::{Autosave, DEFAULT_INTERVAL, RecoveryEntry, RecoveryMeta, RecoveryStore};
use crate::speech;
use crate::spell;
use crate::theme;
use crate::translate::{self, TranslationConfig, TranslationReport};
use subtitle_engine::repair::RepairReport;
use subtitle_engine::validation::{
    CharacterCountStrategy, ValidationIssue, ValidationRules, ValidationSeverity, validate_with,
};
use ui_components::locale::{Language, Localization, MessageId};
use ui_components::rtl::{
    TextAlignment, TextDirection, aligns_right, body_text_alignment, logical_index_at,
};

const MEDIA_SUMMARY_SEPARATOR: &str = " · ";

/// The capped cues from the last speech result and the uncapped total.
type SpeechResultCues = (Vec<(String, f64, f64)>, usize);

/// A newer release offered by the signed manifest.
#[derive(Clone, Debug)]
pub(crate) struct UpdateOffer {
    /// The release version.
    pub(crate) version: String,
    /// The release notes carried in the verified manifest.
    pub(crate) notes: String,
    /// The artifact for this target.
    pub(crate) artifact: updater::Artifact,
    /// Whether the signed manifest marks this release mandatory.
    pub(crate) mandatory: bool,
}

/// A trial launch of an installed update awaiting health confirmation.
#[derive(Clone, Debug)]
pub(crate) struct UpdateHealth {
    /// The version installed and now on trial.
    version: String,
    /// The executable path the pending marker belongs to.
    target: PathBuf,
    /// When the next health confirmation attempt is due.
    deadline: Instant,
}

/// The resource an update request is fetching, for localized error text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpdateResource {
    /// The signed manifest envelope.
    Manifest,
    /// The platform update artifact.
    Artifact,
}

/// A cloneable snapshot of an `updater` crate error.
///
/// Keeps each variant so the UI can localize it; only the I/O source string
/// is raw detail carried as a fallback.
#[derive(Clone, Debug)]
pub(crate) enum UpdateProblem {
    ManifestTooLarge,
    MalformedEnvelope,
    InvalidEncoding,
    InvalidPublicKey,
    InvalidSignature,
    InvalidManifest,
    UnsupportedSchema(u32),
    ManifestExpired {
        expires_at: String,
    },
    ManifestNotYetValid {
        published_at: String,
    },
    ChannelMismatch {
        expected: updater::Channel,
        found: updater::Channel,
    },
    NoArtifactForTarget {
        platform: updater::Platform,
        arch: updater::Arch,
    },
    ClientTooOld {
        current: String,
        min_supported: String,
    },
    InsecureUrl,
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    DigestMismatch,
    UnsafeFileName(String),
    BackupExists(PathBuf),
    PendingUpdateExists(PathBuf),
    InvalidPendingUpdate,
    NoBackup(PathBuf),
    PackageManaged(PathBuf),
    Cancelled,
    InvalidDownloadMetadata(String),
    CorruptPartial(String),
    InvalidJournal(String),
    UpdateInProgress(PathBuf),
    BackupCorrupt(PathBuf),
    BackupMissing(PathBuf),
    RecoveryFailed(String),
    HealthCheckFailed(String),
    InsufficientDiskSpace {
        required: u64,
        available: u64,
    },
    InvalidResourceLimits(String),
    InvalidTrustRoot(String),
    KeyExpired {
        key_id: String,
    },
    KeyNotYetValid {
        key_id: String,
    },
    TrustThresholdNotMet {
        role: String,
        required: u32,
        verified: u32,
    },
    KeyRevoked {
        key_id: String,
    },
    UnknownKey {
        key_id: String,
    },
    InvalidReplayState(String),
    ReplayDetected(String),
    RetryBlocked {
        version: String,
        retry_after_unix: i64,
    },
    Io {
        path: PathBuf,
        error: String,
    },
}

impl From<updater::UpdateError> for UpdateProblem {
    fn from(error: updater::UpdateError) -> Self {
        match error {
            updater::UpdateError::ManifestTooLarge => Self::ManifestTooLarge,
            updater::UpdateError::MalformedEnvelope(_) => Self::MalformedEnvelope,
            updater::UpdateError::InvalidEncoding { .. } => Self::InvalidEncoding,
            updater::UpdateError::InvalidPublicKey => Self::InvalidPublicKey,
            updater::UpdateError::InvalidSignature => Self::InvalidSignature,
            updater::UpdateError::InvalidManifest(_) => Self::InvalidManifest,
            updater::UpdateError::UnsupportedSchema(schema) => Self::UnsupportedSchema(schema),
            updater::UpdateError::ManifestExpired { expires_at } => {
                Self::ManifestExpired { expires_at }
            }
            updater::UpdateError::ManifestNotYetValid { published_at } => {
                Self::ManifestNotYetValid { published_at }
            }
            updater::UpdateError::ChannelMismatch { expected, found } => {
                Self::ChannelMismatch { expected, found }
            }
            updater::UpdateError::NoArtifactForTarget { platform, arch } => {
                Self::NoArtifactForTarget { platform, arch }
            }
            updater::UpdateError::ClientTooOld {
                current,
                min_supported,
            } => Self::ClientTooOld {
                current,
                min_supported,
            },
            updater::UpdateError::InsecureUrl(_) => Self::InsecureUrl,
            updater::UpdateError::SizeMismatch { expected, actual } => {
                Self::SizeMismatch { expected, actual }
            }
            updater::UpdateError::DigestMismatch { .. } => Self::DigestMismatch,
            updater::UpdateError::UnsafeFileName(name) => Self::UnsafeFileName(name),
            updater::UpdateError::BackupExists(path) => Self::BackupExists(path),
            updater::UpdateError::PendingUpdateExists(path) => Self::PendingUpdateExists(path),
            updater::UpdateError::InvalidPendingUpdate(_) => Self::InvalidPendingUpdate,
            updater::UpdateError::NoBackup(path) => Self::NoBackup(path),
            updater::UpdateError::PackageManaged(path) => Self::PackageManaged(path),
            updater::UpdateError::Cancelled => Self::Cancelled,
            updater::UpdateError::InvalidDownloadMetadata(detail) => {
                Self::InvalidDownloadMetadata(detail)
            }
            updater::UpdateError::CorruptPartial(detail) => Self::CorruptPartial(detail),
            updater::UpdateError::InvalidJournal(detail) => Self::InvalidJournal(detail),
            updater::UpdateError::UpdateInProgress(path) => Self::UpdateInProgress(path),
            updater::UpdateError::BackupCorrupt(path) => Self::BackupCorrupt(path),
            updater::UpdateError::BackupMissing(path) => Self::BackupMissing(path),
            updater::UpdateError::RecoveryFailed(detail) => Self::RecoveryFailed(detail),
            updater::UpdateError::HealthCheckFailed(detail) => Self::HealthCheckFailed(detail),
            updater::UpdateError::InsufficientDiskSpace {
                required,
                available,
            } => Self::InsufficientDiskSpace {
                required,
                available,
            },
            updater::UpdateError::InvalidResourceLimits(detail) => {
                Self::InvalidResourceLimits(detail)
            }
            updater::UpdateError::InvalidTrustRoot(detail) => Self::InvalidTrustRoot(detail),
            updater::UpdateError::KeyExpired { key_id } => Self::KeyExpired { key_id },
            updater::UpdateError::KeyNotYetValid { key_id } => Self::KeyNotYetValid { key_id },
            updater::UpdateError::TrustThresholdNotMet {
                role,
                required,
                verified,
            } => Self::TrustThresholdNotMet {
                role,
                required,
                verified,
            },
            updater::UpdateError::KeyRevoked { key_id } => Self::KeyRevoked { key_id },
            updater::UpdateError::UnknownKey { key_id } => Self::UnknownKey { key_id },
            updater::UpdateError::InvalidReplayState(detail) => Self::InvalidReplayState(detail),
            updater::UpdateError::ReplayDetected(detail) => Self::ReplayDetected(detail),
            updater::UpdateError::RetryBlocked {
                version,
                retry_after_unix,
            } => Self::RetryBlocked {
                version,
                retry_after_unix,
            },
            updater::UpdateError::Io { path, source, .. } => Self::Io {
                path,
                error: source.to_string(),
            },
        }
    }
}

/// A structured failure from the desktop update flow.
///
/// Errors from the `updater` crate keep their variants so the UI can localize
/// each one; only raw transport, task and I/O detail is carried as a fallback
/// string.
#[derive(Clone, Debug)]
pub(crate) enum UpdateFlowError {
    /// The updater crate rejected the manifest, artifact or target.
    Updater(UpdateProblem),
    /// The HTTPS client could not be constructed.
    Client(String),
    /// A manifest or artifact request returned a non-success status.
    Request {
        resource: UpdateResource,
        status: u16,
    },
    /// A response declared a byte length above the allowed limit.
    DeclaredTooLarge {
        resource: UpdateResource,
        size: u64,
        limit: u64,
    },
    /// A streamed response body exceeded its byte limit.
    BodyTooLarge {
        resource: UpdateResource,
        limit: u64,
    },
    /// An artifact response declared more bytes than the manifest entry.
    UnexpectedArtifactLength { declared: u64, expected: u64 },
    /// Reading a response body failed.
    Body(String),
    /// The running executable path could not be resolved.
    CurrentExe(String),
    /// A blocking task was cancelled or panicked.
    Task(String),
}

impl From<updater::UpdateError> for UpdateFlowError {
    fn from(error: updater::UpdateError) -> Self {
        Self::Updater(error.into())
    }
}

/// What a background manifest check produced; `Ok(None)` is up to date.
pub(crate) type UpdateCheckResult = Result<Option<UpdateOffer>, UpdateFlowError>;

/// The result of the background download/install task.
#[derive(Clone, Debug)]
pub(crate) enum UpdateDownloadOutcome {
    /// Installed and awaiting restart/trial launch; carries the backup path.
    Installed(PathBuf),
    /// Download paused with resumable state persisted on disk.
    Paused { downloaded: u64 },
    /// Operation cancelled before installation completed.
    Cancelled,
    /// Operation failed before installation completed. When a partial file is
    /// still resumable on disk, `resumable_bytes` is its persisted length.
    Failed {
        error: UpdateFlowError,
        resumable_bytes: u64,
    },
}

use crate::update_task::{UPDATE_PHASE_DOWNLOAD, UPDATE_PHASE_INSTALL};

/// Most session update-history entries kept in the update center.
const UPDATE_HISTORY_CAP: usize = 8;
/// How often the download progress label refreshes while an update runs.
const UPDATE_PROGRESS_INTERVAL: Duration = Duration::from_millis(150);
/// Periodic background check cadence when a feed and trust anchor are set.
const UPDATE_PERIODIC_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// How long an updated binary runs before its launch is confirmed healthy.
const UPDATE_HEALTH_WINDOW: Duration = Duration::from_secs(30);
/// Delay before retrying a failed health confirmation.
const UPDATE_HEALTH_RETRY_INTERVAL: Duration = Duration::from_secs(60);
/// How often the pending health deadline is polled.
const UPDATE_HEALTH_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Rows above which the grid stops building all of them.
///
/// The 10,000-row prototype number kept here: a real subtitle file is smaller,
/// but a converted batch file is not, and building 10,000 widgets is where an
/// unvirtualized list falls over.
const ROW_HEIGHT: f32 = 28.0;

/// Height of the top menu bar, used to drop menus and click-catchers below it.
const MENU_BAR_OFFSET: f32 = 42.0;

/// The extensions both file dialogs offer, aliases included.
///
/// The registry is the source of truth for what can be opened and saved; a
/// registered extension that is missing here is a file the dialogs cannot
/// show, which is the defect this constant exists to prevent. Aliases the
/// registry does not register (`.ssa` for the Substation Alpha family) are
/// offered so a Save-As to them still resolves a writer.
const DIALOG_SUBTITLE_EXTENSIONS: &[&str] = &[
    "890",
    "1HD",
    "aqt",
    "asc",
    "atpj",
    "ats",
    "ass",
    "aya",
    "bcc",
    "C",
    "cac",
    "cap",
    "caption",
    "chk",
    "cin",
    "cip",
    "clqtt",
    "cmft",
    "crk",
    "ctm",
    "csv",
    "dat",
    "detx",
    "dfxp",
    "dost",
    "dtc",
    "dv",
    "dvbttx",
    "edl",
    "elr",
    "ezt",
    "eztxml",
    "fcpxml",
    "ffmeta",
    "flc",
    "fte",
    "g608",
    "gst",
    "htm",
    "html",
    "imtpro",
    "fpc",
    "imscr",
    "inqscr",
    "ismt",
    "itt",
    "json",
    "jss",
    "lrc",
    "m2ts",
    "mcc",
    "mvt",
    "pac",
    "pjs",
    "pns",
    "psl",
    "pst",
    "rt",
    "rtf",
    "sbv",
    "scc",
    "sdb",
    "sif",
    "smi",
    "son",
    "spc",
    "spt",
    "sptx",
    "srt",
    "ssa",
    "sst",
    "stl",
    "stp",
    "sub",
    "subtitle",
    "ted",
    "tek",
    "titl",
    "tmm",
    "tmx",
    "trs",
    "tsv",
    "ttml",
    "tts",
    "ttxt",
    "txt",
    "ult",
    "usf",
    "utx",
    "vid",
    "vtt",
    "w32",
    "wsb",
    "xif",
    "xml",
    "xmp",
    "xsubtitle",
    "ytt",
    "zeg",
];

/// A side effect of a spell action that lives outside the document.
#[derive(Clone, Debug)]
enum SpellUndoReverse {
    /// Only the document and issue list changed.
    None,
    /// A word added to `<language>_user.xml`.
    UserWord(String),
    /// A name added to the names list.
    Name(String),
    /// A use-always pair added or updated.
    UseAlways {
        from: String,
        previous_to: Option<String>,
        persisted: bool,
    },
}

/// One spell-check action that can be undone from the panel.
#[derive(Clone, Debug)]
struct SpellUndoEntry {
    /// The localized description of the action, shown when it is undone.
    description: String,
    /// The findings before the action.
    issues: Vec<spell::SpellIssue>,
    /// The session ignore list before the action.
    ignored: Vec<String>,
    /// Paragraph texts before the action, to restore through one snapshot.
    paragraph_edits: Vec<(usize, String)>,
    /// The side effect to reverse outside the document.
    reverse: SpellUndoReverse,
}

/// The shell's state.
pub struct DesktopApp {
    document: Document,
    /// The selected row, if any.
    selected: Option<usize>,
    /// The text editor's buffer for the selected row.
    editing: String,
    dark: bool,
    /// What the status bar says.
    status: String,
    /// The grid's scroll position, for the virtualization window.
    offset_y: f32,
    viewport_h: f32,
    /// The find field and the replacement it writes.
    search: String,
    replacement: String,
    /// The selected row's times, as editable text.
    timing_start: String,
    timing_end: String,
    /// The bounded recent-files list and where it persists.
    recent: RecentFiles,
    recent_path: Option<PathBuf>,
    /// Autosave snapshots and the entries currently on disk.
    recovery: Option<RecoveryStore>,
    recoveries: Vec<RecoveryEntry>,
    autosave: Autosave,
    /// What the status bar says about the last snapshot.
    autosave_status: String,
    /// Whether the timing and text checks are open.
    show_issues: bool,
    /// The loaded media, when the user opened one.
    media: Option<MediaAsset>,
    /// Why the last media load failed, or an empty string.
    media_error: String,
    /// Whether an analysis or preview task is in flight.
    media_busy: bool,
    /// The seek position on the media timeline, in milliseconds.
    media_position_ms: f64,
    /// The current still frame, kept as a renderer handle rather than pixels.
    media_preview: Option<ImageHandle>,
    /// Why the last frame extraction failed, or an empty string.
    media_preview_error: String,
    /// Whether the media panel occupies the right side.
    show_media: bool,
    /// The playback transport for the loaded media, while one is open.
    ///
    /// It decodes and presents on background threads; dropping it shuts those
    /// down without waiting, so opening another file never blocks the UI.
    playback: Option<media::MediaPlayback>,
    /// The transport state mirrored for the play/pause button.
    playback_state: audio_engine::PlaybackState,
    /// Why playback failed or what its last worker error was, or empty.
    playback_error: String,
    /// Whether the timeline slider is being dragged: ticks must not move it.
    media_scrubbing: bool,
    /// A generation counter that makes a stale media analysis harmless.
    media_generation: u64,
    /// The cancellation flag of the media task currently running, if any.
    ///
    /// A new media task cancels this one first: a superseded ffprobe or ffmpeg
    /// run is killed rather than left to finish on its own. This slot holds the
    /// analysis and the extraction, which never need to run together; the two
    /// listings that do run side by side carry their own flags.
    media_cancel: Option<Cancel>,
    /// The cancellation flag of the track listing running, if any.
    ///
    /// A listing and a keyframe listing start together when a file opens, so
    /// each needs its own flag: one shared slot would cancel the other's probe.
    tracks_cancel: Option<Cancel>,
    /// The cancellation flag of the keyframe listing running, if any.
    keyframes_cancel: Option<Cancel>,
    /// A generation counter that makes a stale still-frame extraction harmless.
    preview_generation: u64,
    /// The cancellation flag of the still-frame extraction running, if any.
    preview_cancel: Option<Cancel>,
    /// The container's tracks, once the loaded media has been listed.
    media_tracks: Vec<video_engine::tracks::StreamInfo>,
    /// The video's keyframe positions in seconds, once they have been listed.
    media_keyframes: Vec<f64>,
    /// The cue starts the last keyframe sweep proposed, in milliseconds.
    media_sweep: Vec<f64>,
    /// The media generation the sweep was computed against.
    ///
    /// A sweep is only accepted while the media it came from is still open:
    /// proposals from another file's keyframes are times this document's
    /// media never had.
    sweep_generation: u64,
    /// Why the track listing failed, or an empty string.
    media_tracks_error: String,
    /// What the last track extraction answered.
    media_extract_status: String,
    /// Whether an audio sync analysis is running.
    sync_busy: bool,
    /// Why the last sync analysis failed, or an empty string.
    sync_error: String,
    /// The offset the last analysis suggested, while it still matches the
    /// document's cue times.
    sync_result: Option<audio_engine::SyncAnalysis>,
    /// A generation counter that makes a stale sync result harmless.
    sync_generation: u64,
    /// The cancellation flag of the sync analysis running, if any.
    sync_cancel: Option<Cancel>,
    /// The start and end bits of every cue when the analysis started.
    ///
    /// The apply handler compares this with the document as it is then, so a
    /// timing edit made during the run is never overwritten by its result.
    sync_timing: Vec<(u64, u64)>,
    /// Whether a drift analysis is running.
    drift_busy: bool,
    /// Why the last drift analysis failed, or an empty string.
    drift_error: String,
    /// The latest drift correction, while it still matches the cue times.
    drift_result: Option<audio_engine::DriftAnalysis>,
    /// A generation counter that makes a stale drift result harmless.
    drift_generation: u64,
    /// The cancellation flag of the drift analysis running, if any.
    drift_cancel: Option<Cancel>,
    /// The start and end bits of every cue when the drift run started.
    drift_timing: Vec<(u64, u64)>,
    /// The image chosen for OCR, before or after a recognition run.
    ocr_image: Option<PathBuf>,
    /// The last completed recognition run.
    ocr: Option<OcrAsset>,
    /// The Tesseract language argument for the next run.
    ocr_language: String,
    /// The first cue's start, as editable text.
    ocr_start: String,
    /// The duration each recognised line receives, as editable text.
    ocr_cue_ms: String,
    /// Whether Tesseract is running.
    ocr_busy: bool,
    /// Why the last OCR run failed, or an empty string.
    ocr_error: String,
    /// Whether the OCR panel occupies the right side.
    show_ocr: bool,
    /// A generation counter that makes a stale OCR result harmless.
    ocr_generation: u64,
    /// The cancellation flag of the recognition running, if any.
    ocr_cancel: Option<Cancel>,
    /// Whether the loaded-video caption pass is running.
    ocr_video_busy: bool,
    /// Why the last loaded-video pass failed, or an empty string.
    ocr_video_error: String,
    /// The summary of the last loaded-video pass, for the panel.
    ocr_video_summary: String,
    /// A generation counter that makes a stale loaded-video result harmless.
    ocr_video_generation: u64,
    /// The cancellation flag of the loaded-video pass, if any.
    ocr_video_cancel: Option<Cancel>,
    /// The text each cue held when the loaded-video pass started, so a cue
    /// edited during the run keeps the user's text.
    ocr_video_sources: Vec<(usize, String)>,
    /// Whether a hard-subtitle export is running.
    burn_busy: bool,
    /// Why the last export failed, or an empty string.
    burn_error: String,
    /// The last exported video, for the media panel.
    burn_output: Option<PathBuf>,
    /// A generation counter that makes a stale export result harmless.
    burn_generation: u64,
    /// The cancellation flag of the export running, if any.
    burn_cancel: Option<Cancel>,
    /// Whether the speech panel occupies the right side.
    show_speech: bool,
    /// The audio or video file chosen for transcription.
    asr_audio: Option<PathBuf>,
    /// The whisper.cpp model file, as typed.
    asr_model: String,
    /// The whisper.cpp language argument, as typed.
    asr_language: String,
    /// The gap that starts a new cue, as editable text.
    asr_gap_ms: String,
    /// Whether whisper.cpp is running.
    asr_busy: bool,
    /// Why the last transcription failed, or an empty string.
    asr_error: String,
    /// The last completed transcription run.
    asr: Option<speech::Transcription>,
    /// A generation counter that makes a stale transcription harmless.
    asr_generation: u64,
    /// The cancellation flag of the transcription running, if any.
    asr_cancel: Option<Cancel>,
    /// Whether forced alignment is running.
    align_busy: bool,
    /// Why the last forced alignment failed, or an empty string.
    align_error: String,
    /// The last completed forced-alignment run.
    alignment: Option<speech::Alignment>,
    /// A generation counter that makes a stale alignment harmless.
    align_generation: u64,
    /// The cancellation flag of the alignment running, if any.
    align_cancel: Option<Cancel>,
    /// The text the next synthesis speaks.
    tts_text: String,
    /// The WAV file the next synthesis writes, as typed.
    tts_output: String,
    /// Whether the synthesizer is running.
    tts_busy: bool,
    /// Why the last synthesis failed, or an empty string.
    tts_error: String,
    /// The last WAV file written, for the panel.
    tts_written: Option<PathBuf>,
    /// A generation counter that makes a stale synthesis harmless.
    tts_generation: u64,
    /// The cancellation flag of the synthesis running, if any.
    tts_cancel: Option<Cancel>,
    /// The loaded preferences and their on-disk location.
    preferences: Preferences,
    preferences_path: Option<PathBuf>,
    /// Localization manager for UI strings.
    localization: Localization,
    /// The autosave field while the preferences panel is open.
    preferences_autosave: String,
    /// The shortcut fields while the preferences panel is open.
    shortcut_edits: std::collections::BTreeMap<String, String>,
    /// The validation fields while the preferences panel is open.
    validation_strategy: CharacterCountStrategy,
    validation_cps: String,
    validation_line_length: String,
    validation_lines: String,
    validation_min_duration: String,
    validation_max_duration: String,
    validation_gap: String,
    /// Why the last preferences save failed, or an empty string.
    preferences_error: String,
    /// Whether the preferences panel occupies the right side.
    show_preferences: bool,
    /// Whether the batch converter panel occupies the right side.
    show_batch: bool,
    /// The files queued for the next batch run.
    batch_inputs: Vec<PathBuf>,
    /// The batch output folder, as typed.
    batch_output_dir: String,
    /// The batch target format spec; empty keeps each file's format.
    batch_target: String,
    /// Whether a batch run may replace existing outputs.
    batch_overwrite: bool,
    /// Whether a batch run is in flight.
    batch_busy: bool,
    /// Why the last batch request failed, or an empty string.
    batch_error: String,
    /// The last completed run, one outcome per file.
    batch_report: Option<BatchReport>,
    /// A generation counter that makes a stale report harmless.
    batch_generation: u64,
    /// Whether the AI panel occupies the right side.
    show_ai: bool,
    /// Which backend the AI panel runs.
    ai_provider: TranslationProviderKind,
    /// The AI endpoint, model, credential variable and language pair.
    ai_endpoint: String,
    ai_model: String,
    ai_llama_binary: String,
    ai_llama_model: String,
    ai_credential_env: String,
    ai_source: String,
    ai_target: String,
    /// Whether the user allows a remote endpoint.
    ai_cloud_consent: bool,
    /// Whether the user acknowledged the provider's data-handling disclosure
    /// for the endpoint named in the AI panel.
    ///
    /// Cloud consent and disclosure are separate decisions, so this is a
    /// separate field with a separate checkbox: the consent says the
    /// translation category may use a remote provider, and this says the user
    /// read what that provider does with cue text. A local endpoint needs
    /// neither, and changing the endpoint drops the acknowledgement because
    /// the stored one named a different provider.
    ai_disclosure_acknowledged: bool,
    /// The offline gate's switch: on, no cue leaves the machine.
    offline_mode: bool,
    /// Where a bearer token is resolved from.
    credential_source: CredentialSourceKind,
    /// The token being typed for the OS credential store.
    ///
    /// It is held only for as long as the field is being written to: storing
    /// clears it, and it is never persisted in preferences, logged, or echoed
    /// in a status message.
    ai_token: String,
    /// What the last store or remove operation answered.
    ai_credential_status: String,
    /// Whether a translation run is in flight.
    ai_busy: bool,
    /// Why the last translation failed, or an empty string.
    ai_error: String,
    /// The cue selected when the run started, or `None` for the document.
    ai_selection: Option<usize>,
    /// The texts each cue held when the run started, so an edit made during a
    /// run is never overwritten by its result.
    ai_sources: Vec<(usize, String)>,
    /// A generation counter that makes a stale translation harmless.
    ai_generation: u64,
    /// The stop flag for the cloud run in flight, if any.
    ai_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The stop token for the local run in flight, if any.
    ai_local_cancel: Option<core::Cancel>,
    /// How many cues the last successful run changed.
    ai_applied: usize,
    /// Whether the combined AI workspace panel occupies the right side.
    show_workspace: bool,
    /// Where a workspace run gets its cues from.
    workspace_source: workspace::Source,
    /// Whether a workspace run translates after its source stage.
    workspace_translate: bool,
    /// Whether a workspace run synthesizes speech after translation.
    workspace_tts: bool,
    /// The stage sequence in flight, if any.
    workspace_run: Option<workspace::Sequence>,
    /// Why the last workspace run could not start or finish, or empty.
    workspace_error: String,
    /// The input that last received explicit keyboard focus.
    focused_target: Option<FocusTarget>,
    /// The top-level menu currently dropped down, if any.
    open_menu: Option<CommandCategory>,
    /// Whether the command palette overlay is open.
    show_palette: bool,
    /// The command palette search query.
    palette_query: String,
    /// The highlighted row in the filtered palette results.
    palette_selection: usize,
    /// Whether the update center occupies the right side.
    show_update_center: bool,
    /// The signed update manifest URL, as typed.
    update_url: String,
    /// The release channel the update center accepts.
    update_channel: updater::Channel,
    /// The base64 Ed25519 public key used as the trust anchor, as typed.
    update_trust_anchor: String,
    /// Generation-safe single-operation lifecycle machine.
    update_machine: updater::state::UpdateStateMachine,
    /// Cancellation token for the active check or download/install task.
    update_cancel: Option<updater::download::CancellationToken>,
    /// Cooperative pause flag for the active download task.
    update_pause: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Bytes already persisted when the last download paused.
    update_paused_bytes: u64,
    /// The `.part` file used by the current or paused download.
    update_part_path: Option<PathBuf>,
    /// Package-manager handoff guidance when in-place replacement is refused.
    update_package_handoff: Option<updater::package::PackageHandoff>,
    /// Structured diagnostics from the last transaction, if one ran.
    update_diagnostics: Option<updater::transaction::UpdateDiagnostics>,
    /// Why the last update operation failed, or an empty string.
    update_error: String,
    /// What the last update operation answered.
    update_status: String,
    /// A newer release version and its artifact, once a check found one.
    update_available: Option<UpdateOffer>,
    /// The backup path a verified install left behind, if one ran.
    update_backup: Option<PathBuf>,
    /// Bytes downloaded so far for the artifact in flight.
    update_downloaded: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Worker phase of the update in flight (download or verified install).
    update_phase: std::sync::Arc<std::sync::atomic::AtomicU8>,
    /// The version the artifact in flight will install.
    update_pending_version: String,
    /// The offered artifact size, for the download progress percentage.
    update_pending_total: u64,
    /// Update centre history for this session, oldest first.
    update_history: Vec<String>,
    /// The pending trial launch awaiting post-window confirmation, if any.
    update_health: Option<UpdateHealth>,
    /// Whether the spell-check panel occupies the right side.
    show_spellcheck: bool,
    /// The spell-check language code, as typed.
    spell_language: String,
    /// The dictionary folder, as typed.
    spell_folder: String,
    /// The spell-checker binary, as typed.
    spell_binary: String,
    /// Whether a spell scan is in flight.
    spell_busy: bool,
    /// Why the last spell operation failed, or an empty string.
    spell_error: String,
    /// What the last spell operation answered.
    spell_status: String,
    /// Findings from the last completed scan.
    spell_issues: Vec<spell::SpellIssue>,
    /// A generation counter that makes a stale scan result harmless.
    spell_generation: u64,
    /// Words ignored for this session by "ignore all".
    spell_ignored: Vec<String>,
    /// The persisted and session "use always" pairs shown in the panel.
    spell_use_always: Vec<spell::UseAlwaysPair>,
    /// "Use always" pairs kept only for this session.
    spell_session_pairs: Vec<spell::UseAlwaysPair>,
    /// Whether change-all pairs are written to `<language>_UseAlways.xml`.
    spell_remember_use_always: bool,
    /// Spell actions that can still be undone, newest last.
    spell_undo: Vec<SpellUndoEntry>,
    /// The misspelled-word input for a new "use always" pair.
    spell_use_always_from: String,
    /// The replacement input for a new "use always" pair.
    spell_use_always_to: String,
}

/// What the user did.
#[derive(Debug, Clone)]
pub enum Message {
    /// Open a file through the native dialog.
    Open,
    /// Save to the document's path.
    Save,
    /// Save to a path the user picks.
    SaveAs,
    /// Start a new document.
    New,
    /// Select a grid row.
    Select(usize),
    /// The text editor changed.
    Edit(String),
    /// Insert a paragraph after the selection.
    Insert,
    /// Delete the selection.
    Delete,
    /// Split the selection at a character offset.
    Split,
    /// Merge the selection with the paragraph below it.
    Merge,
    /// Sort every paragraph by start time, as the C# UI's sort command does.
    SortByStartTime,
    /// Undo the last edit.
    Undo,
    /// Redo it.
    Redo,
    /// Light and dark.
    ToggleTheme,
    /// The grid scrolled.
    Scrolled(Viewport),
    /// The find field changed.
    SearchChanged(String),
    /// The replacement field changed.
    ReplacementChanged(String),
    /// Select the next row containing the find text.
    FindNext,
    /// Replace in the selected row.
    ReplaceCurrent,
    /// Replace in every row.
    ReplaceAll,
    /// The selected row's start field changed.
    TimingStartChanged(String),
    /// The selected row's end field changed.
    TimingEndChanged(String),
    /// Apply the two timing fields to the selected row.
    ApplyTiming,
    /// Move the selected row's start and end by this many milliseconds.
    ShiftTiming(i64),
    /// Move every row by this many milliseconds.
    ShiftAllTiming(i64),
    /// Open a file from the recent list.
    OpenRecent(PathBuf),
    /// Forget every file in the recent list.
    ClearRecent,
    /// Restore the newest autosaved snapshot.
    RestoreDraft,
    /// Delete every autosaved snapshot.
    DiscardDrafts,
    /// The autosave timer elapsed.
    AutosaveTick,
    /// Open or close the timing and text checks.
    ToggleIssues,
    /// Repair the document's timing and text findings.
    FixIssues,
    /// Open a video or audio file for preview and waveform analysis.
    OpenMedia,
    /// The background media analysis finished.
    MediaLoaded(u64, Result<MediaAsset, String>),
    /// The user moved the media timeline.
    MediaSeek(f64),
    /// Start or pause playing the loaded media.
    TogglePlayback,
    /// Stop playing and return the transport to the start.
    StopPlayback,
    /// The playback transport's periodic tick: frames and position.
    PlaybackTick,
    /// Extract a still frame at the current seek position.
    PreviewAtPosition,
    /// Move the seek position to the selected cue and extract its frame.
    PreviewAtCue,
    /// The background frame extraction finished.
    PreviewLoaded(u64, Result<video_engine::Frame, String>),
    /// The loaded media's track listing finished. The value is the media
    /// generation the listing was started for, so a listing that arrives for a
    /// file no longer open is dropped rather than shown.
    MediaTracksLoaded(u64, Result<Vec<video_engine::tracks::StreamInfo>, String>),
    /// Extract one track out of the loaded media; the value is the stream index.
    ExtractSubtitleTrack(u32),
    /// A track extraction finished.
    SubtitleTrackExtracted(Result<std::path::PathBuf, String>),
    /// The media's keyframe listing finished, with its media generation.
    MediaKeyframesLoaded(u64, Result<Vec<f64>, String>),
    /// Sweep the listed keyframes into proposed cue starts.
    SweepKeyframes,
    /// Insert every sweep proposal as cues in one undo step.
    AcceptSweep,
    /// Clear the sweep's proposals.
    DismissSweep,
    /// Show or hide the media panel.
    ToggleMedia,
    /// Show or hide the OCR panel.
    ToggleOcr,
    /// Show or hide the preferences panel.
    TogglePreferences,
    /// Show or hide the AI panel.
    ToggleAi,
    /// Which translation backend the panel should run.
    AiProviderPicked(TranslationProviderKind),
    /// The AI endpoint, model, credential variable or language pair changed.
    AiEndpointChanged(String),
    AiModelChanged(String),
    /// The local llama-completion path or GGUF model path changed.
    AiLlamaBinaryChanged(String),
    AiLlamaModelChanged(String),
    AiCredentialChanged(String),
    AiSourceChanged(String),
    AiTargetChanged(String),
    /// The user allowed or refused a remote endpoint.
    AiConsentToggled,
    /// The user acknowledged or withdrew the provider's data-handling
    /// disclosure. The decision is written to the preferences when it is
    /// made, so the gate's approval comes from a record that exists on disk
    /// rather than from a flag this session happens to hold.
    AiDisclosureToggled,
    /// The offline gate's switch moved.
    OfflineToggled,
    /// The credential source changed.
    CredentialSourcePicked(CredentialSourceKind),
    /// The token being typed for the OS credential store changed.
    AiTokenChanged(String),
    /// Store the typed token in the OS credential store.
    StoreAiToken,
    /// Remove the stored token from the OS credential store.
    RemoveAiToken,
    /// A store or remove operation answered; the string is the status line.
    TokenOperationFinished(String),
    /// Translate every non-empty cue.
    TranslateDocument,
    /// Translate only the selected cue.
    TranslateSelected,
    /// The background translation finished.
    AiFinished(u64, Result<TranslationReport, String>),
    /// Abandon the translation run in flight.
    CancelTranslation,
    /// Persist the AI panel settings.
    SaveAiSettings,
    /// The autosave field changed.
    PreferenceAutosaveChanged(String),
    /// One shortcut field changed; the first value is the action id.
    PreferenceShortcutChanged(String, String),
    /// One validation threshold field changed.
    ValidationCpsChanged(String),
    ValidationLineLengthChanged(String),
    ValidationLinesChanged(String),
    ValidationMinDurationChanged(String),
    ValidationMaxDurationChanged(String),
    ValidationGapChanged(String),
    /// Select the next character-count strategy.
    CycleValidationStrategy,
    /// Validate and persist the preferences panel.
    SavePreferences,
    /// Restore every default preference.
    ResetPreferences,
    /// The UI language changed.
    PreferenceLanguageChanged(Language),
    /// Show or hide the batch converter panel.
    ToggleBatch,
    /// Show or hide the combined AI workspace panel.
    ToggleWorkspace,
    /// Choose where a workspace run starts from.
    WorkspaceSource(workspace::Source),
    /// Toggle translation in the workspace plan.
    WorkspaceTranslateToggled,
    /// Toggle speech synthesis in the workspace plan.
    WorkspaceTtsToggled,
    /// Run the workspace plan stage by stage.
    RunWorkspace,
    /// Abandon the workspace run in flight.
    CancelWorkspace,
    /// Move keyboard focus to the next input in the explicit ring.
    FocusNext,
    /// Move keyboard focus to the previous input in the explicit ring.
    FocusPrevious,
    /// Move keyboard focus straight to the cue editor.
    SkipToEditor,
    /// Dismiss the topmost open panel or overlay (the Escape alias).
    DismissPanel,
    /// Add input files to the batch queue through the native dialog.
    BatchAddFiles,
    /// Take one file out of the batch queue.
    BatchRemoveInput(usize),
    /// Empty the batch queue.
    BatchClearInputs,
    /// The batch output folder changed.
    BatchOutputDirChanged(String),
    /// Pick the batch output folder with the native dialog.
    BatchChooseOutputDir,
    /// The batch target format changed; empty keeps each file's format.
    BatchTargetChanged(String),
    /// Allow or refuse replacing existing batch outputs.
    BatchOverwriteToggled,
    /// Plan and run the queued batch in the background.
    BatchRun,
    /// The background batch run finished, with the generation it ran for.
    BatchFinished(u64, Result<BatchReport, BatchError>),
    /// Choose an image with burned-in subtitles.
    OpenOcrImage,
    /// The Tesseract language field changed.
    OcrLanguageChanged(String),
    /// The OCR first-cue start field changed.
    OcrStartChanged(String),
    /// The OCR per-line duration field changed.
    OcrCueDurationChanged(String),
    /// Run Tesseract over the chosen image.
    RunOcr,
    /// The background OCR run finished.
    OcrLoaded(u64, Result<OcrAsset, String>),
    /// Insert the recognised lines as timed cues.
    OcrInsert,
    /// Replace the selected cue with the recognised text.
    OcrReplaceSelected,
    /// Sample the loaded video at every cue's midpoint and replace its text.
    RunVideoOcr,
    /// The background loaded-video caption pass finished.
    VideoOcrLoaded(u64, Result<ocr::TimelineOcr, String>),
    /// A file was dropped on the window.
    FileDropped(PathBuf),
    /// Export the document burned into the loaded video.
    BurnSubtitles,
    /// The background hard-subtitle export finished.
    BurnFinished(u64, Result<BurnReport, String>),
    /// Show or hide the speech panel.
    ToggleSpeech,
    /// Choose an audio or video file to transcribe.
    OpenSpeechAudio,
    /// The whisper.cpp model path changed.
    AsrModelChanged(String),
    /// The transcription language changed.
    AsrLanguageChanged(String),
    /// The cue gap changed.
    AsrGapChanged(String),
    /// Run whisper.cpp over the chosen file.
    RunAsr,
    /// Abandon the transcription in flight.
    CancelAsr,
    /// The background transcription finished.
    AsrFinished(u64, Result<speech::Transcription, String>),
    /// Insert the transcribed cues after the selected row.
    AsrInsertCues,
    /// Replace the whole document with the transcribed cues.
    AsrReplaceDocument,
    /// Align the open document's text against the chosen audio.
    RunAlign,
    /// Abandon the forced alignment in flight.
    CancelAlign,
    /// The background forced alignment finished.
    AlignFinished(u64, Result<speech::Alignment, String>),
    /// The synthesis text changed.
    TtsTextChanged(String),
    /// The synthesis output path changed.
    TtsOutputChanged(String),
    /// Pick the synthesis output file with the native dialog.
    ChooseTtsOutput,
    /// Copy the selected cue's text into the synthesis field.
    TtsFromSelectedCue,
    /// Speak the text into the output file.
    RunTts,
    /// Abandon the synthesis in flight.
    CancelTts,
    /// The background synthesis finished.
    TtsFinished(u64, Result<(), String>),
    /// Compare the document's cue times with the loaded media's speech.
    RunSyncDetection,
    /// Stop the sync analysis in flight.
    CancelSyncDetection,
    /// The background sync analysis finished.
    SyncDetectionLoaded(u64, Result<audio_engine::SyncAnalysis, String>),
    /// Apply the suggested offset to every cue as one undo step.
    ApplySyncOffset,
    /// Measure whether the sync offset drifts across the document.
    RunDriftDetection,
    /// Stop the drift analysis in flight.
    CancelDriftDetection,
    /// The background drift analysis finished.
    DriftDetectionLoaded(u64, Result<audio_engine::DriftAnalysis, String>),
    /// Apply the measured drift correction to every cue in one undo step.
    ApplyDriftCorrection,
    /// Open or close a top-level menu.
    MenuToggled(CommandCategory),
    /// Close any open top-level menu.
    MenuClosed,
    /// Run a menu or command-palette command by its registry id.
    RunCommand(&'static str),
    /// Show or hide the command palette.
    ToggleCommandPalette,
    /// The command palette query changed.
    PaletteQueryChanged(String),
    /// Move the palette highlight by a signed step.
    PaletteNavigate(i32),
    /// Run the highlighted palette command.
    PaletteSubmit,
    /// Run the palette command at a clicked row.
    PaletteRun(usize),
    /// Close the palette or the open menu without touching any panel.
    PaletteClose,
    /// Show or hide the update center.
    ToggleUpdateCenter,
    /// The update manifest URL changed.
    UpdateUrlChanged(String),
    /// The update trust anchor changed.
    UpdateTrustAnchorChanged(String),
    /// A release channel was picked.
    UpdateChannelPicked(updater::Channel),
    /// Fetch and verify the signed update manifest.
    CheckForUpdate,
    /// The background manifest check finished.
    UpdateCheckFinished(u64, UpdateCheckResult),
    /// Download, verify and install the offered update (or resume a pause).
    DownloadUpdate,
    /// Pause the active artifact download after persisting its prefix.
    PauseUpdate,
    /// Cancel the active update operation or discard a paused download.
    CancelUpdate,
    /// The background download finished.
    UpdateDownloadFinished(u64, UpdateDownloadOutcome),
    /// Restore the previous binary from its backup.
    RollbackUpdate,
    /// The rollback finished.
    UpdateRollbackFinished(Result<(), UpdateFlowError>),
    /// Refresh the download progress label while an update is busy.
    UpdateProgressTick,
    /// Poll the pending-update health window and confirm when it elapses.
    UpdateHealthTick,
    /// Dismiss the offered version until the next explicit check.
    RemindUpdateLater,
    /// A periodic automatic check ticked while a feed is configured.
    PeriodicUpdateCheck,
    /// Show or hide the spell-check panel.
    ToggleSpellcheck,
    /// The spell-check language changed.
    SpellLanguageChanged(String),
    /// The dictionary folder changed.
    SpellFolderChanged(String),
    /// The spell-checker binary changed.
    SpellBinaryChanged(String),
    /// Pick the dictionary folder with the native dialog.
    SpellChooseFolder,
    /// Pick the spell-checker binary with the native dialog.
    SpellChooseBinary,
    /// Scan the open document with the configured backend.
    RunSpellcheck,
    /// The background spell scan finished.
    SpellcheckFinished(u64, Result<spell::SpellScan, spell::SpellFailure>),
    /// Replace one finding with a suggestion, by finding index.
    SpellApplySuggestion(usize, String),
    /// Replace every occurrence of one finding's word.
    SpellChangeAll(usize, String),
    /// Remove one finding from the list without editing.
    SpellIgnore(usize),
    /// Remove every finding of one word and ignore it for this session.
    SpellIgnoreAll(usize),
    /// Add one finding's word to the user dictionary.
    SpellAddWord(usize),
    /// Add one finding's word to the names list.
    SpellAddName(usize),
    /// Undo the last spell action.
    SpellUndo,
    /// Toggle whether use-always pairs are remembered on disk.
    SpellRememberToggled,
    /// Remove one use-always pair by its misspelled word.
    SpellRemoveUseAlways(String),
    /// The new use-always "from" text changed.
    SpellUseAlwaysFromChanged(String),
    /// The new use-always "to" text changed.
    SpellUseAlwaysToChanged(String),
    /// Add the typed use-always pair.
    SpellAddUseAlways,
}

/// Turn a blocking task's `JoinError` into the user-visible error string.
///
/// A panic inside the closure keeps its payload; a cancelled task keeps the
/// existing generic message so cancellation semantics are unchanged.
pub(crate) fn blocking_task_error(operation: &str, error: tokio::task::JoinError) -> String {
    match error.try_into_panic() {
        Ok(payload) => {
            let text = if let Some(message) = payload.downcast_ref::<&str>() {
                message.to_string()
            } else if let Some(message) = payload.downcast_ref::<String>() {
                message.clone()
            } else {
                "a panic with an unprintable payload".to_string()
            };
            format!("{operation}: {text}")
        }
        Err(cancelled) => format!("{operation}: {cancelled}"),
    }
}

impl DesktopApp {
    pub fn new() -> Self {
        let recent_path = recent_path();
        let recent = recent_path
            .as_deref()
            .map(RecentFiles::load)
            .unwrap_or_default();
        let preferences_path = preferences::preferences_path();
        let preferences = preferences_path
            .as_deref()
            .map(Preferences::load)
            .unwrap_or_default();
        let autosave = Autosave::new(std::time::Duration::from_secs(preferences.autosave_secs));
        let shortcut_edits = preferences.shortcuts.clone();
        let preferences_autosave = preferences.autosave_secs.to_string();
        let dark = preferences.dark;
        let ai_provider = preferences.ai_provider;
        let ai_endpoint = preferences.ai_endpoint.clone();
        let ai_model = preferences.ai_model.clone();
        let ai_llama_binary = preferences.ai_llama_binary.clone();
        let ai_llama_model = preferences.ai_llama_model.clone();
        let ai_credential_env = preferences.ai_credential_env.clone();
        let ai_source = preferences.ai_source.clone();
        let ai_target = preferences.ai_target.clone();
        let ai_cloud_consent = preferences.ai_cloud_consent;
        let ai_disclosure_acknowledged =
            preferences.disclosure_acknowledged_for(&preferences.ai_endpoint);
        let offline_mode = preferences.offline_mode;
        let credential_source = preferences.credential_source;
        let validation_strategy = preferences.validation.strategy();
        let validation_cps = preferences.validation.max_characters_per_second.to_string();
        let validation_line_length = preferences.validation.max_line_length.to_string();
        let validation_lines = preferences.validation.max_lines.to_string();
        let validation_min_duration = preferences.validation.min_duration_ms.to_string();
        let validation_max_duration = preferences.validation.max_duration_ms.to_string();
        let validation_gap = preferences.validation.min_gap_ms.to_string();
        let batch_output_dir = preferences.batch_output_dir.clone();
        let batch_target = preferences.batch_target.clone();
        let batch_overwrite = preferences.batch_overwrite;
        let update_url = preferences.update_manifest_url.clone();
        let update_channel = updater::Channel::parse(&preferences.update_channel)
            .unwrap_or(updater::Channel::Stable);
        let update_trust_anchor = preferences.update_trust_anchor.clone();
        let spell_language = preferences.spell_language.clone();
        let spell_folder = preferences.spell_dictionary_folder.clone();
        let spell_binary = preferences.spell_binary.clone();
        let spell_remember_use_always = preferences.spell_remember_use_always;
        let recovery = RecoveryStore::default_store();
        let recoveries = recovery
            .as_ref()
            .map(RecoveryStore::list)
            .unwrap_or_default();
        // Initialize localization from preferences
        let mut localization = Localization::new();
        let lang = Language::parse(&preferences.language).unwrap_or(Language::En);
        localization.set_language(lang);
        let status = localized_ready_status(&localization);
        Self {
            localization,
            document: Document::new(),
            selected: None,
            editing: String::new(),
            dark,
            status,
            offset_y: 0.0,
            viewport_h: 0.0,
            search: String::new(),
            replacement: String::new(),
            timing_start: String::new(),
            timing_end: String::new(),
            recent,
            recent_path,
            recovery,
            recoveries,
            autosave,
            autosave_status: String::new(),
            show_issues: false,
            media: None,
            media_error: String::new(),
            media_busy: false,
            media_position_ms: 0.0,
            media_preview: None,
            media_preview_error: String::new(),
            show_media: true,
            playback: None,
            playback_state: audio_engine::PlaybackState::Stopped,
            playback_error: String::new(),
            media_scrubbing: false,
            media_generation: 0,
            media_cancel: None,
            tracks_cancel: None,
            keyframes_cancel: None,
            preview_generation: 0,
            preview_cancel: None,
            media_tracks: Vec::new(),
            media_keyframes: Vec::new(),
            media_sweep: Vec::new(),
            sweep_generation: 0,
            media_tracks_error: String::new(),
            media_extract_status: String::new(),
            sync_busy: false,
            sync_error: String::new(),
            sync_result: None,
            sync_generation: 0,
            sync_cancel: None,
            sync_timing: Vec::new(),
            drift_busy: false,
            drift_error: String::new(),
            drift_result: None,
            drift_generation: 0,
            drift_cancel: None,
            drift_timing: Vec::new(),
            ocr_image: None,
            ocr: None,
            ocr_language: "eng".to_string(),
            ocr_start: "0".to_string(),
            ocr_cue_ms: format!("{:.0}", ocr::DEFAULT_CUE_DURATION_MS),
            ocr_busy: false,
            ocr_error: String::new(),
            show_ocr: false,
            ocr_generation: 0,
            ocr_cancel: None,
            ocr_video_busy: false,
            ocr_video_error: String::new(),
            ocr_video_summary: String::new(),
            ocr_video_generation: 0,
            ocr_video_cancel: None,
            ocr_video_sources: Vec::new(),
            burn_busy: false,
            burn_error: String::new(),
            burn_output: None,
            burn_generation: 0,
            burn_cancel: None,
            show_speech: false,
            asr_audio: None,
            asr_model: String::new(),
            asr_language: "en".to_string(),
            asr_gap_ms: format!("{:.0}", speech::DEFAULT_GAP_MS),
            asr_busy: false,
            asr_error: String::new(),
            asr: None,
            asr_generation: 0,
            asr_cancel: None,
            align_busy: false,
            align_error: String::new(),
            alignment: None,
            align_generation: 0,
            align_cancel: None,
            tts_text: String::new(),
            tts_output: String::new(),
            tts_busy: false,
            tts_error: String::new(),
            tts_written: None,
            tts_generation: 0,
            tts_cancel: None,
            preferences,
            preferences_path,
            preferences_autosave,
            shortcut_edits,
            validation_strategy,
            validation_cps,
            validation_line_length,
            validation_lines,
            validation_min_duration,
            validation_max_duration,
            validation_gap,
            preferences_error: String::new(),
            show_preferences: false,
            show_batch: false,
            batch_inputs: Vec::new(),
            batch_output_dir,
            batch_target,
            batch_overwrite,
            batch_busy: false,
            batch_error: String::new(),
            batch_report: None,
            batch_generation: 0,
            show_ai: false,
            ai_provider,
            ai_endpoint,
            ai_model,
            ai_llama_binary,
            ai_llama_model,
            ai_credential_env,
            ai_source,
            ai_target,
            ai_cloud_consent,
            ai_disclosure_acknowledged,
            offline_mode,
            credential_source,
            ai_token: String::new(),
            ai_credential_status: String::new(),
            ai_busy: false,
            ai_error: String::new(),
            ai_selection: None,
            ai_sources: Vec::new(),
            ai_generation: 0,
            ai_cancel: None,
            ai_local_cancel: None,
            ai_applied: 0,
            show_workspace: false,
            workspace_source: workspace::Source::Document,
            workspace_translate: false,
            workspace_tts: false,
            workspace_run: None,
            workspace_error: String::new(),
            focused_target: None,
            open_menu: None,
            show_palette: false,
            palette_query: String::new(),
            palette_selection: 0,
            show_update_center: false,
            update_url,
            update_channel,
            update_trust_anchor,
            update_machine: updater::state::UpdateStateMachine::new(),
            update_cancel: None,
            update_pause: None,
            update_paused_bytes: 0,
            update_part_path: None,
            update_package_handoff: None,
            update_diagnostics: None,
            update_error: String::new(),
            update_status: String::new(),
            update_available: None,
            update_backup: None,
            update_downloaded: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            update_phase: std::sync::Arc::new(std::sync::atomic::AtomicU8::new(
                UPDATE_PHASE_DOWNLOAD,
            )),
            update_pending_version: String::new(),
            update_pending_total: 0,
            update_history: Vec::new(),
            update_health: None,
            show_spellcheck: false,
            spell_language,
            spell_folder,
            spell_binary,
            spell_busy: false,
            spell_error: String::new(),
            spell_status: String::new(),
            spell_issues: Vec::new(),
            spell_generation: 0,
            spell_ignored: Vec::new(),
            spell_use_always: Vec::new(),
            spell_session_pairs: Vec::new(),
            spell_remember_use_always,
            spell_undo: Vec::new(),
            spell_use_always_from: String::new(),
            spell_use_always_to: String::new(),
        }
    }

    /// The boot function: the state the application starts in.
    ///
    /// `SUBTITLE_RUST_OPEN_FILE` names a file to open at launch, which is what
    /// a smoke test and a file-association launch both need. With no file to
    /// open, an autosaved draft is announced rather than restored without the
    /// user asking.
    pub fn boot(open_file: Option<std::path::PathBuf>) -> Self {
        let mut app = match open_file {
            Some(path) => Self::with_open(&path),
            None => Self::new(),
        };
        if app.document.path().is_none() && !app.recoveries.is_empty() {
            app.status = app.tf(
                "status.draft_available",
                &[("count", &app.recoveries.len().to_string())],
            );
        }
        app
    }

    /// The subtitle file the `SUBTITLE_RUST_OPEN_FILE` variable names, opened at
    /// start-up. A shell that cannot be handed a file at launch cannot be
    /// scripted or tested.
    pub fn with_open(path: &std::path::Path) -> Self {
        let mut app = Self::new();
        match Document::load(path) {
            Ok(document) => {
                app.document = document;
                app.remember_recent(path);
                app.discard_recovery_for(Some(path));
                app.status = app.tf(
                    "status.opened_path",
                    &[("path", &path.display().to_string())],
                );
            }
            Err(error) => {
                app.status = app.tf(
                    "status.could_not_open",
                    &[
                        ("path", &path.display().to_string()),
                        ("error", &error.to_string()),
                    ],
                );
            }
        }
        app
    }

    /// The writing direction of the current UI language.
    ///
    /// Iced 0.14 has no container direction and no widget focus API, so the
    /// shell asks the pure RTL helpers what to draw and reverses/aligns the
    /// affected rows itself. English keeps the exact previous layout.
    fn direction(&self) -> TextDirection {
        TextDirection::for_language(self.localization.current_language())
    }

    /// Resolve one catalogue message in the current UI language.
    ///
    /// The catalogue is the single source of truth for user-visible text; a
    /// hardcoded literal here is a string the Arabic interface can never show.
    fn t(&self, id: &'static str) -> String {
        self.localization.t(&MessageId::new(id))
    }

    /// Resolve a catalogue message and fill its `{placeholders}`.
    fn tf(&self, id: &'static str, params: &[(&str, &str)]) -> String {
        self.localization.t_with(&MessageId::new(id), params)
    }

    /// Which side panel or strip is open, in priority order for dismissal.
    fn panel_states(&self) -> PanelStates {
        PanelStates {
            preferences: self.show_preferences,
            batch: self.show_batch,
            workspace: self.show_workspace,
            update_center: self.show_update_center,
            spellcheck: self.show_spellcheck,
            issues: self.show_issues,
            ai: self.show_ai,
            speech: self.show_speech,
            ocr: self.show_ocr,
            media: self.show_media,
        }
    }

    /// Record the next focus target and move Iced's widget focus to it.
    fn focus_target(&mut self, target: FocusTarget) -> Task<Message> {
        self.focused_target = Some(target);
        iced::widget::operation::focus(target.id())
    }

    /// Move focus into a newly opened panel's first input, if it has one.
    fn focus_panel_entry(&mut self, panel: WhichPanel) -> Task<Message> {
        match a11y::panel_entry_target(panel) {
            Some(target) => self.focus_target(target),
            None => Task::none(),
        }
    }

    /// Move focus out of a panel's owned inputs when it closes.
    ///
    /// Iced 0.14 buttons have no focus state, so focus cannot return to the
    /// toolbar button that opened the panel; it goes to the cue editor
    /// instead. A focused field that is still visible keeps focus.
    fn focus_after_close(&mut self, panel: WhichPanel) -> Task<Message> {
        let base = a11y::focus_ring(WhichPanel::None);
        let mut owned = a11y::focus_ring(panel);
        owned.retain(|target| !base.contains(target));
        let inside = self
            .focused_target
            .is_some_and(|target| owned.contains(&target));
        if inside {
            self.focus_target(FocusTarget::Editor)
        } else {
            Task::none()
        }
    }

    /// Restore application focus after a blocking native file dialog closes.
    ///
    /// `rfd` runs a platform modal picker outside Iced's focus tree. Once it
    /// returns, the field that held focus before the dialog gets Iced focus
    /// again when it is still visible; otherwise focus lands in the cue editor.
    /// `saved` is captured before the picker blocks.
    fn focus_after_dialog(&mut self, saved: Option<FocusTarget>) -> Task<Message> {
        let open = dismissal_target(self.panel_states());
        self.focus_target(a11y::dialog_return_target(saved, open))
    }

    /// Move along the explicit focus ring for Tab (`backwards` false) or
    /// Shift-Tab. The ring follows RTL reading order in Arabic.
    fn move_focus(&mut self, backwards: bool) -> Task<Message> {
        let open = dismissal_target(self.panel_states());
        let ring = a11y::ordered_focus_ring(a11y::focus_ring(open), self.direction().is_rtl());
        match a11y::adjacent_target(&ring, self.focused_target, backwards) {
            Some(target) => self.focus_target(target),
            None => Task::none(),
        }
    }

    /// Resolve the credential lifecycle statuses to the UI language.
    fn localize_credential_status(&self, status: &str) -> String {
        match status {
            translate::CREDENTIAL_STORED => self.t("credential.stored"),
            translate::CREDENTIAL_REMOVED => self.t("credential.removed"),
            translate::CREDENTIAL_MISSING_REFERENCE => self.t("credential.missing_reference"),
            translate::CREDENTIAL_MISSING_TOKEN => self.t("credential.missing_token"),
            translate::CREDENTIAL_STORE_UNAVAILABLE => self.t("credential.unavailable"),
            other => other.to_string(),
        }
    }

    /// Resolve the validation messages of the AI gate to the UI language.
    fn localize_translate_error(&self, error: &str) -> String {
        match error {
            "enter an OpenAI-compatible endpoint such as http://127.0.0.1:8080/v1" => {
                self.t("ai.needs_endpoint")
            }
            "the endpoint must start with http:// or https:// and contain no spaces" => {
                self.t("ai.endpoint_invalid")
            }
            "enter a target language such as ar or en" => self.t("ai.target_invalid"),
            "the document has no non-empty cue to translate" => self.t("ai.no_non_empty_cues"),
            "the document has no cues to translate" => self.t("ai.no_cues"),
            "a remote endpoint needs the consent checkbox in the AI panel" => {
                self.t("ai.consent_required")
            }
            "acknowledge the provider's data-handling disclosure in the AI panel before cue text leaves this machine" => {
                self.t("ai.disclosure_required")
            }
            "the translation run was cancelled" => self.t("ai.run_cancelled"),
            other => {
                if let Some(message) = other.strip_prefix("the provider cannot be used: ") {
                    self.tf("ai.provider_refused", &[("message", message)])
                } else if let Some(message) =
                    other.strip_prefix("the local translator is unavailable: ")
                {
                    self.tf("ai.local_unavailable", &[("message", message)])
                } else if let Some(message) = other.strip_prefix("local translation failed: ") {
                    self.tf("ai.local_failed", &[("message", message)])
                } else if let Some(rest) = other.strip_prefix("cue ") {
                    if let Some((cue, message)) = rest.split_once(": ") {
                        self.tf("ai.cue_error", &[("cue", cue), ("message", message)])
                    } else if let Some(cue) = rest.strip_suffix(" is longer than 20000 characters")
                    {
                        self.tf("ai.cue_too_long", &[("cue", cue)])
                    } else if let Some((cue, bytes)) = rest
                        .strip_suffix(" bytes; the local translation limit is 4096 bytes")
                        .and_then(|head| head.split_once(" is "))
                    {
                        self.tf("ai.local_cue_too_long", &[("cue", cue), ("bytes", bytes)])
                    } else {
                        other.to_string()
                    }
                } else if let Some(count) = other
                    .strip_prefix("this run would translate ")
                    .and_then(|rest| rest.strip_suffix(" cues; select a cue or use at most 200"))
                {
                    self.tf("ai.too_many_cues", &[("count", count)])
                } else {
                    other.to_string()
                }
            }
        }
    }

    /// Resolve the export errors to the UI language, keeping tool output intact.
    fn localize_burn_error(&self, error: &str) -> String {
        match error {
            "the document has no cues to burn" => self.t("burn.needs_cues"),
            "choose an output file other than the source video" => self.t("burn.same_output"),
            "the document produced no subtitle text" => self.t("burn.no_text"),
            "could not create an export directory after 16 attempts" => {
                self.t("burn.export_dir_exhausted")
            }
            other => {
                if let Some(detail) = other.strip_prefix("the cues could not be written as SRT: ") {
                    self.tf("burn.srt_write_error", &[("error", detail)])
                } else if let Some(detail) = other.strip_prefix("the temporary SRT: ") {
                    self.tf("burn.temp_srt_error", &[("error", detail)])
                } else if let Some(detail) =
                    other.strip_prefix("could not create an export directory: ")
                {
                    self.tf("burn.export_dir_error", &[("error", detail)])
                } else {
                    other.to_string()
                }
            }
        }
    }

    /// Resolve the refusal reasons of a drift correction to the UI language.
    fn localize_drift_reason(&self, reason: &str) -> String {
        match reason {
            "the correction would move a cue outside the supported time range" => {
                self.t("drift.shift_out_of_range")
            }
            "there are no rows to shift" => self.t("drift.no_rows"),
            "the correction is not finite" => self.t("drift.not_finite"),
            "the correction would end a cue before it starts" => self.t("drift.end_before_start"),
            other => other.to_string(),
        }
    }

    /// Resolve the OCR validation and tool failures to the UI language.
    fn localize_ocr_error(&self, error: &str) -> String {
        match error {
            "enter a Tesseract language code such as eng or ara" => self.t("ocr.needs_language"),
            "the document has no cues to sample" => self.t("ocr.video.needs_cues"),
            other => other.to_string(),
        }
    }

    /// Resolve the media loader's known failures to the UI language.
    fn localize_media_error(&self, error: &str) -> String {
        if let Some(rest) = error.strip_prefix("nothing in ")
            && let Some((path, notes)) = rest.split_once(" could be read:\n")
        {
            return self.tf("media.nothing_read", &[("path", path), ("notes", notes)]);
        }
        error.to_string()
    }

    /// One translated technical summary for the media panel and status bar.
    fn media_summary(&self, asset: &MediaAsset) -> String {
        let parts: Vec<String> = asset
            .summary()
            .split(MEDIA_SUMMARY_SEPARATOR)
            .map(|part| match part {
                "audio only" => self.t("media.audio_only_short"),
                "waveform truncated" => self.t("media.waveform_truncated"),
                other => other.to_string(),
            })
            .collect();
        parts.join(MEDIA_SUMMARY_SEPARATOR)
    }

    /// Translate the media notes the panel knows how to name.
    fn media_note(&self, note: &str) -> String {
        match note {
            "no audio samples were decoded" => self.t("media.no_samples"),
            other => other.to_string(),
        }
    }

    /// The OCR asset summary in the current language.
    fn ocr_summary(&self, asset: &OcrAsset) -> String {
        let localized = self.tf(
            "ocr.image_summary",
            &[
                ("width", &asset.result.image_width.to_string()),
                ("height", &asset.result.image_height.to_string()),
                ("lines", &asset.line_count().to_string()),
                ("language", &asset.language),
            ],
        );
        // The English template is the technical summary's own wording; a drift
        // between the two is a catalogue typo, not a translation choice.
        if self.localization.current_language() == Language::En {
            debug_assert_eq!(localized, asset.summary());
        }
        localized
    }

    /// The panel label of one validation field.
    fn localize_preferences_label(&self, label: &str) -> String {
        match label {
            "characters per second" => self.t("prefs.label_cps"),
            "characters per line" => self.t("prefs.label_line_length"),
            "lines per cue" => self.t("prefs.label_lines"),
            "minimum duration" => self.t("prefs.label_min_duration"),
            "maximum duration" => self.t("prefs.label_max_duration"),
            "minimum gap" => self.t("prefs.label_gap"),
            other => other.to_string(),
        }
    }

    /// The panel label of one configurable shortcut action.
    fn localize_action_label(&self, label: &str) -> String {
        match label {
            "New document" => self.t("shortcut.new"),
            "Open" => self.t("shortcut.open"),
            "Save" => self.t("shortcut.save"),
            "Save as" => self.t("shortcut.save_as"),
            "Undo" => self.t("shortcut.undo"),
            "Redo" => self.t("shortcut.redo"),
            "Find next" => self.t("shortcut.find"),
            "Batch converter" => self.t("shortcut.batch"),
            "Preferences" => self.t("shortcut.preferences"),
            "Close panel" => self.t("shortcut.close_panel"),
            other => other.to_string(),
        }
    }

    /// Resolve the preference validation messages to the UI language.
    fn localize_preferences_error(&self, error: &str) -> String {
        match error {
            "enter a shortcut such as Cmd+Shift+S" => self.t("prefs.shortcut_format"),
            "the shortcut has no key" => self.t("prefs.shortcut_no_key"),
            "the command modifier is repeated" => self.t("prefs.shortcut_duplicate_mod"),
            "Shift is repeated" => self.t("prefs.shortcut_duplicate_shift"),
            "Alt is repeated" => self.t("prefs.shortcut_duplicate_alt"),
            "include Cmd or Alt so a plain letter never triggers an action" => {
                self.t("prefs.shortcut_needs_mod")
            }
            "the autosave interval must be between 10 and 3600 seconds" => {
                self.t("prefs.autosave_range")
            }
            "the maximum duration must not be shorter than the minimum" => {
                self.t("prefs.max_duration_min")
            }
            other => {
                if let Some(label) = other.strip_prefix("enter the ") {
                    let label = self.localize_preferences_label(label);
                    self.tf("prefs.field_empty", &[("label", &label)])
                } else if let Some(label) = other.strip_suffix(" must be a whole number") {
                    let label = self.localize_preferences_label(label);
                    self.tf("prefs.field_whole_number", &[("label", &label)])
                } else if let Some(detail) = other.strip_prefix("the ") {
                    if let Some((label, range)) = detail.split_once(" must be between ")
                        && let Some((minimum, maximum)) = range.split_once(" and ")
                    {
                        let label = self.localize_preferences_label(label);
                        return self.tf(
                            "prefs.field_range",
                            &[
                                ("label", &label),
                                ("minimum", minimum),
                                ("maximum", maximum),
                            ],
                        );
                    }
                    other.to_string()
                } else {
                    self.localize_shortcut_or_action_error(other)
                }
            }
        }
    }

    /// Resolve shortcut binding errors that carry an action label.
    fn localize_shortcut_or_action_error(&self, error: &str) -> String {
        if let Some(rest) = error
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix("\" must be one letter or digit, not a key name"))
        {
            return self.tf("prefs.shortcut_one_key", &[("token", rest)]);
        }
        if let Some(rest) = error
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix("\" is not a modifier"))
        {
            return self.tf("prefs.shortcut_invalid_mod", &[("token", rest)]);
        }
        for (_, label) in preferences::ACTIONS {
            let missing = format!("{label} has no shortcut");
            if error == missing {
                let label = self.localize_action_label(label);
                return self.tf("prefs.shortcut_missing_action", &[("label", &label)]);
            }
        }
        for (_, first) in preferences::ACTIONS {
            for (_, second) in preferences::ACTIONS {
                let prefix = format!("{first} and {second} both use ");
                if let Some(shortcut) = error.strip_prefix(&prefix) {
                    let first = self.localize_action_label(first);
                    let second = self.localize_action_label(second);
                    return self.tf(
                        "prefs.duplicate_shortcut",
                        &[
                            ("label1", &first),
                            ("label2", &second),
                            ("shortcut", shortcut),
                        ],
                    );
                }
            }
        }
        error.to_string()
    }

    /// The localized label of one character-counting strategy.
    fn validation_strategy_label(&self, strategy: CharacterCountStrategy) -> String {
        use CharacterCountStrategy::*;
        let id = match strategy {
            All => "validation.strategy.all",
            NoSpaceCpsOnly => "validation.strategy.no_space_cps_only",
            NoSpace => "validation.strategy.no_space_plain",
            Cjk => "validation.strategy.cjk_weighted",
            CjkNoSpace => "validation.strategy.cjk_weighted_no_space",
            IncludeCompositionCharacters => "validation.strategy.include_composition",
            IncludeCompositionCharactersNoSpace => {
                "validation.strategy.include_composition_no_space"
            }
            NoSpaceOrPunctuation => "validation.strategy.no_space_or_punctuation",
            NoSpaceOrPunctuationCpsOnly => "validation.strategy.no_space_or_punctuation_cps_only",
            IgnoreArabicDiacritics => "validation.strategy.ignore_arabic_diacritics",
            IgnoreArabicDiacriticsNoSpace => {
                "validation.strategy.ignore_arabic_diacritics_no_space"
            }
        };
        self.t(id)
    }

    pub fn title(&self) -> String {
        let name = self
            .document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.t("app.untitled"));
        let dirty = if self.document.is_dirty() {
            self.t("app.dirty_marker")
        } else {
            String::new()
        };
        self.tf("app.title", &[("name", &name), ("dirty", &dirty)])
    }

    pub fn theme(&self) -> Theme {
        theme::build_theme(self.dark)
    }

    /// The update half of the Elm loop.
    ///
    /// Commands that run a tool (media analysis, still-frame extraction) return
    /// an iced [`Task`], so ffmpeg never blocks the render loop. A command with
    /// no background work returns [`Task::none`].
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open => self.open(),
            Message::Save => {
                self.save();
                Task::none()
            }
            Message::SaveAs => self.save_as(),
            Message::New => {
                self.new_document();
                Task::none()
            }
            Message::Select(index) => {
                self.select(index);
                self.seek_to_selected_cue()
            }
            Message::Edit(text) => {
                self.edit(text);
                Task::none()
            }
            Message::Insert => {
                self.insert();
                Task::none()
            }
            Message::Delete => {
                self.delete();
                Task::none()
            }
            Message::Split => {
                self.split();
                Task::none()
            }
            Message::Merge => {
                self.merge();
                Task::none()
            }
            Message::SortByStartTime => {
                self.sort_by_start_time();
                Task::none()
            }
            Message::Undo => {
                self.undo();
                Task::none()
            }
            Message::Redo => {
                self.redo();
                Task::none()
            }
            Message::ToggleTheme => {
                self.dark = !self.dark;
                self.preferences.dark = self.dark;
                self.persist_preferences();
                Task::none()
            }
            Message::Scrolled(viewport) => {
                self.scrolled(viewport);
                Task::none()
            }
            Message::SearchChanged(value) => {
                self.search = value;
                Task::none()
            }
            Message::ReplacementChanged(value) => {
                self.replacement = value;
                Task::none()
            }
            Message::FindNext => {
                self.find_next();
                Task::none()
            }
            Message::ReplaceCurrent => {
                self.replace_current();
                Task::none()
            }
            Message::ReplaceAll => {
                self.replace_all();
                Task::none()
            }
            Message::TimingStartChanged(value) => {
                self.timing_start = value;
                Task::none()
            }
            Message::TimingEndChanged(value) => {
                self.timing_end = value;
                Task::none()
            }
            Message::ApplyTiming => {
                self.apply_timing();
                Task::none()
            }
            Message::ShiftTiming(delta) => {
                self.shift_timing(delta);
                Task::none()
            }
            Message::ShiftAllTiming(delta) => {
                self.shift_all_timing(delta);
                Task::none()
            }
            Message::OpenRecent(path) => {
                self.open_recent(path);
                Task::none()
            }
            Message::ClearRecent => {
                self.clear_recent();
                Task::none()
            }
            Message::RestoreDraft => {
                self.restore_draft();
                Task::none()
            }
            Message::DiscardDrafts => {
                self.discard_drafts();
                Task::none()
            }
            Message::AutosaveTick => {
                self.autosave_tick();
                Task::none()
            }
            Message::ToggleIssues => {
                self.show_issues = !self.show_issues;
                Task::none()
            }
            Message::FixIssues => {
                self.fix_issues();
                Task::none()
            }
            Message::OpenMedia => self.open_media(),
            Message::MediaLoaded(generation, result) => self.media_loaded(generation, result),
            Message::MediaSeek(value) => {
                if value.is_finite() {
                    self.media_position_ms = value.max(0.0);
                    // A drag previews the time under the thumb; the transport
                    // seeks once, on release, instead of restarting ffmpeg at
                    // every intermediate position.
                    self.media_scrubbing = true;
                }
                Task::none()
            }
            Message::TogglePlayback => {
                self.toggle_playback();
                Task::none()
            }
            Message::StopPlayback => {
                self.stop_playback();
                Task::none()
            }
            Message::PlaybackTick => {
                self.playback_tick();
                Task::none()
            }
            Message::PreviewAtPosition => {
                self.media_scrubbing = false;
                if self.playback.is_some() {
                    self.seek_playback(self.media_position_ms);
                    Task::none()
                } else {
                    self.preview_at(self.media_position_ms)
                }
            }
            Message::PreviewAtCue => self.seek_to_selected_cue(),
            Message::PreviewLoaded(generation, result) => {
                self.preview_loaded(generation, result);
                Task::none()
            }
            Message::MediaTracksLoaded(generation, result) => {
                // A listing that arrives for a file no longer open is dropped:
                // the panel shows the tracks of the media it holds, not of
                // whatever was being listed a moment ago.
                if generation != self.media_generation {
                    return Task::none();
                }
                match result {
                    Ok(tracks) => {
                        self.media_tracks = tracks;
                        self.media_tracks_error.clear();
                    }
                    Err(error) => {
                        // A file whose ffprobe listing failed still plays and
                        // still previews; the panel says what it could not
                        // learn instead of offering an empty list.
                        self.media_tracks.clear();
                        self.media_tracks_error = error;
                    }
                }
                Task::none()
            }
            Message::MediaKeyframesLoaded(generation, result) => {
                if generation != self.media_generation {
                    return Task::none();
                }
                // The sweep's proposals describe the keyframe list being
                // replaced, so they go with it.
                self.media_sweep.clear();
                match result {
                    Ok(times) => self.media_keyframes = times,
                    Err(_) => self.media_keyframes.clear(),
                }
                Task::none()
            }
            Message::SweepKeyframes => {
                self.sweep_keyframes();
                Task::none()
            }
            Message::AcceptSweep => {
                self.accept_sweep();
                Task::none()
            }
            Message::DismissSweep => {
                self.dismiss_sweep();
                Task::none()
            }
            Message::ExtractSubtitleTrack(stream_index) => {
                self.extract_subtitle_track(stream_index)
            }
            Message::SubtitleTrackExtracted(result) => {
                match result {
                    Ok(path) => {
                        self.media_extract_status = self.tf(
                            "media.extract_status",
                            &[("path", &path.display().to_string())],
                        );
                        self.status = self.media_extract_status.clone();
                    }
                    Err(error) => {
                        self.media_extract_status = error.clone();
                        self.status = self.tf("media.extraction_failed", &[("error", &error)]);
                    }
                }
                Task::none()
            }
            Message::ToggleMedia => {
                self.show_media = !self.show_media;
                if self.show_media {
                    self.show_ocr = false;
                    self.show_speech = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    Task::none()
                } else {
                    if let Some(player) = self.playback.as_ref() {
                        // A hidden panel has no visible transport: stop the sound
                        // rather than leaving it playing out of sight.
                        player.pause();
                        self.playback_state = player.state();
                    }
                    self.focus_after_close(WhichPanel::Media)
                }
            }
            Message::ToggleOcr => {
                self.show_ocr = !self.show_ocr;
                if self.show_ocr {
                    self.show_media = false;
                    self.show_speech = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.focus_panel_entry(WhichPanel::Ocr)
                } else {
                    self.focus_after_close(WhichPanel::Ocr)
                }
            }
            Message::TogglePreferences => {
                self.show_preferences = !self.show_preferences;
                if self.show_preferences {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_speech = false;
                    self.show_ai = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.shortcut_edits = self.preferences.shortcuts.clone();
                    self.preferences_autosave = self.preferences.autosave_secs.to_string();
                    self.reload_validation_fields();
                    self.preferences_error.clear();
                    self.focus_panel_entry(WhichPanel::Preferences)
                } else {
                    self.focus_after_close(WhichPanel::Preferences)
                }
            }
            Message::ToggleAi => {
                self.show_ai = !self.show_ai;
                if self.show_ai {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_speech = false;
                    self.show_preferences = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.focus_panel_entry(WhichPanel::Ai)
                } else {
                    self.focus_after_close(WhichPanel::Ai)
                }
            }
            Message::AiProviderPicked(provider) => {
                self.ai_provider = provider;
                Task::none()
            }
            Message::AiLlamaBinaryChanged(value) => {
                self.ai_llama_binary = value;
                Task::none()
            }
            Message::AiLlamaModelChanged(value) => {
                self.ai_llama_model = value;
                Task::none()
            }
            Message::AiEndpointChanged(value) => {
                self.ai_endpoint = value;
                // The stored acknowledgement names one provider: a different
                // endpoint is a different recipient, so the panel drops it
                // rather than carrying a decision forward to a provider it
                // was never made about.
                self.ai_disclosure_acknowledged = self
                    .preferences
                    .disclosure_acknowledged_for(&self.ai_endpoint);
                Task::none()
            }
            Message::AiModelChanged(value) => {
                self.ai_model = value;
                Task::none()
            }
            Message::AiCredentialChanged(value) => {
                self.ai_credential_env = value;
                Task::none()
            }
            Message::AiSourceChanged(value) => {
                self.ai_source = value;
                Task::none()
            }
            Message::AiTargetChanged(value) => {
                self.ai_target = value;
                Task::none()
            }
            Message::AiConsentToggled => {
                self.ai_cloud_consent = !self.ai_cloud_consent;
                Task::none()
            }
            Message::AiDisclosureToggled => {
                self.ai_disclosure_acknowledged = !self.ai_disclosure_acknowledged;
                // The acknowledgement is a record of a decision, not a session
                // flag: it is written when it is made and removed when it is
                // withdrawn, and the write names the endpoint it was made
                // about, so a later run against another provider cannot
                // inherit it.
                self.persist_disclosure();
                Task::none()
            }
            Message::OfflineToggled => {
                self.offline_mode = !self.offline_mode;
                Task::none()
            }
            Message::CredentialSourcePicked(kind) => {
                self.credential_source = kind;
                self.ai_credential_status.clear();
                Task::none()
            }
            Message::AiTokenChanged(token) => {
                self.ai_token = token;
                Task::none()
            }
            Message::StoreAiToken => self.store_token(),
            Message::RemoveAiToken => self.remove_token(),
            Message::TokenOperationFinished(status) => {
                // The typed token leaves the field the moment the store has
                // answered, whether it stored the token or refused to.
                self.ai_token.clear();
                let status = self.localize_credential_status(&status);
                self.ai_credential_status = status.clone();
                self.status = status;
                Task::none()
            }
            Message::TranslateDocument => self.start_translation(None),
            Message::TranslateSelected => match self.selected {
                Some(index) => self.start_translation(Some(index)),
                None => {
                    self.ai_error = self.t("ai.needs_selection");
                    self.status = self.ai_error.clone();
                    Task::none()
                }
            },
            Message::AiFinished(generation, result) => self.ai_finished(generation, result),
            Message::CancelTranslation => {
                if self.ai_busy {
                    self.cancel_ai_run();
                    self.status = self.t("ai.cancelled");
                    if self.workspace_active_stage() == Some(workspace::Stage::Translate) {
                        self.workspace_run = None;
                        self.workspace_error.clear();
                        self.status = self.t("workspace.cancelled");
                    }
                }
                Task::none()
            }
            Message::SaveAiSettings => {
                self.save_ai_settings();
                Task::none()
            }
            Message::PreferenceAutosaveChanged(value) => {
                self.preferences_autosave = value;
                Task::none()
            }
            Message::PreferenceShortcutChanged(action, value) => {
                self.shortcut_edits.insert(action, value);
                Task::none()
            }
            Message::ValidationCpsChanged(value) => {
                self.validation_cps = value;
                Task::none()
            }
            Message::ValidationLineLengthChanged(value) => {
                self.validation_line_length = value;
                Task::none()
            }
            Message::ValidationLinesChanged(value) => {
                self.validation_lines = value;
                Task::none()
            }
            Message::ValidationMinDurationChanged(value) => {
                self.validation_min_duration = value;
                Task::none()
            }
            Message::ValidationMaxDurationChanged(value) => {
                self.validation_max_duration = value;
                Task::none()
            }
            Message::ValidationGapChanged(value) => {
                self.validation_gap = value;
                Task::none()
            }
            Message::CycleValidationStrategy => {
                self.validation_strategy = self.validation_strategy.next();
                Task::none()
            }
            Message::SavePreferences => {
                self.save_preferences();
                Task::none()
            }
            Message::ResetPreferences => {
                self.reset_preferences();
                Task::none()
            }
            Message::PreferenceLanguageChanged(lang) => {
                self.localization.set_language(lang);
                self.preferences.language = lang.code().to_string();
                // The status line is the one string the shell resolves through
                // the catalogue, so it is the one that must change immediately:
                // otherwise the picker looks inert until the next status write.
                self.status = localized_ready_status(&self.localization);
                self.persist_preferences();
                Task::none()
            }
            Message::ToggleBatch => {
                self.show_batch = !self.show_batch;
                if self.show_batch {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_speech = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.batch_error.clear();
                    self.focus_panel_entry(WhichPanel::Batch)
                } else {
                    self.focus_after_close(WhichPanel::Batch)
                }
            }
            Message::ToggleWorkspace => {
                self.show_workspace = !self.show_workspace;
                if self.show_workspace {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_speech = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                    self.show_batch = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.workspace_error.clear();
                    Task::none()
                } else {
                    self.focus_after_close(WhichPanel::Workspace)
                }
            }
            Message::WorkspaceSource(source) => {
                self.workspace_source = source;
                self.workspace_error.clear();
                Task::none()
            }
            Message::WorkspaceTranslateToggled => {
                self.workspace_translate = !self.workspace_translate;
                self.workspace_error.clear();
                Task::none()
            }
            Message::WorkspaceTtsToggled => {
                self.workspace_tts = !self.workspace_tts;
                self.workspace_error.clear();
                Task::none()
            }
            Message::RunWorkspace => self.run_workspace(),
            Message::CancelWorkspace => {
                self.cancel_workspace();
                Task::none()
            }
            Message::FocusNext => self.move_focus(false),
            Message::FocusPrevious => self.move_focus(true),
            Message::SkipToEditor => self.focus_target(FocusTarget::Editor),
            Message::DismissPanel => {
                let target = dismissal_target(self.panel_states());
                match target {
                    WhichPanel::Preferences => self.show_preferences = false,
                    WhichPanel::Batch => self.show_batch = false,
                    WhichPanel::Workspace => self.show_workspace = false,
                    WhichPanel::UpdateCenter => self.show_update_center = false,
                    WhichPanel::Spellcheck => self.show_spellcheck = false,
                    WhichPanel::Issues => self.show_issues = false,
                    WhichPanel::Ai => self.show_ai = false,
                    WhichPanel::Speech => self.show_speech = false,
                    WhichPanel::Ocr => self.show_ocr = false,
                    WhichPanel::Media => self.show_media = false,
                    WhichPanel::None => {}
                }
                self.focus_after_close(target)
            }
            Message::BatchAddFiles => self.batch_add_files(),
            Message::BatchRemoveInput(index) => {
                if index < self.batch_inputs.len() {
                    self.batch_inputs.remove(index);
                }
                Task::none()
            }
            Message::BatchClearInputs => {
                self.batch_inputs.clear();
                Task::none()
            }
            Message::BatchOutputDirChanged(value) => {
                self.batch_output_dir = value;
                Task::none()
            }
            Message::BatchChooseOutputDir => self.batch_choose_output_dir(),
            Message::BatchTargetChanged(value) => {
                self.batch_target = value;
                Task::none()
            }
            Message::BatchOverwriteToggled => {
                self.batch_overwrite = !self.batch_overwrite;
                Task::none()
            }
            Message::BatchRun => self.start_batch(),
            Message::BatchFinished(generation, result) => {
                self.batch_finished(generation, result);
                Task::none()
            }
            Message::OpenOcrImage => self.open_ocr_image(),
            Message::OcrLanguageChanged(value) => {
                self.ocr_language = value;
                Task::none()
            }
            Message::OcrStartChanged(value) => {
                self.ocr_start = value;
                Task::none()
            }
            Message::OcrCueDurationChanged(value) => {
                self.ocr_cue_ms = value;
                Task::none()
            }
            Message::RunOcr => self.run_ocr(),
            Message::OcrLoaded(generation, result) => self.ocr_loaded(generation, result),
            Message::OcrInsert => {
                self.insert_ocr_cues();
                Task::none()
            }
            Message::OcrReplaceSelected => {
                self.replace_selected_with_ocr();
                Task::none()
            }
            Message::RunVideoOcr => self.run_video_ocr(),
            Message::VideoOcrLoaded(generation, result) => {
                self.video_ocr_loaded(generation, result)
            }
            Message::FileDropped(path) => self.open_dropped(path),
            Message::BurnSubtitles => self.start_burn(),
            Message::BurnFinished(generation, result) => {
                self.burn_finished(generation, result);
                Task::none()
            }
            Message::ToggleSpeech => {
                self.show_speech = !self.show_speech;
                if self.show_speech {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_update_center = false;
                    self.show_spellcheck = false;
                    self.focus_panel_entry(WhichPanel::Speech)
                } else {
                    self.focus_after_close(WhichPanel::Speech)
                }
            }
            Message::OpenSpeechAudio => self.open_speech_audio(),
            Message::AsrModelChanged(value) => {
                self.asr_model = value;
                Task::none()
            }
            Message::AsrLanguageChanged(value) => {
                self.asr_language = value;
                Task::none()
            }
            Message::AsrGapChanged(value) => {
                self.asr_gap_ms = value;
                Task::none()
            }
            Message::RunAsr => self.run_asr(),
            Message::CancelAsr => {
                self.cancel_asr();
                Task::none()
            }
            Message::AsrFinished(generation, result) => self.asr_finished(generation, result),
            Message::AsrInsertCues => {
                self.insert_asr_cues();
                Task::none()
            }
            Message::AsrReplaceDocument => {
                self.replace_document_with_asr();
                Task::none()
            }
            Message::RunAlign => self.run_align(),
            Message::CancelAlign => {
                self.cancel_align();
                Task::none()
            }
            Message::AlignFinished(generation, result) => self.align_finished(generation, result),
            Message::TtsTextChanged(value) => {
                self.tts_text = value;
                Task::none()
            }
            Message::TtsOutputChanged(value) => {
                self.tts_output = value;
                Task::none()
            }
            Message::ChooseTtsOutput => self.choose_tts_output(),
            Message::TtsFromSelectedCue => {
                self.tts_from_selected_cue();
                Task::none()
            }
            Message::RunTts => self.run_tts(),
            Message::CancelTts => {
                self.cancel_tts();
                Task::none()
            }
            Message::TtsFinished(generation, result) => self.tts_finished(generation, result),
            Message::RunSyncDetection => self.run_sync_detection(),
            Message::CancelSyncDetection => {
                self.cancel_sync_detection();
                Task::none()
            }
            Message::SyncDetectionLoaded(generation, result) => {
                self.sync_detection_loaded(generation, result);
                Task::none()
            }
            Message::ApplySyncOffset => {
                self.apply_sync_offset();
                Task::none()
            }
            Message::RunDriftDetection => self.run_drift_detection(),
            Message::CancelDriftDetection => {
                self.cancel_drift_detection();
                Task::none()
            }
            Message::DriftDetectionLoaded(generation, result) => {
                self.drift_detection_loaded(generation, result);
                Task::none()
            }
            Message::ApplyDriftCorrection => {
                self.apply_drift_correction();
                Task::none()
            }
            Message::MenuToggled(category) => {
                if self.open_menu == Some(category) {
                    self.open_menu = None;
                } else {
                    self.open_menu = Some(category);
                    self.show_palette = false;
                }
                Task::none()
            }
            Message::MenuClosed => {
                self.open_menu = None;
                Task::none()
            }
            Message::RunCommand(id) => self.run_command(id),
            Message::ToggleCommandPalette => {
                self.show_palette = !self.show_palette;
                if self.show_palette {
                    self.open_menu = None;
                    self.palette_query.clear();
                    self.palette_selection = 0;
                    self.focus_target(FocusTarget::PaletteQuery)
                } else {
                    self.close_palette_focus()
                }
            }
            Message::PaletteQueryChanged(value) => {
                self.palette_query = value;
                self.palette_selection = 0;
                Task::none()
            }
            Message::PaletteNavigate(step) => {
                if !self.show_palette {
                    return Task::none();
                }
                let len = self.palette_results().len();
                if len == 0 {
                    self.palette_selection = 0;
                    return Task::none();
                }
                let current = self.palette_selection.min(len - 1) as i32;
                let next = (current + step).rem_euclid(len as i32);
                self.palette_selection = next as usize;
                Task::none()
            }
            Message::PaletteSubmit => {
                if !self.show_palette {
                    return Task::none();
                }
                let index = self.palette_selection;
                self.submit_palette_at(index)
            }
            Message::PaletteRun(index) => {
                if !self.show_palette {
                    return Task::none();
                }
                self.submit_palette_at(index)
            }
            Message::PaletteClose => {
                if self.show_palette {
                    self.show_palette = false;
                    self.close_palette_focus()
                } else {
                    self.open_menu = None;
                    Task::none()
                }
            }
            Message::ToggleUpdateCenter => {
                self.show_update_center = !self.show_update_center;
                if self.show_update_center {
                    self.show_preferences = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_ai = false;
                    self.show_speech = false;
                    self.show_ocr = false;
                    self.show_media = false;
                    self.show_spellcheck = false;
                    self.update_error.clear();
                    self.focus_panel_entry(WhichPanel::UpdateCenter)
                } else {
                    self.focus_after_close(WhichPanel::UpdateCenter)
                }
            }
            Message::UpdateUrlChanged(value) => {
                self.update_url = value;
                self.update_error.clear();
                Task::none()
            }
            Message::UpdateTrustAnchorChanged(value) => {
                self.update_trust_anchor = value;
                self.update_error.clear();
                Task::none()
            }
            Message::UpdateChannelPicked(channel) => {
                if self.update_channel != channel {
                    self.update_channel = channel;
                    self.update_available = None;
                    self.update_status.clear();
                    self.update_error.clear();
                }
                Task::none()
            }
            Message::CheckForUpdate => self.start_update_check(),
            Message::UpdateCheckFinished(generation, result) => {
                self.update_check_finished(generation, result);
                Task::none()
            }
            Message::DownloadUpdate => self.download_update(),
            Message::PauseUpdate => {
                self.pause_update();
                Task::none()
            }
            Message::CancelUpdate => {
                self.cancel_update();
                Task::none()
            }
            Message::UpdateDownloadFinished(generation, result) => {
                self.update_download_finished(generation, result);
                Task::none()
            }
            Message::RollbackUpdate => self.rollback_update(),
            Message::UpdateRollbackFinished(result) => {
                self.update_rollback_finished(result);
                Task::none()
            }
            Message::UpdateProgressTick => {
                self.refresh_update_progress();
                Task::none()
            }
            Message::UpdateHealthTick => {
                self.update_health_tick_at(Instant::now());
                Task::none()
            }
            Message::RemindUpdateLater => {
                if self
                    .update_available
                    .as_ref()
                    .is_some_and(|offer| offer.mandatory)
                {
                    self.update_error.clear();
                    self.update_status = self.t("update.mandatory_required");
                    self.status = self.update_status.clone();
                } else if self.update_available.take().is_some() {
                    self.update_error.clear();
                    self.update_status = self.t("update.reminded");
                    self.status = self.update_status.clone();
                }
                Task::none()
            }
            Message::PeriodicUpdateCheck => {
                if self.offline_mode
                    || self.update_machine.is_busy()
                    || self.update_url.trim().is_empty()
                    || self.update_trust_anchor.trim().is_empty()
                {
                    Task::none()
                } else {
                    self.start_update_check()
                }
            }
            Message::ToggleSpellcheck => {
                self.show_spellcheck = !self.show_spellcheck;
                if self.show_spellcheck {
                    self.show_preferences = false;
                    self.show_batch = false;
                    self.show_workspace = false;
                    self.show_ai = false;
                    self.show_speech = false;
                    self.show_ocr = false;
                    self.show_media = false;
                    self.show_update_center = false;
                    self.spell_error.clear();
                    self.spell_reload_use_always();
                    self.focus_panel_entry(WhichPanel::Spellcheck)
                } else {
                    self.focus_after_close(WhichPanel::Spellcheck)
                }
            }
            Message::SpellLanguageChanged(value) => {
                self.spell_language = value;
                self.spell_error.clear();
                Task::none()
            }
            Message::SpellFolderChanged(value) => {
                self.spell_folder = value;
                self.spell_error.clear();
                Task::none()
            }
            Message::SpellBinaryChanged(value) => {
                self.spell_binary = value;
                self.spell_error.clear();
                Task::none()
            }
            Message::SpellChooseFolder => self.spell_choose_folder(),
            Message::SpellChooseBinary => self.spell_choose_binary(),
            Message::RunSpellcheck => self.run_spellcheck(),
            Message::SpellcheckFinished(generation, result) => {
                self.spellcheck_finished(generation, result);
                Task::none()
            }
            Message::SpellApplySuggestion(index, replacement) => {
                self.spell_apply_suggestion(index, replacement);
                Task::none()
            }
            Message::SpellChangeAll(index, replacement) => {
                self.spell_change_all(index, replacement);
                Task::none()
            }
            Message::SpellIgnore(index) => {
                self.spell_ignore(index);
                Task::none()
            }
            Message::SpellIgnoreAll(index) => {
                self.spell_ignore_all(index);
                Task::none()
            }
            Message::SpellAddWord(index) => {
                self.spell_add_word(index);
                Task::none()
            }
            Message::SpellAddName(index) => {
                self.spell_add_name(index);
                Task::none()
            }
            Message::SpellUndo => {
                self.spell_undo();
                Task::none()
            }
            Message::SpellRememberToggled => {
                self.spell_remember_use_always = !self.spell_remember_use_always;
                self.preferences.spell_remember_use_always = self.spell_remember_use_always;
                self.persist_preferences();
                self.spell_reload_use_always();
                Task::none()
            }
            Message::SpellRemoveUseAlways(from) => {
                self.spell_remove_use_always(from);
                Task::none()
            }
            Message::SpellUseAlwaysFromChanged(value) => {
                self.spell_use_always_from = value;
                Task::none()
            }
            Message::SpellUseAlwaysToChanged(value) => {
                self.spell_use_always_to = value;
                Task::none()
            }
            Message::SpellAddUseAlways => {
                self.spell_add_use_always();
                Task::none()
            }
        }
    }

    /// Commands the palette currently offers: the registry filtered by the
    /// query and by availability (draft commands appear only with a recovery).
    fn palette_results(&self) -> Vec<&'static Command> {
        commands::filter_commands(&self.palette_query, |key| self.t(key))
            .into_iter()
            .filter(|command| self.command_available(command.id))
            .collect()
    }

    /// Whether a command can run in the current state.
    ///
    /// Commands stay in the registry and in the menus; unavailable ones are
    /// shown disabled instead of being silently dropped from the menu. The
    /// palette offers only commands that can run right now.
    fn command_available(&self, id: &str) -> bool {
        match id {
            "file.restore-draft" | "file.discard-draft" => !self.recoveries.is_empty(),
            "edit.undo" => self.document.can_undo(),
            "edit.redo" => self.document.can_redo(),
            "subtitle.apply-timing" => self.selected.is_some(),
            "subtitle.shift-earlier" | "subtitle.shift-later" => {
                self.document.paragraph_count() > 0
            }
            "subtitle.spell-scan" => !self.spell_busy && self.document.paragraph_count() > 0,
            "video.play-pause" => self.media.is_some(),
            "video.stop" => self.playback.is_some(),
            "video.preview-position" => {
                self.playback.is_some()
                    || self
                        .media
                        .as_ref()
                        .is_some_and(|media| media.video.is_some())
            }
            "video.preview-cue" => self.media.is_some(),
            "video.sweep-keyframes" => self.media.is_some() && !self.media_keyframes.is_empty(),
            "video.accept-sweep" | "video.dismiss-sweep" => !self.media_sweep.is_empty(),
            "video.ocr" => {
                !self.ocr_video_busy
                    && self
                        .media
                        .as_ref()
                        .is_some_and(|media| media.video.is_some())
            }
            "audio.run-asr" | "audio.run-align" => {
                !self.asr_busy && !self.align_busy && self.asr_audio.is_some()
            }
            "audio.cancel-asr" => self.asr_busy,
            "audio.cancel-align" => self.align_busy,
            "audio.run-tts" => !self.tts_busy,
            "audio.cancel-tts" => self.tts_busy,
            "audio.detect-sync" => self.media.is_some() && !self.sync_busy && !self.drift_busy,
            "audio.cancel-sync" => self.sync_busy,
            "audio.apply-sync" => self.sync_result_is_current() && !self.sync_busy,
            "audio.detect-drift" => self.media.is_some() && !self.drift_busy && !self.sync_busy,
            "audio.cancel-drift" => self.drift_busy,
            "audio.apply-drift" => self.drift_result_is_current() && !self.drift_busy,
            "ai.translate-document" => !self.ai_busy,
            "ai.translate-selected" => !self.ai_busy && self.selected.is_some(),
            "ai.cancel" => self.ai_busy,
            "window.dismiss-panel" => dismissal_target(self.panel_states()) != WhichPanel::None,
            "help.check-for-updates" => !self.offline_mode && !self.update_machine.is_busy(),
            _ => true,
        }
    }

    /// Run the command at `index` in the current palette results and close the
    /// palette.
    fn submit_palette_at(&mut self, index: usize) -> Task<Message> {
        let results = self.palette_results();
        let Some(command) = results.get(index).copied() else {
            return Task::none();
        };
        self.show_palette = false;
        let focus = self.close_palette_focus();
        let run = self.run_command(command.id);
        Task::batch(vec![focus, run])
    }

    /// Move focus out of the palette's query field when the overlay closes.
    fn close_palette_focus(&mut self) -> Task<Message> {
        if self.focused_target != Some(FocusTarget::PaletteQuery) {
            return Task::none();
        }
        let open = dismissal_target(self.panel_states());
        match a11y::panel_entry_target(open) {
            Some(target) => self.focus_target(target),
            None => self.focus_target(FocusTarget::Editor),
        }
    }

    /// Dispatch one registry command through the shell's existing messages.
    fn run_command(&mut self, id: &'static str) -> Task<Message> {
        // Choosing a menu entry runs its command and dismisses the dropdown;
        // leaving the menu open would sit on top of the panel it just opened.
        self.open_menu = None;
        match message_for_command(id) {
            Some(message) => self.update(message),
            None => {
                self.status = self.tf("status.unknown_command", &[("id", id)]);
                Task::none()
            }
        }
    }

    /// Refuse update work while the offline gate is on or another operation is
    /// running. Returns the error text when refused.
    fn update_operation_refusal(&mut self) -> Option<String> {
        let refusal = if self.offline_mode {
            Some(self.t("update.offline_refused"))
        } else if self.update_machine.is_busy() {
            Some(self.t("update.already_busy"))
        } else {
            None
        };
        if let Some(reason) = &refusal {
            self.update_error = reason.clone();
            self.status = reason.clone();
        }
        refusal
    }

    /// Record the "another update operation is already active" refusal.
    fn refuse_busy_update(&mut self) {
        self.update_error = self.t("update.already_busy");
        self.status = self.update_error.clone();
    }

    /// Fetch, verify and compare the signed update manifest in the background.
    fn start_update_check(&mut self) -> Task<Message> {
        if self.update_operation_refusal().is_some() {
            return Task::none();
        }
        let url = self.update_url.trim().to_string();
        if let Err(error) = updater::validate_artifact_url(&url) {
            self.update_error = self.tf(
                "update.invalid_url",
                &[(
                    "error",
                    &self.update_problem_text(&UpdateProblem::from(error)),
                )],
            );
            self.status = self.update_error.clone();
            return Task::none();
        }
        let anchor = self.update_trust_anchor.trim().to_string();
        if let Err(error) = updater::trust_anchor_fingerprint(&anchor) {
            self.update_error = self.tf(
                "update.invalid_trust_anchor",
                &[(
                    "error",
                    &self.update_problem_text(&UpdateProblem::from(error)),
                )],
            );
            self.status = self.update_error.clone();
            return Task::none();
        }
        let Some(platform) = updater::Platform::current() else {
            self.update_error = self.t("update.unsupported_platform");
            self.status = self.update_error.clone();
            return Task::none();
        };
        let Some(arch) = updater::Arch::current() else {
            self.update_error = self.t("update.unsupported_platform");
            self.status = self.update_error.clone();
            return Task::none();
        };
        let channel = self.update_channel;
        let current_version = env!("CARGO_PKG_VERSION").to_string();
        let generation = match self
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
        {
            Ok(generation) => generation,
            Err(_) => {
                self.refuse_busy_update();
                return Task::none();
            }
        };
        let cancel = updater::download::CancellationToken::new();
        self.update_cancel = Some(cancel.clone());
        self.update_error.clear();
        self.update_available = None;
        self.update_package_handoff = None;
        self.update_status = self.t("update.checking");
        self.status = self.update_status.clone();
        Task::perform(
            crate::update_task::check_update(
                url,
                anchor,
                current_version,
                channel,
                platform,
                arch,
                cancel,
            ),
            move |result| Message::UpdateCheckFinished(generation, result),
        )
    }

    fn update_check_finished(&mut self, generation: u64, result: UpdateCheckResult) {
        if !self.update_machine.is_current(generation) {
            return;
        }
        let cancelled = matches!(
            result,
            Err(UpdateFlowError::Updater(UpdateProblem::Cancelled))
        );
        let outcome = if cancelled {
            updater::state::UpdateOutcome::CheckCancelled
        } else if result.is_ok() {
            if matches!(result, Ok(Some(_))) {
                updater::state::UpdateOutcome::CheckAvailable
            } else {
                updater::state::UpdateOutcome::CheckUpToDate
            }
        } else {
            updater::state::UpdateOutcome::CheckFailed
        };
        if self.update_machine.finish(generation, outcome).is_err() {
            return;
        }
        self.update_cancel = None;
        match result {
            Ok(Some(offer)) => {
                let version = offer.version.clone();
                let mandatory = offer.mandatory;
                self.update_available = Some(offer);
                self.update_error.clear();
                let (status_key, history_key) = if mandatory {
                    (
                        "update.available_mandatory",
                        "update.history_available_mandatory",
                    )
                } else {
                    ("update.available", "update.history_available")
                };
                self.update_status = self.tf(status_key, &[("version", &version)]);
                self.status = self.update_status.clone();
                let entry = self.tf(history_key, &[("version", &version)]);
                self.record_update_history(entry);
            }
            Ok(None) => {
                self.update_available = None;
                self.update_error.clear();
                self.update_status = self.tf(
                    "update.up_to_date",
                    &[("version", env!("CARGO_PKG_VERSION"))],
                );
                self.status = self.update_status.clone();
                let entry = self.tf(
                    "update.history_up_to_date",
                    &[("version", env!("CARGO_PKG_VERSION"))],
                );
                self.record_update_history(entry);
            }
            Err(UpdateFlowError::Updater(UpdateProblem::Cancelled)) => {
                self.update_available = None;
                self.update_error.clear();
                self.update_status = self.t("update.cancelled");
                self.status = self.update_status.clone();
                self.record_update_history(self.t("update.history_cancelled"));
            }
            Err(error) => {
                self.update_available = None;
                self.update_status.clear();
                self.update_error = self.tf(
                    "update.error",
                    &[("error", &self.update_flow_error_text(&error))],
                );
                self.status = self.update_error.clone();
                self.record_update_history(self.t("update.history_error"));
            }
        }
    }

    /// Render an updater failure snapshot through the locale catalogue.
    fn update_problem_text(&self, error: &UpdateProblem) -> String {
        match error {
            UpdateProblem::ManifestTooLarge => self.t("update.error.manifest_too_large"),
            UpdateProblem::MalformedEnvelope => self.t("update.error.malformed_envelope"),
            UpdateProblem::InvalidEncoding => self.t("update.error.invalid_encoding"),
            UpdateProblem::InvalidPublicKey => self.t("update.error.public_key"),
            UpdateProblem::InvalidSignature => self.t("update.error.signature"),
            UpdateProblem::InvalidManifest => self.t("update.error.invalid_manifest"),
            UpdateProblem::UnsupportedSchema(schema) => self.tf(
                "update.error.unsupported_schema",
                &[("schema", &schema.to_string())],
            ),
            UpdateProblem::ManifestExpired { expires_at } => self.tf(
                "update.error.manifest_expired",
                &[("expires_at", expires_at)],
            ),
            UpdateProblem::ManifestNotYetValid { published_at } => self.tf(
                "update.error.manifest_not_yet_valid",
                &[("published_at", published_at)],
            ),
            UpdateProblem::ChannelMismatch { expected, found } => self.tf(
                "update.error.channel_mismatch",
                &[
                    ("expected", &expected.to_string()),
                    ("found", &found.to_string()),
                ],
            ),
            UpdateProblem::NoArtifactForTarget { platform, arch } => self.tf(
                "update.error.no_artifact",
                &[
                    ("platform", &platform.to_string()),
                    ("arch", &arch.to_string()),
                ],
            ),
            UpdateProblem::ClientTooOld {
                current,
                min_supported,
            } => self.tf(
                "update.error.client_too_old",
                &[("current", current), ("min_supported", min_supported)],
            ),
            UpdateProblem::InsecureUrl => self.t("update.error.insecure_url"),
            UpdateProblem::SizeMismatch { expected, actual } => self.tf(
                "update.error.size",
                &[
                    ("expected", &expected.to_string()),
                    ("actual", &actual.to_string()),
                ],
            ),
            UpdateProblem::DigestMismatch => self.t("update.error.digest"),
            UpdateProblem::UnsafeFileName(name) => {
                self.tf("update.error.unsafe_file_name", &[("name", name)])
            }
            UpdateProblem::BackupExists(path) => {
                let path = path.display().to_string();
                self.tf("update.error.backup_exists", &[("path", &path)])
            }
            UpdateProblem::PendingUpdateExists(path) => {
                let path = path.display().to_string();
                self.tf("update.error.pending_update_exists", &[("path", &path)])
            }
            UpdateProblem::InvalidPendingUpdate => self.t("update.error.invalid_pending_update"),
            UpdateProblem::NoBackup(path) => {
                let path = path.display().to_string();
                self.tf("update.error.no_backup", &[("path", &path)])
            }
            UpdateProblem::PackageManaged(path) => {
                let path = path.display().to_string();
                self.tf("update.error.package_managed", &[("path", &path)])
            }
            UpdateProblem::Cancelled => self.t("update.error.cancelled"),
            UpdateProblem::InvalidDownloadMetadata(detail) => self.tf(
                "update.error.invalid_download_metadata",
                &[("detail", detail)],
            ),
            UpdateProblem::CorruptPartial(detail) => {
                self.tf("update.error.corrupt_partial", &[("detail", detail)])
            }
            UpdateProblem::InvalidJournal(detail) => {
                self.tf("update.error.invalid_journal", &[("detail", detail)])
            }
            UpdateProblem::UpdateInProgress(path) => {
                let path = path.display().to_string();
                self.tf("update.error.update_in_progress", &[("path", &path)])
            }
            UpdateProblem::BackupCorrupt(path) => {
                let path = path.display().to_string();
                self.tf("update.error.backup_corrupt", &[("path", &path)])
            }
            UpdateProblem::BackupMissing(path) => {
                let path = path.display().to_string();
                self.tf("update.error.backup_missing", &[("path", &path)])
            }
            UpdateProblem::RecoveryFailed(detail) => {
                self.tf("update.error.recovery_failed", &[("detail", detail)])
            }
            UpdateProblem::HealthCheckFailed(detail) => {
                self.tf("update.error.health_check_failed", &[("detail", detail)])
            }
            UpdateProblem::InsufficientDiskSpace {
                required,
                available,
            } => self.tf(
                "update.error.insufficient_disk_space",
                &[
                    ("required", &required.to_string()),
                    ("available", &available.to_string()),
                ],
            ),
            UpdateProblem::InvalidResourceLimits(detail) => self.tf(
                "update.error.invalid_resource_limits",
                &[("detail", detail)],
            ),
            UpdateProblem::InvalidTrustRoot(detail) => {
                self.tf("update.error.invalid_trust_root", &[("detail", detail)])
            }
            UpdateProblem::KeyExpired { key_id } => {
                self.tf("update.error.key_expired", &[("key_id", key_id)])
            }
            UpdateProblem::KeyNotYetValid { key_id } => {
                self.tf("update.error.key_not_yet_valid", &[("key_id", key_id)])
            }
            UpdateProblem::TrustThresholdNotMet {
                role,
                required,
                verified,
            } => self.tf(
                "update.error.trust_threshold",
                &[
                    ("role", role),
                    ("required", &required.to_string()),
                    ("verified", &verified.to_string()),
                ],
            ),
            UpdateProblem::KeyRevoked { key_id } => {
                self.tf("update.error.key_revoked", &[("key_id", key_id)])
            }
            UpdateProblem::UnknownKey { key_id } => {
                self.tf("update.error.unknown_key", &[("key_id", key_id)])
            }
            UpdateProblem::InvalidReplayState(detail) => {
                self.tf("update.error.invalid_replay_state", &[("detail", detail)])
            }
            UpdateProblem::ReplayDetected(detail) => {
                self.tf("update.error.replay", &[("detail", detail)])
            }
            UpdateProblem::RetryBlocked {
                version,
                retry_after_unix,
            } => self.tf(
                "update.error.retry_blocked",
                &[
                    ("version", version),
                    ("retry_after", &retry_after_unix.to_string()),
                ],
            ),
            UpdateProblem::Io { path, error } => {
                let path = path.display().to_string();
                self.tf("update.error.io", &[("path", &path), ("error", error)])
            }
        }
    }

    /// Render a structured update-flow failure through the locale catalogue.
    fn update_flow_error_text(&self, error: &UpdateFlowError) -> String {
        match error {
            UpdateFlowError::Updater(error) => self.update_problem_text(error),
            UpdateFlowError::Client(detail) | UpdateFlowError::Body(detail) => {
                self.tf("update.error.fetch", &[("error", detail)])
            }
            UpdateFlowError::Request { resource, status } => {
                let resource = self.update_resource_label(*resource);
                self.tf(
                    "update.error.request",
                    &[("resource", &resource), ("status", &status.to_string())],
                )
            }
            UpdateFlowError::DeclaredTooLarge {
                resource,
                size,
                limit,
            } => {
                let resource = self.update_resource_label(*resource);
                self.tf(
                    "update.error.too_large",
                    &[
                        ("resource", &resource),
                        ("size", &size.to_string()),
                        ("limit", &limit.to_string()),
                    ],
                )
            }
            UpdateFlowError::BodyTooLarge { resource, limit } => {
                let resource = self.update_resource_label(*resource);
                self.tf(
                    "update.error.body_too_large",
                    &[("resource", &resource), ("limit", &limit.to_string())],
                )
            }
            UpdateFlowError::UnexpectedArtifactLength { declared, expected } => self.tf(
                "update.error.artifact_length",
                &[
                    ("declared", &declared.to_string()),
                    ("expected", &expected.to_string()),
                ],
            ),
            UpdateFlowError::CurrentExe(detail) => {
                self.tf("update.error.current_exe", &[("error", detail)])
            }
            UpdateFlowError::Task(detail) => self.tf("update.error.task", &[("error", detail)]),
        }
    }

    /// The localized noun for one fetched update resource.
    fn update_resource_label(&self, resource: UpdateResource) -> String {
        match resource {
            UpdateResource::Manifest => self.t("update.resource.manifest"),
            UpdateResource::Artifact => self.t("update.resource.artifact"),
        }
    }

    /// Adopt the trial launch that `main` recorded when this process started.
    pub(crate) fn adopt_pending_update_launch(
        &mut self,
        target: &Path,
        pending: &updater::PendingUpdate,
    ) {
        self.adopt_pending_update_launch_at(target, pending, Instant::now());
    }

    /// [`Self::adopt_pending_update_launch`] with an explicit start instant.
    pub(crate) fn adopt_pending_update_launch_at(
        &mut self,
        target: &Path,
        pending: &updater::PendingUpdate,
        now: Instant,
    ) {
        let _ = self.update_machine.adopt_trial();
        self.update_health = Some(UpdateHealth {
            version: pending.version.clone(),
            target: target.to_path_buf(),
            deadline: now + UPDATE_HEALTH_WINDOW,
        });
        self.update_backup = Some(updater::rollback_backup_path(target));
        self.refresh_update_diagnostics(Some(target));
        self.update_error.clear();
        self.update_status = self.tf("update.health_trial", &[("version", &pending.version)]);
        self.status = self.update_status.clone();
    }

    /// Read the durable journal diagnostics for `target` into the update
    /// center and emit one structured, secret-free log line when present.
    fn refresh_update_diagnostics(&mut self, target: Option<&Path>) {
        let Some(target) = target else {
            return;
        };
        match updater::transaction::collect_diagnostics(target) {
            Ok(Some(diagnostics)) => {
                eprintln!("{}", diagnostics.to_log_line());
                self.update_diagnostics = Some(diagnostics);
            }
            Ok(None) => {}
            Err(_) => {}
        }
    }

    /// Confirm a trial update once its health window has elapsed.
    ///
    /// Confirmation checks the installed digest against the transaction
    /// journal, discards the rollback backup and clears the pending marker. A
    /// failure is reported through the localized update error wrapper and
    /// retried after [`UPDATE_HEALTH_RETRY_INTERVAL`].
    fn update_health_tick_at(&mut self, now: Instant) {
        let Some(pending) = self.update_health.clone() else {
            return;
        };
        if now < pending.deadline {
            return;
        }
        let legacy_marker = updater::pending_update_path(&pending.target).exists();
        let confirmation = match updater::transaction::confirm_transactional(
            &pending.target,
            updater::now_unix_seconds(),
        ) {
            Ok(Some(journal)) if journal.phase == updater::transaction::JournalPhase::Committed => {
                Ok(true)
            }
            Ok(Some(journal)) => Err(updater::UpdateError::RecoveryFailed(format!(
                "update journal is in phase {} instead of awaiting confirmation",
                journal.phase.as_str()
            ))),
            Ok(None) => {
                Ok(legacy_marker && !updater::pending_update_path(&pending.target).exists())
            }
            Err(error) => Err(error),
        };
        match confirmation {
            Ok(confirmed) => {
                self.update_health = None;
                self.update_backup = None;
                self.update_error.clear();
                let _ = self.update_machine.health_confirmed();
                self.refresh_update_diagnostics(Some(&pending.target));
                if confirmed {
                    self.update_status =
                        self.tf("update.health_confirmed", &[("version", &pending.version)]);
                    let entry =
                        self.tf("update.history_confirmed", &[("version", &pending.version)]);
                    self.record_update_history(entry);
                } else {
                    self.update_status.clear();
                }
                self.status = self.update_status.clone();
            }
            Err(error) => {
                self.update_status.clear();
                let problem = UpdateProblem::from(error);
                self.update_error = self.tf(
                    "update.health_error",
                    &[("error", &self.update_problem_text(&problem))],
                );
                self.refresh_update_diagnostics(Some(&pending.target));
                self.status = self.update_error.clone();
                if let Some(state) = self.update_health.as_mut() {
                    state.deadline = now + UPDATE_HEALTH_RETRY_INTERVAL;
                }
            }
        }
    }

    /// Append one session update-history entry, keeping the newest entries.
    fn record_update_history(&mut self, entry: String) {
        if self.update_history.len() >= UPDATE_HISTORY_CAP {
            self.update_history.remove(0);
        }
        self.update_history.push(entry);
    }

    /// Refresh the status line from the download counters shared with the
    /// background task, and report the install phase once bytes are complete.
    fn refresh_update_progress(&mut self) {
        if !self.update_machine.is_busy() || self.update_pending_total == 0 {
            return;
        }
        if self.update_machine.state() == updater::state::UpdateState::Cancelling {
            return;
        }
        let phase = self.update_phase.load(std::sync::atomic::Ordering::Relaxed);
        let next = if phase == UPDATE_PHASE_INSTALL {
            self.tf(
                "update.verifying",
                &[("version", &self.update_pending_version)],
            )
        } else {
            let downloaded = self
                .update_downloaded
                .load(std::sync::atomic::Ordering::Relaxed)
                .min(self.update_pending_total);
            let percent = downloaded.saturating_mul(100) / self.update_pending_total;
            self.tf(
                "update.progress",
                &[
                    ("version", &self.update_pending_version),
                    ("percent", &percent.to_string()),
                ],
            )
        };
        if next != self.update_status {
            self.status = next.clone();
            self.update_status = next;
        }
    }

    /// Download the offered artifact with bounded streaming into a resumable
    /// `.part` file, re-verify it, and install it transactionally beside the
    /// running binary after keeping a rollback backup. When a valid partial
    /// download is paused on disk, this resumes it with a Range request.
    fn download_update(&mut self) -> Task<Message> {
        if self.update_operation_refusal().is_some() {
            return Task::none();
        }
        let Some(offer) = self.update_available.clone() else {
            self.update_error = self.t("update.nothing_to_install");
            self.status = self.update_error.clone();
            return Task::none();
        };
        let version = offer.version;
        let artifact = offer.artifact;
        if let Err(error) = updater::validate_artifact_url(&artifact.url) {
            self.update_error = self.tf(
                "update.invalid_url",
                &[(
                    "error",
                    &self.update_problem_text(&UpdateProblem::from(error)),
                )],
            );
            self.status = self.update_error.clone();
            return Task::none();
        }
        let target = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                let error = UpdateFlowError::CurrentExe(error.to_string());
                self.update_error = self.tf(
                    "update.install_error",
                    &[("error", &self.update_flow_error_text(&error))],
                );
                self.status = self.update_error.clone();
                return Task::none();
            }
        };
        // Package-manager and installer-owned installs are never replaced in
        // place, even before the download begins: hand the user the mechanism
        // that actually owns the installation.
        let manager = updater::package::detect_package_manager(&target);
        if let Some(handoff) = updater::package::package_handoff(manager, &target) {
            self.update_package_handoff = Some(handoff);
            self.update_status.clear();
            self.update_error = self.tf(
                "update.install_error",
                &[(
                    "error",
                    &self.update_problem_text(&UpdateProblem::PackageManaged(target)),
                )],
            );
            self.status = self.update_error.clone();
            return Task::none();
        }
        let generation = match self
            .update_machine
            .begin(updater::state::UpdateOperation::Download)
        {
            Ok(generation) => generation,
            Err(_) => {
                self.refuse_busy_update();
                return Task::none();
            }
        };
        let cancel = updater::download::CancellationToken::new();
        let pause = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.update_cancel = Some(cancel.clone());
        self.update_pause = Some(pause.clone());
        let part = crate::update_task::update_part_path(&target);
        self.update_part_path = Some(part);
        self.update_package_handoff = None;
        self.update_error.clear();
        let resumed = self.update_paused_bytes > 0;
        self.update_downloaded.store(
            self.update_paused_bytes.min(artifact.size),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.update_phase
            .store(UPDATE_PHASE_DOWNLOAD, std::sync::atomic::Ordering::Relaxed);
        self.update_pending_version = version.clone();
        self.update_pending_total = artifact.size;
        let status_key = if resumed {
            "update.resuming"
        } else {
            "update.downloading"
        };
        self.update_status = self.tf(status_key, &[("version", &version)]);
        self.status = self.update_status.clone();
        let task_error = self.t("error.task_update_download");
        let task = crate::update_task::DownloadTask {
            target,
            version,
            artifact,
            generation,
            cancel,
            pause,
            progress: self.update_downloaded.clone(),
            phase: self.update_phase.clone(),
            task_error,
        };
        Task::perform(
            crate::update_task::download_and_install(task),
            move |outcome| Message::UpdateDownloadFinished(generation, outcome),
        )
    }

    /// Ask the active download to pause after persisting its current prefix.
    /// Pause is cooperative: the task reports `Paused` only after the partial
    /// file and its resumable metadata are durable on disk.
    fn pause_update(&mut self) {
        if self.update_machine.state() != updater::state::UpdateState::Downloading {
            return;
        }
        if let Some(pause) = &self.update_pause {
            pause.store(true, std::sync::atomic::Ordering::Relaxed);
            self.update_status = self.tf(
                "update.pausing",
                &[("version", &self.update_pending_version)],
            );
            self.status = self.update_status.clone();
        }
    }

    /// Cancel the active check/download, or discard a paused download after
    /// removing its partial data.
    fn cancel_update(&mut self) {
        match self.update_machine.state() {
            updater::state::UpdateState::Checking | updater::state::UpdateState::Downloading => {
                let generation = self.update_machine.generation();
                if self.update_machine.request_cancel(generation).is_ok() {
                    if let Some(cancel) = &self.update_cancel {
                        cancel.cancel();
                    }
                    self.update_error.clear();
                    self.update_status = self.t("update.cancelling");
                    self.status = self.update_status.clone();
                }
            }
            updater::state::UpdateState::Paused => self.discard_paused_update(),
            _ => {}
        }
    }

    /// Cancel a paused download, remove its partial artifact and reset the
    /// paused-download bookkeeping.
    fn discard_paused_update(&mut self) {
        if self.update_machine.cancel_paused().is_err() {
            return;
        }
        if let Some(part) = self.update_part_path.take() {
            let _ = updater::download::discard_download(&part);
        }
        self.update_paused_bytes = 0;
        self.update_cancel = None;
        self.update_pause = None;
        self.update_pending_version.clear();
        self.update_pending_total = 0;
        self.update_downloaded
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self.update_error.clear();
        self.update_status = self.t("update.cancelled");
        self.status = self.update_status.clone();
        self.record_update_history(self.t("update.history_cancelled"));
    }

    fn update_download_finished(&mut self, generation: u64, result: UpdateDownloadOutcome) {
        if !self.update_machine.is_current(generation) {
            return;
        }
        let outcome = match &result {
            UpdateDownloadOutcome::Installed(_) => updater::state::UpdateOutcome::DownloadInstalled,
            UpdateDownloadOutcome::Paused { .. } => updater::state::UpdateOutcome::DownloadPaused,
            UpdateDownloadOutcome::Cancelled => updater::state::UpdateOutcome::DownloadCancelled,
            UpdateDownloadOutcome::Failed { .. } => updater::state::UpdateOutcome::DownloadFailed,
        };
        if self.update_machine.finish(generation, outcome).is_err() {
            return;
        }
        self.update_cancel = None;
        self.update_pause = None;
        self.update_phase
            .store(UPDATE_PHASE_DOWNLOAD, std::sync::atomic::Ordering::Relaxed);
        let target = std::env::current_exe().ok();
        match result {
            UpdateDownloadOutcome::Installed(backup) => {
                let version = self
                    .update_available
                    .take()
                    .map(|offer| offer.version)
                    .unwrap_or_default();
                self.update_backup = Some(backup);
                self.update_paused_bytes = 0;
                self.update_part_path = None;
                self.update_package_handoff = None;
                self.update_pending_version.clear();
                self.update_pending_total = 0;
                self.update_error.clear();
                self.update_status = self.tf("update.installed", &[("version", &version)]);
                self.status = self.update_status.clone();
                if !version.is_empty() {
                    let entry = self.tf("update.history_installed", &[("version", &version)]);
                    self.record_update_history(entry);
                }
                self.refresh_update_diagnostics(target.as_deref());
            }
            UpdateDownloadOutcome::Paused { downloaded } => {
                let version = if self.update_pending_version.is_empty() {
                    self.update_available
                        .as_ref()
                        .map(|offer| offer.version.clone())
                        .unwrap_or_default()
                } else {
                    self.update_pending_version.clone()
                };
                self.update_paused_bytes = downloaded;
                self.update_pending_version.clear();
                self.update_pending_total = 0;
                self.update_error.clear();
                self.update_status = self.tf(
                    "update.paused",
                    &[
                        ("version", &version),
                        ("downloaded", &downloaded.to_string()),
                    ],
                );
                self.status = self.update_status.clone();
                self.record_update_history(
                    self.tf("update.history_paused", &[("version", &version)]),
                );
            }
            UpdateDownloadOutcome::Cancelled => {
                self.update_paused_bytes = 0;
                self.update_part_path = None;
                self.update_pending_version.clear();
                self.update_pending_total = 0;
                self.update_downloaded
                    .store(0, std::sync::atomic::Ordering::Relaxed);
                self.update_error.clear();
                self.update_status = self.t("update.cancelled");
                self.status = self.update_status.clone();
                self.record_update_history(self.t("update.history_cancelled"));
            }
            UpdateDownloadOutcome::Failed {
                error,
                resumable_bytes,
            } => {
                self.update_paused_bytes = resumable_bytes;
                self.update_pending_version.clear();
                self.update_pending_total = 0;
                if matches!(
                    error,
                    UpdateFlowError::Updater(UpdateProblem::PackageManaged(_))
                ) && let Some(target) = target.as_deref()
                {
                    let manager = updater::package::detect_package_manager(target);
                    self.update_package_handoff =
                        updater::package::package_handoff(manager, target);
                }
                self.update_status.clear();
                self.update_error = self.tf(
                    "update.install_error",
                    &[("error", &self.update_flow_error_text(&error))],
                );
                self.status = self.update_error.clone();
                self.refresh_update_diagnostics(target.as_deref());
            }
        }
    }

    /// Restore the previous binary from the backup kept by the last install.
    fn rollback_update(&mut self) -> Task<Message> {
        if self.update_machine.is_busy() {
            return Task::none();
        }
        let Some(backup) = self.update_backup.clone() else {
            self.update_error = self.t("update.no_backup");
            self.status = self.update_error.clone();
            return Task::none();
        };
        let target = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                let error = UpdateFlowError::CurrentExe(error.to_string());
                self.update_error = self.tf(
                    "update.rollback_error",
                    &[("error", &self.update_flow_error_text(&error))],
                );
                self.status = self.update_error.clone();
                return Task::none();
            }
        };
        let generation = match self
            .update_machine
            .begin(updater::state::UpdateOperation::Rollback)
        {
            Ok(generation) => generation,
            Err(_) => {
                self.refuse_busy_update();
                return Task::none();
            }
        };
        self.update_error.clear();
        self.update_status = self.t("update.rolling_back");
        self.status = self.update_status.clone();
        let task_error = self.t("error.task_update");
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let journal_phase = updater::transaction::read_update_journal(&target)
                        .map(|journal| journal.map(|journal| journal.phase))
                        .map_err(UpdateFlowError::from)?;
                    match journal_phase {
                        Some(_) => updater::transaction::rollback_transactional(
                            &target,
                            generation,
                            "explicit rollback requested from the update center",
                            updater::now_unix_seconds(),
                        )
                        .map(|_| ())
                        .map_err(UpdateFlowError::from),
                        None => {
                            // Pre-journal installs only have the pending marker
                            // and backup; restore them without a journal.
                            updater::rollback(&target, &backup).map_err(UpdateFlowError::from)?;
                            updater::clear_pending_update(&target).map_err(UpdateFlowError::from)
                        }
                    }
                })
                .await
                .unwrap_or_else(|error| {
                    Err(UpdateFlowError::Task(blocking_task_error(
                        &task_error,
                        error,
                    )))
                })
            },
            Message::UpdateRollbackFinished,
        )
    }

    fn update_rollback_finished(&mut self, result: Result<(), UpdateFlowError>) {
        if self
            .update_machine
            .active_operation()
            .is_some_and(|operation| operation == updater::state::UpdateOperation::Rollback)
        {
            let generation = self.update_machine.generation();
            let outcome = if result.is_ok() {
                updater::state::UpdateOutcome::RollbackFinished
            } else {
                updater::state::UpdateOutcome::RollbackFailed
            };
            let _ = self.update_machine.finish(generation, outcome);
        }
        let target = std::env::current_exe().ok();
        match result {
            Ok(()) => {
                self.update_backup = None;
                self.update_health = None;
                self.update_error.clear();
                self.update_status = self.t("update.rolled_back");
                self.status = self.update_status.clone();
                self.record_update_history(self.t("update.history_rollback"));
                self.refresh_update_diagnostics(target.as_deref());
            }
            Err(error) => {
                self.update_status.clear();
                self.update_error = self.tf(
                    "update.rollback_error",
                    &[("error", &self.update_flow_error_text(&error))],
                );
                self.status = self.update_error.clone();
                self.refresh_update_diagnostics(target.as_deref());
            }
        }
    }

    /// Pick the dictionary folder with the native dialog.
    fn spell_choose_folder(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .set_title(self.t("dialog.spell_folder"))
            .pick_folder();
        if let Some(path) = picked {
            self.spell_folder = path.display().to_string();
            self.spell_error.clear();
        } else {
            self.status = self.t("spell.folder_cancelled");
        }
        self.focus_after_dialog(saved)
    }

    /// Pick the spell-checker binary with the native dialog.
    fn spell_choose_binary(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .set_title(self.t("dialog.spell_binary"))
            .pick_file();
        if let Some(path) = picked {
            self.spell_binary = path.display().to_string();
            self.spell_error.clear();
        } else {
            self.status = self.t("spell.binary_cancelled");
        }
        self.focus_after_dialog(saved)
    }

    /// Scan every paragraph with the configured local backend in the
    /// background. A failed scan is reported as an error, never as clean.
    fn run_spellcheck(&mut self) -> Task<Message> {
        if self.spell_busy {
            self.status = self.t("spell.already_running");
            return Task::none();
        }
        let texts: Vec<String> = self
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.clone())
            .collect();
        if texts.is_empty() {
            self.spell_issues.clear();
            self.spell_error = self.t("spell.needs_document");
            self.status = self.spell_error.clone();
            return Task::none();
        }
        let language = self.spell_language.trim().to_string();
        let folder = self.spell_folder.trim().to_string();
        let binary = self.spell_binary.trim().to_string();
        let ignored = self.spell_ignored.clone();
        let session_pairs = self.spell_session_pairs.clone();
        let remember_use_always = self.spell_remember_use_always;
        self.spell_busy = true;
        self.spell_error.clear();
        self.spell_issues.clear();
        self.spell_status = self.t("spell.running");
        self.status = self.spell_status.clone();
        self.spell_generation = self.spell_generation.wrapping_add(1);
        let generation = self.spell_generation;
        let task_error = self.t("error.task_spell");
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    spell::scan_texts(
                        &language,
                        &folder,
                        &binary,
                        &texts,
                        &ignored,
                        &session_pairs,
                        remember_use_always,
                    )
                    .map_err(spell::SpellFailure::from)
                })
                .await
                .unwrap_or_else(|error| {
                    Err(spell::SpellFailure::Internal(blocking_task_error(
                        &task_error,
                        error,
                    )))
                })
            },
            move |result| Message::SpellcheckFinished(generation, result),
        )
    }

    fn spellcheck_finished(
        &mut self,
        generation: u64,
        result: Result<spell::SpellScan, spell::SpellFailure>,
    ) {
        if generation != self.spell_generation {
            return;
        }
        self.spell_busy = false;
        match result {
            Ok(scan) => {
                let rewrites: Vec<(usize, String)> = scan
                    .rewrites
                    .into_iter()
                    .filter_map(|rewrite| {
                        self.document
                            .paragraph(rewrite.paragraph_index)
                            .filter(|paragraph| paragraph.text == rewrite.before)
                            .map(|_| (rewrite.paragraph_index, rewrite.after))
                    })
                    .collect();
                if !rewrites.is_empty() {
                    self.document.replace_texts(&rewrites);
                    self.refresh_editor();
                }
                let count = scan.issues.len();
                self.spell_issues = scan.issues;
                self.spell_use_always = scan.use_always;
                self.spell_undo.clear();
                self.spell_error.clear();
                self.spell_status = if scan.replacements > 0 {
                    if count == 0 {
                        self.tf(
                            "spell.clean_after_replacements",
                            &[("count", &scan.replacements.to_string())],
                        )
                    } else {
                        self.tf(
                            "spell.found_after_replacements",
                            &[
                                ("count", &count.to_string()),
                                ("replacements", &scan.replacements.to_string()),
                            ],
                        )
                    }
                } else if count == 0 {
                    self.t("spell.clean")
                } else {
                    self.tf("spell.found", &[("count", &count.to_string())])
                };
                self.status = self.spell_status.clone();
            }
            Err(error) => {
                self.spell_issues.clear();
                self.spell_status.clear();
                self.spell_error =
                    self.tf("spell.error", &[("error", &self.spell_error_text(&error))]);
                self.status = self.spell_error.clone();
            }
        }
    }

    /// Render a structured spell-check failure through the locale catalogue.
    ///
    /// Backend detail is English-only, so each known kind maps to its own
    /// localized sentence; only an unexpected task failure keeps raw detail.
    fn spell_error_text(&self, error: &spell::SpellFailure) -> String {
        match error {
            spell::SpellFailure::MissingLanguage => self.t("spell.error.missing_language"),
            spell::SpellFailure::BackendNotFound => self.t("spell.error.backend_not_found"),
            spell::SpellFailure::BinaryNotFile(path) => {
                let path = path.display().to_string();
                self.tf("spell.error.binary_not_file", &[("path", &path)])
            }
            spell::SpellFailure::ProbeBackend => self.t("spell.error.probe_backend"),
            spell::SpellFailure::FolderNotDirectory(path) => {
                let path = path.display().to_string();
                self.tf("spell.error.folder_not_directory", &[("path", &path)])
            }
            spell::SpellFailure::LoadLanguage => self.t("spell.error.load_language"),
            spell::SpellFailure::AddMissingFolder => self.t("spell.error.add_missing_folder"),
            spell::SpellFailure::AddMissingLanguage => self.t("spell.error.add_missing_language"),
            spell::SpellFailure::AddDictionary => self.t("spell.error.add_dictionary"),
            spell::SpellFailure::RemoveDictionary => self.t("spell.error.remove_dictionary"),
            spell::SpellFailure::Names => self.t("spell.error.names"),
            spell::SpellFailure::UseAlways => self.t("spell.error.use_always"),
            spell::SpellFailure::Scan => self.t("spell.error.scan"),
            spell::SpellFailure::Internal(detail) => {
                self.tf("spell.error.internal", &[("error", detail)])
            }
        }
    }

    /// Whether a use-always write has a folder and language to target.
    fn spell_can_persist_use_always(&self) -> bool {
        self.spell_remember_use_always
            && !self.spell_folder.trim().is_empty()
            && !self.spell_language.trim().is_empty()
    }

    /// Load the persisted use-always list for the current language and merge
    /// session-only pairs on top.
    fn spell_reload_use_always(&mut self) {
        let mut merged = if self.spell_remember_use_always {
            match spell::load_use_always(&self.spell_folder, &self.spell_language) {
                Ok(pairs) => pairs,
                Err(error) => {
                    self.spell_fail_use_always(error);
                    return;
                }
            }
        } else {
            Vec::new()
        };
        for pair in &self.spell_session_pairs {
            spell::upsert_use_always(&mut merged, &pair.from, &pair.to);
        }
        self.spell_use_always = merged;
    }

    /// Report a use-always list failure without touching the document.
    fn spell_fail_use_always(&mut self, error: spell::SpellError) {
        let failure = spell::SpellFailure::from(error);
        self.spell_status.clear();
        self.spell_error = self.spell_error_text(&failure);
        self.status = self.spell_error.clone();
    }

    /// Report an undo-side-effect failure and keep the undo entry.
    fn spell_fail_undo(&mut self, error: spell::SpellError) {
        let failure = spell::SpellFailure::from(error);
        self.spell_status.clear();
        self.spell_error = self.tf(
            "spell.undo_error",
            &[("error", &self.spell_error_text(&failure))],
        );
        self.status = self.spell_error.clone();
    }

    /// Record the state before a spell action so the panel can undo it.
    fn spell_push_undo(
        &mut self,
        description: String,
        paragraph_edits: Vec<(usize, String)>,
        reverse: SpellUndoReverse,
    ) {
        self.spell_undo.push(SpellUndoEntry {
            description,
            issues: self.spell_issues.clone(),
            ignored: self.spell_ignored.clone(),
            paragraph_edits,
            reverse,
        });
    }

    /// Replace one finding with a suggestion and keep the remaining findings in
    /// that paragraph addressable after the text length change.
    fn spell_apply_suggestion(&mut self, index: usize, replacement: String) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        let Some(paragraph) = self.document.paragraph(issue.paragraph_index) else {
            self.spell_issues.remove(index);
            return;
        };
        let Some(updated) =
            spell::replace_word_at(&paragraph.text, issue.char_index, &issue.word, &replacement)
        else {
            self.spell_issues.remove(index);
            self.spell_error = self.t("spell.stale");
            self.spell_status.clear();
            self.status = self.spell_error.clone();
            return;
        };
        let description = self.tf(
            "spell.applied",
            &[("word", &issue.word), ("replacement", &replacement)],
        );
        let old_text = paragraph.text.clone();
        self.spell_push_undo(
            description,
            vec![(issue.paragraph_index, old_text)],
            SpellUndoReverse::None,
        );
        self.document
            .set_paragraph_text(issue.paragraph_index, updated);
        self.refresh_editor();
        self.spell_issues.remove(index);
        let word_chars = issue.word.chars().count();
        let edit_end = issue.char_index.saturating_add(word_chars);
        let delta = replacement.chars().count() as isize - word_chars as isize;
        for other in &mut self.spell_issues {
            if other.paragraph_index == issue.paragraph_index && other.char_index >= edit_end {
                other.char_index = (other.char_index as isize + delta).max(0) as usize;
            }
        }
        self.spell_error.clear();
        self.spell_status = self.tf(
            "spell.applied",
            &[("word", &issue.word), ("replacement", &replacement)],
        );
        self.status = self.spell_status.clone();
    }

    /// Replace every occurrence of one finding's word in one undo step and
    /// remember the replacement as a "use always" pair.
    fn spell_change_all(&mut self, index: usize, replacement: String) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        let mut edits = Vec::new();
        let mut edits_before = Vec::new();
        for (paragraph_index, paragraph) in self.document.subtitle().paragraphs.iter().enumerate() {
            if let Some(updated) =
                spell::replace_all_word(&paragraph.text, &issue.word, &replacement)
                && updated != paragraph.text
            {
                edits.push((paragraph_index, updated));
                edits_before.push((paragraph_index, paragraph.text.clone()));
            }
        }
        if edits.is_empty() {
            self.spell_issues.remove(index);
            self.spell_error = self.t("spell.stale");
            self.spell_status.clear();
            self.status = self.spell_error.clone();
            return;
        }
        let previous_to = self
            .spell_use_always
            .iter()
            .find(|pair| pair.from == issue.word)
            .map(|pair| pair.to.clone());
        let persisted = self.spell_can_persist_use_always();
        if persisted {
            let mut disk = match spell::load_use_always(&self.spell_folder, &self.spell_language) {
                Ok(pairs) => pairs,
                Err(error) => {
                    self.spell_fail_use_always(error);
                    return;
                }
            };
            spell::upsert_use_always(&mut disk, &issue.word, &replacement);
            if let Err(error) =
                spell::save_use_always(&self.spell_folder, &self.spell_language, &disk)
            {
                self.spell_fail_use_always(error);
                return;
            }
            spell::remove_use_always(&mut self.spell_session_pairs, &issue.word);
        } else {
            spell::upsert_use_always(&mut self.spell_session_pairs, &issue.word, &replacement);
        }
        spell::upsert_use_always(&mut self.spell_use_always, &issue.word, &replacement);
        let description = self.tf("spell.changed_all", &[("word", &issue.word)]);
        self.spell_push_undo(
            description,
            edits_before,
            SpellUndoReverse::UseAlways {
                from: issue.word.clone(),
                previous_to,
                persisted,
            },
        );
        let changed = self.document.replace_texts(&edits);
        if changed == 0 {
            self.spell_undo.pop();
            self.spell_issues.remove(index);
            self.spell_error = self.t("spell.stale");
            self.spell_status.clear();
            self.status = self.spell_error.clone();
            return;
        }
        self.spell_issues.retain(|found| found.word != issue.word);
        self.refresh_editor();
        self.spell_error.clear();
        self.spell_status = self.tf("spell.changed_all", &[("word", &issue.word)]);
        self.status = self.spell_status.clone();
    }

    /// Drop one finding without touching the document.
    fn spell_ignore(&mut self, index: usize) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        let description = self.tf("spell.ignored", &[("word", &issue.word)]);
        self.spell_push_undo(description, Vec::new(), SpellUndoReverse::None);
        self.spell_issues.remove(index);
        self.spell_error.clear();
        self.spell_status = self.tf("spell.ignored", &[("word", &issue.word)]);
        self.status = self.spell_status.clone();
    }

    /// Drop every finding of one word and remember it for the next scans.
    fn spell_ignore_all(&mut self, index: usize) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        let description = self.tf("spell.ignored_all", &[("word", &issue.word)]);
        self.spell_push_undo(description, Vec::new(), SpellUndoReverse::None);
        if !spell::word_is_ignored(&issue.word, &self.spell_ignored) {
            self.spell_ignored.push(issue.word.clone());
        }
        let ignored = vec![issue.word.clone()];
        self.spell_issues
            .retain(|found| !spell::word_is_ignored(&found.word, &ignored));
        self.spell_error.clear();
        self.spell_status = self.tf("spell.ignored_all", &[("word", &issue.word)]);
        self.status = self.spell_status.clone();
    }

    /// Add one finding's word to the user dictionary and drop matching findings.
    fn spell_add_word(&mut self, index: usize) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        match spell::add_user_word(&self.spell_folder, &self.spell_language, &issue.word)
            .map_err(spell::SpellFailure::from)
        {
            Ok(()) => {
                let description = self.tf("spell.added_word", &[("word", &issue.word)]);
                self.spell_push_undo(
                    description,
                    Vec::new(),
                    SpellUndoReverse::UserWord(issue.word.clone()),
                );
                self.spell_issues.retain(|found| found.word != issue.word);
                self.spell_error.clear();
                self.spell_status = self.tf("spell.added_word", &[("word", &issue.word)]);
                self.status = self.spell_status.clone();
            }
            Err(error) => {
                self.spell_status.clear();
                self.spell_error = self.tf(
                    "spell.add_word_error",
                    &[("error", &self.spell_error_text(&error))],
                );
                self.status = self.spell_error.clone();
            }
        }
    }

    /// Add one finding's word to the names list and drop matching findings.
    fn spell_add_name(&mut self, index: usize) {
        let Some(issue) = self.spell_issues.get(index).cloned() else {
            return;
        };
        match spell::add_name_word(&self.spell_folder, &self.spell_language, &issue.word)
            .map_err(spell::SpellFailure::from)
        {
            Ok(()) => {
                let description = self.tf("spell.added_name", &[("word", &issue.word)]);
                self.spell_push_undo(
                    description,
                    Vec::new(),
                    SpellUndoReverse::Name(issue.word.clone()),
                );
                self.spell_issues.retain(|found| found.word != issue.word);
                self.spell_error.clear();
                self.spell_status = self.tf("spell.added_name", &[("word", &issue.word)]);
                self.status = self.spell_status.clone();
            }
            Err(error) => {
                self.spell_status.clear();
                self.spell_error = self.tf(
                    "spell.add_name_error",
                    &[("error", &self.spell_error_text(&error))],
                );
                self.status = self.spell_error.clone();
            }
        }
    }

    /// Undo the newest spell action: restore the document, findings, ignored
    /// words and any dictionary, name or use-always side effect.
    fn spell_undo(&mut self) {
        let Some(entry) = self.spell_undo.last().cloned() else {
            self.spell_status = self.t("spell.nothing_to_undo");
            self.status = self.spell_status.clone();
            return;
        };
        match &entry.reverse {
            SpellUndoReverse::None => {}
            SpellUndoReverse::UserWord(word) => {
                if let Err(error) =
                    spell::remove_user_word(&self.spell_folder, &self.spell_language, word)
                {
                    self.spell_fail_undo(error);
                    return;
                }
            }
            SpellUndoReverse::Name(word) => {
                if let Err(error) =
                    spell::remove_name_word(&self.spell_folder, &self.spell_language, word)
                {
                    self.spell_fail_undo(error);
                    return;
                }
            }
            SpellUndoReverse::UseAlways {
                from,
                previous_to,
                persisted,
            } => {
                if *persisted {
                    let mut disk =
                        match spell::load_use_always(&self.spell_folder, &self.spell_language) {
                            Ok(pairs) => pairs,
                            Err(error) => {
                                self.spell_fail_use_always(error);
                                return;
                            }
                        };
                    match previous_to {
                        Some(to) => {
                            spell::upsert_use_always(&mut disk, from, to);
                        }
                        None => {
                            spell::remove_use_always(&mut disk, from);
                        }
                    }
                    if let Err(error) =
                        spell::save_use_always(&self.spell_folder, &self.spell_language, &disk)
                    {
                        self.spell_fail_use_always(error);
                        return;
                    }
                }
                let mut restored = self.spell_use_always.clone();
                match previous_to {
                    Some(to) => {
                        spell::upsert_use_always(&mut restored, from, to);
                    }
                    None => {
                        spell::remove_use_always(&mut restored, from);
                    }
                }
                self.spell_use_always = restored;
                if !*persisted {
                    match previous_to {
                        Some(to) => {
                            spell::upsert_use_always(&mut self.spell_session_pairs, from, to);
                        }
                        None => {
                            spell::remove_use_always(&mut self.spell_session_pairs, from);
                        }
                    }
                }
            }
        }
        if !entry.paragraph_edits.is_empty() {
            self.document.replace_texts(&entry.paragraph_edits);
            self.refresh_editor();
        }
        self.spell_issues = entry.issues;
        self.spell_ignored = entry.ignored;
        self.spell_undo.pop();
        self.spell_error.clear();
        self.spell_status = self.tf("spell.undone", &[("action", &entry.description)]);
        self.status = self.spell_status.clone();
    }

    /// Add the typed use-always pair from the list editor.
    fn spell_add_use_always(&mut self) {
        let from = self.spell_use_always_from.trim().to_string();
        let to = self.spell_use_always_to.trim().to_string();
        if from.is_empty() || to.is_empty() || from == to {
            self.spell_status.clear();
            self.spell_error = self.t("spell.use_always_invalid");
            self.status = self.spell_error.clone();
            return;
        }
        if self.spell_can_persist_use_always() {
            let mut disk = match spell::load_use_always(&self.spell_folder, &self.spell_language) {
                Ok(pairs) => pairs,
                Err(error) => {
                    self.spell_fail_use_always(error);
                    return;
                }
            };
            spell::upsert_use_always(&mut disk, &from, &to);
            if let Err(error) =
                spell::save_use_always(&self.spell_folder, &self.spell_language, &disk)
            {
                self.spell_fail_use_always(error);
                return;
            }
            spell::remove_use_always(&mut self.spell_session_pairs, &from);
        } else {
            spell::upsert_use_always(&mut self.spell_session_pairs, &from, &to);
        }
        spell::upsert_use_always(&mut self.spell_use_always, &from, &to);
        self.spell_use_always_from.clear();
        self.spell_use_always_to.clear();
        self.spell_error.clear();
        self.spell_status = self.tf("spell.use_always_added", &[("from", &from), ("to", &to)]);
        self.status = self.spell_status.clone();
    }

    /// Remove one use-always pair from the panel editor and its file.
    fn spell_remove_use_always(&mut self, from: String) {
        if self.spell_can_persist_use_always() {
            let mut disk = match spell::load_use_always(&self.spell_folder, &self.spell_language) {
                Ok(pairs) => pairs,
                Err(error) => {
                    self.spell_fail_use_always(error);
                    return;
                }
            };
            if spell::remove_use_always(&mut disk, &from)
                && let Err(error) =
                    spell::save_use_always(&self.spell_folder, &self.spell_language, &disk)
            {
                self.spell_fail_use_always(error);
                return;
            }
        }
        spell::remove_use_always(&mut self.spell_use_always, &from);
        spell::remove_use_always(&mut self.spell_session_pairs, &from);
        self.spell_error.clear();
        self.spell_status = self.tf("spell.use_always_removed", &[("from", &from)]);
        self.status = self.spell_status.clone();
    }

    /// A native modal picker. It blocks until the user answers, which is what
    /// a modal dialog does.
    fn open(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(self.t("filter.subtitles"), DIALOG_SUBTITLE_EXTENSIONS)
            .set_title(self.t("dialog.open_subtitle"))
            .pick_file();
        self.apply_opened(picked);
        self.focus_after_dialog(saved)
    }

    fn save(&mut self) {
        match self.document.save() {
            Ok(()) => {
                if let Some(path) = self.document.path().map(Path::to_path_buf) {
                    self.remember_recent(&path);
                    self.discard_recovery_for(Some(&path));
                }
                self.autosave_status.clear();
                self.status = self.t("status.saved");
            }
            Err(error) => self.status = describe(&error),
        }
    }

    fn save_as(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(self.t("filter.subtitles"), DIALOG_SUBTITLE_EXTENSIONS)
            .set_title(self.t("dialog.save_as"))
            .save_file();
        if let Some(path) = picked {
            self.apply_save_as(path);
        }
        self.focus_after_dialog(saved)
    }

    fn new_document(&mut self) {
        self.document = Document::new();
        self.selected = None;
        self.forget_ai_run();
        self.forget_video_ocr_run();
        self.forget_sync_run();
        self.refresh_editor();
        self.autosave_status.clear();
        self.status = self.t("status.new_document");
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.refresh_editor();
    }

    fn edit(&mut self, text: String) {
        self.editing = text.clone();
        if let Some(index) = self.selected {
            self.document.set_paragraph_text(index, text);
            self.status = self.tf("status.edited_row", &[("number", &(index + 1).to_string())]);
        }
    }

    fn insert(&mut self) {
        if self.document.paragraph_count() == 0 {
            self.document.insert_after(0);
            self.selected = Some(0);
            self.refresh_editor();
            self.status = self.t("status.inserted_first");
            return;
        }
        match self.selected {
            Some(index) => {
                self.document.insert_after(index);
                self.selected = Some((index + 1).min(self.document.paragraph_count() - 1));
                self.refresh_editor();
                self.status = self.t("status.inserted");
            }
            None => {
                // No selection appends rather than refusing: a new row is the
                // one editing action that always has an unambiguous place.
                let last = self.document.paragraph_count() - 1;
                self.document.insert_after(last);
                self.selected = Some(last + 1);
                self.refresh_editor();
                self.status = self.t("status.inserted_end");
            }
        }
    }

    fn delete(&mut self) {
        match self.selected {
            Some(index) => {
                self.document.delete(index);
                self.selected = None;
                self.refresh_editor();
                self.status = self.t("status.deleted");
            }
            None => self.status = self.t("status.select_row"),
        }
    }

    fn split(&mut self) {
        // Split at the midpoint of the selection's text: the command's real
        // work is the timing split, which the engine owns.
        let middle = self.editing.chars().count() / 2;
        if let Some(index) = self.selected {
            if middle > 0 {
                self.document.split(index, middle);
                self.selected = Some(index + 1);
                self.status = self.t("status.split");
            } else {
                self.status = self.t("status.nothing_to_split");
            }
        } else {
            self.status = self.t("status.select_row");
        }
    }

    fn merge(&mut self) {
        match self.selected {
            Some(index) if self.document.merge_with_next(index) => {
                self.refresh_editor();
                self.status = self.tf("status.merged", &[("number", &(index + 1).to_string())]);
            }
            Some(_) => self.status = self.t("status.last_row_no_merge"),
            None => self.status = self.t("status.select_row"),
        }
    }

    fn sort_by_start_time(&mut self) {
        if self
            .document
            .sort(subtitle_engine::sort::SubtitleSortCriteria::StartTime)
        {
            let count = self.document.paragraph_count().to_string();
            self.status = self.tf("status.sorted", &[("count", &count)]);
            let count = self.document.paragraph_count();
            self.selected = self.selected.filter(|index| *index < count);
            self.refresh_editor();
        } else {
            self.status = self.t("status.already_sorted");
        }
    }

    fn undo(&mut self) {
        match self.document.undo() {
            Some(fallback) => {
                let status = self.t("status.undid");
                self.after_history_move(fallback, &status)
            }
            None => self.status = self.t("status.nothing_to_undo"),
        }
    }

    fn redo(&mut self) {
        match self.document.redo() {
            Some(fallback) => {
                let status = self.t("status.redid");
                self.after_history_move(fallback, &status)
            }
            None => self.status = self.t("status.nothing_to_redo"),
        }
    }

    fn after_history_move(&mut self, fallback: usize, status: &str) {
        // Keep the row the user is looking at when it still exists; an undo
        // should not jump to the last row of the document.
        let count = self.document.paragraph_count();
        self.selected = self
            .selected
            .filter(|index| *index < count)
            .or_else(|| count.checked_sub(1))
            .or((count > 0).then_some(fallback));
        self.refresh_editor();
        self.status = status.to_string();
    }

    fn scrolled(&mut self, viewport: Viewport) {
        self.offset_y = viewport.absolute_offset().y;
        self.viewport_h = viewport.bounds().height;
    }

    fn find_next(&mut self) {
        if self.search.is_empty() {
            self.status = self.t("status.find_enter_text");
        } else {
            let from = self.selected.map(|index| index + 1).unwrap_or(0);
            match self.document.find_next(&self.search, from) {
                Some(index) => {
                    self.selected = Some(index);
                    self.refresh_editor();
                    self.status = self.tf(
                        "status.found_in_row",
                        &[("number", &(index + 1).to_string())],
                    );
                }
                None => {
                    self.status = self.tf(
                        "status.no_match",
                        &[("search", &format!("{:?}", self.search))],
                    );
                }
            }
        }
    }

    fn replace_current(&mut self) {
        match self.selected {
            Some(index) => {
                if self
                    .document
                    .replace_in(index, &self.search, &self.replacement)
                {
                    self.refresh_editor();
                    self.status = self.tf(
                        "status.replaced_in_row",
                        &[("number", &(index + 1).to_string())],
                    );
                } else {
                    self.status = self.t("status.no_match_in_row");
                }
            }
            None => self.status = self.t("status.select_row"),
        }
    }

    fn replace_all(&mut self) {
        if self.search.is_empty() {
            self.status = self.t("status.replace_enter_text");
        } else {
            let count = self.document.replace_all(&self.search, &self.replacement);
            if count > 0 {
                self.refresh_editor();
                self.status = self.tf(
                    "status.replaced_occurrences",
                    &[("count", &count.to_string())],
                );
            } else {
                self.status = self.t("status.no_match_to_replace");
            }
        }
    }

    fn apply_timing(&mut self) {
        let Some(index) = self.selected else {
            self.status = self.t("status.select_row");
            return;
        };
        let (Some(start), Some(end)) = (
            parse_time_code(&self.timing_start),
            parse_time_code(&self.timing_end),
        ) else {
            self.status = self.t("status.time_format");
            return;
        };
        match self.document.set_timing_ms(index, start, end) {
            Ok(()) => {
                self.refresh_editor();
                self.status = self.tf("status.timing_set", &[("number", &(index + 1).to_string())]);
            }
            Err(reason) => self.status = reason,
        }
    }

    fn shift_timing(&mut self, delta: i64) {
        match self.selected {
            Some(index) => {
                if self.document.shift_timing(index, delta as f64) {
                    self.refresh_editor();
                    self.status = self.tf(
                        "status.shifted_row",
                        &[
                            ("number", &(index + 1).to_string()),
                            ("delta", &delta.to_string()),
                        ],
                    );
                } else {
                    self.status = self.t("status.shift_out_of_range");
                }
            }
            None => self.status = self.t("status.select_row"),
        }
    }

    fn shift_all_timing(&mut self, delta: i64) {
        if self.document.shift_all_timing(delta as f64) {
            self.refresh_editor();
            self.status = self.tf("status.shifted_all", &[("delta", &delta.to_string())]);
        } else if self.document.paragraph_count() == 0 {
            self.status = self.t("status.no_rows_to_shift");
        } else {
            self.status = self.t("status.shift_out_of_range");
        }
    }

    /// Put the selected row's text and times back into the editor fields.
    fn refresh_editor(&mut self) {
        match self
            .selected
            .and_then(|index| self.document.paragraph(index))
        {
            Some(paragraph) => {
                self.editing = paragraph.text.clone();
                self.timing_start = time_code_text(&paragraph.start_time);
                self.timing_end = time_code_text(&paragraph.end_time);
            }
            None => {
                self.editing.clear();
                self.timing_start.clear();
                self.timing_end.clear();
            }
        }
    }

    fn apply_opened(&mut self, path: Option<PathBuf>) {
        match path {
            Some(path) => match Document::load(&path) {
                Ok(document) => {
                    self.document = document;
                    self.selected = None;
                    self.forget_ai_run();
                    self.forget_video_ocr_run();
                    self.forget_sync_run();
                    self.refresh_editor();
                    self.remember_recent(&path);
                    self.discard_recovery_for(Some(&path));
                    self.autosave_status.clear();
                    let opened_path = path.display().to_string();
                    let count = self.document.paragraph_count().to_string();
                    let format = self.document.format().name().to_string();
                    self.status = self.tf(
                        "status.opened",
                        &[
                            ("path", &opened_path),
                            ("count", &count),
                            ("format", &format),
                        ],
                    );
                }
                Err(error) => {
                    self.status = self.tf(
                        "status.could_not_open",
                        &[
                            ("path", &path.display().to_string()),
                            ("error", &error.to_string()),
                        ],
                    );
                }
            },
            None => self.status = self.t("status.open_cancelled"),
        }
    }

    fn apply_save_as(&mut self, path: PathBuf) {
        let previous = self.document.path().map(Path::to_path_buf);
        match self.document.save_as(&path) {
            Ok(()) => {
                if let Some(previous) = previous {
                    self.discard_recovery_for(Some(&previous));
                }
                self.discard_recovery_for(Some(&path));
                self.remember_recent(&path);
                self.autosave_status.clear();
                self.status = self.tf("status.saved_as", &[("path", &path.display().to_string())]);
            }
            Err(error) => self.status = describe(&error),
        }
    }

    /// Open a file from the recent list; a path that vanished is forgotten
    /// with an explanation rather than opening an empty window.
    fn open_recent(&mut self, path: PathBuf) {
        if !path.is_file() {
            self.recent.remove(&path);
            self.persist_recent();
            self.status = self.tf(
                "status.recent_removed",
                &[("path", &path.display().to_string())],
            );
            return;
        }
        self.apply_opened(Some(path));
    }

    fn clear_recent(&mut self) {
        if self.recent.clear() {
            self.persist_recent();
            self.status = self.t("status.recent_cleared");
        }
    }

    /// Move a path to the front of the recent list and persist it.
    fn remember_recent(&mut self, path: &Path) {
        if self.recent.record(path) {
            self.persist_recent();
        }
    }

    fn persist_recent(&mut self) {
        let Some(path) = self.recent_path.clone() else {
            return;
        };
        if let Err(error) = self.recent.save(&path) {
            self.status = self.tf(
                "recent.save_failed_status",
                &[
                    ("status", &self.status.clone()),
                    ("error", &error.to_string()),
                ],
            );
        }
    }

    /// Save the active preference set without touching the panel fields.
    fn persist_preferences(&mut self) {
        let Some(path) = self.preferences_path.clone() else {
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.preferences_error = self.tf("prefs.save_error", &[("error", &error.to_string())]);
            self.status = self.preferences_error.clone();
        }
    }

    /// Repair every timing and text finding the current rules describe.
    ///
    /// The repairs are applied as one undo step, the checks are recomputed from
    /// the repaired document, and the status line names what changed, what
    /// could not be repaired, or that the document was already clean.
    fn fix_issues(&mut self) {
        let rules = self.validation_rules();
        let before = validate_with(self.document.subtitle(), &rules);
        if before.is_empty() {
            self.status = self.t("status.nothing_to_repair");
            return;
        }
        let report: RepairReport = self.document.repair_issues(&rules);
        if report.is_empty() {
            self.status = self.tf(
                "status.issues_nothing_repairable",
                &[("count", &before.len().to_string())],
            );
            return;
        }
        self.refresh_editor();
        let mut status = self.tf(
            "status.repaired",
            &[("count", &report.applied_count().to_string())],
        );
        let unresolved = report.unresolved_count();
        if unresolved > 0 {
            status.push_str(&format!(
                "; {}",
                self.tf(
                    "status.issues_unrepaired",
                    &[("unresolved", &unresolved.to_string())],
                )
            ));
        }
        self.status = status;
    }

    /// Copy the live validation settings into the panel fields.
    fn reload_validation_fields(&mut self) {
        let validation = &self.preferences.validation;
        self.validation_strategy = validation.strategy();
        self.validation_cps = validation.max_characters_per_second.to_string();
        self.validation_line_length = validation.max_line_length.to_string();
        self.validation_lines = validation.max_lines.to_string();
        self.validation_min_duration = validation.min_duration_ms.to_string();
        self.validation_max_duration = validation.max_duration_ms.to_string();
        self.validation_gap = validation.min_gap_ms.to_string();
    }

    /// The rules the live checks use, with ASSA comment blocks ignored only
    /// when the open document is ASSA/SSA.
    fn validation_rules(&self) -> ValidationRules {
        self.preferences.validation.rules(self.document.is_asssa())
    }

    /// Validate every field, write the file, and apply the accepted values.
    fn save_preferences(&mut self) {
        let autosave_secs = match self.preferences_autosave.trim().parse::<u64>() {
            Ok(seconds) => seconds,
            Err(_) => {
                self.preferences_error = self.t("prefs.autosave_whole_number");
                return;
            }
        };
        let validation = match ValidationSettings::parse(
            self.validation_strategy,
            &ValidationFields {
                max_characters_per_second: &self.validation_cps,
                max_line_length: &self.validation_line_length,
                max_lines: &self.validation_lines,
                min_duration_ms: &self.validation_min_duration,
                max_duration_ms: &self.validation_max_duration,
                min_gap_ms: &self.validation_gap,
            },
        ) {
            Ok(validation) => validation,
            Err(error) => {
                self.preferences_error = self.localize_preferences_error(&error);
                return;
            }
        };
        let built = match Preferences::build_with_validation(
            self.dark,
            autosave_secs,
            &self.shortcut_edits,
            validation,
        ) {
            Ok(preferences) => preferences,
            Err(error) => {
                self.preferences_error = self.localize_preferences_error(&error);
                return;
            }
        };
        // The preferences panel owns theme, cadence and shortcuts; the AI
        // panel owns its own settings and saves them separately.
        let mut built = built;
        built.ai_endpoint = self.preferences.ai_endpoint.clone();
        built.ai_model = self.preferences.ai_model.clone();
        built.ai_credential_env = self.preferences.ai_credential_env.clone();
        built.ai_source = self.preferences.ai_source.clone();
        built.ai_target = self.preferences.ai_target.clone();
        built.ai_cloud_consent = self.preferences.ai_cloud_consent;
        built.ai_disclosure_acknowledged = self.preferences.ai_disclosure_acknowledged;
        built.ai_disclosure_provider = self.preferences.ai_disclosure_provider.clone();
        built.ai_disclosure_policy_version = self.preferences.ai_disclosure_policy_version;
        built.offline_mode = self.preferences.offline_mode;
        built.credential_source = self.preferences.credential_source;
        built.batch_output_dir = self.preferences.batch_output_dir.clone();
        built.batch_target = self.preferences.batch_target.clone();
        built.batch_overwrite = self.preferences.batch_overwrite;
        built.update_manifest_url = self.update_url.clone();
        built.update_channel = self.update_channel.as_str().to_string();
        built.update_trust_anchor = self.update_trust_anchor.clone();
        built.spell_language = self.spell_language.clone();
        built.spell_dictionary_folder = self.spell_folder.clone();
        built.spell_binary = self.spell_binary.clone();
        built.spell_remember_use_always = self.spell_remember_use_always;
        built.language = self.localization.current_language().code().to_string();
        let Some(path) = self.preferences_path.clone() else {
            self.preferences_error = self.t("error.preferences_unknown_dir");
            return;
        };
        if let Err(error) = built.save(&path) {
            self.preferences_error = self.tf("prefs.save_error", &[("error", &error.to_string())]);
            return;
        }
        self.autosave = Autosave::new(std::time::Duration::from_secs(built.autosave_secs));
        self.preferences_autosave = built.autosave_secs.to_string();
        self.shortcut_edits = built.shortcuts.clone();
        self.preferences = built;
        self.reload_validation_fields();
        self.preferences_error.clear();
        self.status = self.tf("prefs.saved", &[("path", &path.display().to_string())]);
    }

    /// Restore the defaults, apply them and write them when the location is
    /// known.
    fn reset_preferences(&mut self) {
        self.preferences = Preferences::default();
        self.dark = self.preferences.dark;
        self.autosave = Autosave::new(std::time::Duration::from_secs(
            self.preferences.autosave_secs,
        ));
        self.preferences_autosave = self.preferences.autosave_secs.to_string();
        self.shortcut_edits = self.preferences.shortcuts.clone();
        self.ai_endpoint = self.preferences.ai_endpoint.clone();
        self.ai_model = self.preferences.ai_model.clone();
        self.ai_credential_env = self.preferences.ai_credential_env.clone();
        self.ai_source = self.preferences.ai_source.clone();
        self.ai_target = self.preferences.ai_target.clone();
        self.ai_cloud_consent = self.preferences.ai_cloud_consent;
        self.ai_disclosure_acknowledged = self
            .preferences
            .disclosure_acknowledged_for(&self.preferences.ai_endpoint);
        self.offline_mode = self.preferences.offline_mode;
        self.credential_source = self.preferences.credential_source;
        // Reset localization to English (default)
        self.localization.set_language(Language::En);
        self.reload_validation_fields();
        self.preferences_error.clear();
        match self.preferences_path.clone() {
            Some(path) => match self.preferences.save(&path) {
                Ok(()) => self.status = self.t("prefs.defaults_restored"),
                Err(error) => {
                    self.preferences_error = self.tf(
                        "prefs.defaults_save_error",
                        &[("error", &error.to_string())],
                    );
                    self.status = self.preferences_error.clone();
                }
            },
            None => {
                self.status = self.t("prefs.defaults_session_only");
            }
        }
        self.batch_output_dir = self.preferences.batch_output_dir.clone();
        self.batch_target = self.preferences.batch_target.clone();
        self.batch_overwrite = self.preferences.batch_overwrite;
        self.update_url = self.preferences.update_manifest_url.clone();
        self.update_channel = updater::Channel::parse(&self.preferences.update_channel)
            .unwrap_or(updater::Channel::Stable);
        self.update_trust_anchor = self.preferences.update_trust_anchor.clone();
        self.spell_language = self.preferences.spell_language.clone();
        self.spell_folder = self.preferences.spell_dictionary_folder.clone();
        self.spell_binary = self.preferences.spell_binary.clone();
        self.spell_remember_use_always = self.preferences.spell_remember_use_always;
    }

    /// Add the files the native dialog returns, keeping the queue unique.
    fn batch_add_files(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(self.t("filter.subtitles"), DIALOG_SUBTITLE_EXTENSIONS)
            .set_title(self.t("dialog.batch_inputs"))
            .pick_files();
        let Some(paths) = picked else {
            self.status = self.t("batch.cancelled");
            return self.focus_after_dialog(saved);
        };
        for path in paths {
            if !self.batch_inputs.contains(&path) {
                self.batch_inputs.push(path);
            }
        }
        self.focus_after_dialog(saved)
    }

    /// Pick the folder batch outputs go into.
    fn batch_choose_output_dir(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        match rfd::FileDialog::new()
            .set_title(self.t("dialog.batch_output"))
            .pick_folder()
        {
            Some(path) => self.batch_output_dir = path.display().to_string(),
            None => self.status = self.t("batch.cancelled"),
        }
        self.focus_after_dialog(saved)
    }

    /// Validate the panel, persist its defaults, and start the background run.
    ///
    /// Planning runs in the background with the conversion: it touches the
    /// filesystem for every input, which must not happen on the UI thread.
    fn start_batch(&mut self) -> Task<Message> {
        if self.batch_busy {
            return Task::none();
        }
        if self.batch_inputs.is_empty() {
            self.batch_error = self.t("batch.no_inputs_error");
            self.status = self.batch_error.clone();
            return Task::none();
        }
        let output_dir = self.batch_output_dir.trim().to_string();
        if output_dir.is_empty() {
            self.batch_error = self.t("batch.no_output");
            self.status = self.batch_error.clone();
            return Task::none();
        }
        // The panel's fields are the batch defaults from now on: a run writes
        // them to the preferences first, so the next session opens with the
        // same folder, format and overwrite choice.
        self.preferences.batch_output_dir = output_dir.clone();
        self.preferences.batch_target = self.batch_target.trim().to_string();
        self.preferences.batch_overwrite = self.batch_overwrite;
        self.persist_preferences();

        self.batch_generation = self.batch_generation.wrapping_add(1);
        let generation = self.batch_generation;
        self.batch_busy = true;
        self.batch_error.clear();
        self.batch_report = None;
        let inputs = self.batch_inputs.clone();
        let target = BatchTarget::parse(&self.batch_target);
        let overwrite = self.batch_overwrite;
        self.status = self.tf("batch.running", &[("count", &inputs.len().to_string())]);
        let task_error = self.t("error.task_batch");
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    batch::run_plan(
                        &inputs,
                        std::path::Path::new(&output_dir),
                        &target,
                        overwrite,
                    )
                })
                .await
                .unwrap_or_else(|error| {
                    Err(BatchError::Task(blocking_task_error(&task_error, error)))
                })
            },
            move |result| Message::BatchFinished(generation, result),
        )
    }

    /// Apply a finished run, unless a newer one has started since.
    fn batch_finished(&mut self, generation: u64, result: Result<BatchReport, BatchError>) {
        if generation != self.batch_generation {
            return;
        }
        self.batch_busy = false;
        match result {
            Ok(report) => {
                self.batch_error.clear();
                self.status = self.tf(
                    "batch.report_summary",
                    &[
                        ("converted", &report.converted().to_string()),
                        ("skipped", &report.skipped().to_string()),
                        ("failed", &report.failed().to_string()),
                    ],
                );
                self.batch_report = Some(report);
            }
            Err(error) => {
                let error = self.localize_batch_error(&error);
                self.batch_error = error.clone();
                self.status = error;
            }
        }
    }

    /// Resolve a planning error through the catalogue.
    fn localize_batch_error(&self, error: &BatchError) -> String {
        match error {
            BatchError::NoInputs => self.t("batch.no_inputs_error"),
            BatchError::NotAFile(path) => {
                self.tf("batch.not_a_file", &[("path", &path.display().to_string())])
            }
            BatchError::NoExtension(path) => self.tf(
                "batch.no_extension",
                &[("path", &path.display().to_string())],
            ),
            BatchError::UnknownFormat(spec) => self.tf("batch.unknown_format", &[("format", spec)]),
            BatchError::OutputNotDirectory(path) => self.tf(
                "batch.output_not_directory",
                &[("path", &path.display().to_string())],
            ),
            BatchError::Collision {
                output,
                first,
                second,
            } => self.tf(
                "batch.collision",
                &[
                    ("output", &output.display().to_string()),
                    ("first", &first.display().to_string()),
                    ("second", &second.display().to_string()),
                ],
            ),
            BatchError::Task(error) => self.tf("batch.task_error", &[("error", error)]),
        }
    }

    /// One report line, in the current UI language.
    fn batch_outcome_line(&self, outcome: &BatchOutcome) -> String {
        match outcome {
            BatchOutcome::Converted {
                input,
                output,
                cues,
            } => self.tf(
                "batch.outcome_converted",
                &[
                    ("input", &input.display().to_string()),
                    ("output", &output.display().to_string()),
                    ("cues", &cues.to_string()),
                ],
            ),
            BatchOutcome::Skipped {
                input,
                output,
                reason,
            } => match reason {
                BatchSkip::OutputExists => self.tf(
                    "batch.outcome_skipped_exists",
                    &[
                        ("input", &input.display().to_string()),
                        ("output", &output.display().to_string()),
                    ],
                ),
                BatchSkip::SameFile => self.tf(
                    "batch.outcome_skipped_same_file",
                    &[("input", &input.display().to_string())],
                ),
            },
            BatchOutcome::Failed { input, reason, .. } => {
                let input = input.display().to_string();
                match reason {
                    BatchFailure::Read(error) => self.tf(
                        "batch.outcome_failed_read",
                        &[("input", &input), ("error", error)],
                    ),
                    BatchFailure::NotDetected => {
                        self.tf("batch.outcome_failed_not_detected", &[("input", &input)])
                    }
                    BatchFailure::Load { format, message } => self.tf(
                        "batch.outcome_failed_load",
                        &[("input", &input), ("format", format), ("error", message)],
                    ),
                    BatchFailure::Save { format, message } => self.tf(
                        "batch.outcome_failed_save",
                        &[("input", &input), ("format", format), ("error", message)],
                    ),
                    BatchFailure::Write(error) => self.tf(
                        "batch.outcome_failed_write",
                        &[("input", &input), ("error", error)],
                    ),
                }
            }
        }
    }

    /// Forget a translation that belongs to a document that is no longer open.
    ///
    /// The generation bump makes a result already in flight harmless even if it
    /// arrives after the new document has loaded.
    fn forget_ai_run(&mut self) {
        self.cancel_ai_run();
        self.ai_applied = 0;
        self.ai_error.clear();
    }

    /// Stop the translation in flight, whichever backend is running it.
    fn cancel_ai_run(&mut self) {
        self.ai_generation = self.ai_generation.wrapping_add(1);
        self.ai_busy = false;
        self.ai_selection = None;
        self.ai_sources.clear();
        if let Some(cancel) = self.ai_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(cancel) = self.ai_local_cancel.take() {
            cancel.cancel();
        }
    }

    /// Forget a video-OCR pass that belongs to a document or media file that
    /// is no longer open.
    ///
    /// The generation bump makes a result already in flight harmless even if it
    /// arrives after the new document or media has loaded; the cancel stops the
    /// ffmpeg or Tesseract child that would produce it.
    fn forget_video_ocr_run(&mut self) {
        self.ocr_video_generation = self.ocr_video_generation.wrapping_add(1);
        self.ocr_video_busy = false;
        self.ocr_video_error.clear();
        self.ocr_video_summary.clear();
        self.ocr_video_sources.clear();
        if let Some(cancel) = self.ocr_video_cancel.take() {
            cancel.cancel();
        }
    }

    /// Store the typed token in the OS credential store.
    ///
    /// The keyring is a blocking OS call, so the write runs on the blocking
    /// pool: a run that holds an async worker for a keychain round trip would
    /// stall every other task on it. The token is cleared from the field when
    /// the store answers, whichever way it answers.
    fn store_token(&mut self) -> Task<Message> {
        let reference = self.ai_credential_env.trim().to_string();
        let token = self.ai_token.clone();
        if reference.is_empty() || token.trim().is_empty() {
            // The incomplete cases are answered without touching the store,
            // so there is nothing to move off the executor for.
            let status =
                self.localize_credential_status(&translate::store_token(&reference, &token));
            self.ai_credential_status = status.clone();
            self.status = status;
            return Task::none();
        }
        let localization = self.localization.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || translate::store_token(&reference, &token))
                    .await
                    .unwrap_or_else(|error| {
                        let message = error.to_string();
                        localization.t_with(
                            &MessageId::new("error.credential_store"),
                            &[("error", &message)],
                        )
                    })
            },
            Message::TokenOperationFinished,
        )
    }

    /// Remove the token the OS credential store holds for this reference.
    fn remove_token(&mut self) -> Task<Message> {
        let reference = self.ai_credential_env.trim().to_string();
        if reference.is_empty() {
            self.ai_credential_status = self.t("credential.missing_reference");
            self.status = self.ai_credential_status.clone();
            return Task::none();
        }
        let localization = self.localization.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || translate::remove_token(&reference))
                    .await
                    .unwrap_or_else(|error| {
                        let message = error.to_string();
                        localization.t_with(
                            &MessageId::new("error.credential_store"),
                            &[("error", &message)],
                        )
                    })
            },
            Message::TokenOperationFinished,
        )
    }

    /// Start a gated translation of the whole document or one cue.
    ///
    /// The panel's fields become the configuration at the moment the run
    /// starts, so editing them while the task runs cannot change what it sends.
    fn start_translation(&mut self, selection: Option<usize>) -> Task<Message> {
        if self.ai_busy {
            self.status = self.t("ai.already_running");
            return Task::none();
        }
        let subtitle = match selection {
            Some(index) => {
                let Some(paragraph) = self.document.paragraph(index) else {
                    self.ai_error = self.t("ai.needs_selection");
                    self.status = self.ai_error.clone();
                    return Task::none();
                };
                core::Subtitle::new(vec![paragraph.clone()])
            }
            None => self.document.subtitle().clone(),
        };
        if subtitle.paragraphs.is_empty() {
            self.ai_error = self.t("ai.no_cues");
            self.status = self.ai_error.clone();
            return Task::none();
        }
        let config = TranslationConfig {
            provider: self.ai_provider,
            endpoint: self.ai_endpoint.clone(),
            model: self.ai_model.clone(),
            llama_binary: self.ai_llama_binary.clone(),
            llama_model: self.ai_llama_model.clone(),
            credential_env: self.ai_credential_env.clone(),
            source: self.ai_source.clone(),
            target: self.ai_target.clone(),
            allow_cloud: self.ai_cloud_consent,
            disclosure_acknowledged: self.ai_disclosure_acknowledged,
            offline_mode: self.offline_mode,
            credential_source: self.credential_source,
        };
        if let Err(error) = translate::validate(&subtitle, &config) {
            self.ai_error = self.localize_translate_error(&error.to_string());
            self.status = self.tf(
                "translation.not_started",
                &[("error", &self.ai_error.clone())],
            );
            return Task::none();
        }
        self.ai_busy = true;
        self.ai_error.clear();
        self.ai_applied = 0;
        self.ai_selection = selection;
        self.ai_sources = subtitle
            .paragraphs
            .iter()
            .enumerate()
            .map(|(index, paragraph)| {
                let index = selection.unwrap_or(index);
                (index, paragraph.text.clone())
            })
            .collect();
        self.ai_generation = self.ai_generation.wrapping_add(1);
        let generation = self.ai_generation;
        let scope = if selection.is_some() {
            self.t("ai.scope_selection")
        } else {
            self.tf(
                "ai.scope_cues",
                &[("count", &subtitle.paragraphs.len().to_string())],
            )
        };
        self.status = self.tf(
            "translation.running",
            &[("scope", &scope), ("target", &config.target)],
        );
        if config.provider == TranslationProviderKind::Local {
            let cancel = core::Cancel::new();
            self.ai_local_cancel = Some(cancel.clone());
            self.ai_cancel = None;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        translate::translate_cues_local(&subtitle, &config, Some(cancel))
                            .map_err(|error| error.to_string())
                    })
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()))
                },
                move |result| Message::AiFinished(generation, result),
            );
        }
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.ai_cancel = Some(cancel.clone());
        self.ai_local_cancel = None;
        Task::perform(
            async move {
                translate::translate_cues_with_cancel(
                    &subtitle,
                    &config,
                    std::sync::Arc::new(translate::EnvCredentials),
                    Some(cancel),
                )
                .await
                .map_err(|error| error.to_string())
            },
            move |result| Message::AiFinished(generation, result),
        )
    }

    /// Apply a finished translation as one undo step, ignoring a stale run.
    fn ai_finished(
        &mut self,
        generation: u64,
        result: Result<TranslationReport, String>,
    ) -> Task<Message> {
        if generation != self.ai_generation {
            return Task::none();
        }
        self.ai_busy = false;
        self.ai_cancel = None;
        self.ai_local_cancel = None;
        let in_workspace = self.workspace_active_stage() == Some(workspace::Stage::Translate);
        let sources = std::mem::take(&mut self.ai_sources);
        match result {
            Ok(mut report) => {
                if let Some(selected) = self.ai_selection {
                    report.translations = report
                        .translations
                        .into_iter()
                        .next()
                        .map(|(_, text)| vec![(selected, text)])
                        .unwrap_or_default();
                }
                let requested = report.translations.len();
                report.translations.retain(|(index, _)| {
                    sources.iter().any(|(source_index, source_text)| {
                        source_index == index
                            && self
                                .document
                                .paragraph(*index)
                                .is_some_and(|paragraph| paragraph.text == *source_text)
                    })
                });
                let skipped = requested.saturating_sub(report.translations.len());
                let changed = self.document.replace_texts(&report.translations);
                self.refresh_editor();
                self.ai_applied = changed;
                self.status = if changed == 0 && skipped > 0 {
                    self.tf(
                        "translation.cues_changed_now",
                        &[("skipped", &skipped.to_string())],
                    )
                } else if skipped > 0 {
                    self.tf(
                        "translation.edited_during_run",
                        &[
                            ("changed", &changed.to_string()),
                            ("model", &report.model),
                            ("skipped", &skipped.to_string()),
                        ],
                    )
                } else if changed == 0 {
                    self.t("translation.no_changes")
                } else {
                    self.tf(
                        "translation.report",
                        &[("changed", &changed.to_string()), ("model", &report.model)],
                    )
                };
                if in_workspace {
                    return self.advance_workspace();
                }
            }
            Err(error) => {
                self.ai_error = self.localize_translate_error(&error);
                self.status = self.tf("translation.failed", &[("error", &self.ai_error.clone())]);
                if in_workspace {
                    let error = self.ai_error.clone();
                    self.fail_workspace(error);
                }
            }
        }
        Task::none()
    }

    /// Write the disclosure acknowledgement, or its withdrawal, now.
    ///
    /// A separate write rather than part of `save_ai_settings`, because the
    /// acknowledgement is the user's own act and the other panel fields are
    /// not: a user who ticks the disclosure box and then navigates away has
    /// still made the decision that box records.
    fn persist_disclosure(&mut self) {
        if !self.ai_disclosure_acknowledged {
            self.preferences.ai_disclosure_acknowledged = false;
            self.preferences.ai_disclosure_provider.clear();
            self.preferences.ai_disclosure_policy_version = 0;
        } else {
            let endpoint = self.ai_endpoint.trim().to_string();
            self.preferences.acknowledge_disclosure(&endpoint);
        }
        let Some(path) = self.preferences_path.clone() else {
            self.preferences_error = self.t("error.disclosure_unknown_dir");
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.preferences_error =
                self.tf("ai.disclosure_save_error", &[("error", &error.to_string())]);
        }
    }

    /// Validate and write the AI panel fields without touching the other
    /// preference fields.
    fn save_ai_settings(&mut self) {
        let mut preferences = self.preferences.clone();
        preferences.ai_provider = self.ai_provider;
        preferences.ai_endpoint = self.ai_endpoint.clone();
        preferences.ai_model = self.ai_model.clone();
        preferences.ai_llama_binary = self.ai_llama_binary.clone();
        preferences.ai_llama_model = self.ai_llama_model.clone();
        preferences.ai_credential_env = self.ai_credential_env.clone();
        preferences.ai_source = self.ai_source.clone();
        preferences.ai_target = self.ai_target.clone();
        preferences.ai_cloud_consent = self.ai_cloud_consent;
        if self.ai_disclosure_acknowledged {
            // The acknowledgement records the provider it was made about and
            // the policy version it was made under.
            let endpoint = preferences.ai_endpoint.clone();
            preferences.acknowledge_disclosure(&endpoint);
        } else {
            preferences.ai_disclosure_acknowledged = false;
            preferences.ai_disclosure_provider.clear();
            preferences.ai_disclosure_policy_version = 0;
        }
        let preferences = preferences.sanitized();
        self.ai_provider = preferences.ai_provider;
        self.ai_endpoint = preferences.ai_endpoint.clone();
        self.ai_model = preferences.ai_model.clone();
        self.ai_llama_binary = preferences.ai_llama_binary.clone();
        self.ai_llama_model = preferences.ai_llama_model.clone();
        self.ai_credential_env = preferences.ai_credential_env.clone();
        self.ai_source = preferences.ai_source.clone();
        self.ai_target = preferences.ai_target.clone();
        self.ai_cloud_consent = preferences.ai_cloud_consent;
        self.preferences = preferences;
        let Some(path) = self.preferences_path.clone() else {
            self.ai_error = self.t("ai.config_dir_unknown");
            self.status = self.ai_error.clone();
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.ai_error = self.tf("ai.save_error", &[("error", &error.to_string())]);
            self.status = self.ai_error.clone();
            return;
        }
        self.ai_error.clear();
        self.status = self.tf("ai.saved", &[("path", &path.display().to_string())]);
    }

    /// Refresh the recovery list from the store.
    fn refresh_recoveries(&mut self) {
        self.recoveries = self
            .recovery
            .as_ref()
            .map(RecoveryStore::list)
            .unwrap_or_default();
    }

    /// Remove the snapshot of `source`, if one exists.
    fn discard_recovery_for(&mut self, source: Option<&Path>) {
        let Some(store) = self.recovery.clone() else {
            return;
        };
        for entry in &self.recoveries {
            let Ok(meta) = store.metadata(entry) else {
                continue;
            };
            let matches = match (source, meta.original_path().as_deref()) {
                (Some(source), Some(original)) => source == original,
                (None, None) => true,
                _ => false,
            };
            if matches {
                let _ = store.remove(entry);
            }
        }
        self.refresh_recoveries();
    }

    /// The autosave clock: snapshot a dirty document once per interval.
    fn autosave_tick(&mut self) {
        if !self.document.is_dirty() {
            return;
        }
        let now = Instant::now();
        if !self.autosave.due(now) {
            return;
        }
        self.autosave.mark(now);
        self.write_draft();
    }

    fn write_draft(&mut self) {
        let Some(store) = self.recovery.clone() else {
            return;
        };
        let bytes = match self.document.serialize_for_recovery() {
            Ok(bytes) => bytes,
            Err(error) => {
                self.autosave_status = self.tf(
                    "status.autosave_failed_error",
                    &[("error", &error.to_string())],
                );
                return;
            }
        };
        let meta = RecoveryMeta {
            original: self
                .document
                .path()
                .and_then(|path| path.to_str())
                .map(str::to_string),
            format: self.document.format().name().to_string(),
            extension: self.document.format().extension().to_string(),
            binary: self.document.is_binary(),
        };
        match store.snapshot(self.document.path(), &bytes, &meta) {
            Ok(_) => {
                self.autosave_status = self.t("status.autosave_draft");
                self.refresh_recoveries();
            }
            Err(error) => {
                self.autosave_status = self.t("status.autosave_failed");
                self.status = self.tf("status.autosave_error", &[("error", &error.to_string())]);
            }
        }
    }

    fn restore_draft(&mut self) {
        let Some(store) = self.recovery.clone() else {
            self.status = self.t("error.recovery_unavailable");
            return;
        };
        let Some(entry) = self.recoveries.first().cloned() else {
            self.status = self.t("status.no_draft");
            return;
        };
        let (meta, bytes) = match store.read(&entry) {
            Ok(read) => read,
            Err(error) => {
                self.status = self.tf("status.draft_read_error", &[("error", &error.to_string())]);
                return;
            }
        };
        let document = match Document::from_recovery(
            meta.original_path(),
            &meta.format,
            &meta.extension,
            meta.binary,
            &bytes,
        ) {
            Ok(document) => document,
            Err(error) => {
                self.status = self.tf(
                    "status.draft_restore_error",
                    &[("error", &error.to_string())],
                );
                return;
            }
        };
        let name = document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.t("app.untitled"));
        self.document = document;
        self.selected = None;
        self.forget_ai_run();
        self.forget_video_ocr_run();
        self.forget_sync_run();
        self.refresh_editor();
        let _ = store.remove(&entry);
        self.refresh_recoveries();
        self.autosave_status.clear();
        self.status = self.tf("status.draft_restored", &[("name", &name)]);
    }

    fn discard_drafts(&mut self) {
        let Some(store) = self.recovery.clone() else {
            self.status = self.t("error.recovery_unavailable");
            return;
        };
        match store.clear() {
            Ok(count) => {
                self.refresh_recoveries();
                self.autosave_status.clear();
                self.status = self.tf("status.discarded_drafts", &[("count", &count.to_string())]);
            }
            Err(error) => {
                self.status = self.tf(
                    "status.draft_discard_error",
                    &[("error", &error.to_string())],
                );
            }
        }
    }

    /// Ask for a media file, then analyse it off the render thread.
    fn open_media(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(
                self.t("filter.media"),
                &[
                    "mp4", "m4v", "mkv", "mov", "webm", "avi", "wmv", "flv", "m4a", "mp3", "wav",
                    "flac", "ogg", "opus", "aac",
                ],
            )
            .set_title(self.t("dialog.open_media"))
            .pick_file();
        let Some(path) = picked else {
            self.status = self.t("error.media_cancelled");
            return self.focus_after_dialog(saved);
        };
        let restore = self.focus_after_dialog(saved);
        Task::batch(vec![restore, self.analyse_media(path)])
    }

    /// Cancel the tool task running in this slot and arm a fresh flag.
    ///
    /// A task a user supersedes - opening another file, seeking again, starting
    /// another recognition - cancels the child it started instead of leaving
    /// ffmpeg or Tesseract to finish work nobody will read. The flag the
    /// previous task held dies with this slot, so a finished task's handle
    /// cancels nothing.
    fn replace_cancel(slot: &mut Option<Cancel>) -> Cancel {
        if let Some(previous) = slot.take() {
            previous.cancel();
        }
        let cancel = Cancel::new();
        *slot = Some(cancel.clone());
        cancel
    }

    /// Start background analysis of one media file.
    fn analyse_media(&mut self, path: PathBuf) -> Task<Message> {
        self.forget_video_ocr_run();
        self.forget_sync_run();
        // The transport reads the file being replaced: shut it down first.
        self.close_playback();
        self.media_busy = true;
        self.media_error.clear();
        self.media_preview_error.clear();
        self.media_generation = self.media_generation.wrapping_add(1);
        let generation = self.media_generation;
        self.show_media = true;
        self.show_ocr = false;
        self.show_speech = false;
        self.show_preferences = false;
        self.show_ai = false;
        self.show_batch = false;
        self.show_workspace = false;
        self.show_update_center = false;
        self.show_spellcheck = false;
        self.status = self.tf(
            "media.analysing_path",
            &[("path", &path.display().to_string())],
        );
        let task_error = self.t("error.task_media_analysis");
        let cancel = Self::replace_cancel(&mut self.media_cancel);
        Task::perform(
            async move {
                // ffprobe is an external process: a blocking call on an async
                // worker would stall every other task sharing it, so it runs
                // on the blocking pool where a long probe belongs.
                tokio::task::spawn_blocking(move || media::load_media(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::MediaLoaded(generation, result),
        )
    }

    fn media_loaded(
        &mut self,
        generation: u64,
        result: Result<MediaAsset, String>,
    ) -> Task<Message> {
        if generation != self.media_generation {
            return Task::none();
        }
        self.media_busy = false;
        match result {
            Ok(asset) => {
                let name = asset.display_name();
                let summary = self.media_summary(&asset);
                let duration = asset.duration_ms();
                let has_video = asset.video.is_some();
                let note = asset.notes.first().map(|note| self.media_note(note));
                self.media_tracks_error.clear();
                self.media_extract_status.clear();
                // The previous file's tracks and keyframes are dropped before
                // the new file's listings land, so a panel never shows what
                // another media file held.
                self.media_tracks.clear();
                self.media_keyframes.clear();
                self.media_sweep.clear();
                let track_listing = self.list_media_tracks(&asset.path);
                let keyframe_listing = self.list_media_keyframes(&asset.path);
                self.media = Some(asset);
                self.media_error.clear();
                self.media_preview = None;
                self.media_preview_error.clear();
                self.media_position_ms = self
                    .selected
                    .and_then(|index| self.document.paragraph(index))
                    .map(|paragraph| media::seek_time(&paragraph.start_time, duration))
                    .unwrap_or(0.0);
                self.status = match note {
                    Some(note) => self.tf(
                        "media.loaded_with_note",
                        &[("name", &name), ("summary", &summary), ("note", &note)],
                    ),
                    None => self.tf("media.loaded", &[("name", &name), ("summary", &summary)]),
                };
                let mut tasks = vec![track_listing];
                if has_video {
                    tasks.insert(0, self.preview_at(self.media_position_ms));
                    tasks.push(keyframe_listing);
                }
                Task::batch(tasks)
            }
            Err(error) => {
                // A failed load leaves no panel state behind: the tracks and
                // keyframes of the file that failed are not the file's.
                self.media = None;
                self.media_tracks.clear();
                self.media_keyframes.clear();
                self.media_sweep.clear();
                self.media_tracks_error.clear();
                self.media_extract_status.clear();
                self.media_preview = None;
                self.media_error = self.localize_media_error(&error);
                self.status = self.tf("media.error", &[("error", &self.media_error.clone())]);
                Task::none()
            }
        }
    }

    /// Ask ffprobe what the loaded media holds.
    ///
    /// The listing runs on the blocking pool like every other external process
    /// this shell starts, and it is a task rather than a synchronous call in
    /// `media_loaded` so opening a file stays responsive.
    fn list_media_tracks(&mut self, path: &std::path::Path) -> Task<Message> {
        let path = path.to_path_buf();
        let generation = self.media_generation;
        let task_error = self.t("error.task_track_listing");
        let cancel = Self::replace_cancel(&mut self.tracks_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || media::list_tracks(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::MediaTracksLoaded(generation, result),
        )
    }

    /// List the video's keyframe positions.
    ///
    /// A keyframe list is what makes a seek instant - the demuxer starts
    /// decoding from the nearest one - and the panel shows the count so a user
    /// can see the file's seek granularity without running ffprobe themselves.
    fn list_media_keyframes(&mut self, path: &std::path::Path) -> Task<Message> {
        let path = path.to_path_buf();
        let generation = self.media_generation;
        let task_error = self.t("error.task_keyframe_listing");
        let cancel = Self::replace_cancel(&mut self.keyframes_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || media::keyframes(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::MediaKeyframesLoaded(generation, result),
        )
    }

    /// Sweep the listed keyframes into bounded cue-start proposals.
    ///
    /// The sweep is arithmetic over a list ffprobe already produced in the
    /// background, so it runs here: there is no child process to cancel and
    /// no I/O to block. The proposals remember the media generation, and the
    /// accept path checks it, so a sweep from a file the user has since
    /// replaced can never be inserted. No frames are extracted - a proposal
    /// is a position to review, not a picture.
    fn sweep_keyframes(&mut self) {
        if self.media.is_none() {
            self.status = self.t("sweep.needs_media");
            return;
        }
        if self.media_keyframes.is_empty() {
            self.status = self.t("sweep.no_keyframes");
            return;
        }
        match media::sweep_proposals(&self.media_keyframes, &media::sweep_bounds()) {
            Ok(proposals) if proposals.is_empty() => {
                self.media_sweep.clear();
                self.status = self.t("sweep.no_proposals");
            }
            Ok(proposals) => {
                let count = proposals.len();
                self.media_sweep = proposals;
                self.sweep_generation = self.media_generation;
                self.status = self.tf("sweep.proposed", &[("count", &count.to_string())]);
            }
            Err(error) => {
                self.media_sweep.clear();
                self.status = self.tf("sweep.failed", &[("error", &error)]);
            }
        }
    }

    /// Clear the sweep's proposals; nothing to clear is a no-op.
    fn dismiss_sweep(&mut self) {
        if self.media_sweep.is_empty() {
            return;
        }
        self.media_sweep.clear();
        self.status = self.t("sweep.dismissed");
    }

    /// Insert every proposal as a cue, in one undo step.
    ///
    /// The proposals are only inserted while the media that produced them is
    /// still open: opening another file clears them, and the generation check
    /// covers a proposal that raced the clear.
    fn accept_sweep(&mut self) {
        if self.media_sweep.is_empty() {
            self.status = self.t("sweep.nothing_to_accept");
            return;
        }
        if self.media.is_none() || self.sweep_generation != self.media_generation {
            self.media_sweep.clear();
            self.status = self.t("sweep.stale");
            return;
        }
        let count = self.media_sweep.len();
        let times = self.media_sweep.clone();
        match self.document.insert_swept_cues(None, &times) {
            Some(index) => {
                self.media_sweep.clear();
                self.selected = Some(index);
                self.refresh_editor();
                self.status = self.tf("sweep.accepted", &[("count", &count.to_string())]);
            }
            None => {
                self.media_sweep.clear();
                self.status = self.t("sweep.nothing_to_accept");
            }
        }
    }

    /// Extract an embedded subtitle track to a file beside the media.
    fn extract_subtitle_track(&mut self, stream_index: u32) -> Task<Message> {
        let Some(asset) = self.media.as_ref() else {
            return Task::none();
        };
        let path = asset.path.clone();
        self.media_extract_status =
            self.tf("media.extracting", &[("index", &stream_index.to_string())]);
        let task_error = self.t("error.task_extraction");
        let cancel = Self::replace_cancel(&mut self.media_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    media::extract_track(&path, stream_index, None, &cancel)
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            Message::SubtitleTrackExtracted,
        )
    }

    /// Move the timeline to the selected cue and preview its still frame.
    fn seek_to_selected_cue(&mut self) -> Task<Message> {
        let Some(asset) = self.media.as_ref() else {
            return Task::none();
        };
        let duration = asset.duration_ms();
        let has_video = asset.video.is_some();
        let position = self
            .selected
            .and_then(|index| media::cue_start_ms(self.document.subtitle(), index))
            .map(|start| {
                if duration > 0.0 {
                    start.min(duration)
                } else {
                    start
                }
            })
            .unwrap_or(self.media_position_ms);
        self.media_position_ms = position;
        if self.playback.is_some() {
            self.seek_playback(position);
            Task::none()
        } else if has_video {
            self.preview_at(position)
        } else {
            Task::none()
        }
    }

    /// Start or pause the transport for the loaded media.
    ///
    /// The first press opens the transport at the timeline's position; later
    /// presses toggle. Opening and toggling only send commands to the engine's
    /// supervisor, so nothing here touches the render thread's time.
    fn toggle_playback(&mut self) {
        let Some(asset) = self.media.as_ref() else {
            return;
        };
        if self.playback.is_none() {
            let duration = asset.duration_ms();
            let has_video = asset.video.is_some();
            match media::MediaPlayback::open(&asset.path, duration, has_video) {
                Ok(player) => {
                    // Start where the timeline stands, not at zero.
                    player.seek(self.media_position_ms);
                    self.playback = Some(player);
                    self.playback_error.clear();
                }
                Err(error) => {
                    self.playback_error = error;
                    return;
                }
            }
        }
        let Some(player) = self.playback.as_ref() else {
            return;
        };
        if player.state() == audio_engine::PlaybackState::Playing {
            player.pause();
        } else {
            player.play();
        }
        self.playback_state = player.state();
    }

    /// Stop the transport and put the timeline back at the start.
    fn stop_playback(&mut self) {
        let Some(player) = self.playback.as_ref() else {
            return;
        };
        player.stop();
        self.playback_state = player.state();
        self.media_position_ms = 0.0;
        self.media_scrubbing = false;
    }

    /// Drop the transport; its supervisor shuts the workers down in the
    /// background.
    fn close_playback(&mut self) {
        self.playback = None;
        self.playback_state = audio_engine::PlaybackState::Stopped;
        self.playback_error.clear();
        self.media_scrubbing = false;
    }

    /// Move the running transport to a position.
    fn seek_playback(&mut self, position_ms: f64) {
        if let Some(player) = self.playback.as_ref() {
            player.seek(position_ms);
            self.playback_state = player.state();
        }
    }

    /// One transport tick: draw the newest frame, follow the clock, surface a
    /// worker error. Every call is a cheap read; no decode happens here.
    fn playback_tick(&mut self) {
        let Some(player) = self.playback.as_ref() else {
            return;
        };
        if let Some(frame) = player.take_frame()
            && frame.is_well_formed()
        {
            self.media_preview = Some(ImageHandle::from_rgba(
                frame.width,
                frame.height,
                frame.pixels,
            ));
            self.media_preview_error.clear();
        }
        if !self.media_scrubbing {
            self.media_position_ms = player.position_ms();
        }
        self.playback_state = player.state();
        if let Some(error) = player.take_error() {
            self.playback_error = error;
            self.status = self.playback_error.clone();
        }
    }

    /// Extract a still frame without borrowing the whole media asset.
    fn preview_at(&mut self, time_ms: f64) -> Task<Message> {
        let Some(asset) = self.media.as_ref() else {
            return Task::none();
        };
        if asset.video.is_none() {
            return Task::none();
        }
        let path = asset.path.clone();
        let duration = asset.duration_ms();
        let time_ms = if duration > 0.0 {
            time_ms.clamp(0.0, duration)
        } else {
            time_ms.max(0.0)
        };
        self.media_position_ms = time_ms;
        self.media_preview_error.clear();
        self.preview_generation = self.preview_generation.wrapping_add(1);
        let generation = self.preview_generation;
        let task_error = self.t("error.task_frame_extraction");
        let cancel = Self::replace_cancel(&mut self.preview_cancel);
        Task::perform(
            async move {
                // ffmpeg is an external process; see the analysis path above.
                tokio::task::spawn_blocking(move || {
                    media::load_preview_path(&path, time_ms, &cancel)
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::PreviewLoaded(generation, result),
        )
    }

    fn preview_loaded(&mut self, generation: u64, result: Result<video_engine::Frame, String>) {
        if generation != self.preview_generation {
            return;
        }
        match result {
            Ok(frame) if frame.is_well_formed() => {
                self.media_preview = Some(ImageHandle::from_rgba(
                    frame.width,
                    frame.height,
                    frame.pixels,
                ));
                self.media_preview_error.clear();
                self.status = self.tf(
                    "media.preview_at",
                    &[("time", &media::format_time(frame.time_ms))],
                );
            }
            Ok(_) => {
                self.media_preview_error = self.t("media.preview_incomplete");
                self.status = self.media_preview_error.clone();
            }
            Err(error) => {
                self.media_preview_error = error.clone();
                self.status = self.tf("media.preview_error", &[("error", &error)]);
            }
        }
    }

    /// Pick one image for OCR. A run already in flight is invalidated, so its
    /// result cannot land under the newly chosen file.
    fn open_ocr_image(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(
                self.t("filter.images"),
                &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"],
            )
            .set_title(self.t("dialog.open_ocr_image"))
            .pick_file();
        let Some(path) = picked else {
            self.status = self.t("error.ocr_image_cancelled");
            return self.focus_after_dialog(saved);
        };
        self.set_ocr_image(path);
        self.focus_after_dialog(saved)
    }

    /// Record the chosen OCR image and invalidate a run for the old one.
    fn set_ocr_image(&mut self, path: PathBuf) {
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        self.ocr_busy = false;
        self.ocr = None;
        self.ocr_error.clear();
        self.show_ocr = true;
        self.show_media = false;
        self.show_speech = false;
        self.show_preferences = false;
        self.show_ai = false;
        self.show_batch = false;
        self.show_workspace = false;
        self.show_update_center = false;
        self.show_spellcheck = false;
        self.status = self.tf("ocr.image_loaded", &[("path", &path.display().to_string())]);
        self.ocr_image = Some(path);
    }

    /// A file dropped on the window: route it by kind and perform the same
    /// operation the matching dialog would.
    fn open_dropped(&mut self, path: PathBuf) -> Task<Message> {
        if path.is_dir() {
            self.status = self.t("error.drop_folder");
            return Task::none();
        }
        match drop_target(&path) {
            DropTarget::Subtitle => {
                self.apply_opened(Some(path));
                Task::none()
            }
            DropTarget::Image => {
                self.set_ocr_image(path);
                Task::none()
            }
            DropTarget::Media => self.analyse_media(path),
        }
    }

    /// Run real Tesseract over the chosen image as a background task.
    fn run_ocr(&mut self) -> Task<Message> {
        let Some(path) = self.ocr_image.clone() else {
            self.ocr_error = self.t("ocr.needs_image");
            self.status = self.ocr_error.clone();
            return Task::none();
        };
        let language = self.ocr_language.trim().to_string();
        if language.is_empty() {
            self.ocr_error = self.t("ocr.needs_language");
            self.status = self.ocr_error.clone();
            return Task::none();
        }
        self.ocr_busy = true;
        self.ocr_error.clear();
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        let generation = self.ocr_generation;
        let task_error = self.t("error.task_recognition");
        let cancel = Self::replace_cancel(&mut self.ocr_cancel);
        self.status = self.tf(
            "ocr.recognising_path",
            &[("path", &path.display().to_string())],
        );
        Task::perform(
            async move {
                // Tesseract is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || ocr::recognize(&path, &language, &cancel))
                    .await
                    .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::OcrLoaded(generation, result),
        )
    }

    fn ocr_loaded(&mut self, generation: u64, result: Result<OcrAsset, String>) -> Task<Message> {
        if generation != self.ocr_generation {
            return Task::none();
        }
        self.ocr_busy = false;
        let in_workspace = self.workspace_active_stage() == Some(workspace::Stage::Recognize);
        match result {
            Ok(asset) => {
                let name = asset.display_name();
                let summary = self.ocr_summary(&asset);
                let lines = asset.line_count();
                let start = self
                    .selected
                    .and_then(|index| self.document.paragraph(index))
                    .map(|paragraph| paragraph.start_time.total_milliseconds())
                    .unwrap_or(0.0);
                self.ocr_start = time_code_text(&core::TimeCode::new(start));
                self.ocr = Some(asset);
                self.ocr_error.clear();
                self.status = if lines == 0 {
                    self.tf(
                        "ocr.result_no_text",
                        &[("name", &name), ("summary", &summary)],
                    )
                } else {
                    self.tf("ocr.result", &[("name", &name), ("summary", &summary)])
                };
                if in_workspace {
                    return self.apply_ocr_workspace_cues();
                }
            }
            Err(error) => {
                self.ocr = None;
                self.ocr_error = self.localize_ocr_error(&error);
                self.status = self.tf("ocr.error", &[("error", &self.ocr_error.clone())]);
                if in_workspace {
                    let error = self.ocr_error.clone();
                    self.fail_workspace(error);
                }
            }
        }
        Task::none()
    }

    /// Insert every recognised line as its own cue after the selected row.
    fn insert_ocr_cues(&mut self) {
        let Some(asset) = self.ocr.as_ref() else {
            self.status = self.t("ocr.run_first_insert");
            return;
        };
        let Some(start) = parse_time_code(&self.ocr_start) else {
            self.status = self.t("ocr.invalid_start");
            return;
        };
        let duration = match self.ocr_cue_ms.trim().parse::<f64>() {
            Ok(duration) if duration.is_finite() && duration > 0.0 => duration,
            _ => {
                self.status = self.t("ocr.invalid_duration");
                return;
            }
        };

        let cues = ocr::cue_plan(asset, start, duration);
        if cues.is_empty() {
            self.status = self.t("ocr.no_text_to_insert");
            return;
        }
        let entries: Vec<(String, f64, f64)> = cues
            .iter()
            .map(|cue| (cue.text.clone(), cue.start_ms, cue.end_ms))
            .collect();
        let total = asset.line_count();
        let first_start = cues[0].start_ms;
        let Some(index) = self.document.insert_cues(self.selected, &entries) else {
            self.status = self.t("ocr.no_text_to_insert");
            return;
        };
        self.selected = Some(index);
        self.refresh_editor();
        let time = media::format_time(first_start);
        self.status = if total > entries.len() {
            self.tf(
                "ocr.inserted_some",
                &[
                    ("inserted", &entries.len().to_string()),
                    ("total", &total.to_string()),
                    ("time", &time),
                ],
            )
        } else {
            self.tf(
                "ocr.inserted_all",
                &[("count", &entries.len().to_string()), ("time", &time)],
            )
        };
    }

    /// Replace the selected cue's text with the bounded OCR text.
    fn replace_selected_with_ocr(&mut self) {
        let Some(index) = self.selected else {
            self.status = self.t("ocr.select_row");
            return;
        };
        let Some(asset) = self.ocr.as_ref() else {
            self.status = self.t("ocr.run_first");
            return;
        };
        let text = asset.replacement_text();
        if text.is_empty() {
            self.status = self.t("ocr.no_text_to_use");
            return;
        }
        let lines = text.lines().count();
        self.document.set_paragraph_text(index, text);
        self.refresh_editor();
        self.status = self.tf(
            "ocr.replaced",
            &[
                ("number", &(index + 1).to_string()),
                ("lines", &lines.to_string()),
            ],
        );
    }

    /// Pick one audio or video file to transcribe.
    fn open_speech_audio(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(
                self.t("filter.media"),
                &[
                    "wav", "mp3", "m4a", "flac", "ogg", "opus", "mp4", "mkv", "mov", "webm",
                ],
            )
            .set_title(self.t("dialog.open_speech_audio"))
            .pick_file();
        let Some(path) = picked else {
            self.status = self.t("error.speech_audio_cancelled");
            return self.focus_after_dialog(saved);
        };
        self.set_speech_audio(path);
        self.focus_after_dialog(saved)
    }

    /// Record the chosen audio file and invalidate a run for the old one.
    fn set_speech_audio(&mut self, path: PathBuf) {
        if let Some(cancel) = self.asr_cancel.take() {
            cancel.cancel();
        }
        self.asr_generation = self.asr_generation.wrapping_add(1);
        self.asr_busy = false;
        self.asr = None;
        self.asr_error.clear();
        if let Some(cancel) = self.align_cancel.take() {
            cancel.cancel();
        }
        self.align_generation = self.align_generation.wrapping_add(1);
        self.align_busy = false;
        self.alignment = None;
        self.align_error.clear();
        self.show_speech = true;
        self.show_media = false;
        self.show_ocr = false;
        self.show_preferences = false;
        self.show_ai = false;
        self.show_batch = false;
        self.show_workspace = false;
        self.show_update_center = false;
        self.show_spellcheck = false;
        self.status = self.tf(
            "speech.audio_loaded",
            &[("path", &path.display().to_string())],
        );
        self.asr_audio = Some(path);
    }

    /// Run whisper.cpp over the chosen file as a background task.
    fn run_asr(&mut self) -> Task<Message> {
        if self.asr_busy || self.align_busy {
            self.status = self.t("speech.busy");
            return Task::none();
        }
        let Some(audio) = self.asr_audio.clone() else {
            self.asr_error = self.t("speech.needs_audio");
            self.status = self.asr_error.clone();
            return Task::none();
        };
        let model_text = self.asr_model.trim().to_string();
        if model_text.is_empty() {
            self.asr_error = self.t("speech.needs_model");
            self.status = self.asr_error.clone();
            return Task::none();
        }
        let language = self.asr_language.trim().to_string();
        if language.is_empty() {
            self.asr_error = self.t("speech.needs_language");
            self.status = self.asr_error.clone();
            return Task::none();
        }
        let gap_ms = match self.asr_gap_ms.trim().parse::<f64>() {
            Ok(gap) if speech::validate_gap_ms(gap).is_ok() => gap,
            _ => {
                self.asr_error = self.t("speech.invalid_gap");
                self.status = self.asr_error.clone();
                return Task::none();
            }
        };
        let model = PathBuf::from(model_text);
        self.asr_busy = true;
        self.asr_error.clear();
        self.alignment = None;
        self.align_error.clear();
        self.asr_generation = self.asr_generation.wrapping_add(1);
        let generation = self.asr_generation;
        let task_error = self.t("error.task_transcription");
        let cancel = Self::replace_cancel(&mut self.asr_cancel);
        self.status = self.tf(
            "speech.transcribing_path",
            &[("path", &audio.display().to_string())],
        );
        Task::perform(
            async move {
                // whisper.cpp is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || {
                    speech::transcribe(&audio, &model, &language, gap_ms, Some(&cancel))
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::AsrFinished(generation, result),
        )
    }

    fn asr_finished(
        &mut self,
        generation: u64,
        result: Result<speech::Transcription, String>,
    ) -> Task<Message> {
        if generation != self.asr_generation {
            return Task::none();
        }
        self.asr_busy = false;
        self.asr_cancel = None;
        let in_workspace = self.workspace_active_stage() == Some(workspace::Stage::Transcribe);
        match result {
            Ok(transcription) => {
                let name = transcription.display_name();
                let summary = transcription.summary();
                let cues = transcription.cue_count();
                self.asr = Some(transcription);
                self.asr_error.clear();
                self.status = if cues == 0 {
                    self.tf(
                        "speech.result_no_cues",
                        &[("name", &name), ("summary", &summary)],
                    )
                } else {
                    self.tf("speech.result", &[("name", &name), ("summary", &summary)])
                };
                if in_workspace {
                    return self.apply_asr_workspace_cues();
                }
            }
            Err(error) => {
                self.asr = None;
                self.asr_error = error.clone();
                self.status = self.tf("speech.error", &[("error", &error)]);
                if in_workspace {
                    let error = self.asr_error.clone();
                    self.fail_workspace(error);
                }
            }
        }
        Task::none()
    }

    /// Stop the transcription in flight; its late result is ignored.
    fn cancel_asr(&mut self) {
        if !self.asr_busy {
            return;
        }
        self.asr_generation = self.asr_generation.wrapping_add(1);
        self.asr_busy = false;
        if let Some(cancel) = self.asr_cancel.take() {
            cancel.cancel();
        }
        self.status = self.t("speech.cancelled");
        if self.workspace_active_stage() == Some(workspace::Stage::Transcribe) {
            self.workspace_run = None;
            self.workspace_error.clear();
            self.status = self.t("workspace.cancelled");
        }
    }

    /// Align the open document's text against the chosen audio as a
    /// background task.
    fn run_align(&mut self) -> Task<Message> {
        if self.asr_busy || self.align_busy {
            self.status = self.t("speech.busy");
            return Task::none();
        }
        let Some(audio) = self.asr_audio.clone() else {
            self.align_error = self.t("speech.needs_audio");
            self.status = self.align_error.clone();
            return Task::none();
        };
        let model_text = self.asr_model.trim().to_string();
        if model_text.is_empty() {
            self.align_error = self.t("speech.needs_model");
            self.status = self.align_error.clone();
            return Task::none();
        }
        let language = self.asr_language.trim().to_string();
        if language.is_empty() {
            self.align_error = self.t("speech.needs_language");
            self.status = self.align_error.clone();
            return Task::none();
        }
        let transcript = self
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if transcript.is_empty() {
            self.align_error = self.t("speech.align.needs_transcript");
            self.status = self.align_error.clone();
            return Task::none();
        }
        let model = PathBuf::from(model_text);
        self.align_busy = true;
        self.align_error.clear();
        self.asr = None;
        self.asr_error.clear();
        self.align_generation = self.align_generation.wrapping_add(1);
        let generation = self.align_generation;
        let task_error = self.t("error.task_alignment");
        let cancel = Self::replace_cancel(&mut self.align_cancel);
        self.status = self.tf(
            "speech.align.running_path",
            &[("path", &audio.display().to_string())],
        );
        Task::perform(
            async move {
                // whisper.cpp is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || {
                    speech::align_transcript(&audio, &model, &language, &transcript, Some(&cancel))
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::AlignFinished(generation, result),
        )
    }

    fn align_finished(
        &mut self,
        generation: u64,
        result: Result<speech::Alignment, String>,
    ) -> Task<Message> {
        if generation != self.align_generation {
            return Task::none();
        }
        self.align_busy = false;
        self.align_cancel = None;
        match result {
            Ok(alignment) => {
                let name = alignment.display_name();
                let summary = alignment.summary();
                let cues = alignment.cue_count();
                self.alignment = Some(alignment);
                self.asr = None;
                self.align_error.clear();
                self.status = if cues == 0 {
                    self.tf(
                        "speech.align.result_no_cues",
                        &[("name", &name), ("summary", &summary)],
                    )
                } else {
                    self.tf(
                        "speech.align.result",
                        &[("name", &name), ("summary", &summary)],
                    )
                };
            }
            Err(error) => {
                self.alignment = None;
                self.align_error = error.clone();
                self.status = self.tf("speech.align.error", &[("error", &error)]);
            }
        }
        Task::none()
    }

    /// Stop the alignment in flight; its late result is ignored.
    fn cancel_align(&mut self) {
        if !self.align_busy {
            return;
        }
        self.align_generation = self.align_generation.wrapping_add(1);
        self.align_busy = false;
        if let Some(cancel) = self.align_cancel.take() {
            cancel.cancel();
        }
        self.status = self.t("speech.align.cancelled");
    }

    /// The cues from the last transcription or alignment result, with the
    /// uncapped count for the status message.
    fn speech_result_cues(&self) -> Option<SpeechResultCues> {
        if let Some(transcription) = &self.asr {
            Some((transcription.cues(), transcription.cue_count()))
        } else {
            self.alignment
                .as_ref()
                .map(|alignment| (alignment.cues(), alignment.cue_count()))
        }
    }

    /// Insert the transcribed or aligned cues after the selected row, as one
    /// undo step.
    fn insert_asr_cues(&mut self) {
        let Some((cues, total)) = self.speech_result_cues() else {
            self.status = self.t("speech.run_first");
            return;
        };
        if cues.is_empty() {
            self.status = self.t("speech.no_text_to_insert");
            return;
        }
        let first_start = cues[0].1;
        let entries: Vec<(String, f64, f64)> = cues;
        let Some(index) = self.document.insert_cues(self.selected, &entries) else {
            self.status = self.t("speech.no_text_to_insert");
            return;
        };
        self.selected = Some(index);
        self.refresh_editor();
        let time = media::format_time(first_start);
        self.status = if total > entries.len() {
            self.tf(
                "speech.inserted_some",
                &[
                    ("inserted", &entries.len().to_string()),
                    ("total", &total.to_string()),
                    ("time", &time),
                ],
            )
        } else {
            self.tf(
                "speech.inserted_all",
                &[("count", &entries.len().to_string()), ("time", &time)],
            )
        };
    }

    /// Replace the whole document with the transcribed or aligned cues, as
    /// one undo step.
    fn replace_document_with_asr(&mut self) {
        let Some((cues, _)) = self.speech_result_cues() else {
            self.status = self.t("speech.run_first");
            return;
        };
        if cues.is_empty() {
            self.status = self.t("speech.no_text_to_insert");
            return;
        }
        let count = cues.len();
        let mut subtitle = core::Subtitle::empty();
        for (index, (text, start_ms, end_ms)) in cues.into_iter().enumerate() {
            subtitle.add_paragraph(core::Paragraph::new(
                index as i32 + 1,
                text,
                core::TimeCode::new(start_ms),
                core::TimeCode::new(end_ms),
            ));
        }
        self.document.replace_subtitle(subtitle);
        self.selected = None;
        self.refresh_editor();
        self.status = self.tf("speech.replaced_document", &[("count", &count.to_string())]);
    }

    /// Pick the WAV file the next synthesis writes.
    fn choose_tts_output(&mut self) -> Task<Message> {
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(self.t("filter.wav"), &["wav"])
            .set_title(self.t("dialog.save_speech"))
            .set_file_name("speech.wav")
            .save_file();
        let Some(path) = picked else {
            self.status = self.t("error.speech_output_cancelled");
            return self.focus_after_dialog(saved);
        };
        self.tts_output = path.display().to_string();
        self.tts_error.clear();
        self.focus_after_dialog(saved)
    }

    /// Copy the selected cue's text into the synthesis field.
    fn tts_from_selected_cue(&mut self) {
        let Some(index) = self.selected else {
            self.status = self.t("speech.tts.select_row");
            return;
        };
        let Some(paragraph) = self.document.paragraph(index) else {
            self.status = self.t("speech.tts.select_row");
            return;
        };
        let text = paragraph.text.trim().to_string();
        if text.is_empty() {
            self.status = self.t("speech.tts.selected_empty");
            return;
        }
        self.tts_text = text;
        self.status = self.tf(
            "speech.tts.cue_loaded",
            &[("number", &(index + 1).to_string())],
        );
    }

    /// Speak the typed text into the chosen file as a background task.
    fn run_tts(&mut self) -> Task<Message> {
        if self.tts_busy {
            self.status = self.t("speech.tts.already_running");
            return Task::none();
        }
        let text = self.tts_text.trim().to_string();
        if text.is_empty() {
            self.tts_error = self.t("speech.tts.needs_text");
            self.status = self.tts_error.clone();
            return Task::none();
        }
        let output_text = self.tts_output.trim().to_string();
        if output_text.is_empty() {
            self.tts_error = self.t("speech.tts.needs_output");
            self.status = self.tts_error.clone();
            return Task::none();
        }
        let output = PathBuf::from(output_text);
        if let Err(error) = speech::validate_synthesis(&text, &output) {
            self.tts_error = error.clone();
            self.status = error;
            return Task::none();
        }
        self.tts_busy = true;
        self.tts_error.clear();
        self.tts_written = None;
        self.tts_generation = self.tts_generation.wrapping_add(1);
        let generation = self.tts_generation;
        let task_error = self.t("error.task_synthesis");
        let cancel = Self::replace_cancel(&mut self.tts_cancel);
        self.status = self.tf(
            "speech.tts.writing_path",
            &[("path", &output.display().to_string())],
        );
        Task::perform(
            async move {
                // The synthesizer is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || {
                    speech::synthesize(&text, &output, Some(&cancel))
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::TtsFinished(generation, result),
        )
    }

    fn tts_finished(&mut self, generation: u64, result: Result<(), String>) -> Task<Message> {
        if generation != self.tts_generation {
            return Task::none();
        }
        self.tts_busy = false;
        self.tts_cancel = None;
        let in_workspace = self.workspace_active_stage() == Some(workspace::Stage::Synthesize);
        match result {
            Ok(()) => {
                let path = self.tts_output.trim().to_string();
                self.tts_written = Some(PathBuf::from(&path));
                self.tts_error.clear();
                self.status = self.tf("speech.tts.done", &[("path", &path)]);
                if in_workspace {
                    return self.advance_workspace();
                }
            }
            Err(error) => {
                self.tts_written = None;
                self.tts_error = error.clone();
                self.status = self.tf("speech.tts.error", &[("error", &error)]);
                if in_workspace {
                    let error = self.tts_error.clone();
                    self.fail_workspace(error);
                }
            }
        }
        Task::none()
    }

    /// Stop the synthesis in flight; its late result is ignored.
    fn cancel_tts(&mut self) {
        if !self.tts_busy {
            return;
        }
        self.tts_generation = self.tts_generation.wrapping_add(1);
        self.tts_busy = false;
        if let Some(cancel) = self.tts_cancel.take() {
            cancel.cancel();
        }
        self.status = self.t("speech.tts.cancelled");
        if self.workspace_active_stage() == Some(workspace::Stage::Synthesize) {
            self.workspace_run = None;
            self.workspace_error.clear();
            self.status = self.t("workspace.cancelled");
        }
    }

    /// The stage the workspace sequence is currently waiting on, if any.
    fn workspace_active_stage(&self) -> Option<workspace::Stage> {
        self.workspace_run
            .as_ref()
            .and_then(workspace::Sequence::current)
    }

    /// Validate the workspace plan and start its first stage.
    ///
    /// A run replaces the document from its source stage (speech or OCR),
    /// then translates and synthesizes in the order the plan lists. Standalone
    /// stage buttons keep their own single-stage behaviour.
    fn run_workspace(&mut self) -> Task<Message> {
        if self.workspace_run.is_some() {
            self.status = self.t("workspace.already_running");
            return Task::none();
        }
        let plan = workspace::Plan {
            source: self.workspace_source,
            translate: self.workspace_translate,
            tts: self.workspace_tts,
        };
        let sequence = match workspace::Sequence::new(plan) {
            Ok(sequence) => sequence,
            Err(error) => {
                let message = self.t(error.message_key());
                self.workspace_error = message.clone();
                self.status = message;
                return Task::none();
            }
        };
        self.workspace_error.clear();
        self.workspace_run = Some(sequence);
        self.start_workspace_stage()
    }

    /// Start the current stage of the active workspace sequence.
    fn start_workspace_stage(&mut self) -> Task<Message> {
        let Some(stage) = self.workspace_active_stage() else {
            self.workspace_run = None;
            self.workspace_error.clear();
            self.status = self.t("workspace.done");
            return Task::none();
        };
        let busy = match stage {
            workspace::Stage::Transcribe => self.asr_busy,
            workspace::Stage::Recognize => self.ocr_busy,
            workspace::Stage::Translate => self.ai_busy,
            workspace::Stage::Synthesize => self.tts_busy,
        };
        if busy {
            // Never adopt a standalone run that was already in flight: its
            // inputs and completion belong to that run, not this sequence.
            let error = self.t("workspace.stage_busy");
            self.fail_workspace(error);
            return Task::none();
        }
        let task = match stage {
            workspace::Stage::Transcribe => self.run_asr(),
            workspace::Stage::Recognize => self.run_ocr(),
            workspace::Stage::Translate => self.start_translation(None),
            workspace::Stage::Synthesize => {
                self.tts_text = workspace::synthesis_text(self.document.subtitle());
                match workspace::check_synthesis_text(&self.tts_text) {
                    Ok(()) => {}
                    Err(workspace::SynthesisTextError::Empty) => {
                        let error = self.t("speech.tts.needs_text");
                        self.fail_workspace(error);
                        return Task::none();
                    }
                    Err(workspace::SynthesisTextError::TooLong { chars, limit }) => {
                        let error = self.tf(
                            "workspace.text_too_long",
                            &[("chars", &chars.to_string()), ("limit", &limit.to_string())],
                        );
                        self.fail_workspace(error);
                        return Task::none();
                    }
                }
                self.run_tts()
            }
        };
        let started = match stage {
            workspace::Stage::Transcribe => self.asr_busy,
            workspace::Stage::Recognize => self.ocr_busy,
            workspace::Stage::Translate => self.ai_busy,
            workspace::Stage::Synthesize => self.tts_busy,
        };
        if !started {
            let error = match stage {
                workspace::Stage::Transcribe => self.asr_error.clone(),
                workspace::Stage::Recognize => self.ocr_error.clone(),
                workspace::Stage::Translate => self.ai_error.clone(),
                workspace::Stage::Synthesize => self.tts_error.clone(),
            };
            let error = if error.is_empty() {
                self.t("workspace.failed_generic")
            } else {
                error
            };
            self.fail_workspace(error);
            return Task::none();
        }
        let stage_label = self.t(stage.label_key());
        self.status = self.tf("workspace.running", &[("stage", &stage_label)]);
        task
    }

    /// Move past the stage that just succeeded and start the next one.
    fn advance_workspace(&mut self) -> Task<Message> {
        let Some(sequence) = self.workspace_run.as_mut() else {
            return Task::none();
        };
        let next = sequence.advance();
        if next.is_none() {
            self.workspace_run = None;
            self.workspace_error.clear();
            self.status = self.t("workspace.done");
            return Task::none();
        }
        self.start_workspace_stage()
    }

    /// End the workspace run with a visible error.
    fn fail_workspace(&mut self, error: String) {
        self.workspace_run = None;
        self.workspace_error = error.clone();
        self.status = self.tf("workspace.failed", &[("error", &error)]);
    }

    /// Apply a finished workspace transcription to the document.
    fn apply_asr_workspace_cues(&mut self) -> Task<Message> {
        let cues = self
            .asr
            .as_ref()
            .map(speech::Transcription::cues)
            .unwrap_or_default();
        if cues.is_empty() {
            let error = self.t("speech.no_text_to_insert");
            self.fail_workspace(error);
            return Task::none();
        }
        self.document
            .replace_subtitle(workspace::subtitle_from_cues(&cues));
        self.selected = None;
        self.refresh_editor();
        self.advance_workspace()
    }

    /// Apply finished workspace OCR text to the document using the cue timing
    /// fields the OCR panel shares.
    fn apply_ocr_workspace_cues(&mut self) -> Task<Message> {
        let Some(start) = parse_time_code(&self.ocr_start) else {
            let error = self.t("ocr.invalid_start");
            self.fail_workspace(error);
            return Task::none();
        };
        let duration = match self.ocr_cue_ms.trim().parse::<f64>() {
            Ok(duration) if duration.is_finite() && duration > 0.0 => duration,
            _ => {
                let error = self.t("ocr.invalid_duration");
                self.fail_workspace(error);
                return Task::none();
            }
        };
        let cues = self
            .ocr
            .as_ref()
            .map(|asset| ocr::cue_plan(asset, start, duration))
            .unwrap_or_default();
        if cues.is_empty() {
            let error = self.t("ocr.no_text_to_insert");
            self.fail_workspace(error);
            return Task::none();
        }
        let entries: Vec<(String, f64, f64)> = cues
            .iter()
            .map(|cue| (cue.text.clone(), cue.start_ms, cue.end_ms))
            .collect();
        self.document
            .replace_subtitle(workspace::subtitle_from_cues(&entries));
        self.selected = None;
        self.refresh_editor();
        self.advance_workspace()
    }

    /// Stop the workspace run and whichever stage it is waiting on.
    fn cancel_workspace(&mut self) {
        let Some(stage) = self.workspace_active_stage() else {
            return;
        };
        match stage {
            workspace::Stage::Transcribe => self.cancel_asr(),
            workspace::Stage::Recognize => {
                if self.ocr_busy {
                    self.ocr_generation = self.ocr_generation.wrapping_add(1);
                    self.ocr_busy = false;
                    if let Some(cancel) = self.ocr_cancel.take() {
                        cancel.cancel();
                    }
                }
            }
            workspace::Stage::Translate => {
                if self.ai_busy {
                    self.cancel_ai_run();
                    self.status = self.t("ai.cancelled");
                }
            }
            workspace::Stage::Synthesize => self.cancel_tts(),
        }
        self.workspace_run = None;
        self.workspace_error.clear();
        self.status = self.t("workspace.cancelled");
    }

    /// Read the loaded video at every cue's midpoint and replace the cue texts.
    ///
    /// The document and the media path are cloned for the background task; the
    /// result is applied only if it still belongs to the current generation.
    /// A failed or cancelled pass leaves the editor's document untouched.
    fn run_video_ocr(&mut self) -> Task<Message> {
        if self.ocr_video_busy {
            self.status = self.t("ocr.video.already_running");
            return Task::none();
        }
        let Some(media) = self.media.as_ref() else {
            self.ocr_video_error = self.t("ocr.video.needs_video");
            self.status = self.ocr_video_error.clone();
            return Task::none();
        };
        if media.video.is_none() {
            self.ocr_video_error = self.t("ocr.video.needs_video_stream");
            self.status = self.ocr_video_error.clone();
            return Task::none();
        }
        if self.document.paragraph_count() == 0 {
            self.ocr_video_error = self.t("ocr.video.needs_cues");
            self.status = self.ocr_video_error.clone();
            return Task::none();
        }
        let language = self.ocr_language.trim().to_string();
        if language.is_empty() {
            self.ocr_video_error = self.t("ocr.needs_language");
            self.status = self.ocr_video_error.clone();
            return Task::none();
        }

        let path = media.path.clone();
        let subtitle = self.document.subtitle().clone();
        self.ocr_video_sources = subtitle
            .paragraphs
            .iter()
            .enumerate()
            .map(|(index, paragraph)| (index, paragraph.text.clone()))
            .collect();
        self.ocr_video_busy = true;
        self.ocr_video_error.clear();
        self.ocr_video_summary.clear();
        self.ocr_video_generation = self.ocr_video_generation.wrapping_add(1);
        let generation = self.ocr_video_generation;
        let task_error = self.t("error.task_video_ocr");
        let cancel = Self::replace_cancel(&mut self.ocr_video_cancel);
        self.status = self.tf(
            "ocr.video.reading_path",
            &[("path", &path.display().to_string())],
        );
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    ocr::recognize_timeline(&subtitle, &path, &language, &cancel)
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::VideoOcrLoaded(generation, result),
        )
    }

    fn video_ocr_loaded(
        &mut self,
        generation: u64,
        result: Result<ocr::TimelineOcr, String>,
    ) -> Task<Message> {
        if generation != self.ocr_video_generation {
            return Task::none();
        }
        self.ocr_video_busy = false;
        match result {
            Ok(pass) => {
                let sources = std::mem::take(&mut self.ocr_video_sources);
                let mut replacements = Vec::new();
                let mut edited = 0usize;
                for (index, paragraph) in pass.subtitle.paragraphs.iter().enumerate() {
                    let unchanged = sources.iter().any(|(source_index, source_text)| {
                        *source_index == index
                            && self
                                .document
                                .paragraph(index)
                                .is_some_and(|current| current.text == *source_text)
                    });
                    if unchanged {
                        replacements.push((index, paragraph.text.clone()));
                    } else {
                        edited += 1;
                    }
                }
                let changed = self.document.replace_texts(&replacements);
                self.refresh_editor();
                let summary = pass.summary;
                let sampled = self.tf(
                    "ocr.video.sampled",
                    &[
                        ("count", &summary.sampled.to_string()),
                        ("sampled", &summary.sampled.to_string()),
                        ("total", &summary.cues.to_string()),
                    ],
                );
                let with_text = self.tf(
                    "ocr.video.with_text",
                    &[("count", &summary.recognized.to_string())],
                );
                let empty = self.tf("ocr.video.empty", &[("count", &summary.empty.to_string())]);
                let skipped = self.tf(
                    "ocr.video.skipped",
                    &[("count", &summary.skipped.to_string())],
                );
                let text = self.tf(
                    "ocr.video.summary_line",
                    &[
                        ("sampled", &sampled),
                        ("with_text", &with_text),
                        ("empty", &empty),
                        ("skipped", &skipped),
                    ],
                );
                self.ocr_video_summary = text.clone();
                self.ocr_video_error.clear();
                self.status = if summary.sampled == 0 {
                    self.tf("ocr.video.no_cue_in_video", &[("text", &text)])
                } else if changed == 0 && edited > 0 {
                    self.tf(
                        "ocr.video.edited_during_run",
                        &[("text", &text), ("edited", &edited.to_string())],
                    )
                } else if edited > 0 {
                    self.tf(
                        "ocr.video.replaced_with_edits",
                        &[
                            ("text", &text),
                            ("changed", &changed.to_string()),
                            ("edited", &edited.to_string()),
                        ],
                    )
                } else if changed == 0 {
                    self.tf("ocr.video.already_matched", &[("text", &text)])
                } else {
                    self.tf(
                        "ocr.video.replaced_all",
                        &[("text", &text), ("changed", &changed.to_string())],
                    )
                };
            }
            Err(error) => {
                self.ocr_video_sources.clear();
                self.ocr_video_error = self.localize_ocr_error(&error);
                self.ocr_video_summary.clear();
                self.status = self.tf(
                    "ocr.video.error",
                    &[("error", &self.ocr_video_error.clone())],
                );
            }
        }
        Task::none()
    }

    /// Ask for an output file, then burn the document into a copy of the
    /// loaded video off the render thread.
    fn start_burn(&mut self) -> Task<Message> {
        let Some(media) = self.media.as_ref() else {
            self.burn_error = self.t("burn.needs_video");
            self.status = self.burn_error.clone();
            return Task::none();
        };
        if media.video.is_none() {
            self.burn_error = self.t("burn.needs_video_stream");
            self.status = self.burn_error.clone();
            return Task::none();
        }
        if self.document.subtitle().paragraphs.is_empty() {
            self.burn_error = self.t("burn.needs_cues");
            self.status = self.burn_error.clone();
            return Task::none();
        }
        let input = media.path.clone();
        let stem = input
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "video".to_string());
        let saved = self.focused_target;
        let picked = rfd::FileDialog::new()
            .add_filter(self.t("filter.video"), &["mp4", "mkv", "mov", "webm"])
            .set_file_name(format!("{stem}-subtitled.mp4"))
            .set_title(self.t("dialog.burn_subtitles"))
            .save_file();
        let Some(mut output) = picked else {
            self.status = self.t("burn.cancelled");
            return self.focus_after_dialog(saved);
        };
        if output.extension().is_none() {
            output.set_extension("mp4");
        }

        self.burn_busy = true;
        self.burn_error.clear();
        self.burn_output = None;
        self.burn_generation = self.burn_generation.wrapping_add(1);
        let generation = self.burn_generation;
        let subtitle = self.document.subtitle().clone();
        let task_error = self.t("error.task_export");
        let cancel = Self::replace_cancel(&mut self.burn_cancel);
        self.status = self.tf(
            "burn.exporting_path",
            &[("path", &output.display().to_string())],
        );
        let export = Task::perform(
            async move {
                // ffmpeg is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || burn::burn(&subtitle, &input, &output, &cancel))
                    .await
                    .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::BurnFinished(generation, result),
        );
        let restore = self.focus_after_dialog(saved);
        Task::batch(vec![restore, export])
    }

    fn burn_finished(&mut self, generation: u64, result: Result<BurnReport, String>) {
        if generation != self.burn_generation {
            return;
        }
        self.burn_busy = false;
        match result {
            Ok(report) => {
                self.burn_error.clear();
                self.status = self.tf(
                    "burn.exported",
                    &[
                        ("count", &report.cues.to_string()),
                        ("path", &report.output.display().to_string()),
                    ],
                );
                self.burn_output = Some(report.output);
            }
            Err(error) => {
                self.burn_error = self.localize_burn_error(&error);
                self.status = self.tf("burn.failed", &[("error", &self.burn_error.clone())]);
            }
        }
    }

    /// Every cue's start and end, as their exact bit patterns.
    ///
    /// A sync analysis runs against a snapshot of the document; comparing this
    /// fingerprint at arrival and at apply keeps a timing edit made during the
    /// run from being overwritten by a shift that assumed the old times.
    /// Paragraph identity and text are not part of the fingerprint because a
    /// constant timing shift remains valid when only text changes.
    fn timing_fingerprint(&self) -> Vec<(u64, u64)> {
        self.document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| {
                (
                    paragraph.start_time.total_milliseconds().to_bits(),
                    paragraph.end_time.total_milliseconds().to_bits(),
                )
            })
            .collect()
    }

    /// Whether a suggestion is still about the document as it is now.
    fn sync_result_is_current(&self) -> bool {
        self.sync_result.is_some() && self.timing_fingerprint() == self.sync_timing
    }

    /// Count the cues with a finite, non-inverted start and end.
    fn timed_cue_count(&self) -> usize {
        self.document
            .subtitle()
            .paragraphs
            .iter()
            .filter(|paragraph| {
                let start = paragraph.start_time.total_milliseconds();
                let end = paragraph.end_time.total_milliseconds();
                start.is_finite() && end.is_finite() && end > start
            })
            .count()
    }

    /// Forget a sync analysis that belongs to a document or media file that is
    /// no longer open.
    ///
    /// The generation bump makes a result already in flight harmless even if
    /// it arrives after the new document or media has loaded; the cancel stops
    /// the decode or the scoring behind it.
    fn forget_sync_run(&mut self) {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        self.sync_busy = false;
        self.sync_error.clear();
        self.sync_result = None;
        self.sync_timing.clear();
        if let Some(cancel) = self.sync_cancel.take() {
            cancel.cancel();
        }
        self.forget_drift_run();
    }

    /// Forget a drift analysis that belongs to a document or media file that is
    /// no longer open. The generation bump makes an in-flight result harmless.
    fn forget_drift_run(&mut self) {
        self.drift_generation = self.drift_generation.wrapping_add(1);
        self.drift_busy = false;
        self.drift_error.clear();
        self.drift_result = None;
        self.drift_timing.clear();
        if let Some(cancel) = self.drift_cancel.take() {
            cancel.cancel();
        }
    }

    /// Compare the document's cue times with the loaded media's speech and
    /// suggest one constant shift. Nothing is applied until the user presses
    /// the panel's shift button.
    fn run_sync_detection(&mut self) -> Task<Message> {
        if self.sync_busy {
            self.status = self.t("sync.already_running");
            return Task::none();
        }
        if self.drift_busy {
            self.status = self.t("drift.wait_for_finish");
            return Task::none();
        }
        self.drift_result = None;
        self.drift_error.clear();
        self.drift_timing.clear();
        let Some(asset) = self.media.as_ref() else {
            self.sync_result = None;
            self.sync_error = self.t("sync.needs_media");
            self.status = self.sync_error.clone();
            return Task::none();
        };
        if self.timed_cue_count() < 2 {
            self.sync_result = None;
            self.sync_error = self.t("sync.needs_cues");
            self.status = self.sync_error.clone();
            return Task::none();
        }
        let path = asset.path.clone();
        let waveform = asset.waveform.clone();
        let subtitle = self.document.subtitle().clone();
        self.sync_busy = true;
        self.sync_error.clear();
        self.sync_result = None;
        self.sync_generation = self.sync_generation.wrapping_add(1);
        let generation = self.sync_generation;
        self.sync_timing = self.timing_fingerprint();
        let task_error = self.t("error.task_sync");
        let cancel = Self::replace_cancel(&mut self.sync_cancel);
        self.status = self.t("sync.running");
        Task::perform(
            async move {
                // The analysis scores every shift over the whole document, so
                // it belongs on the blocking pool rather than an async worker.
                tokio::task::spawn_blocking(move || match waveform {
                    Some(waveform) => audio_engine::analyze_sync_waveform_cancellable(
                        &subtitle, &waveform, &cancel,
                    )
                    .map_err(|error| error.to_string()),
                    None => audio_engine::detect_sync_offset_cancellable(&subtitle, &path, &cancel)
                        .map_err(|error| error.to_string()),
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::SyncDetectionLoaded(generation, result),
        )
    }

    /// Stop the analysis in flight and make a late result harmless.
    fn cancel_sync_detection(&mut self) {
        if !self.sync_busy {
            return;
        }
        self.sync_generation = self.sync_generation.wrapping_add(1);
        self.sync_busy = false;
        self.sync_result = None;
        self.sync_timing.clear();
        if let Some(cancel) = self.sync_cancel.take() {
            cancel.cancel();
        }
        self.status = self.t("sync.cancelled");
    }

    fn sync_detection_loaded(
        &mut self,
        generation: u64,
        result: Result<audio_engine::SyncAnalysis, String>,
    ) {
        if generation != self.sync_generation {
            return;
        }
        self.sync_busy = false;
        self.sync_cancel = None;
        match result {
            Ok(analysis) => {
                if self.timing_fingerprint() != self.sync_timing {
                    self.sync_result = None;
                    self.sync_error = self.t("media.sync.changed_reanalyse");
                    self.status =
                        self.tf("media.sync.error", &[("error", &self.sync_error.clone())]);
                    return;
                }
                self.sync_error.clear();
                self.status = self.tf(
                    "sync.suggestion",
                    &[("offset", &media::format_offset(analysis.offset_ms))],
                );
                self.sync_result = Some(analysis);
            }
            Err(error) => {
                self.sync_result = None;
                self.sync_error = error.clone();
                self.status = self.tf("sync.failed", &[("error", &error)]);
            }
        }
    }

    /// Apply the suggested constant shift to every cue in one undo step.
    fn apply_sync_offset(&mut self) {
        if self.sync_busy {
            self.status = self.t("sync.wait_for_finish");
            return;
        }
        let Some(analysis) = self.sync_result else {
            self.status = self.t("sync.run_first");
            return;
        };
        if self.timing_fingerprint() != self.sync_timing {
            self.sync_result = None;
            self.sync_error = self.t("sync.cues_changed");
            self.status = self.tf("media.sync.error", &[("error", &self.sync_error.clone())]);
            return;
        }
        if analysis.offset_ms == 0 {
            self.sync_result = None;
            self.sync_error.clear();
            self.status = self.t("sync.already_aligned");
            return;
        }
        if self.document.shift_all_timing(analysis.offset_ms as f64) {
            // The suggestion described the timings before the shift, so it is
            // spent whether or not the shift succeeded.
            self.sync_result = None;
            self.sync_timing.clear();
            self.drift_result = None;
            self.drift_timing.clear();
            self.refresh_editor();
            self.sync_error.clear();
            self.status = self.tf(
                "sync.shift_applied",
                &[("offset", &media::format_offset(analysis.offset_ms))],
            );
        } else {
            // The document did not change, so the suggestion is still valid and
            // stays on screen for a second attempt.
            self.sync_error = self.t("sync.shift_out_of_range");
            self.status = self.tf("media.sync.error", &[("error", &self.sync_error.clone())]);
        }
    }

    /// Whether a drift suggestion is still about the document as it is now.
    fn drift_result_is_current(&self) -> bool {
        self.drift_result.is_some() && self.timing_fingerprint() == self.drift_timing
    }

    /// Measure whether the cue-to-speech offset changes across the document
    /// and suggest a linear correction. Nothing is applied until the user
    /// presses the panel's correction button.
    fn run_drift_detection(&mut self) -> Task<Message> {
        if self.drift_busy {
            self.status = self.t("drift.already_running");
            return Task::none();
        }
        if self.sync_busy {
            self.status = self.t("sync.wait_for_finish");
            return Task::none();
        }
        self.sync_result = None;
        self.sync_error.clear();
        self.sync_timing.clear();
        let Some(asset) = self.media.as_ref() else {
            self.drift_result = None;
            self.drift_error = self.t("drift.needs_media");
            self.status = self.drift_error.clone();
            return Task::none();
        };
        if self.timed_cue_count() < 4 {
            self.drift_result = None;
            self.drift_error = self.t("drift.needs_cues");
            self.status = self.drift_error.clone();
            return Task::none();
        }
        let path = asset.path.clone();
        let waveform = asset.waveform.clone();
        let subtitle = self.document.subtitle().clone();
        self.drift_busy = true;
        self.drift_error.clear();
        self.drift_result = None;
        self.drift_generation = self.drift_generation.wrapping_add(1);
        let generation = self.drift_generation;
        self.drift_timing = self.timing_fingerprint();
        let task_error = self.t("error.task_drift");
        let cancel = Self::replace_cancel(&mut self.drift_cancel);
        self.status = self.t("drift.running");
        Task::perform(
            async move {
                // Scoring every shift for both halves belongs on the blocking
                // pool, not on an async worker.
                tokio::task::spawn_blocking(move || match waveform {
                    Some(waveform) => audio_engine::analyze_drift_waveform_cancellable(
                        &subtitle, &waveform, &cancel,
                    )
                    .map_err(|error| error.to_string()),
                    None => audio_engine::detect_drift_cancellable(&subtitle, &path, &cancel)
                        .map_err(|error| error.to_string()),
                })
                .await
                .unwrap_or_else(|error| Err(blocking_task_error(&task_error, error)))
            },
            move |result| Message::DriftDetectionLoaded(generation, result),
        )
    }

    /// Stop the drift analysis in flight and make a late result harmless.
    fn cancel_drift_detection(&mut self) {
        if !self.drift_busy {
            return;
        }
        self.drift_generation = self.drift_generation.wrapping_add(1);
        self.drift_busy = false;
        self.drift_result = None;
        self.drift_timing.clear();
        if let Some(cancel) = self.drift_cancel.take() {
            cancel.cancel();
        }
        self.status = self.t("drift.cancelled");
    }

    fn drift_detection_loaded(
        &mut self,
        generation: u64,
        result: Result<audio_engine::DriftAnalysis, String>,
    ) {
        if generation != self.drift_generation {
            return;
        }
        self.drift_busy = false;
        self.drift_cancel = None;
        match result {
            Ok(analysis) => {
                if self.timing_fingerprint() != self.drift_timing {
                    self.drift_result = None;
                    self.drift_error = self.t("media.drift_changed_reanalyse");
                    self.status = self.tf("drift.error", &[("error", &self.drift_error.clone())]);
                    return;
                }
                self.drift_error.clear();
                self.status = self.tf(
                    "drift.suggestion",
                    &[
                        ("start", &media::format_offset(analysis.start_offset_ms)),
                        ("end", &media::format_offset(analysis.end_offset_ms)),
                    ],
                );
                self.drift_result = Some(analysis);
            }
            Err(error) => {
                self.drift_result = None;
                self.drift_error = error.clone();
                self.status = self.tf("drift.failed", &[("error", &error)]);
            }
        }
    }

    /// Apply the measured drift correction to every cue in one undo step.
    fn apply_drift_correction(&mut self) {
        if self.drift_busy {
            self.status = self.t("drift.wait_for_finish");
            return;
        }
        let Some(analysis) = self.drift_result else {
            self.status = self.t("drift.run_first");
            return;
        };
        if self.timing_fingerprint() != self.drift_timing {
            self.drift_result = None;
            self.drift_timing.clear();
            self.drift_error = self.t("drift.cues_changed");
            self.status = self.tf("drift.error", &[("error", &self.drift_error.clone())]);
            return;
        }
        if analysis.start_offset_ms == 0 && analysis.end_offset_ms == 0 {
            self.drift_result = None;
            self.drift_error.clear();
            self.status = self.t("sync.already_aligned");
            return;
        }
        match self.document.shift_drift(&analysis) {
            Ok(()) => {
                self.drift_result = None;
                self.drift_timing.clear();
                self.sync_result = None;
                self.sync_timing.clear();
                self.refresh_editor();
                self.drift_error.clear();
                self.status = self.tf(
                    "drift.corrected",
                    &[
                        ("start", &media::format_offset(analysis.start_offset_ms)),
                        ("end", &media::format_offset(analysis.end_offset_ms)),
                    ],
                );
            }
            Err(reason) => {
                self.drift_error = self.localize_drift_reason(&reason);
                self.status = self.tf("drift.error", &[("error", &self.drift_error.clone())]);
            }
        }
    }

    /// The application subscription: keyboard shortcuts and the autosave
    /// clock. The shortcuts dispatch the same messages the buttons do, and the
    /// clock writes only while the document is dirty.
    pub fn subscription(&self) -> Subscription<Message> {
        let overlay_open = self.show_palette || self.open_menu.is_some();
        // `.with` carries the bindings into the stream: `filter_map` itself
        // must stay non-capturing, which iced enforces at compile time.
        // Shortcuts stay quiet while a menu or the command palette is open, so
        // a palette query can never trigger an editor command by accident.
        let mut subscriptions = vec![
            iced::keyboard::listen()
                .with((self.preferences.clone(), overlay_open))
                .filter_map(|((preferences, overlay_open), event)| match event {
                    iced::keyboard::Event::KeyPressed { key, modifiers, .. } if !overlay_open => {
                        preferences
                            .action_for(modifiers, key)
                            .and_then(message_for_action)
                    }
                    _ => None,
                }),
            // The palette and the menu bar need key presses even when a widget
            // such as the query input has already captured them, so they use
            // the runtime event stream instead of `keyboard::listen`.
            iced::event::listen_with(overlay_key_message),
            // Iced 0.14 does not traverse text inputs with Tab on its own and
            // has no button focus. The explicit ring in `a11y` gives keyboard
            // users Tab / Shift-Tab over the visible inputs, plus F6 to jump
            // straight to the cue editor. Tab is suppressed while the palette
            // owns the keyboard.
            iced::keyboard::listen()
                .with(self.show_palette)
                .filter_map(|(palette_open, event)| match event {
                    iced::keyboard::Event::KeyPressed { key, modifiers, .. } if !palette_open => {
                        if let Some(backwards) = a11y::tab_direction(&key, modifiers) {
                            Some(if backwards {
                                Message::FocusPrevious
                            } else {
                                Message::FocusNext
                            })
                        } else if a11y::is_editor_skip_shortcut(&key, modifiers) {
                            Some(Message::SkipToEditor)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }),
            iced::window::events().filter_map(|(_window, event)| match event {
                iced::window::Event::FileDropped(path) => Some(Message::FileDropped(path)),
                _ => None,
            }),
            iced::time::every(DEFAULT_INTERVAL).map(|_| Message::AutosaveTick),
        ];
        if self.playback.is_some() {
            // The transport is polled at display rate only while it exists:
            // one cheap message that reads the clock and takes a frame.
            subscriptions
                .push(iced::time::every(Duration::from_millis(33)).map(|_| Message::PlaybackTick));
        }
        if self.update_machine.is_busy() {
            // Progress polling stops as soon as the update operation ends.
            subscriptions.push(
                iced::time::every(UPDATE_PROGRESS_INTERVAL).map(|_| Message::UpdateProgressTick),
            );
        }
        if self.update_health.is_some() {
            // Poll only while a trial launch still awaits health confirmation.
            subscriptions.push(
                iced::time::every(UPDATE_HEALTH_POLL_INTERVAL).map(|_| Message::UpdateHealthTick),
            );
        }
        if !self.offline_mode
            && !self.update_url.trim().is_empty()
            && !self.update_trust_anchor.trim().is_empty()
        {
            // Automatic checks run only when a signed feed is configured and
            // offline mode is off; the user can always check manually.
            subscriptions.push(
                iced::time::every(UPDATE_PERIODIC_INTERVAL).map(|_| Message::PeriodicUpdateCheck),
            );
        }
        Subscription::batch(subscriptions)
    }

    /// The view half of the Elm loop.
    pub fn view(&self) -> Element<'_, Message> {
        let issues = validate_with(self.document.subtitle(), &self.validation_rules());
        let menu = self.menu_bar();
        let mut layout = column![menu];
        if !self.recent.is_empty() {
            layout = layout.push(self.recent_bar());
        }
        layout = layout.push(self.toolbar(&issues)).push(self.search_bar());
        let editor_area = column![self.grid(), self.editor_panel()]
            .spacing(theme::SPACE_SM)
            .width(Length::Fill)
            .height(Length::Fill);
        let body: Element<'_, Message> = if self.show_preferences {
            row![editor_area, self.preferences_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_batch {
            row![editor_area, self.batch_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_workspace {
            row![editor_area, self.workspace_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_update_center {
            row![editor_area, self.update_center_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_spellcheck {
            row![editor_area, self.spellcheck_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_ai {
            row![editor_area, self.ai_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_speech {
            row![editor_area, self.speech_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_ocr {
            row![editor_area, self.ocr_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else if self.show_media {
            row![editor_area, self.media_panel()]
                .spacing(theme::SPACE_SM)
                .height(Length::Fill)
                .into()
        } else {
            editor_area.into()
        };
        let mut workspace = column![body].spacing(theme::SPACE_SM).height(Length::Fill);
        if self.show_issues {
            workspace = workspace.push(self.issues_panel(&issues));
        }
        layout = layout.push(
            container(workspace)
                .padding([theme::SPACE_SM, theme::SPACE_MD])
                .width(Length::Fill)
                .height(Length::Fill),
        );
        layout = layout.push(self.status_bar());
        let base: Element<'_, Message> = layout.width(Length::Fill).height(Length::Fill).into();

        if self.show_palette {
            let backdrop = mouse_area(
                container(Space::new())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(theme::modal_dim),
            )
            .on_press(Message::PaletteClose);
            return stack(vec![base, backdrop.into(), self.palette_overlay()])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }
        if self.open_menu.is_some() {
            let backdrop = container(
                mouse_area(
                    container(Space::new())
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .on_press(Message::MenuClosed),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::ZERO.top(MENU_BAR_OFFSET));
            return stack(vec![base, backdrop.into(), self.menu_dropdown()])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }
        base
    }

    /// One consistent header for every right-hand panel: a semibold title on
    /// the reading side and a quiet close action on the opposite side, with
    /// the row mirrored in Arabic.
    fn panel_header(
        &self,
        title: String,
        close_label: String,
        close_message: Message,
    ) -> Element<'static, Message> {
        rtl_row(
            self.direction(),
            theme::SPACE_SM,
            vec![
                text(title)
                    .size(theme::TEXT_PANEL_TITLE)
                    .font(theme::ui_semibold_font())
                    .into(),
                space::horizontal().into(),
                button(
                    text(close_label)
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([4, 9])
                .style(theme::btn_ghost)
                .on_press(close_message)
                .into(),
            ],
        )
        .into()
    }

    /// The recent-files strip, styled as quiet metadata chips.
    fn recent_bar(&self) -> Element<'_, Message> {
        let mut entries: Vec<Element<'_, Message>> = vec![
            text(self.t("recent.label"))
                .size(theme::TEXT_SMALL)
                .style(subtle_text_style)
                .into(),
        ];
        for path in self.recent.paths().iter().take(6) {
            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            entries.push(
                button(text(label).size(theme::TEXT_SMALL))
                    .padding([theme::SPACE_XS, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::OpenRecent(path.clone()))
                    .into(),
            );
        }
        entries.push(space::horizontal().into());
        entries.push(
            button(text(self.t("recent.clear")).size(theme::TEXT_SMALL))
                .padding([theme::SPACE_XS, theme::INPUT_PAD_X])
                .style(theme::btn_ghost)
                .on_press(Message::ClearRecent)
                .into(),
        );
        container(rtl_row(self.direction(), theme::SPACE_SM, entries))
            .padding([theme::SPACE_XS, 12.0])
            .width(Length::Fill)
            .style(theme::strip_bar)
            .into()
    }

    /// Find and replace over the whole document. The match is exact-case text.
    fn search_bar(&self) -> Element<'_, Message> {
        let find_placeholder = self.t("search.find_placeholder");
        let replace_placeholder = self.t("search.replace_placeholder");
        let children = vec![
            text_input(&find_placeholder, &self.search)
                .id(FocusTarget::Search.id())
                .on_input(Message::SearchChanged)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .style(theme::input)
                .width(Length::Fixed(240.0))
                .into(),
            text_input(&replace_placeholder, &self.replacement)
                .id(FocusTarget::Replacement.id())
                .on_input(Message::ReplacementChanged)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .style(theme::input)
                .width(Length::Fixed(240.0))
                .into(),
            button(text(self.t("search.find_next")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::FindNext)
                .into(),
            button(text(self.t("search.replace")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::ReplaceCurrent)
                .into(),
            button(text(self.t("search.replace_all")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_ghost)
                .on_press(Message::ReplaceAll)
                .into(),
            space::horizontal().into(),
        ];
        container(rtl_row(self.direction(), theme::SPACE_SM, children))
            .padding([theme::CONTROL_PAD_Y, 12.0])
            .width(Length::Fill)
            .style(theme::strip_bar)
            .into()
    }

    fn menu_bar(&self) -> Element<'_, Message> {
        let sep = || {
            container(Space::new().width(1).height(18))
                .style(theme::divider_style)
                .padding([0, 2])
        };

        let mut menus = row![].spacing(theme::SPACE_XS).align_y(Alignment::Center);
        for category in CommandCategory::ALL {
            let is_open = self.open_menu == Some(category);
            let style = if is_open {
                theme::btn_active
            } else {
                theme::btn_ghost
            };
            menus = menus.push(
                button(
                    text(self.t(category.menu_key()))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(style)
                .on_press(Message::MenuToggled(category)),
            );
        }

        let theme_id = if self.dark {
            "view.light_theme"
        } else {
            "view.dark_theme"
        };
        let palette_style = if self.show_palette {
            theme::btn_active
        } else {
            theme::btn_ghost
        };

        let update_badge = match (&self.update_available, self.show_update_center) {
            (Some(offer), false) => {
                let badge_key = if offer.mandatory {
                    "update.badge_mandatory"
                } else {
                    "update.badge"
                };
                Some(
                    button(
                        text(self.tf(badge_key, &[("version", &offer.version)]))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_warning)
                    .on_press(Message::ToggleUpdateCenter),
                )
            }
            _ => None,
        };
        let mut bar = row![
            menus,
            sep(),
            button(text(self.t("menu.command_palette")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(palette_style)
                .on_press(Message::ToggleCommandPalette),
            space::horizontal(),
        ]
        .spacing(theme::SPACE_SM)
        .align_y(Alignment::Center);
        if let Some(badge) = update_badge {
            bar = bar.push(badge).push(sep());
        }
        bar = bar.push(
            button(text(self.t(theme_id)).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::ToggleTheme),
        );
        container(bar)
            .padding([6, 12])
            .width(Length::Fill)
            .style(theme::menu_bar)
            .into()
    }

    /// The open menu's dropdown card, rendered above the click-catcher layer.
    fn menu_dropdown(&self) -> Element<'_, Message> {
        let Some(category) = self.open_menu else {
            return Space::new().width(0).height(0).into();
        };
        let mut items: Vec<Element<'_, Message>> = Vec::new();
        for command in commands::in_category(category) {
            let available = self.command_available(command.id);
            let label = self.t(command.label_key);
            let hint = command
                .shortcut_action
                .and_then(|action| self.preferences.shortcut(action))
                .map(|shortcut| shortcut.to_spec())
                .unwrap_or_default();
            let mut content = row![text(label).size(theme::TEXT_BODY)]
                .spacing(theme::SPACE_SM)
                .align_y(Alignment::Center);
            if !hint.is_empty() {
                content = content
                    .push(space::horizontal())
                    .push(text(hint).size(theme::TEXT_SMALL).style(subtle_text_style));
            }
            let item = button(content)
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .width(Length::Fill)
                .style(theme::btn_ghost)
                .on_press_maybe(if available {
                    Some(Message::RunCommand(command.id))
                } else {
                    None
                });
            items.push(item.into());
        }
        let popup = container(column(items).spacing(2.0))
            .width(Length::Fixed(248.0))
            .padding(theme::SPACE_XS)
            .style(theme::menu_popup);
        let direction = self.direction();
        let padding = if direction.is_rtl() {
            Padding::ZERO.top(MENU_BAR_OFFSET).right(12.0)
        } else {
            Padding::ZERO.top(MENU_BAR_OFFSET).left(12.0)
        };
        let align_x = if direction.is_rtl() {
            Horizontal::Right
        } else {
            Horizontal::Left
        };
        container(popup)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding)
            .align_x(align_x)
            .align_y(Vertical::Top)
            .into()
    }

    /// The command palette card, centered over the dimmed shell.
    fn palette_overlay(&self) -> Element<'_, Message> {
        let results = self.palette_results();
        let selected = if results.is_empty() {
            0
        } else {
            self.palette_selection.min(results.len() - 1)
        };
        let mut popup = column![].spacing(theme::SPACE_SM);
        popup = popup.push(
            row![
                text(self.t("palette.title"))
                    .size(theme::TEXT_PANEL_TITLE)
                    .font(theme::ui_semibold_font()),
                space::horizontal(),
                button(text(self.t("palette.close")).size(theme::TEXT_SMALL))
                    .padding([4, 9])
                    .style(theme::btn_ghost)
                    .on_press(Message::PaletteClose),
            ]
            .spacing(theme::SPACE_SM)
            .align_y(Alignment::Center),
        );
        popup = popup.push(
            text_input(&self.t("palette.placeholder"), &self.palette_query)
                .id(FocusTarget::PaletteQuery.id())
                .on_input(Message::PaletteQueryChanged)
                .on_submit(Message::PaletteSubmit)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .style(theme::input)
                .width(Length::Fill),
        );
        if results.is_empty() {
            popup = popup.push(empty_state(
                text(self.t("palette.empty"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            ));
        } else {
            let mut rows = column![].spacing(2.0);
            for (index, command) in results.iter().enumerate() {
                let label = self.t(command.label_key);
                let category = self.t(command.category.menu_key());
                let hint = command
                    .shortcut_action
                    .and_then(|action| self.preferences.shortcut(action))
                    .map(|shortcut| shortcut.to_spec())
                    .unwrap_or_default();
                let mut content = row![
                    text(label).size(theme::TEXT_BODY),
                    space::horizontal(),
                    text(category)
                        .size(theme::TEXT_SMALL)
                        .style(subtle_text_style),
                ]
                .spacing(theme::SPACE_SM)
                .align_y(Alignment::Center);
                if !hint.is_empty() {
                    content =
                        content.push(text(hint).size(theme::TEXT_SMALL).style(subtle_text_style));
                }
                let style = if index == selected {
                    theme::btn_active
                } else {
                    theme::btn_ghost
                };
                rows = rows.push(
                    button(content)
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .width(Length::Fill)
                        .style(style)
                        .on_press(Message::PaletteRun(index)),
                );
            }
            popup = popup.push(scrollable(rows).height(Length::Fixed(320.0)));
        }
        popup = popup.push(
            text(self.t("palette.hint"))
                .size(theme::TEXT_SMALL)
                .style(subtle_text_style),
        );
        let card = container(popup)
            .width(Length::Fixed(560.0))
            .padding(theme::SPACE_MD)
            .style(theme::palette_card);
        container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Top)
            .padding(Padding::ZERO.top(88.0))
            .into()
    }

    fn toolbar(&self, issues: &[ValidationIssue]) -> Element<'_, Message> {
        let count = self.document.paragraph_count();
        let paragraphs = self.tf("toolbar.paragraphs", &[("count", &count.to_string())]);
        let summary = self.localized_issue_summary(issues);
        let checks = self.tf("toolbar.checks", &[("summary", &summary)]);
        let history = self.localized_history_label();
        let media_id = if self.show_media {
            "view.hide_media"
        } else {
            "view.show_media"
        };
        let has_errors = issues
            .iter()
            .any(|i| i.severity() == ValidationSeverity::Error);
        let checks_style = if self.show_issues {
            theme::btn_active
        } else if has_errors {
            theme::btn_error_row
        } else if !issues.is_empty() {
            theme::btn_warning
        } else {
            theme::btn_ghost
        };
        let tab_style = |active: bool| {
            if active {
                theme::btn_active
            } else {
                theme::btn_ghost
            }
        };

        let sep = || {
            container(Space::new().width(1).height(18))
                .style(theme::divider_style)
                .padding([0, 2])
        };
        let tab = |label: String, active: bool, message: Message| {
            button(
                text(label)
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font()),
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(tab_style(active))
            .on_press(message)
        };
        let mut left = row![
            container(
                text(paragraphs)
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
            )
            .padding([3, 9])
            .style(theme::pill),
            container(
                text(self.document.format().name().to_string())
                    .size(theme::TEXT_SMALL)
                    .font(theme::mono_font())
            )
            .padding([3, 9])
            .style(theme::pill_accent),
        ]
        .spacing(theme::SPACE_SM)
        .align_y(Alignment::Center);
        if !history.is_empty() {
            left =
                left.push(
                    text(history)
                        .size(theme::TEXT_SMALL)
                        .style(|t: &Theme| text::Style {
                            color: Some(theme::tokens(t).text_subtle),
                        }),
                );
        }

        // Build the tabs explicitly so each group reads as one control cluster.
        let panels = row![
            button(
                text(checks)
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font())
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(checks_style)
            .on_press(Message::ToggleIssues),
            tab(self.t(media_id), self.show_media, Message::ToggleMedia,),
            sep(),
            tab(self.t("toolbar.ocr"), self.show_ocr, Message::ToggleOcr),
            tab(self.t("toolbar.ai"), self.show_ai, Message::ToggleAi),
            tab(
                self.t("toolbar.workspace"),
                self.show_workspace,
                Message::ToggleWorkspace,
            ),
            tab(
                self.t("toolbar.speech"),
                self.show_speech,
                Message::ToggleSpeech,
            ),
            sep(),
            tab(
                self.t("toolbar.batch"),
                self.show_batch,
                Message::ToggleBatch
            ),
            tab(
                self.t("toolbar.preferences"),
                self.show_preferences,
                Message::TogglePreferences,
            ),
        ]
        .spacing(theme::SPACE_XS)
        .align_y(Alignment::Center);

        container(
            row![left, space::horizontal(), panels]
                .spacing(theme::SPACE_MD)
                .align_y(Alignment::Center),
        )
        .padding([4, 12])
        .width(Length::Fill)
        .style(theme::strip_bar)
        .into()
    }

    /// Timing and text findings under the default rules. A finding button
    /// selects its row, so the panel is a way into the document, not a report
    /// that sits beside it.
    fn issues_panel(&self, issues: &[ValidationIssue]) -> Element<'_, Message> {
        let mut body = column![].spacing(theme::SPACE_SM);
        if issues.is_empty() {
            body = body.push(empty_state(
                text(self.t("issues.no_findings"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            ));
        } else {
            body = body.push(
                text(self.t("issues.select_finding"))
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
            );
            for issue in issues.iter().take(12) {
                let is_error = issue.severity() == ValidationSeverity::Error;
                let severity = if is_error {
                    self.t("issues.error")
                } else {
                    self.t("issues.warning")
                };
                let message = issue.message();
                let line = self.tf(
                    "issues.finding_line",
                    &[("severity", &severity), ("message", &message)],
                );
                let row_btn_style = if is_error {
                    theme::btn_error_row
                } else {
                    theme::btn_warning
                };
                body = body.push(
                    button(
                        text(line)
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::SPACE_SM, theme::CONTROL_PAD_X])
                    .style(row_btn_style)
                    .on_press(Message::Select(issue.paragraph_index))
                    .width(Length::Fill),
                );
            }
            if issues.len() > 12 {
                let more = (issues.len() - 12).to_string();
                body = body.push(
                    text(self.tf("issues.and_more", &[("count", &more)]))
                        .size(theme::TEXT_SMALL)
                        .style(subtle_text_style),
                );
            }
        }

        let summary_pill_style = if issues.is_empty() {
            theme::pill_accent
        } else {
            theme::pill_warning
        };

        let header = rtl_row(
            self.direction(),
            theme::SPACE_SM,
            vec![
                text(self.t("issues.title"))
                    .size(theme::TEXT_PANEL_TITLE)
                    .font(theme::ui_semibold_font())
                    .into(),
                space::horizontal().into(),
                container(
                    text(self.localized_issue_summary(issues))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([2, 8])
                .style(summary_pill_style)
                .into(),
                button(
                    text(self.t("issues.fix_all"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press(Message::FixIssues)
                .into(),
                button(text(self.t("issues.close")).size(theme::TEXT_SMALL))
                    .padding([4, 9])
                    .style(theme::btn_ghost)
                    .on_press(Message::ToggleIssues)
                    .into(),
            ],
        );
        container(
            column![
                header,
                text(self.validation_summary())
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
                scrollable(body).height(Length::Fill),
            ]
            .spacing(theme::SPACE_SM),
        )
        .padding(theme::SPACE_MD)
        .width(Length::Fill)
        .height(Length::Fixed(190.0))
        .style(theme::panel)
        .into()
    }

    /// The checks summary in the current language ("1 error, 2 warnings").
    fn localized_issue_summary(&self, issues: &[ValidationIssue]) -> String {
        issue_summary(&self.localization, issues)
    }

    /// The toolbar's undo/redo wording in the current language.
    fn localized_history_label(&self) -> String {
        history_label(&self.localization, &self.document)
    }

    /// One line naming the active rules and count strategy.
    fn validation_summary(&self) -> String {
        let rules = self.validation_rules();
        let strategy = self.validation_strategy_label(rules.character_count);
        let cps = format_number(rules.max_characters_per_second);
        let line = format_number(rules.max_line_length);
        let lines = rules.max_lines.to_string();
        let min = format!("{:.0}", rules.min_duration_ms);
        let max = format!("{:.0}", rules.max_duration_ms);
        let gap = format!("{:.0}", rules.min_gap_ms);
        self.tf(
            "validation.summary",
            &[
                ("strategy", &strategy),
                ("cps", &cps),
                ("line", &line),
                ("lines", &lines),
                ("min", &min),
                ("max", &max),
                ("gap", &gap),
            ],
        )
    }

    /// The subtitle grid: a virtualized list with structured tabular columns
    /// so cue numbers and timecodes stay aligned regardless of script direction.
    fn grid(&self) -> Element<'_, Message> {
        let total = self.document.paragraph_count();
        let viewport_h = if self.viewport_h > 1.0 {
            self.viewport_h
        } else {
            360.0
        };
        let visible = (viewport_h / ROW_HEIGHT).ceil() as usize + 4;
        let start = (self.offset_y / ROW_HEIGHT) as usize;
        let end = (start + visible).min(total);

        let direction = self.direction();
        let text_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header_style = |t: &Theme| text::Style {
            color: Some(theme::tokens(t).text_subtle),
        };
        let col_header = container(
            row![
                text(self.t("grid.col_number"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(header_style)
                    .width(Length::Fixed(theme::COL_NUMBER_W))
                    .align_x(Horizontal::Right),
                text(self.t("editor.start"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(header_style)
                    .width(Length::Fixed(theme::COL_TIME_W)),
                text(self.t("editor.end"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(header_style)
                    .width(Length::Fixed(theme::COL_TIME_W)),
                text(self.t("grid.col_duration"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(header_style)
                    .width(Length::Fixed(theme::COL_DURATION_W))
                    .align_x(Horizontal::Right),
                text(self.t("grid.col_text"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(header_style)
                    .width(Length::Fill)
                    .align_x(text_alignment),
            ]
            .spacing(theme::SPACE_MD)
            .align_y(Alignment::Center),
        )
        .padding([4.0, theme::CONTROL_PAD_X])
        .width(Length::Fill)
        .style(theme::grid_header);

        let mut rows = column![].spacing(1.0);
        // Cue numbers travel with their rows: reversing the visual order must
        // never renumber a cue or change which document row a button selects.
        for (pos, index) in grid_window_indices(start, end, direction)
            .into_iter()
            .enumerate()
        {
            let paragraph = match self.document.paragraph(index) {
                Some(paragraph) => paragraph,
                None => continue,
            };
            let selected = self.selected == Some(index);
            let zebra = pos % 2 == 1;
            let start_tc = time_code_text(&paragraph.start_time);
            let end_tc = time_code_text(&paragraph.end_time);
            let dur_s = ((paragraph.end_time.total_milliseconds
                - paragraph.start_time.total_milliseconds)
                / 1000.0)
                .max(0.0);
            let dur_label = format!("{dur_s:.1}s");
            let row_text = paragraph.text.replace('\n', " ⏎ ");

            let num_color = move |t: &Theme| text::Style {
                color: Some(if selected {
                    theme::tokens(t).accent
                } else {
                    theme::tokens(t).text_subtle
                }),
            };
            let time_color = move |t: &Theme| text::Style {
                color: Some(if selected {
                    theme::tokens(t).text
                } else {
                    theme::tokens(t).text_muted
                }),
            };
            let dur_color = |t: &Theme| text::Style {
                color: Some(theme::tokens(t).text_subtle),
            };
            let row_content = row![
                text(paragraph.number.to_string())
                    .size(theme::TEXT_BODY)
                    .font(theme::mono_font())
                    .style(num_color)
                    .width(Length::Fixed(theme::COL_NUMBER_W))
                    .align_x(Horizontal::Right),
                text(start_tc)
                    .size(theme::TEXT_BODY)
                    .font(theme::mono_font())
                    .style(time_color)
                    .width(Length::Fixed(theme::COL_TIME_W)),
                text(end_tc)
                    .size(theme::TEXT_BODY)
                    .font(theme::mono_font())
                    .style(time_color)
                    .width(Length::Fixed(theme::COL_TIME_W)),
                text(dur_label)
                    .size(theme::TEXT_SMALL)
                    .font(theme::mono_font())
                    .style(dur_color)
                    .width(Length::Fixed(theme::COL_DURATION_W))
                    .align_x(Horizontal::Right),
                text(row_text)
                    .size(13)
                    .width(Length::Fill)
                    .align_x(text_alignment),
            ]
            .spacing(theme::SPACE_MD)
            .align_y(Alignment::Center);

            let row_button = button(
                container(row_content)
                    .width(Length::Fill)
                    .height(Length::Fixed(ROW_HEIGHT))
                    .align_y(Alignment::Center),
            )
            .padding([0.0, theme::CONTROL_PAD_X])
            .on_press(Message::Select(index))
            .width(Length::Fill)
            .style(move |theme: &Theme, status| theme::grid_row(theme, status, selected, zebra));
            rows = rows.push(row_button);
        }

        let list = scrollable(
            column![
                Space::new()
                    .width(Length::Fill)
                    .height(Length::Fixed(start as f32 * ROW_HEIGHT)),
                rows,
                Space::new()
                    .width(Length::Fill)
                    .height(Length::Fixed((total - end) as f32 * ROW_HEIGHT)),
            ]
            .width(Length::Fill),
        )
        .on_scroll(Message::Scrolled)
        .height(Length::Fill);

        container(
            column![col_header, list]
                .spacing(theme::SPACE_XS)
                .height(Length::Fill),
        )
        .padding(theme::SPACE_SM)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::panel)
        .into()
    }

    fn editor_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let selected_label = match self.selected {
            Some(index) => self.tf("editor.row_label", &[("number", &(index + 1).to_string())]),
            None => self.t("editor.no_row_selected"),
        };
        let editor_placeholder = self.t("editor.text_placeholder");
        let editor = text_input(&editor_placeholder, &self.editing)
            .id(FocusTarget::Editor.id())
            .on_input(Message::Edit)
            .style(theme::input)
            .size(15)
            .padding([10, 12]);

        let muted = |t: &Theme| text::Style {
            color: Some(theme::tokens(t).text_muted),
        };
        let time_placeholder = self.t("editor.time_placeholder");
        let timing = rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text(self.t("editor.start"))
                    .size(theme::TEXT_BODY)
                    .style(muted)
                    .into(),
                text_input(&time_placeholder, &self.timing_start)
                    .id(FocusTarget::TimingStart.id())
                    .on_input(Message::TimingStartChanged)
                    .style(theme::input)
                    .font(theme::mono_font())
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(128.0))
                    .into(),
                text(self.t("editor.end"))
                    .size(theme::TEXT_BODY)
                    .style(muted)
                    .into(),
                text_input(&time_placeholder, &self.timing_end)
                    .id(FocusTarget::TimingEnd.id())
                    .on_input(Message::TimingEndChanged)
                    .style(theme::input)
                    .font(theme::mono_font())
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(128.0))
                    .into(),
                button(
                    text(self.t("editor.apply_timing"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press(Message::ApplyTiming)
                .into(),
                space::horizontal().into(),
                button(text(self.t("editor.minus_100ms")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::ShiftTiming(-100))
                    .into(),
                button(text(self.t("editor.plus_100ms")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::ShiftTiming(100))
                    .into(),
                button(text(self.t("editor.all_minus_100ms")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::ShiftAllTiming(-100))
                    .into(),
                button(text(self.t("editor.all_plus_100ms")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::ShiftAllTiming(100))
                    .into(),
            ],
        );

        let characters = self.tf(
            "editor.char_count",
            &[("count", &self.editing.chars().count().to_string())],
        );
        let duration_pill: Element<'_, Message> =
            match self.selected.and_then(|idx| self.document.paragraph(idx)) {
                Some(p) => {
                    let dur = ((p.end_time.total_milliseconds - p.start_time.total_milliseconds)
                        / 1000.0)
                        .max(0.0);
                    container(
                        text(format!("{dur:.2}s"))
                            .size(theme::TEXT_SMALL)
                            .font(theme::mono_font()),
                    )
                    .padding([2, 8])
                    .style(theme::pill)
                    .into()
                }
                None => Space::new().width(0).height(0).into(),
            };
        let meta = rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                container(
                    text(selected_label)
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([2, 8])
                .style(theme::pill_accent)
                .into(),
                duration_pill,
                space::horizontal().into(),
                container(
                    text(characters)
                        .size(theme::TEXT_SMALL)
                        .font(theme::mono_font()),
                )
                .padding([2, 8])
                .style(theme::pill)
                .into(),
            ],
        );
        container(column![meta, editor, timing].spacing(theme::SPACE_MD))
            .padding(theme::SPACE_MD)
            .width(Length::Fill)
            .height(Length::Fixed(148.0))
            .style(theme::panel)
            .into()
    }

    /// The right-hand AI panel: an OpenAI-compatible endpoint behind the
    /// privacy gate, translating the whole document or the selected cue.
    fn ai_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let label_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header = self.panel_header(self.t("ai.title"), self.t("ai.close"), Message::ToggleAi);
        let mut body = column![header].spacing(theme::SPACE_SM);

        let cloud_label = self.t("ai.provider_cloud");
        let local_label = self.t("ai.provider_local");
        let provider_selected = match self.ai_provider {
            TranslationProviderKind::Cloud => cloud_label.clone(),
            TranslationProviderKind::Local => local_label.clone(),
        };
        let picked_local = local_label.clone();
        let provider_options = vec![cloud_label, local_label];
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("ai.provider"), label_alignment),
                space::horizontal().into(),
                pick_list(provider_options, Some(provider_selected), move |label| {
                    Message::AiProviderPicked(if label == picked_local {
                        TranslationProviderKind::Local
                    } else {
                        TranslationProviderKind::Cloud
                    })
                })
                .style(theme::pick_list_style)
                .font(theme::ui_font())
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .width(Length::Fixed(220.0))
                .text_size(theme::TEXT_BODY)
                .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("ai.languages"), label_alignment),
                text_input("auto", &self.ai_source)
                    .id(FocusTarget::AiSource.id())
                    .on_input(Message::AiSourceChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                text(self.t("ai.language_arrow"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style)
                    .into(),
                text_input("ar", &self.ai_target)
                    .id(FocusTarget::AiTarget.id())
                    .on_input(Message::AiTargetChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
            ],
        ));
        if self.ai_provider == TranslationProviderKind::Cloud {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.endpoint"), label_alignment),
                    text_input(&self.t("ai.endpoint_placeholder"), &self.ai_endpoint)
                        .id(FocusTarget::AiEndpoint.id())
                        .on_input(Message::AiEndpointChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fill)
                        .into(),
                ],
            ));
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.model"), label_alignment),
                    text_input(&self.t("ai.model_placeholder"), &self.ai_model)
                        .id(FocusTarget::AiModel.id())
                        .on_input(Message::AiModelChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fill)
                        .into(),
                ],
            ));
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.token_variable"), label_alignment),
                    text_input("SUBTITLE_RUST_AI_API_KEY", &self.ai_credential_env)
                        .id(FocusTarget::AiCredential.id())
                        .on_input(Message::AiCredentialChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fill)
                        .into(),
                ],
            ));
            body = body.push(
                checkbox(self.ai_cloud_consent)
                    .label(self.t("ai.cloud_consent"))
                    .on_toggle(|_| Message::AiConsentToggled)
                    .size(14)
                    .text_size(theme::TEXT_BODY)
                    .font(theme::ui_font())
                    .style(theme::checkbox_style),
            );
            // The disclosure acknowledgement is only meaningful for a remote
            // endpoint: a local endpoint answers on this machine and needs no
            // cloud disclosure, so the checkbox appears when the endpoint
            // leaves the machine and stays out of the way when it does not.
            let remote_endpoint =
                ai_orchestrator::privacy::classify_destination(Some(self.ai_endpoint.trim()), None)
                    .is_remote();
            if remote_endpoint {
                body = body.push(
                    container(
                        checkbox(self.ai_disclosure_acknowledged)
                            .label(self.t("ai.disclosure"))
                            .on_toggle(|_| Message::AiDisclosureToggled)
                            .size(14)
                            .text_size(theme::TEXT_BODY)
                            .font(theme::ui_font())
                            .style(theme::checkbox_style),
                    )
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_warning),
                );
            }
            body = body.push(
                checkbox(self.offline_mode)
                    .label(self.t("ai.offline_mode"))
                    .on_toggle(|_| Message::OfflineToggled)
                    .size(14)
                    .text_size(theme::TEXT_BODY)
                    .font(theme::ui_font())
                    .style(theme::checkbox_style),
            );
            let source_environment = self.t("ai.source_environment");
            let source_keyring = self.t("ai.source_keyring");
            let source_selected = match self.credential_source {
                CredentialSourceKind::Environment => source_environment.clone(),
                CredentialSourceKind::Keyring => source_keyring.clone(),
            };
            let picked_keyring = source_keyring.clone();
            let source_options = vec![source_environment, source_keyring];
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.credential_source"), label_alignment),
                    space::horizontal().into(),
                    pick_list(source_options, Some(source_selected), move |label| {
                        Message::CredentialSourcePicked(if label == picked_keyring {
                            CredentialSourceKind::Keyring
                        } else {
                            CredentialSourceKind::Environment
                        })
                    })
                    .style(theme::pick_list_style)
                    .font(theme::ui_font())
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .width(Length::Fixed(220.0))
                    .text_size(theme::TEXT_BODY)
                    .into(),
                ],
            ));
            // The credential lifecycle, for the store option: without it the
            // choice is a promise the application cannot keep, because nothing
            // in the product could put a token where a run reads one from.
            if self.credential_source == CredentialSourceKind::Keyring {
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        form_label(self.t("ai.token"), label_alignment),
                        text_input(&self.t("ai.token_placeholder"), &self.ai_token)
                            .id(FocusTarget::AiToken.id())
                            .secure(true)
                            .on_input(Message::AiTokenChanged)
                            .style(theme::input)
                            .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                            .size(theme::TEXT_BODY)
                            .width(Length::Fill)
                            .into(),
                    ],
                ));
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        button(
                            text(self.t("ai.save_token"))
                                .size(theme::TEXT_BODY)
                                .font(theme::ui_medium_font()),
                        )
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::StoreAiToken)
                        .into(),
                        button(
                            text(self.t("ai.remove_token"))
                                .size(theme::TEXT_BODY)
                                .font(theme::ui_medium_font()),
                        )
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_danger)
                        .on_press(Message::RemoveAiToken)
                        .into(),
                    ],
                ));
            }
            // Name where the token actually comes from, so the choice is
            // visible rather than implied by a pick list.
            let credential_env = self.ai_credential_env.trim();
            let token_source = match self.credential_source {
                CredentialSourceKind::Environment => {
                    self.tf("ai.env_description", &[("env", credential_env)])
                }
                CredentialSourceKind::Keyring => {
                    self.tf("ai.keyring_description", &[("env", credential_env)])
                }
            };
            body = body.push(
                text(token_source)
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
            );
        } else {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.llama_binary"), label_alignment),
                    text_input(
                        &self.t("ai.llama_binary_placeholder"),
                        &self.ai_llama_binary,
                    )
                    .id(FocusTarget::AiLlamaBinary.id())
                    .on_input(Message::AiLlamaBinaryChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                ],
            ));
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.t("ai.llama_model"), label_alignment),
                    text_input(&self.t("ai.llama_model_placeholder"), &self.ai_llama_model)
                        .id(FocusTarget::AiLlamaModel.id())
                        .on_input(Message::AiLlamaModelChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fill)
                        .into(),
                ],
            ));
            body = body.push(
                text(self.t("ai.local_description"))
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
            );
        }

        let selected = match self.selected {
            Some(index) => self.tf("ai.cue_selection", &[("number", &(index + 1).to_string())]),
            None => self.t("ai.no_selection"),
        };
        let busy = self.ai_busy;
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(
                    text(self.t("ai.translate_document"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press_maybe((!busy).then_some(Message::TranslateDocument))
                .into(),
                button(text(self.t("ai.translate_selected")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press_maybe((!busy).then_some(Message::TranslateSelected))
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(text(self.t("ai.save_settings")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::SaveAiSettings)
                    .into(),
                button(text(self.t("ai.cancel")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press_maybe(busy.then_some(Message::CancelTranslation))
                    .into(),
            ],
        ));
        body = body.push(
            text(self.tf("ai.selection", &[("selection", &selected)]))
                .size(theme::TEXT_SMALL)
                .style(muted_text_style),
        );
        if self.ai_busy {
            body = body.push(
                container(
                    text(self.t("ai.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        }
        if !self.ai_credential_status.is_empty() {
            body = body.push(
                text(self.ai_credential_status.clone())
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
            );
        }
        if !self.ai_error.is_empty() {
            body = body.push(
                container(text(&self.ai_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }
        if self.ai_applied > 0 && !self.ai_busy {
            let applied = self.tf(
                "ai.last_run_changed_cues",
                &[("count", &self.ai_applied.to_string())],
            );
            body = body.push(
                container(
                    text(applied)
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        }
        body = body.push(
            text(self.t("ai.description"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The right-hand preferences panel: theme, autosave cadence and every
    /// configurable shortcut, with one Save for the validated set.
    fn preferences_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let label_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header = self.panel_header(
            self.t("prefs.title"),
            self.t("prefs.close"),
            Message::TogglePreferences,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        body = body.push(rtl_row(
            direction,
            0.0,
            vec![
                text(self.t("prefs.theme"))
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font())
                    .style(muted_text_style)
                    .into(),
                space::horizontal().into(),
                button(
                    text(if self.dark {
                        self.t("prefs.use_light")
                    } else {
                        self.t("prefs.use_dark")
                    })
                    .size(theme::TEXT_SMALL),
                )
                .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::ToggleTheme)
                .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            0.0,
            vec![
                text(self.t("prefs.language"))
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font())
                    .style(muted_text_style)
                    .into(),
                space::horizontal().into(),
                pick_list(
                    [Language::En, Language::Ar].as_slice(),
                    Some(self.localization.current_language()),
                    Message::PreferenceLanguageChanged,
                )
                .style(theme::pick_list_style)
                .font(theme::ui_font())
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .width(Length::Fixed(120.0))
                .text_size(theme::TEXT_BODY)
                .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            0.0,
            vec![
                text(self.t("prefs.autosave_seconds"))
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font())
                    .style(muted_text_style)
                    .into(),
                space::horizontal().into(),
                text_input(
                    &self.t("prefs.autosave_placeholder"),
                    &self.preferences_autosave,
                )
                .id(FocusTarget::PreferencesAutosave.id())
                .on_input(Message::PreferenceAutosaveChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .width(Length::Fixed(80.0))
                .into(),
            ],
        ));
        body = body.push(section_title(self.t("prefs.timing_text_checks")));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("prefs.counting"), label_alignment),
                button(
                    text(self.validation_strategy_label(self.validation_strategy))
                        .size(theme::TEXT_SMALL),
                )
                .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::CycleValidationStrategy)
                .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_XS,
            vec![
                text(self.t("prefs.cps"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("prefs.cps_placeholder"), &self.validation_cps)
                    .id(FocusTarget::ValidationCps.id())
                    .on_input(Message::ValidationCpsChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, 6.0])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(55.0))
                    .into(),
                text(self.t("prefs.line"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(
                    &self.t("prefs.line_placeholder"),
                    &self.validation_line_length,
                )
                .id(FocusTarget::ValidationLineLength.id())
                .on_input(Message::ValidationLineLengthChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, 6.0])
                .size(theme::TEXT_BODY)
                .width(Length::Fixed(55.0))
                .into(),
                text(self.t("prefs.lines"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("prefs.lines_placeholder"), &self.validation_lines)
                    .id(FocusTarget::ValidationLines.id())
                    .on_input(Message::ValidationLinesChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, 6.0])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(45.0))
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_XS,
            vec![
                text(self.t("prefs.min_ms"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(
                    &self.t("prefs.min_ms_placeholder"),
                    &self.validation_min_duration,
                )
                .id(FocusTarget::ValidationMinDuration.id())
                .on_input(Message::ValidationMinDurationChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, 6.0])
                .size(theme::TEXT_BODY)
                .width(Length::Fixed(70.0))
                .into(),
                text(self.t("prefs.max_ms"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(
                    &self.t("prefs.max_ms_placeholder"),
                    &self.validation_max_duration,
                )
                .id(FocusTarget::ValidationMaxDuration.id())
                .on_input(Message::ValidationMaxDurationChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, 6.0])
                .size(theme::TEXT_BODY)
                .width(Length::Fixed(70.0))
                .into(),
                text(self.t("prefs.gap"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("prefs.gap_placeholder"), &self.validation_gap)
                    .id(FocusTarget::ValidationGap.id())
                    .on_input(Message::ValidationGapChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, 6.0])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(60.0))
                    .into(),
            ],
        ));
        body = body.push(
            text(self.t("prefs.validation_note"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );
        body = body.push(section_title(self.t("prefs.shortcuts")));
        for (index, &(action, label)) in preferences::ACTIONS.iter().enumerate() {
            let value = self
                .shortcut_edits
                .get(action)
                .map(String::as_str)
                .unwrap_or("");
            let message_action = action.to_string();
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    form_label(self.localize_action_label(label), label_alignment),
                    text_input(&self.t("prefs.shortcut_placeholder"), value)
                        .id(FocusTarget::Shortcut(index).id())
                        .on_input(move |value| {
                            Message::PreferenceShortcutChanged(message_action.clone(), value)
                        })
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fill)
                        .into(),
                ],
            ));
        }
        if !self.preferences_error.is_empty() {
            body = body.push(
                container(text(&self.preferences_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(
                    text(self.t("prefs.save"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press(Message::SavePreferences)
                .into(),
                button(text(self.t("prefs.reset")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::ResetPreferences)
                    .into(),
            ],
        ));
        body = body.push(
            text(self.t("prefs.shortcut_note"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The right-hand batch converter panel: queue files, choose where and
    /// what to convert, then read one outcome per file.
    fn batch_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let header = self.panel_header(
            self.t("batch.title"),
            self.t("batch.close"),
            Message::ToggleBatch,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        body = body.push(section_title(self.t("batch.inputs")));
        if self.batch_inputs.is_empty() {
            body = body.push(empty_state(
                text(self.t("batch.no_inputs"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            ));
        }
        for (index, path) in self.batch_inputs.iter().enumerate() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            body = body.push(rtl_row(
                direction,
                theme::SPACE_XS,
                vec![
                    text(name)
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .width(Length::Fill)
                        .into(),
                    button(text(self.t("batch.remove")).size(theme::TEXT_SMALL))
                        .padding([3.0, theme::INPUT_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::BatchRemoveInput(index))
                        .into(),
                ],
            ));
        }
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(text(self.t("batch.add_files")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::BatchAddFiles)
                    .into(),
                button(text(self.t("batch.clear_inputs")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::BatchClearInputs)
                    .into(),
            ],
        ));

        body = body.push(rtl_row(
            direction,
            0.0,
            vec![
                text(self.t("batch.output_dir"))
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font())
                    .style(muted_text_style)
                    .into(),
                space::horizontal().into(),
                button(text(self.t("batch.choose_dir")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::BatchChooseOutputDir)
                    .into(),
            ],
        ));
        body = body.push(
            text_input(&self.t("batch.output_placeholder"), &self.batch_output_dir)
                .id(FocusTarget::BatchOutputDir.id())
                .on_input(Message::BatchOutputDirChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY),
        );
        body = body.push(
            text(self.t("batch.target"))
                .size(theme::TEXT_BODY)
                .font(theme::ui_medium_font())
                .style(muted_text_style),
        );
        body = body.push(
            text_input(&self.t("batch.target_placeholder"), &self.batch_target)
                .id(FocusTarget::BatchTarget.id())
                .on_input(Message::BatchTargetChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY),
        );
        body = body.push(
            text(self.t("batch.target_note"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );
        body = body.push(
            checkbox(self.batch_overwrite)
                .label(self.t("batch.overwrite"))
                .on_toggle(|_| Message::BatchOverwriteToggled)
                .size(14)
                .text_size(theme::TEXT_BODY)
                .font(theme::ui_font())
                .style(theme::checkbox_style),
        );
        let run_label = if self.batch_busy {
            self.t("batch.busy")
        } else {
            self.t("batch.run")
        };
        let run = button(
            text(run_label)
                .size(theme::TEXT_BODY)
                .font(theme::ui_medium_font()),
        )
        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
        .style(theme::btn_primary);
        body = body.push(if self.batch_busy {
            run
        } else {
            run.on_press(Message::BatchRun)
        });

        if !self.batch_error.is_empty() {
            body = body.push(
                container(text(&self.batch_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }
        if let Some(report) = &self.batch_report {
            body = body.push(section_title(self.t("batch.report_title")));
            body = body.push(
                text(self.tf(
                    "batch.report_summary",
                    &[
                        ("converted", &report.converted().to_string()),
                        ("skipped", &report.skipped().to_string()),
                        ("failed", &report.failed().to_string()),
                    ],
                ))
                .size(theme::TEXT_SMALL)
                .style(muted_text_style),
            );
            for outcome in &report.outcomes {
                body = body.push(
                    text(self.batch_outcome_line(outcome))
                        .size(theme::TEXT_HINT)
                        .style(subtle_text_style),
                );
            }
        }

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The combined AI workspace panel: pick the source stage and whether
    /// translation and speech synthesis follow it, then run the sequence.
    fn workspace_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let header = self.panel_header(
            self.t("workspace.title"),
            self.t("workspace.close"),
            Message::ToggleWorkspace,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);
        body = body.push(
            text(self.t("workspace.hint"))
                .size(theme::TEXT_SMALL)
                .style(subtle_text_style),
        );
        body = body.push(
            text(self.t("workspace.source"))
                .size(theme::TEXT_BODY)
                .font(theme::ui_medium_font())
                .style(muted_text_style),
        );
        let mut source_buttons = Vec::new();
        for source in [
            workspace::Source::Document,
            workspace::Source::Speech,
            workspace::Source::Ocr,
        ] {
            let selected = self.workspace_source == source;
            let style = if selected {
                theme::btn_active
            } else {
                theme::btn_secondary
            };
            source_buttons.push(
                button(text(self.t(source.label_key())).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(style)
                    .on_press(Message::WorkspaceSource(source))
                    .into(),
            );
        }
        body = body.push(rtl_row(direction, theme::SPACE_XS, source_buttons));

        let not_set = self.t("workspace.not_set");
        let running = self.workspace_run.is_some();
        match self.workspace_source {
            workspace::Source::Document => {
                body = body.push(
                    text(self.tf(
                        "workspace.document_count",
                        &[("count", &self.document.paragraph_count().to_string())],
                    ))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
                );
            }
            workspace::Source::Speech => {
                let audio_label = self
                    .asr_audio
                    .as_ref()
                    .map(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string())
                    })
                    .unwrap_or_else(|| self.t("speech.audio_none"));
                body = body.push(
                    text(self.tf("workspace.speech_source", &[("file", &audio_label)]))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style),
                );
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        button(text(self.t("speech.open_audio")).size(theme::TEXT_SMALL))
                            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                            .style(theme::btn_secondary)
                            .on_press_maybe((!running).then_some(Message::OpenSpeechAudio))
                            .into(),
                        button(
                            text(self.t("workspace.open_speech_settings")).size(theme::TEXT_SMALL),
                        )
                        .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::ToggleSpeech)
                        .into(),
                    ],
                ));
            }
            workspace::Source::Ocr => {
                let image_label = self
                    .ocr_image
                    .as_ref()
                    .map(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string())
                    })
                    .unwrap_or_else(|| self.t("ocr.no_image"));
                body = body.push(
                    text(self.tf("workspace.ocr_source", &[("file", &image_label)]))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style),
                );
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        button(text(self.t("ocr.open_image")).size(theme::TEXT_SMALL))
                            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                            .style(theme::btn_secondary)
                            .on_press_maybe((!running).then_some(Message::OpenOcrImage))
                            .into(),
                        button(text(self.t("workspace.open_ocr_settings")).size(theme::TEXT_SMALL))
                            .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                            .style(theme::btn_ghost)
                            .on_press(Message::ToggleOcr)
                            .into(),
                    ],
                ));
            }
        }

        body = body.push(
            checkbox(self.workspace_translate)
                .label(self.t("workspace.translate"))
                .on_toggle(|_| Message::WorkspaceTranslateToggled)
                .size(14)
                .text_size(theme::TEXT_BODY)
                .font(theme::ui_font())
                .style(theme::checkbox_style),
        );
        if self.workspace_translate {
            let endpoint = if self.ai_endpoint.trim().is_empty() {
                not_set.clone()
            } else {
                self.ai_endpoint.trim().to_string()
            };
            let model = if self.ai_model.trim().is_empty() {
                not_set.clone()
            } else {
                self.ai_model.trim().to_string()
            };
            body = body.push(
                text(self.tf(
                    "workspace.translate_summary",
                    &[("endpoint", &endpoint), ("model", &model)],
                ))
                .size(theme::TEXT_SMALL)
                .style(muted_text_style),
            );
            body = body.push(
                button(text(self.t("workspace.open_ai_settings")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::ToggleAi),
            );
        }

        body = body.push(
            checkbox(self.workspace_tts)
                .label(self.t("workspace.tts"))
                .on_toggle(|_| Message::WorkspaceTtsToggled)
                .size(14)
                .text_size(theme::TEXT_BODY)
                .font(theme::ui_font())
                .style(theme::checkbox_style),
        );
        if self.workspace_tts {
            let output = if self.tts_output.trim().is_empty() {
                not_set
            } else {
                self.tts_output.trim().to_string()
            };
            body = body.push(
                text(self.tf("workspace.tts_summary", &[("output", &output)]))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            );
            body = body.push(
                button(text(self.t("workspace.open_speech_settings")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::ToggleSpeech),
            );
        }

        if let Some(stage) = self.workspace_active_stage() {
            let label = self.t(stage.label_key());
            body = body.push(
                container(
                    text(self.tf("workspace.running", &[("stage", &label)]))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
            if let Some(sequence) = self.workspace_run.as_ref() {
                let remaining = sequence.remaining().len();
                body = body.push(
                    text(self.tf("workspace.remaining", &[("count", &remaining.to_string())]))
                        .size(theme::TEXT_SMALL)
                        .style(subtle_text_style),
                );
            }
        } else if !self.workspace_error.is_empty() {
            body = body.push(
                container(text(&self.workspace_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }

        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(
                    text(self.t("workspace.run"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press_maybe((!running).then_some(Message::RunWorkspace))
                .into(),
                button(text(self.t("workspace.cancel")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press_maybe(running.then_some(Message::CancelWorkspace))
                    .into(),
            ],
        ));

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The speech panel: whisper.cpp transcription and local TTS.
    fn speech_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let label_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header = self.panel_header(
            self.t("speech.title"),
            self.t("speech.close"),
            Message::ToggleSpeech,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        body = body.push(section_title(self.t("speech.asr.title")));
        let audio_label = self
            .asr_audio
            .as_ref()
            .map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string())
            })
            .unwrap_or_else(|| self.t("speech.audio_none"));
        body = body.push(
            text(audio_label)
                .size(theme::TEXT_BODY)
                .style(muted_text_style),
        );
        body = body.push(
            button(text(self.t("speech.open_audio")).size(theme::TEXT_SMALL))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press_maybe(
                    (!self.asr_busy && !self.align_busy).then_some(Message::OpenSpeechAudio),
                ),
        );
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("speech.model"), label_alignment),
                text_input(&self.t("speech.model_placeholder"), &self.asr_model)
                    .id(FocusTarget::AsrModel.id())
                    .on_input(Message::AsrModelChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("speech.language"), label_alignment),
                text_input(&self.t("speech.language_placeholder"), &self.asr_language)
                    .id(FocusTarget::AsrLanguage.id())
                    .on_input(Message::AsrLanguageChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(70.0))
                    .into(),
                text(self.t("speech.gap"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("speech.gap_placeholder"), &self.asr_gap_ms)
                    .id(FocusTarget::AsrGap.id())
                    .on_input(Message::AsrGapChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(70.0))
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(
                    text(self.t("speech.transcribe"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press_maybe((!self.asr_busy && !self.align_busy).then_some(Message::RunAsr))
                .into(),
                button(text(self.t("speech.cancel")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press_maybe(self.asr_busy.then_some(Message::CancelAsr))
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(text(self.t("speech.align.button")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press_maybe(
                        (!self.asr_busy && !self.align_busy).then_some(Message::RunAlign),
                    )
                    .into(),
                button(text(self.t("speech.align.cancel")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press_maybe(self.align_busy.then_some(Message::CancelAlign))
                    .into(),
            ],
        ));

        if self.asr_busy {
            body = body.push(
                container(
                    text(self.t("speech.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.asr_error.is_empty() {
            body = body.push(
                container(text(&self.asr_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if let Some(transcription) = &self.asr {
            body = body.push(
                text(transcription.summary())
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            );
            let preview = transcription.preview();
            if preview.is_empty() {
                body = body.push(empty_state(
                    text(self.t("speech.no_text"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                ));
            } else {
                body = body.push(
                    text(self.t("speech.preview"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font())
                        .style(subtle_text_style),
                );
                body = body.push(
                    container(scrollable(text(preview).size(theme::TEXT_BODY)))
                        .width(Length::Fill)
                        .height(Length::Fixed(150.0))
                        .padding(theme::SPACE_SM)
                        .style(theme::subpanel),
                );
            }
            body = body.push(
                text(self.tf(
                    "speech.gap_used",
                    &[("gap", &format!("{:.0}", transcription.gap_ms))],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(
                        text(self.t("speech.insert_cues"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::AsrInsertCues)
                    .into(),
                    button(text(self.t("speech.replace_document")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::AsrReplaceDocument)
                        .into(),
                ],
            ));
            body = body.push(
                text(self.tf(
                    "speech.description",
                    &[
                        ("max_cues", &speech::MAX_CUES.to_string()),
                        ("max_chars", &speech::MAX_CUE_CHARS.to_string()),
                    ],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
        } else if self.alignment.is_none() && !self.align_busy && self.align_error.is_empty() {
            body = body.push(
                text(self.t("speech.panel_hint"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            );
        }

        if self.align_busy {
            body = body.push(
                container(
                    text(self.t("speech.align.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.align_error.is_empty() {
            body = body.push(
                container(text(&self.align_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if let Some(alignment) = &self.alignment {
            body = body.push(
                text(alignment.summary())
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            );
            let preview = alignment.preview();
            if preview.is_empty() {
                body = body.push(empty_state(
                    text(self.t("speech.no_text"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                ));
            } else {
                body = body.push(
                    text(self.t("speech.preview"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font())
                        .style(subtle_text_style),
                );
                body = body.push(
                    container(scrollable(text(preview).size(theme::TEXT_BODY)))
                        .width(Length::Fill)
                        .height(Length::Fixed(150.0))
                        .padding(theme::SPACE_SM)
                        .style(theme::subpanel),
                );
            }
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(
                        text(self.t("speech.insert_cues"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::AsrInsertCues)
                    .into(),
                    button(text(self.t("speech.replace_document")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::AsrReplaceDocument)
                        .into(),
                ],
            ));
            body = body.push(
                text(self.t("speech.align.description"))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        } else {
            body = body.push(
                text(self.t("speech.align.hint"))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        }

        body = body.push(section_title(self.t("speech.tts.title")));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text_input(&self.t("speech.tts.text_placeholder"), &self.tts_text)
                    .id(FocusTarget::TtsText.id())
                    .on_input(Message::TtsTextChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                button(text(self.t("speech.tts.from_selected")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::TtsFromSelectedCue)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text(self.t("speech.tts.output"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("speech.tts.output_placeholder"), &self.tts_output)
                    .id(FocusTarget::TtsOutput.id())
                    .on_input(Message::TtsOutputChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                button(text(self.t("speech.tts.choose_output")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::ChooseTtsOutput)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(
                    text(self.t("speech.tts.speak"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press_maybe((!self.tts_busy).then_some(Message::RunTts))
                .into(),
                button(text(self.t("speech.tts.cancel")).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press_maybe(self.tts_busy.then_some(Message::CancelTts))
                    .into(),
            ],
        ));
        if self.tts_busy {
            body = body.push(
                container(
                    text(self.t("speech.tts.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.tts_error.is_empty() {
            body = body.push(
                container(text(&self.tts_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if let Some(output) = &self.tts_written {
            body = body.push(
                text(self.tf(
                    "speech.tts.done",
                    &[("path", &output.display().to_string())],
                ))
                .size(theme::TEXT_SMALL)
                .font(theme::ui_medium_font())
                .style(accent_text_style),
            );
        }
        body = body.push(
            text(self.t("speech.backend_hint"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The right-hand OCR panel: choose an image, run local Tesseract, review
    /// the text, then insert timed cues or replace the selected cue.
    fn ocr_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let header =
            self.panel_header(self.t("ocr.title"), self.t("ocr.close"), Message::ToggleOcr);
        let mut body = column![header].spacing(theme::SPACE_SM);

        let image_label = self.ocr_image.as_ref().map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string())
        });
        match image_label {
            Some(name) => {
                body = body.push(text(name).size(theme::TEXT_BODY).style(muted_text_style))
            }
            None => {
                body = body.push(empty_state(
                    text(self.t("ocr.no_image"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                ))
            }
        }
        body = body.push(
            button(text(self.t("ocr.open_image")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::OpenOcrImage),
        );
        let result_showing = self.ocr.is_some() && !self.ocr_busy;
        let recognise_style = if result_showing {
            theme::btn_secondary
        } else {
            theme::btn_primary
        };
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text(self.t("ocr.language"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style)
                    .into(),
                text_input(&self.t("ocr.language_placeholder"), &self.ocr_language)
                    .id(FocusTarget::OcrLanguage.id())
                    .on_input(Message::OcrLanguageChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fixed(110.0))
                    .into(),
                button(
                    text(self.t("ocr.recognise"))
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(recognise_style)
                .on_press(Message::RunOcr)
                .into(),
            ],
        ));

        if self.ocr_busy {
            body = body.push(
                container(
                    text(self.t("ocr.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.ocr_error.is_empty() {
            body = body.push(
                container(text(&self.ocr_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if let Some(asset) = &self.ocr {
            body = body.push(
                text(self.ocr_summary(asset))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            );
            let preview = asset.preview();
            if preview.is_empty() {
                body = body.push(empty_state(
                    text(self.t("ocr.no_text"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                ));
            } else {
                body = body.push(
                    text(self.t("ocr.recognised_text"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font())
                        .style(subtle_text_style),
                );
                body = body.push(
                    container(scrollable(text(preview).size(theme::TEXT_BODY)))
                        .width(Length::Fill)
                        .height(Length::Fixed(150.0))
                        .padding(theme::SPACE_SM)
                        .style(theme::subpanel),
                );
            }
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    text(self.t("ocr.start"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                    text_input(&self.t("ocr.start_placeholder"), &self.ocr_start)
                        .id(FocusTarget::OcrStart.id())
                        .on_input(Message::OcrStartChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fixed(130.0))
                        .into(),
                    text(self.t("ocr.cue_ms"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                    text_input(&self.t("ocr.cue_ms_placeholder"), &self.ocr_cue_ms)
                        .id(FocusTarget::OcrDuration.id())
                        .on_input(Message::OcrCueDurationChanged)
                        .style(theme::input)
                        .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                        .size(theme::TEXT_BODY)
                        .width(Length::Fixed(70.0))
                        .into(),
                ],
            ));
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(
                        text(self.t("ocr.insert_cues"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::OcrInsert)
                    .into(),
                    button(text(self.t("ocr.replace_selected")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::OcrReplaceSelected)
                        .into(),
                ],
            ));
            body = body.push(
                text(self.tf(
                    "ocr.description",
                    &[
                        ("max_cues", &ocr::MAX_CUES.to_string()),
                        ("max_chars", &ocr::MAX_CUE_CHARS.to_string()),
                    ],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
        } else {
            body = body.push(
                text(self.t("ocr.panel_hint"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            );
        }

        body = body.push(section_title(self.t("ocr.video.title")));
        if self.ocr_video_busy {
            body = body.push(
                container(
                    text(self.t("ocr.video.sampling"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.ocr_video_error.is_empty() {
            body = body.push(
                container(text(&self.ocr_video_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if !self.ocr_video_summary.is_empty() {
            body = body.push(
                text(&self.ocr_video_summary)
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            );
        }
        if self
            .media
            .as_ref()
            .is_some_and(|media| media.video.is_some())
        {
            body = body.push(
                button(text(self.t("ocr.video.read_cues")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press_maybe((!self.ocr_video_busy).then_some(Message::RunVideoOcr)),
            );
            body = body.push(
                text(self.tf(
                    "ocr.video.description",
                    &[
                        (
                            "max_cues",
                            &media_pipeline::MAX_EMBEDDED_OCR_CUES.to_string(),
                        ),
                        (
                            "max_chars",
                            &media_pipeline::MAX_EMBEDDED_OCR_CHARS.to_string(),
                        ),
                    ],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
        } else {
            body = body.push(
                text(self.t("ocr.video.panel_hint"))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        }

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// Add the details of a loaded media asset to the panel.
    fn add_loaded_media<'a>(
        &'a self,
        asset: &'a MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        body = body.push(
            text(asset.display_name())
                .size(13)
                .font(theme::ui_medium_font()),
        );
        body = body.push(
            text(self.media_summary(asset))
                .size(theme::TEXT_SMALL)
                .style(muted_text_style),
        );
        if self.burn_busy {
            body = body.push(
                container(
                    text(self.t("burn.exporting"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.burn_error.is_empty() {
            body = body.push(
                container(text(&self.burn_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if let Some(output) = &self.burn_output {
            body = body.push(
                text(self.tf(
                    "burn.exported_path",
                    &[("path", &output.display().to_string())],
                ))
                .size(theme::TEXT_SMALL)
                .font(theme::ui_medium_font())
                .style(accent_text_style),
            );
        }

        body = self.add_media_preview(asset, body);
        body = self.add_media_timeline(asset, body);
        body = self.add_media_waveform(asset, body);
        body = self.add_media_tracks(body);
        body = self.add_media_sweep(body);

        for note in asset.notes.iter().take(2) {
            body = body.push(
                text(self.tf("media.note", &[("note", note)]))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        }
        // The sync section goes last on purpose: applying a shift removes its
        // suggestion rows, and no other control may move under a double-click.
        body = self.add_media_sync(body);
        body
    }

    /// Add the keyframe sweep controls: propose cue starts, then accept or
    /// dismiss them.
    ///
    /// The keyframe count is shown here rather than beside the tracks because
    /// it is the sweep's input: a user reading "3 keyframes" wants the button
    /// that turns them into cues.
    fn add_media_sweep<'a>(&'a self, mut body: Column<'a, Message>) -> Column<'a, Message> {
        if self.media_keyframes.is_empty() && self.media_sweep.is_empty() {
            return body;
        }
        let direction = self.direction();
        body = body.push(section_title(self.t("media.sweep_title")));
        if !self.media_keyframes.is_empty() {
            body = body.push(
                text(self.tf(
                    "media.keyframes",
                    &[("count", &self.media_keyframes.len().to_string())],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
        }
        body = body.push(
            button(text(self.t("media.sweep_propose")).size(theme::TEXT_SMALL))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press_maybe(
                    (!self.media_keyframes.is_empty()).then_some(Message::SweepKeyframes),
                ),
        );
        if !self.media_sweep.is_empty() {
            body = body.push(
                text(self.tf(
                    "media.sweep_count",
                    &[("count", &self.media_sweep.len().to_string())],
                ))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
            );
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(
                        text(self.t("media.sweep_accept"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::AcceptSweep)
                    .into(),
                    button(text(self.t("media.sweep_dismiss")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::DismissSweep)
                        .into(),
                ],
            ));
        }
        body
    }

    /// List the container's tracks, with an extract button for the subtitle
    /// ones.
    ///
    /// A single-file video routinely carries several languages of embedded
    /// subtitles and more than one audio track; without this the editor's only
    /// view of them is ffprobe in another window. The extraction writes beside
    /// the media file and never replaces it.
    fn add_media_tracks<'a>(&'a self, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let direction = self.direction();
        if !self.media_tracks_error.is_empty() {
            body = body.push(
                container(
                    text(self.tf("media.tracks_error", &[("error", &self.media_tracks_error)]))
                        .size(theme::TEXT_SMALL),
                )
                .padding(theme::SPACE_SM)
                .width(Length::Fill)
                .style(theme::callout_danger),
            );
            return body;
        }
        if self.media_tracks.is_empty() {
            return body;
        }
        body = body.push(section_title(self.t("media.tracks")));
        for track in &self.media_tracks {
            let label = text(track.label())
                .size(theme::TEXT_SMALL)
                .style(muted_text_style);
            if track.kind == video_engine::tracks::StreamKind::Subtitle {
                let index = track.index;
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        label.into(),
                        space::horizontal().into(),
                        button(text(self.t("media.extract")).size(theme::TEXT_SMALL))
                            .padding([3.0, theme::INPUT_PAD_X])
                            .style(theme::btn_secondary)
                            .on_press(Message::ExtractSubtitleTrack(index))
                            .into(),
                    ],
                ));
            } else {
                body = body.push(label);
            }
        }
        if !self.media_extract_status.is_empty() {
            body = body.push(
                text(&self.media_extract_status)
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        }
        body
    }

    /// Add the still frame or the audio-only notice.
    fn add_media_preview<'a>(
        &'a self,
        asset: &MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        if asset.video.is_none() {
            body = body.push(
                text(self.t("media.audio_only"))
                    .size(theme::TEXT_BODY)
                    .style(muted_text_style),
            );
            return body;
        }
        match &self.media_preview {
            Some(handle) => {
                body = body.push(
                    image_widget(handle.clone())
                        .width(Length::Fill)
                        .height(Length::Fixed(180.0))
                        .content_fit(iced::ContentFit::Contain),
                );
            }
            None => {
                body = body.push(
                    container(
                        text(self.t("media.no_frame"))
                            .size(theme::TEXT_BODY)
                            .style(muted_text_style),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(180.0))
                    .center(Length::Fill)
                    .style(theme::empty_state),
                );
            }
        }
        if !self.media_preview_error.is_empty() {
            body = body.push(
                text(&self.media_preview_error)
                    .size(theme::TEXT_SMALL)
                    .style(danger_text_style),
            );
        }
        body
    }

    /// Add the seek slider and preview controls.
    fn add_media_timeline<'a>(
        &'a self,
        asset: &MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let duration = asset.duration_ms();
        if duration.is_nan() || duration <= 0.0 {
            return body;
        }
        body = body.push(
            slider(
                0.0..=duration,
                self.media_position_ms.clamp(0.0, duration),
                Message::MediaSeek,
            )
            .on_release(Message::PreviewAtPosition),
        );
        let direction = self.direction();
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text(media::format_time(self.media_position_ms))
                    .size(theme::TEXT_SMALL)
                    .font(theme::mono_font())
                    .style(muted_text_style)
                    .into(),
                space::horizontal().into(),
                text(media::format_time(duration))
                    .size(theme::TEXT_SMALL)
                    .font(theme::mono_font())
                    .style(muted_text_style)
                    .into(),
            ],
        ));
        let play_label = if self.playback_state == audio_engine::PlaybackState::Playing {
            self.t("media.pause")
        } else {
            self.t("media.play")
        };
        let mut transport = vec![
            button(
                text(play_label)
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font()),
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(theme::btn_primary)
            .on_press(Message::TogglePlayback)
            .into(),
            button(text(self.t("media.stop")).size(theme::TEXT_BODY))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::StopPlayback)
                .into(),
        ];
        if !self.playback_error.is_empty() {
            transport.push(
                text(&self.playback_error)
                    .size(theme::TEXT_SMALL)
                    .style(danger_text_style)
                    .into(),
            );
        }
        body = body.push(rtl_row(direction, theme::SPACE_SM, transport));
        let mut controls = Vec::new();
        if asset.video.is_some() {
            controls.push(
                button(text(self.t("media.frame_here")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::PreviewAtPosition)
                    .into(),
            );
        }
        controls.push(
            button(
                text(if asset.video.is_some() {
                    self.t("media.frame_at_cue")
                } else {
                    self.t("media.seek_to_cue")
                })
                .size(theme::TEXT_SMALL),
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(theme::btn_secondary)
            .on_press(Message::PreviewAtCue)
            .into(),
        );
        body.push(rtl_row(direction, theme::SPACE_SM, controls))
    }

    /// Add the waveform and its cue markers.
    fn add_media_waveform<'a>(
        &'a self,
        asset: &'a MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        if let Some(waveform) = &asset.waveform {
            let cues = media::cue_fractions(self.document.subtitle(), asset.duration_ms());
            body = body.push(
                text(self.t("media.waveform"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
                    .style(muted_text_style),
            );
            body = body.push(
                Canvas::new(WaveformCanvas {
                    waveform: Some(waveform),
                    position: asset.position_fraction(self.media_position_ms),
                    cues,
                })
                .width(Length::Fill)
                .height(Length::Fixed(90.0)),
            );
        } else {
            body = body.push(empty_state(
                text(self.t("media.no_waveform"))
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style),
            ));
        }
        body
    }

    /// Add the audio sync and drift controls.
    ///
    /// The analyses are aids: each suggests a correction and changes nothing
    /// until the user presses its apply button, which moves cues in one undo
    /// step. Both buttons share one row above every result so a applied
    /// suggestion collapsing its rows cannot move another button under a
    /// double-click.
    fn add_media_sync<'a>(&'a self, mut body: Column<'a, Message>) -> Column<'a, Message> {
        let direction = self.direction();
        body = body.push(section_title(self.t("media.sync_drift_title")));
        let analysis_busy = self.sync_busy || self.drift_busy;
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                button(text(self.t("media.sync.detect")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press_maybe((!analysis_busy).then_some(Message::RunSyncDetection))
                    .into(),
                button(text(self.t("media.drift_detect")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press_maybe((!analysis_busy).then_some(Message::RunDriftDetection))
                    .into(),
            ],
        ));
        if self.sync_busy {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    text(self.t("media.sync.analysing"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                    space::horizontal().into(),
                    button(text(self.t("media.sync.cancel")).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::CancelSyncDetection)
                        .into(),
                ],
            ));
        } else if self.drift_busy {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    text(self.t("drift.running"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                    space::horizontal().into(),
                    button(text(self.t("media.sync.cancel")).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::CancelDriftDetection)
                        .into(),
                ],
            ));
        } else if !self.sync_error.is_empty() {
            body = body.push(
                container(text(&self.sync_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if !self.drift_error.is_empty() {
            body = body.push(
                container(text(&self.drift_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }
        if let Some(analysis) = &self.sync_result {
            if self.sync_result_is_current() {
                body = body.push(
                    text(self.tf(
                        "media.sync.suggestion",
                        &[
                            ("offset", &media::format_offset(analysis.offset_ms)),
                            ("coverage", &format!("{:.0}", analysis.coverage * 100.0)),
                            ("baseline", &format!("{:.0}", analysis.baseline * 100.0)),
                            ("margin", &format!("{:.0}", analysis.margin * 100.0)),
                        ],
                    ))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
                );
                body = body.push(
                    button(
                        text(self.t("media.sync.shift_all"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::ApplySyncOffset),
                );
                let ignored_note = if analysis.ignored_cues > 0 {
                    self.t("media.sync.ignored_note")
                } else {
                    String::new()
                };
                let truncated_note = if analysis.truncated {
                    self.t("media.sync.truncated_note")
                } else {
                    String::new()
                };
                body = body.push(
                    text(self.tf(
                        "media.sync.result_details",
                        &[
                            ("cues", &analysis.cues.to_string()),
                            ("ignored", &analysis.ignored_cues.to_string()),
                            ("ignored_note", &ignored_note),
                            ("truncated_note", &truncated_note),
                        ],
                    ))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
                );
            } else if !analysis_busy {
                body = body.push(
                    text(self.t("media.sync.changed_reanalyse"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style),
                );
            }
        } else if let Some(analysis) = &self.drift_result {
            if self.drift_result_is_current() {
                body = body.push(
                    text(self.tf(
                        "media.drift_suggestion",
                        &[
                            ("start", &media::format_offset(analysis.start_offset_ms)),
                            (
                                "start_at",
                                &format!("{:.2}", analysis.anchor_start_ms as f64 / 1_000.0),
                            ),
                            ("end", &media::format_offset(analysis.end_offset_ms)),
                            (
                                "end_at",
                                &format!("{:.2}", analysis.anchor_end_ms as f64 / 1_000.0),
                            ),
                            ("coverage", &format!("{:.0}", analysis.coverage * 100.0)),
                            (
                                "constant",
                                &format!("{:.0}", analysis.constant_coverage * 100.0),
                            ),
                            (
                                "improvement",
                                &format!("{:.0}", analysis.improvement * 100.0),
                            ),
                        ],
                    ))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
                );
                body = body.push(
                    button(
                        text(self.t("media.drift_correct"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::ApplyDriftCorrection),
                );
                let ignored_note = if analysis.ignored_cues > 0 {
                    self.t("media.sync.ignored_note")
                } else {
                    String::new()
                };
                let truncated_note = if analysis.truncated {
                    self.t("media.sync.truncated_note")
                } else {
                    String::new()
                };
                body = body.push(
                    text(self.tf(
                        "media.drift_result_details",
                        &[
                            ("cues", &analysis.cues.to_string()),
                            ("ignored", &analysis.ignored_cues.to_string()),
                            ("ignored_note", &ignored_note),
                            ("truncated_note", &truncated_note),
                        ],
                    ))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
                );
            } else if !analysis_busy {
                body = body.push(
                    text(self.t("media.drift_changed_reanalyse"))
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style),
                );
            }
        } else if !analysis_busy {
            body = body.push(
                text(self.t("media.sync_drift_description"))
                    .size(theme::TEXT_HINT)
                    .style(subtle_text_style),
            );
        }
        body
    }

    /// The right-hand media panel: a still frame, the seek timeline, the cue
    /// markers and the decoded waveform.
    fn media_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let header = self.panel_header(
            self.t("media.title"),
            self.t("media.hide"),
            Message::ToggleMedia,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        if self.media_busy {
            body = body.push(
                container(
                    text(self.t("media.analysing"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                )
                .padding(theme::SPACE_MD)
                .width(Length::Fill)
                .style(theme::subpanel),
            );
        } else if !self.media_error.is_empty() {
            body = body.push(
                container(
                    column![
                        text(&self.media_error)
                            .size(theme::TEXT_BODY)
                            .style(muted_text_style),
                        button(text(self.t("media.choose_another")).size(theme::TEXT_SMALL))
                            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                            .style(theme::btn_secondary)
                            .on_press(Message::OpenMedia),
                    ]
                    .spacing(theme::SPACE_SM),
                )
                .padding(theme::SPACE_SM)
                .width(Length::Fill)
                .style(theme::callout_danger),
            );
        } else if let Some(asset) = &self.media {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(text(self.t("media.open")).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::OpenMedia)
                        .into(),
                    button(text(self.t("media.burn")).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::INPUT_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::BurnSubtitles)
                        .into(),
                ],
            ));
            body = self.add_loaded_media(asset, body);
        } else {
            body = body.push(empty_state(
                column![
                    text(self.t("media.no_media"))
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                    button(
                        text(self.t("media.open_media"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                    )
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_primary)
                    .on_press(Message::OpenMedia),
                ]
                .spacing(theme::SPACE_SM),
            ));
        }

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The right-hand update center: verifies a signed manifest, downloads
    /// the artifact for this target, and installs it atomically with rollback.
    fn update_center_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let label_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header = self.panel_header(
            self.t("update.title"),
            self.t("update.close"),
            Message::ToggleUpdateCenter,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        body = body.push(
            text(self.tf(
                "update.version_label",
                &[("version", env!("CARGO_PKG_VERSION"))],
            ))
            .size(theme::TEXT_SMALL)
            .style(muted_text_style),
        );

        if self.offline_mode {
            body = body.push(
                container(
                    column![
                        text(self.t("update.offline_title"))
                            .size(theme::TEXT_BODY)
                            .font(theme::ui_medium_font()),
                        text(self.t("update.offline_notice"))
                            .size(theme::TEXT_SMALL)
                            .style(muted_text_style),
                    ]
                    .spacing(theme::SPACE_XS),
                )
                .padding(theme::SPACE_SM)
                .width(Length::Fill)
                .style(theme::callout_warning),
            );
        }

        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("update.url_label"), label_alignment),
                text_input(&self.t("update.url_placeholder"), &self.update_url)
                    .id(FocusTarget::UpdateUrl.id())
                    .on_input(Message::UpdateUrlChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("update.trust_anchor_label"), label_alignment),
                text_input(
                    &self.t("update.trust_anchor_placeholder"),
                    &self.update_trust_anchor,
                )
                .id(FocusTarget::UpdateTrustAnchor.id())
                .on_input(Message::UpdateTrustAnchorChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .width(Length::Fill)
                .into(),
            ],
        ));

        let stable_label = self.t("update.channel_stable");
        let beta_label = self.t("update.channel_beta");
        let nightly_label = self.t("update.channel_nightly");
        let selected_channel = match self.update_channel {
            updater::Channel::Stable => stable_label.clone(),
            updater::Channel::Beta => beta_label.clone(),
            updater::Channel::Nightly => nightly_label.clone(),
        };
        let beta_pick = beta_label.clone();
        let nightly_pick = nightly_label.clone();
        let channel_options = vec![stable_label, beta_label, nightly_label];
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("update.channel_label"), label_alignment),
                space::horizontal().into(),
                pick_list(channel_options, Some(selected_channel), move |label| {
                    let channel = if label == beta_pick {
                        updater::Channel::Beta
                    } else if label == nightly_pick {
                        updater::Channel::Nightly
                    } else {
                        updater::Channel::Stable
                    };
                    Message::UpdateChannelPicked(channel)
                })
                .style(theme::pick_list_style)
                .font(theme::ui_font())
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .width(Length::Fixed(180.0))
                .text_size(theme::TEXT_BODY)
                .into(),
            ],
        ));

        let state = self.update_machine.state();
        let busy = self.update_machine.is_busy();
        let paused = state == updater::state::UpdateState::Paused;
        let actions_blocked = busy || self.offline_mode;
        let check_blocked = actions_blocked
            || !matches!(
                state,
                updater::state::UpdateState::Idle
                    | updater::state::UpdateState::OfferReady
                    | updater::state::UpdateState::Cancelled
                    | updater::state::UpdateState::Failed
            );
        let check_label = if busy {
            self.t("update.working")
        } else {
            self.t("update.check")
        };
        body = body.push(
            button(
                text(check_label)
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font()),
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(theme::btn_primary)
            .on_press_maybe(if check_blocked {
                None
            } else {
                Some(Message::CheckForUpdate)
            }),
        );

        if !self.update_status.is_empty() {
            body = body.push(
                container(text(&self.update_status).size(theme::TEXT_SMALL))
                    .padding([theme::SPACE_XS, theme::SPACE_SM])
                    .width(Length::Fill)
                    .style(theme::subpanel),
            );
        }
        if !self.update_error.is_empty() {
            body = body.push(
                container(text(&self.update_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        }
        if state == updater::state::UpdateState::Downloading
            || state == updater::state::UpdateState::Cancelling
            || state == updater::state::UpdateState::Checking
            || paused
        {
            let mut controls: Vec<Element<'_, Message>> = Vec::new();
            if state == updater::state::UpdateState::Downloading
                && self.update_phase.load(std::sync::atomic::Ordering::Relaxed)
                    == UPDATE_PHASE_DOWNLOAD
            {
                controls.push(
                    button(text(self.t("update.pause")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::PauseUpdate)
                        .into(),
                );
            }
            if state != updater::state::UpdateState::Cancelling {
                let cancel_label = if paused {
                    self.t("update.discard")
                } else {
                    self.t("update.cancel")
                };
                controls.push(
                    button(text(cancel_label).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press(Message::CancelUpdate)
                        .into(),
                );
            }
            if !controls.is_empty() {
                body = body.push(rtl_row(direction, theme::SPACE_SM, controls));
            }
        }
        if let Some(handoff) = &self.update_package_handoff {
            body = body.push(
                container(
                    column![
                        text(self.t("update.package_handoff_title"))
                            .size(theme::TEXT_SMALL)
                            .font(theme::ui_medium_font()),
                        text(handoff.summary()).size(theme::TEXT_SMALL),
                    ]
                    .spacing(theme::SPACE_XS),
                )
                .padding(theme::SPACE_SM)
                .width(Length::Fill)
                .style(theme::callout_warning),
            );
        }

        if let Some(offer) = &self.update_available {
            let platform = offer.artifact.platform.as_str().to_string();
            let arch = offer.artifact.arch.as_str().to_string();
            let size = offer.artifact.size.to_string();
            let artifact_info = self.tf(
                "update.artifact_info",
                &[
                    ("version", &offer.version),
                    ("platform", &platform),
                    ("arch", &arch),
                    ("size", &size),
                ],
            );
            let digest_info = self.tf("update.digest_info", &[("sha256", &offer.artifact.sha256)]);
            let notes = if offer.notes.trim().is_empty() {
                self.t("update.notes_empty")
            } else {
                offer.notes.clone()
            };
            let mut card = column![
                section_title(self.t("update.offer_title")),
                text(artifact_info).size(theme::TEXT_SMALL),
                text(digest_info)
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
                text(self.t("update.notes"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font()),
                text(notes).size(theme::TEXT_SMALL).style(muted_text_style),
            ]
            .spacing(theme::SPACE_XS);
            if offer.mandatory {
                card = card.push(
                    container(text(self.t("update.mandatory_notice")).size(theme::TEXT_SMALL))
                        .padding(theme::SPACE_SM)
                        .width(Length::Fill)
                        .style(theme::callout_warning),
                );
            }
            let download_label = if busy {
                self.t("update.working")
            } else if paused {
                self.t("update.resume")
            } else {
                self.t("update.download")
            };
            let mut offer_actions: Vec<Element<'_, Message>> = vec![
                button(
                    text(download_label)
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_medium_font()),
                )
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_primary)
                .on_press_maybe(if actions_blocked {
                    None
                } else {
                    Some(Message::DownloadUpdate)
                })
                .into(),
            ];
            if !offer.mandatory {
                offer_actions.push(
                    button(text(self.t("update.remind_later")).size(theme::TEXT_BODY))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_ghost)
                        .on_press_maybe(if busy || paused {
                            None
                        } else {
                            Some(Message::RemindUpdateLater)
                        })
                        .into(),
                );
            }
            card = card.push(rtl_row(direction, theme::SPACE_SM, offer_actions));
            body = body.push(
                container(card)
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::subpanel),
            );
        }

        if self.update_backup.is_some() {
            let rollback_label = if busy {
                self.t("update.rolling_back")
            } else {
                self.t("update.rollback")
            };
            body = body.push(
                button(text(rollback_label).size(theme::TEXT_BODY))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_warning)
                    .on_press_maybe(if busy {
                        None
                    } else {
                        Some(Message::RollbackUpdate)
                    }),
            );
            let hint = if self.update_health.is_some() {
                self.t("update.health_hint")
            } else {
                self.t("update.restart_hint")
            };
            body = body.push(text(hint).size(theme::TEXT_SMALL).style(muted_text_style));
        }
        if !self.update_history.is_empty() {
            let mut history = column![
                text(self.t("update.history_title"))
                    .size(theme::TEXT_SMALL)
                    .font(theme::ui_medium_font())
            ]
            .spacing(theme::SPACE_XS);
            for entry in self.update_history.iter().rev() {
                history = history.push(text(entry).size(theme::TEXT_SMALL).style(muted_text_style));
            }
            body = body.push(
                container(history)
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::subpanel),
            );
        }
        if let Some(diagnostics) = &self.update_diagnostics {
            body = body.push(
                container(
                    column![
                        text(self.t("update.diagnostics_title"))
                            .size(theme::TEXT_SMALL)
                            .font(theme::ui_medium_font()),
                        text(diagnostics.to_log_line())
                            .size(theme::TEXT_HINT)
                            .style(muted_text_style),
                    ]
                    .spacing(theme::SPACE_XS),
                )
                .padding(theme::SPACE_SM)
                .width(Length::Fill)
                .style(theme::subpanel),
            );
        }
        body = body.push(
            text(self.t("update.footer"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    /// The right-hand spell-check panel: scans the document with a local
    /// backend and offers per-finding apply, change-all, ignore and add-word
    /// actions without ever sending text off the machine.
    fn spellcheck_panel(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let label_alignment = horizontal_alignment(body_text_alignment(direction), direction);
        let header = self.panel_header(
            self.t("spell.title"),
            self.t("spell.close"),
            Message::ToggleSpellcheck,
        );
        let mut body = column![header].spacing(theme::SPACE_SM);

        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("spell.language_label"), label_alignment),
                text_input(&self.t("spell.language_placeholder"), &self.spell_language)
                    .id(FocusTarget::SpellLanguage.id())
                    .on_input(Message::SpellLanguageChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("spell.folder_label"), label_alignment),
                text_input(&self.t("spell.folder_placeholder"), &self.spell_folder)
                    .id(FocusTarget::SpellFolder.id())
                    .on_input(Message::SpellFolderChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                button(text(self.t("spell.browse")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::SpellChooseFolder)
                    .into(),
            ],
        ));
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                form_label(self.t("spell.binary_label"), label_alignment),
                text_input(&self.t("spell.binary_placeholder"), &self.spell_binary)
                    .id(FocusTarget::SpellBinary.id())
                    .on_input(Message::SpellBinaryChanged)
                    .style(theme::input)
                    .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                    .size(theme::TEXT_BODY)
                    .width(Length::Fill)
                    .into(),
                button(text(self.t("spell.browse")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::SpellChooseBinary)
                    .into(),
            ],
        ));

        let scan_label = if self.spell_busy {
            self.t("spell.running")
        } else {
            self.t("spell.scan")
        };
        body = body.push(
            button(
                text(scan_label)
                    .size(theme::TEXT_BODY)
                    .font(theme::ui_medium_font()),
            )
            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
            .style(theme::btn_primary)
            .on_press_maybe(if self.spell_busy {
                None
            } else {
                Some(Message::RunSpellcheck)
            }),
        );

        if !self.spell_error.is_empty() {
            body = body.push(
                container(text(&self.spell_error).size(theme::TEXT_SMALL))
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::callout_danger),
            );
        } else if self.spell_busy {
            body = body.push(
                container(
                    text(self.t("spell.running"))
                        .size(theme::TEXT_SMALL)
                        .font(theme::ui_medium_font()),
                )
                .padding([3, 8])
                .style(theme::pill_accent),
            );
        } else if !self.spell_status.is_empty() {
            if self.spell_issues.is_empty() {
                body = body.push(empty_state(
                    text(&self.spell_status)
                        .size(theme::TEXT_BODY)
                        .style(muted_text_style),
                ));
            } else {
                body = body.push(
                    text(&self.spell_status)
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style),
                );
            }
        }

        if let Some(entry) = self.spell_undo.last() {
            body = body.push(rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    button(text(self.t("spell.undo")).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::SpellUndo)
                        .into(),
                    text(entry.description.clone())
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                ],
            ));
        }

        for (index, issue) in self.spell_issues.iter().enumerate() {
            let paragraph_index = (issue.paragraph_index + 1).to_string();
            let paragraph_label = self.tf("spell.paragraph", &[("index", &paragraph_index)]);
            let mut card = column![rtl_row(
                direction,
                theme::SPACE_SM,
                vec![
                    text(paragraph_label)
                        .size(theme::TEXT_SMALL)
                        .style(muted_text_style)
                        .into(),
                    text(issue.word.clone())
                        .size(theme::TEXT_BODY)
                        .font(theme::ui_semibold_font())
                        .into(),
                ],
            )]
            .spacing(theme::SPACE_XS);

            if issue.suggestions.is_empty() {
                card = card.push(
                    text(self.t("spell.no_suggestions"))
                        .size(theme::TEXT_SMALL)
                        .style(subtle_text_style),
                );
            } else {
                let mut suggestions = row![].spacing(theme::SPACE_XS).align_y(Alignment::Center);
                for suggestion in issue.suggestions.iter().take(6) {
                    suggestions = suggestions.push(
                        button(text(suggestion.clone()).size(theme::TEXT_SMALL))
                            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                            .style(theme::btn_secondary)
                            .on_press(Message::SpellApplySuggestion(index, suggestion.clone())),
                    );
                }
                card = card.push(suggestions);
            }

            let actions: Vec<Element<'_, Message>> = vec![
                button(text(self.t("spell.ignore")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::SpellIgnore(index))
                    .into(),
                button(text(self.t("spell.ignore_all")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_ghost)
                    .on_press(Message::SpellIgnoreAll(index))
                    .into(),
            ];
            card = card.push(rtl_row(direction, theme::SPACE_SM, actions));
            let mut dictionary_actions: Vec<Element<'_, Message>> = vec![
                button(text(self.t("spell.add_word")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::SpellAddWord(index))
                    .into(),
                button(text(self.t("spell.add_name")).size(theme::TEXT_SMALL))
                    .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                    .style(theme::btn_secondary)
                    .on_press(Message::SpellAddName(index))
                    .into(),
            ];
            if let Some(first) = issue.suggestions.first() {
                let change_all_label = self.tf("spell.change_all_hint", &[("replacement", first)]);
                dictionary_actions.push(
                    button(text(change_all_label).size(theme::TEXT_SMALL))
                        .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                        .style(theme::btn_secondary)
                        .on_press(Message::SpellChangeAll(index, first.clone()))
                        .into(),
                );
            }
            card = card.push(rtl_row(direction, theme::SPACE_SM, dictionary_actions));
            body = body.push(
                container(card)
                    .padding(theme::SPACE_SM)
                    .width(Length::Fill)
                    .style(theme::subpanel),
            );
        }
        body = body.push(
            text(self.t("spell.use_always_title"))
                .size(theme::TEXT_BODY)
                .font(theme::ui_semibold_font()),
        );
        body = body.push(
            checkbox(self.spell_remember_use_always)
                .label(self.t("spell.remember_use_always"))
                .on_toggle(|_| Message::SpellRememberToggled)
                .size(14)
                .text_size(theme::TEXT_BODY)
                .font(theme::ui_font())
                .style(theme::checkbox_style),
        );
        if self.spell_use_always.is_empty() {
            body = body.push(empty_state(
                text(self.t("spell.use_always_empty"))
                    .size(theme::TEXT_SMALL)
                    .style(muted_text_style),
            ));
        } else {
            for pair in &self.spell_use_always {
                body = body.push(rtl_row(
                    direction,
                    theme::SPACE_SM,
                    vec![
                        text(format!("{} → {}", pair.from, pair.to))
                            .size(theme::TEXT_SMALL)
                            .into(),
                        button(text(self.t("spell.use_always_remove")).size(theme::TEXT_HINT))
                            .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                            .style(theme::btn_ghost)
                            .on_press(Message::SpellRemoveUseAlways(pair.from.clone()))
                            .into(),
                    ],
                ));
            }
        }
        body = body.push(rtl_row(
            direction,
            theme::SPACE_SM,
            vec![
                text_input(
                    &self.t("spell.use_always_from_placeholder"),
                    &self.spell_use_always_from,
                )
                .id(FocusTarget::SpellUseAlwaysFrom.id())
                .on_input(Message::SpellUseAlwaysFromChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .width(Length::Fill)
                .into(),
                text_input(
                    &self.t("spell.use_always_to_placeholder"),
                    &self.spell_use_always_to,
                )
                .id(FocusTarget::SpellUseAlwaysTo.id())
                .on_input(Message::SpellUseAlwaysToChanged)
                .style(theme::input)
                .padding([theme::INPUT_PAD_Y, theme::INPUT_PAD_X])
                .size(theme::TEXT_BODY)
                .width(Length::Fill)
                .into(),
            ],
        ));
        body = body.push(
            button(text(self.t("spell.use_always_add")).size(theme::TEXT_SMALL))
                .padding([theme::CONTROL_PAD_Y, theme::CONTROL_PAD_X])
                .style(theme::btn_secondary)
                .on_press(Message::SpellAddUseAlways),
        );
        body = body.push(
            text(self.t("spell.footer"))
                .size(theme::TEXT_HINT)
                .style(subtle_text_style),
        );

        container(scrollable(body))
            .width(Length::Fixed(theme::SIDE_PANEL_W))
            .height(Length::Fill)
            .padding(theme::SPACE_MD)
            .style(theme::panel)
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let direction = self.direction();
        let is_dirty = self.document.is_dirty();
        let dirty = if is_dirty {
            self.t("statusbar.unsaved")
        } else {
            self.t("statusbar.saved")
        };
        let mut children: Vec<Element<'_, Message>> = vec![
            text(&self.status)
                .size(theme::TEXT_SMALL)
                .style(muted_text_style)
                .into(),
            space::horizontal().into(),
        ];
        if !self.autosave_status.is_empty() {
            children.push(
                text(&self.autosave_status)
                    .size(theme::TEXT_SMALL)
                    .style(subtle_text_style)
                    .into(),
            );
        }
        if !self.recoveries.is_empty() {
            let count = self.recoveries.len().to_string();
            children.push(
                container(
                    text(self.tf("statusbar.recovery_files", &[("count", &count)]))
                        .size(theme::TEXT_SMALL),
                )
                .padding([1, 7])
                .style(theme::pill_warning)
                .into(),
            );
        }
        children.push(
            container(text(dirty).size(theme::TEXT_SMALL))
                .padding([1, 8])
                .style(if is_dirty {
                    theme::pill_warning
                } else {
                    theme::pill_accent
                })
                .into(),
        );
        container(rtl_row(direction, theme::SPACE_SM, children))
            .padding([theme::SPACE_XS, 12.0])
            .width(Length::Fill)
            .style(theme::status_bar)
            .into()
    }
}

/// The media timeline drawing: waveform peaks, cue starts and the playhead.
///
/// The canvas owns the cue fractions but borrows the waveform from the loaded
/// asset. It draws one column per horizontal pixel, which keeps a ten-hour
/// file as cheap as a ten-second one.
struct WaveformCanvas<'a> {
    waveform: Option<&'a audio_engine::Waveform>,
    position: f32,
    cues: Vec<f32>,
}

impl canvas::Program<Message> for WaveformCanvas<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = CanvasFrame::new(renderer, bounds.size());
        let t = theme::tokens(theme);
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), t.canvas);
        let middle = bounds.height / 2.0;
        frame.fill_rectangle(
            Point::new(0.0, middle),
            Size::new(bounds.width, 1.0),
            t.border,
        );

        if let Some(waveform) = self.waveform
            && !waveform.is_empty()
        {
            let columns = bounds.width.round().max(1.0) as usize;
            let peaks = waveform.peaks_for_width(columns);
            let maximum = peaks.iter().copied().fold(0.0_f32, f32::max).max(0.001);
            let half = (bounds.height - 6.0).max(1.0) / 2.0;
            for (column, peak) in peaks.iter().enumerate() {
                let height = (peak / maximum).sqrt() * half;
                if height <= 0.0 {
                    continue;
                }
                frame.fill_rectangle(
                    Point::new(column as f32, middle - height),
                    Size::new(1.0, height * 2.0),
                    t.accent,
                );
            }
        }

        for cue in &self.cues {
            let x = cue.clamp(0.0, 1.0) * bounds.width;
            frame.fill_rectangle(
                Point::new(x, 0.0),
                Size::new(1.0, bounds.height),
                iced::Color {
                    a: 0.32,
                    ..t.text_muted
                },
            );
        }

        let playhead = self.position.clamp(0.0, 1.0) * bounds.width;
        frame.fill_rectangle(
            Point::new(playhead - 1.0, 0.0),
            Size::new(2.0, bounds.height),
            t.amber,
        );

        vec![frame.into_geometry()]
    }
}

/// "1 warning", "2 errors", "no issues": the toolbar and panel summary.
fn issue_summary(localization: &Localization, issues: &[ValidationIssue]) -> String {
    let errors = issues
        .iter()
        .filter(|issue| issue.severity() == ValidationSeverity::Error)
        .count();
    let warnings = issues.len() - errors;
    let errors_id = MessageId::new("issues.errors");
    let warnings_id = MessageId::new("issues.warnings");
    match (errors, warnings) {
        (0, 0) => localization.t(&MessageId::new("issues.no_issues")),
        (0, warnings) => localization.t_with(&warnings_id, &[("count", &warnings.to_string())]),
        (errors, 0) => localization.t_with(&errors_id, &[("count", &errors.to_string())]),
        (errors, warnings) => {
            let errors_text = localization.t_with(&errors_id, &[("count", &errors.to_string())]);
            let warnings_text =
                localization.t_with(&warnings_id, &[("count", &warnings.to_string())]);
            localization.t_with(
                &MessageId::new("issues.errors_warnings"),
                &[("errors", &errors_text), ("warnings", &warnings_text)],
            )
        }
    }
}

fn format_number(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// What the toolbar says about the undo history.
fn history_label(localization: &Localization, document: &Document) -> String {
    match (document.can_undo(), document.can_redo()) {
        (true, true) => localization.t(&MessageId::new("history.undo_redo")),
        (true, false) => localization.t(&MessageId::new("history.undo")),
        (false, true) => localization.t(&MessageId::new("history.redo")),
        (false, false) => String::new(),
    }
}

/// The status bar's wording for a document error, so a failure is stated rather
/// than swallowed.
fn describe(error: &DocumentError) -> String {
    error.to_string()
}

/// The command-key shortcut a key press stands for.
///
/// The platform's command modifier is `Ctrl` on Windows and Linux and `⌘` on
/// macOS, which `Modifiers::command` already resolves. Shift distinguishes
/// save-as from save and redo from undo; `Ctrl+Y` is accepted as a second redo
/// because Windows editors teach it.
/// Translate a reading-order alignment into the physical alignment the shell
/// can pass to iced. Centred stays centred; the other two swap in RTL.
fn horizontal_alignment(alignment: TextAlignment, direction: TextDirection) -> Horizontal {
    if alignment == TextAlignment::Center {
        Horizontal::Center
    } else if aligns_right(alignment, direction) {
        Horizontal::Right
    } else {
        Horizontal::Left
    }
}

/// Secondary text style used for metadata and form labels.
fn muted_text_style(t: &Theme) -> text::Style {
    text::Style {
        color: Some(theme::tokens(t).text_muted),
    }
}

/// Dimmed text style used for hints, notes, and column metadata.
fn subtle_text_style(t: &Theme) -> text::Style {
    text::Style {
        color: Some(theme::tokens(t).text_subtle),
    }
}

/// Brand accent text style used for positive completion messages.
fn accent_text_style(t: &Theme) -> text::Style {
    text::Style {
        color: Some(theme::tokens(t).accent),
    }
}

/// Semibold ink heading for a section inside a side panel.
fn section_title<'a>(label: impl Into<String>) -> Element<'a, Message> {
    text(label.into())
        .size(theme::TEXT_SECTION)
        .font(theme::ui_semibold_font())
        .into()
}

/// Quiet inset block for empty and placeholder states: soft fill, no border,
/// no nested-card look.
fn empty_state<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding([12, 12])
        .width(Length::Fill)
        .style(theme::empty_state)
        .into()
}

/// Fixed-width form label whose text aligns to the reading side of the panel.
fn form_label<'a>(label: String, alignment: Horizontal) -> Element<'a, Message> {
    container(
        text(label)
            .size(theme::TEXT_SMALL)
            .font(theme::ui_medium_font())
            .style(muted_text_style),
    )
    .width(Length::Fixed(theme::FORM_LABEL_W))
    .align_x(alignment)
    .into()
}

/// Accessible error text style for inline status messages.
fn danger_text_style(t: &Theme) -> text::Style {
    text::Style {
        color: Some(theme::danger_text(t)),
    }
}

/// Build a row whose children follow reading order: the first logical child is
/// drawn from the right edge in RTL and from the left edge in LTR. Spacing and
/// vertical alignment are identical in both directions.
fn rtl_row<'a>(
    direction: TextDirection,
    spacing: f32,
    children: Vec<Element<'a, Message>>,
) -> Row<'a, Message> {
    let mut children = children;
    if direction.is_rtl() {
        children.reverse();
    }
    let mut result = Row::new().spacing(spacing).align_y(Alignment::Center);
    for child in children {
        result = result.push(child);
    }
    result
}

/// The logical row indices a virtualized grid paints, in visual order.
///
/// The scroll spacers still use the document-ordered `start`/`end` window; only
/// the rows painted inside it follow the writing direction.
fn grid_window_indices(start: usize, end: usize, direction: TextDirection) -> Vec<usize> {
    let len = end.saturating_sub(start);
    (0..len)
        .filter_map(|position| {
            logical_index_at(position, len, direction).map(|offset| start + offset)
        })
        .collect()
}

/// The message a registry command id runs.
///
/// Every visible command id in [`commands::COMMANDS`] has an arm here; the
/// completeness test in this module fails if a future registry entry has no
/// implementation behind it.
fn message_for_command(id: &str) -> Option<Message> {
    match id {
        "file.new" => Some(Message::New),
        "file.open" => Some(Message::Open),
        "file.save" => Some(Message::Save),
        "file.save-as" => Some(Message::SaveAs),
        "file.burn" => Some(Message::BurnSubtitles),
        "file.restore-draft" => Some(Message::RestoreDraft),
        "file.discard-draft" => Some(Message::DiscardDrafts),
        "edit.undo" => Some(Message::Undo),
        "edit.redo" => Some(Message::Redo),
        "edit.insert" => Some(Message::Insert),
        "edit.delete" => Some(Message::Delete),
        "edit.split" => Some(Message::Split),
        "edit.merge" => Some(Message::Merge),
        "edit.sort" => Some(Message::SortByStartTime),
        "edit.find-next" => Some(Message::FindNext),
        "edit.replace-current" => Some(Message::ReplaceCurrent),
        "edit.replace-all" => Some(Message::ReplaceAll),
        "subtitle.apply-timing" => Some(Message::ApplyTiming),
        "subtitle.shift-earlier" => Some(Message::ShiftAllTiming(-1000)),
        "subtitle.shift-later" => Some(Message::ShiftAllTiming(1000)),
        "subtitle.spell-scan" => Some(Message::RunSpellcheck),
        "video.play-pause" => Some(Message::TogglePlayback),
        "video.stop" => Some(Message::StopPlayback),
        "video.preview-position" => Some(Message::PreviewAtPosition),
        "video.preview-cue" => Some(Message::PreviewAtCue),
        "video.sweep-keyframes" => Some(Message::SweepKeyframes),
        "video.accept-sweep" => Some(Message::AcceptSweep),
        "video.dismiss-sweep" => Some(Message::DismissSweep),
        "video.ocr" => Some(Message::RunVideoOcr),
        "audio.run-asr" => Some(Message::RunAsr),
        "audio.cancel-asr" => Some(Message::CancelAsr),
        "audio.run-align" => Some(Message::RunAlign),
        "audio.cancel-align" => Some(Message::CancelAlign),
        "audio.run-tts" => Some(Message::RunTts),
        "audio.cancel-tts" => Some(Message::CancelTts),
        "audio.detect-sync" => Some(Message::RunSyncDetection),
        "audio.cancel-sync" => Some(Message::CancelSyncDetection),
        "audio.apply-sync" => Some(Message::ApplySyncOffset),
        "audio.detect-drift" => Some(Message::RunDriftDetection),
        "audio.cancel-drift" => Some(Message::CancelDriftDetection),
        "audio.apply-drift" => Some(Message::ApplyDriftCorrection),
        "ai.translate-document" => Some(Message::TranslateDocument),
        "ai.translate-selected" => Some(Message::TranslateSelected),
        "ai.cancel" => Some(Message::CancelTranslation),
        "view.toggle-theme" => Some(Message::ToggleTheme),
        "view.toggle-media" => Some(Message::ToggleMedia),
        "view.toggle-ocr" => Some(Message::ToggleOcr),
        "view.toggle-ai" => Some(Message::ToggleAi),
        "view.toggle-workspace" => Some(Message::ToggleWorkspace),
        "view.toggle-speech" => Some(Message::ToggleSpeech),
        "view.toggle-batch" => Some(Message::ToggleBatch),
        "view.toggle-preferences" => Some(Message::TogglePreferences),
        "view.toggle-spellcheck" => Some(Message::ToggleSpellcheck),
        "view.toggle-update-center" => Some(Message::ToggleUpdateCenter),
        "tools.toggle-issues" => Some(Message::ToggleIssues),
        "tools.fix-issues" => Some(Message::FixIssues),
        "tools.open-media" => Some(Message::OpenMedia),
        "tools.open-speech-audio" => Some(Message::OpenSpeechAudio),
        "tools.open-ocr-image" => Some(Message::OpenOcrImage),
        "window.dismiss-panel" => Some(Message::DismissPanel),
        "window.focus-next" => Some(Message::FocusNext),
        "window.focus-previous" => Some(Message::FocusPrevious),
        "help.command-palette" => Some(Message::ToggleCommandPalette),
        "help.focus-editor" => Some(Message::SkipToEditor),
        "help.shortcuts" => Some(Message::TogglePreferences),
        "help.check-for-updates" => Some(Message::CheckForUpdate),
        _ => None,
    }
}

/// The message an action id stands for, when it has one.
fn message_for_action(action: &str) -> Option<Message> {
    match action {
        "new" => Some(Message::New),
        "open" => Some(Message::Open),
        "save" => Some(Message::Save),
        "save-as" => Some(Message::SaveAs),
        "undo" => Some(Message::Undo),
        "redo" => Some(Message::Redo),
        "find" => Some(Message::FindNext),
        "batch" => Some(Message::ToggleBatch),
        "preferences" => Some(Message::TogglePreferences),
        "close-panel" => Some(Message::DismissPanel),
        _ => None,
    }
}

/// Key presses for the menu bar and command palette overlay.
///
/// `iced::event::listen_with` sees keys even after a focused input captured
/// them, which is what lets the palette query field keep typing while arrow
/// navigation and Escape still work. Handlers guard on the palette or menu
/// being open, so events produced while both are closed are harmless no-ops.
fn overlay_key_message(
    event: iced::Event,
    _status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) = event
    else {
        return None;
    };
    if modifiers.command()
        && modifiers.shift()
        && !modifiers.alt()
        && let iced::keyboard::Key::Character(character) = key.as_ref()
        && character.eq_ignore_ascii_case("p")
    {
        return Some(Message::ToggleCommandPalette);
    }
    match key.as_ref() {
        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
            Some(Message::PaletteNavigate(-1))
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
            Some(Message::PaletteNavigate(1))
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
            Some(Message::PaletteSubmit)
        }
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
            Some(Message::PaletteClose)
        }
        _ => None,
    }
}

/// Parse a time the user typed.
///
/// Accepted: `hh:mm:ss,fff`, `hh:mm:ss.fff`, `mm:ss.fff`, or a plain number of
/// milliseconds. The field count is bounded, every field is non-negative, and
/// a non-finite value is refused rather than becoming a time code.
fn parse_time_code(text: &str) -> Option<f64> {
    let text = text.trim().replace([',', '٫'], ".");
    if text.is_empty() {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    if parts.len() == 1 {
        // Without separators the number is milliseconds, so "1500" is 1.5 s.
        let milliseconds: f64 = parts[0].trim().parse().ok()?;
        return (milliseconds >= 0.0 && milliseconds.is_finite()).then_some(milliseconds);
    }
    let mut seconds = 0.0f64;
    let last = parts.len() - 1;
    for (index, part) in parts.iter().enumerate() {
        let value: f64 = part.trim().parse().ok()?;
        if value < 0.0 || !value.is_finite() {
            return None;
        }
        // The last field is seconds and must stay below a minute; every field
        // in a three-field time is likewise bounded by the field above it.
        if index == last && value >= 60.0 {
            return None;
        }
        if parts.len() == 3 && index == last - 1 && value >= 60.0 {
            return None;
        }
        seconds = seconds * 60.0 + value;
    }
    let milliseconds = seconds * 1000.0;
    milliseconds.is_finite().then_some(milliseconds)
}

/// "hh:mm:ss,fff", the shape the grid shows.
fn time_code_text(time_code: &core::TimeCode) -> String {
    let total = time_code.total_milliseconds();
    let ms = (total % 1000.0) as i64;
    let seconds = (total / 1000.0) as i64 % 60;
    let minutes = (total / 60_000.0) as i64 % 60;
    let hours = (total / 3_600_000.0) as i64;
    format!("{hours:02}:{minutes:02}:{seconds:02},{ms:03}")
}

/// What a dropped file should open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropTarget {
    /// A subtitle document, either registry text or binary.
    Subtitle,
    /// An image for the OCR panel.
    Image,
    /// A video or audio file for the media panel.
    Media,
}

/// The image extensions the OCR panel accepts.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"];
/// The media extensions the media panel accepts.
const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "mov", "webm", "avi", "wmv", "flv", "m4a", "mp3", "wav", "flac", "ogg",
    "opus", "aac",
];

/// Get the localized "ready" status message.
fn localized_ready_status(localization: &Localization) -> String {
    localization.t(&MessageId::new("status.ready"))
}

/// Classify a dropped path by its lower-cased extension.
///
/// Anything that is not an image or a known media container is handed to
/// [`Document::load`], which detects the subtitle format from the content, so a
/// subtitle extension this list has never heard of is still tried rather than
/// silently ignored.
fn drop_target(path: &Path) -> DropTarget {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some(extension) if IMAGE_EXTENSIONS.contains(&extension) => DropTarget::Image,
        Some(extension) if MEDIA_EXTENSIONS.contains(&extension) => DropTarget::Media,
        _ => DropTarget::Subtitle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y::{PanelStates, WhichPanel, dismissal_target};

    #[test]
    fn the_cue_grid_direction_follows_the_ui_language() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        // Switching language persists preferences: never touch the real file.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        assert_eq!(app.direction(), TextDirection::Ltr);
        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));
        assert_eq!(app.direction(), TextDirection::Rtl);
        let _ = app.update(Message::PreferenceLanguageChanged(Language::En));
        assert_eq!(app.direction(), TextDirection::Ltr);
    }

    #[test]
    fn the_grid_window_is_ordered_by_the_writing_direction() {
        for direction in [TextDirection::Ltr, TextDirection::Rtl] {
            let indices = grid_window_indices(3, 7, direction);
            let expected = if direction.is_rtl() {
                vec![6, 5, 4, 3]
            } else {
                vec![3, 4, 5, 6]
            };
            assert_eq!(indices, expected, "cue numbers stay with their rows");
        }
        assert!(grid_window_indices(4, 4, TextDirection::Rtl).is_empty());
    }

    #[test]
    fn reading_order_alignment_maps_to_the_physical_alignment() {
        assert_eq!(
            horizontal_alignment(TextAlignment::Start, TextDirection::Ltr),
            Horizontal::Left
        );
        assert_eq!(
            horizontal_alignment(TextAlignment::Start, TextDirection::Rtl),
            Horizontal::Right
        );
        assert_eq!(
            horizontal_alignment(TextAlignment::End, TextDirection::Ltr),
            Horizontal::Right
        );
        assert_eq!(
            horizontal_alignment(TextAlignment::End, TextDirection::Rtl),
            Horizontal::Left
        );
        assert_eq!(
            horizontal_alignment(TextAlignment::Center, TextDirection::Rtl),
            Horizontal::Center
        );
    }

    #[test]
    fn the_keyboard_actions_dispatch_the_panel_messages() {
        assert!(matches!(
            message_for_action("batch"),
            Some(Message::ToggleBatch)
        ));
        assert!(matches!(
            message_for_action("preferences"),
            Some(Message::TogglePreferences)
        ));
        assert!(matches!(
            message_for_action("close-panel"),
            Some(Message::DismissPanel)
        ));
        assert!(message_for_action("unknown").is_none());
    }

    #[test]
    fn dismissing_chooses_the_topmost_open_panel() {
        assert_eq!(dismissal_target(PanelStates::closed()), WhichPanel::None);
        assert_eq!(
            dismissal_target(PanelStates {
                preferences: true,
                batch: true,
                workspace: true,
                update_center: true,
                spellcheck: true,
                ai: true,
                speech: true,
                ocr: true,
                media: true,
                issues: true,
            }),
            WhichPanel::Preferences,
            "the right-hand panel wins over the checks strip"
        );
        assert_eq!(
            dismissal_target(PanelStates {
                media: true,
                issues: true,
                ..PanelStates::closed()
            }),
            WhichPanel::Media
        );
        assert_eq!(
            dismissal_target(PanelStates {
                issues: true,
                ..PanelStates::closed()
            }),
            WhichPanel::Issues
        );
    }

    #[test]
    fn escape_closes_one_panel_at_a_time() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleBatch);
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_batch);
        assert!(
            !app.show_media,
            "the media panel was open under the batch panel"
        );

        let _ = app.update(Message::ToggleIssues);
        assert!(app.show_issues);
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_issues);
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_issues, "dismissing with nothing open is harmless");
    }

    #[test]
    fn the_panel_action_labels_are_localized() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        // Switching language persists preferences: never touch the real file.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        assert_eq!(
            app.localize_action_label("Batch converter"),
            "Batch converter"
        );
        assert_eq!(app.localize_action_label("Preferences"), "Preferences");
        assert_eq!(app.localize_action_label("Close panel"), "Close panel");
        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));
        assert_eq!(app.localize_action_label("Batch converter"), "محول الدفعات");
        assert_eq!(app.localize_action_label("Preferences"), "التفضيلات");
        assert_eq!(app.localize_action_label("Close panel"), "إغلاق اللوحة");
    }

    #[test]
    fn a_typed_time_accepts_the_forms_the_fields_show() {
        assert_eq!(parse_time_code("00:00:01,500"), Some(1500.0));
        assert_eq!(parse_time_code("00:00:01.500"), Some(1500.0));
        assert_eq!(parse_time_code("1:02.250"), Some(62_250.0));
        assert_eq!(parse_time_code("1500"), Some(1500.0));
        assert_eq!(parse_time_code(" 00:00:01٫5 "), Some(1500.0));
    }

    #[test]
    fn a_typed_time_refuses_what_is_not_a_time() {
        assert_eq!(parse_time_code(""), None);
        assert_eq!(parse_time_code("soon"), None);
        assert_eq!(parse_time_code("-1"), None);
        assert_eq!(parse_time_code("1:2:3:4"), None);
        assert_eq!(parse_time_code("1:99"), None);
        assert_eq!(parse_time_code("1:99:00"), None);
        assert_eq!(parse_time_code("NaN"), None);
        assert_eq!(parse_time_code("inf"), None);
    }

    #[test]
    fn the_dialogs_offer_every_extension_the_registry_answers_for() {
        for id in subtitle_formats::FormatRegistry::format_ids() {
            assert!(
                DIALOG_SUBTITLE_EXTENSIONS
                    .iter()
                    .any(|extension| extension.eq_ignore_ascii_case(&id.extension)),
                "no dialog filter offers {}, so a {} file cannot be picked",
                id.extension,
                id.name
            );
        }
        for id in subtitle_formats::BinaryFormatRegistry::format_ids() {
            assert!(
                DIALOG_SUBTITLE_EXTENSIONS
                    .iter()
                    .any(|extension| extension.eq_ignore_ascii_case(&id.extension)),
                "no dialog filter offers {}, so a {} file cannot be picked",
                id.extension,
                id.name
            );
        }
    }

    #[test]
    fn the_command_shortcuts_map_to_the_editing_commands() {
        use iced::keyboard::{Key, Modifiers};

        let key = |text: &str| Key::Character(text.into());
        let preferences = Preferences::default();
        let action = |modifiers, key| {
            preferences
                .action_for(modifiers, key)
                .and_then(message_for_action)
        };
        assert!(matches!(
            action(Modifiers::COMMAND, key("s")),
            Some(Message::Save)
        ));
        assert!(matches!(
            action(
                iced::keyboard::Modifiers::COMMAND | iced::keyboard::Modifiers::SHIFT,
                key("s")
            ),
            Some(Message::SaveAs)
        ));
        assert!(matches!(
            action(Modifiers::COMMAND, key("o")),
            Some(Message::Open)
        ));
        assert!(matches!(
            action(Modifiers::COMMAND, key("n")),
            Some(Message::New)
        ));
        assert!(matches!(
            action(Modifiers::COMMAND, key("z")),
            Some(Message::Undo)
        ));
        assert!(matches!(
            action(
                iced::keyboard::Modifiers::COMMAND | iced::keyboard::Modifiers::SHIFT,
                key("z")
            ),
            Some(Message::Redo)
        ));
        assert!(matches!(
            action(Modifiers::COMMAND, key("y")),
            Some(Message::Redo)
        ));
        assert!(matches!(
            action(Modifiers::COMMAND, key("f")),
            Some(Message::FindNext)
        ));
        assert!(
            action(iced::keyboard::Modifiers::NONE, key("s")).is_none(),
            "a bare letter must stay available to the text field"
        );
        assert!(action(Modifiers::COMMAND, key("q")).is_none());
        assert!(action(Modifiers::COMMAND, Key::Unidentified).is_none());
    }

    #[test]
    fn the_shell_can_make_the_first_paragraph_and_announce_a_draft() {
        let mut app = DesktopApp::new();
        assert_eq!(app.document.paragraph_count(), 0);

        let _ = app.update(Message::Insert);
        assert_eq!(app.document.paragraph_count(), 1);
        assert_eq!(app.selected, Some(0));

        let _ = app.update(Message::Edit("first line".to_string()));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "first line");
        assert!(app.document.is_dirty());
    }

    #[test]
    fn the_checks_report_an_overlap_and_open_from_a_finding() {
        use subtitle_engine::validation::ValidationIssueKind;

        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("First line".to_string()));
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("Second line".to_string()));
        let _ = app.update(Message::TimingStartChanged("1500".to_string()));
        let _ = app.update(Message::ApplyTiming);

        let issues = validate_with(app.document.subtitle(), &app.validation_rules());
        assert!(
            issues.iter().any(|issue| matches!(
                issue.kind,
                ValidationIssueKind::Overlap { milliseconds }
                    if (milliseconds - 500.0).abs() < 0.001
            )),
            "the second cue starts 500 ms before the first ends: {issues:?}"
        );
        assert_eq!(issue_summary(&Localization::new(), &issues), "1 error");

        assert!(!app.show_issues);
        let _ = app.update(Message::ToggleIssues);
        assert!(app.show_issues);
        let _ = app.update(Message::ToggleIssues);
        assert!(!app.show_issues);
    }

    #[test]
    fn a_clean_document_says_no_issues() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("Hello".to_string()));
        assert_eq!(
            issue_summary(
                &Localization::new(),
                &validate_with(app.document.subtitle(), &app.validation_rules())
            ),
            "no issues"
        );
    }

    #[test]
    fn the_summary_counts_errors_and_warnings_separately() {
        fn finding(severity: ValidationSeverity) -> ValidationIssue {
            let kind = match severity {
                ValidationSeverity::Error => {
                    subtitle_engine::validation::ValidationIssueKind::Overlap { milliseconds: 10.0 }
                }
                ValidationSeverity::Warning => {
                    subtitle_engine::validation::ValidationIssueKind::EmptyText
                }
            };
            ValidationIssue {
                paragraph_index: 0,
                paragraph_number: 1,
                kind,
            }
        }

        let english = Localization::new();
        assert_eq!(issue_summary(&english, &[]), "no issues");
        assert_eq!(
            issue_summary(&english, &[finding(ValidationSeverity::Warning)]),
            "1 warning"
        );
        assert_eq!(
            issue_summary(
                &english,
                &[
                    finding(ValidationSeverity::Error),
                    finding(ValidationSeverity::Warning),
                    finding(ValidationSeverity::Warning),
                ]
            ),
            "1 error, 2 warnings"
        );
        assert_eq!(
            issue_summary(&english, &[finding(ValidationSeverity::Error)]),
            "1 error"
        );
    }

    fn audio_asset(path: &str, duration_ms: f64) -> MediaAsset {
        MediaAsset {
            path: PathBuf::from(path),
            video: None,
            waveform: Some(audio_engine::Waveform {
                peaks: vec![0.2; 100],
                bucket_ms: 10.0,
                sample_rate: 8_000,
                truncated: false,
            }),
            duration_ms,
            notes: Vec::new(),
        }
    }

    fn video_asset(path: &str, duration_ms: f64) -> MediaAsset {
        MediaAsset {
            path: PathBuf::from(path),
            video: Some(video_engine::VideoInfo {
                width: 320,
                height: 240,
                duration_ms: Some(duration_ms),
                frame_rate: Some(25.0),
            }),
            waveform: None,
            duration_ms,
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_dropped_file_is_routed_by_its_extension() {
        assert_eq!(drop_target(Path::new("captions.PNG")), DropTarget::Image);
        assert_eq!(drop_target(Path::new("photo.jpeg")), DropTarget::Image);
        assert_eq!(drop_target(Path::new("clip.MKV")), DropTarget::Media);
        assert_eq!(drop_target(Path::new("voice.mp3")), DropTarget::Media);
        assert_eq!(drop_target(Path::new("captions.srt")), DropTarget::Subtitle);
        assert_eq!(
            drop_target(Path::new("broadcast.stl")),
            DropTarget::Subtitle
        );
        assert_eq!(
            drop_target(Path::new("unknown.xyz")),
            DropTarget::Subtitle,
            "an unknown extension is still tried as a subtitle rather than ignored"
        );
        assert_eq!(drop_target(Path::new("no-extension")), DropTarget::Subtitle);
    }

    #[test]
    fn accepting_a_sweep_inserts_its_proposals_as_one_undo_step() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        app.media = Some(video_asset("clip.mp4", 10_000.0));
        app.media_generation = 4;
        app.media_keyframes = vec![0.5, 2.0, 4.0];
        let before = app.document.paragraph_count();
        let snapshots = app.document.history_len();

        let _ = app.update(Message::SweepKeyframes);
        assert_eq!(app.media_sweep, vec![500.0, 2_000.0, 4_000.0]);
        assert_eq!(app.sweep_generation, 4);

        let _ = app.update(Message::AcceptSweep);
        assert_eq!(app.document.paragraph_count(), before + 3);
        assert_eq!(app.document.history_len(), snapshots + 1, "one undo step");
        assert!(app.media_sweep.is_empty());
        assert_eq!(app.selected, Some(before));

        let _ = app.update(Message::Undo);
        assert_eq!(
            app.document.paragraph_count(),
            before,
            "one undo removes all"
        );
    }

    #[test]
    fn a_dropped_subtitle_opens_as_a_document_and_a_folder_is_refused() {
        let path =
            std::env::temp_dir().join(format!("subtitle-rust-drop-{}.srt", std::process::id()));
        std::fs::write(&path, "1\n00:00:01,000 --> 00:00:02,000\nDropped\n")
            .expect("the dropped fixture is written");

        let mut app = DesktopApp::new();
        app.recent_path = None;
        app.recovery = None;
        let _ = app.update(Message::FileDropped(path.clone()));
        assert_eq!(app.document.paragraph_count(), 1);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "Dropped");
        assert!(app.status.contains("Opened"));
        assert!(app.status.contains("SubRip"));
        std::fs::remove_file(&path).expect("the fixture is removed");

        let folder = std::env::temp_dir();
        let before = app.document.paragraph_count();
        let _ = app.update(Message::FileDropped(folder));
        assert_eq!(app.document.paragraph_count(), before);
        assert!(app.status.contains("not a folder"));
    }

    #[test]
    fn a_dropped_image_opens_the_ocr_panel_without_recognising_it() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleMedia);
        let _ = app.update(Message::ToggleOcr);
        let _ = app.update(Message::FileDropped(PathBuf::from("captions.png")));

        assert_eq!(app.ocr_image.as_deref(), Some(Path::new("captions.png")));
        assert!(app.show_ocr);
        assert!(!app.show_media);
        assert!(app.ocr.is_none(), "no OCR runs until the user starts it");
        assert!(app.status.contains("OCR image"));
    }

    #[test]
    fn a_dropped_media_file_starts_the_background_analysis() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::FileDropped(PathBuf::from("clip.mp4")));

        assert!(app.media_busy);
        assert!(app.show_media);
        assert!(!app.show_ocr);
        assert!(app.status.contains("Analysing"));
        assert!(app.media_error.is_empty());
    }

    #[test]
    fn burning_requires_a_video_and_a_non_empty_document() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::BurnSubtitles);
        assert!(app.burn_error.contains("open a video"));
        assert!(!app.burn_busy);

        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::BurnSubtitles);
        assert!(app.burn_error.contains("no video stream"));

        app.media = Some(MediaAsset {
            path: PathBuf::from("clip.mp4"),
            video: Some(video_engine::VideoInfo {
                width: 320,
                height: 240,
                duration_ms: Some(5_000.0),
                frame_rate: Some(25.0),
            }),
            waveform: None,
            duration_ms: 5_000.0,
            notes: Vec::new(),
        });
        let _ = app.update(Message::BurnSubtitles);
        assert!(app.burn_error.contains("no cues"));
    }

    #[test]
    fn reading_captions_from_video_requires_a_video_and_a_document() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunVideoOcr);
        assert!(app.ocr_video_error.contains("open a video"));
        assert!(!app.ocr_video_busy);

        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::RunVideoOcr);
        assert!(app.ocr_video_error.contains("no video stream"));

        app.media = Some(MediaAsset {
            path: PathBuf::from("clip.mp4"),
            video: Some(video_engine::VideoInfo {
                width: 320,
                height: 240,
                duration_ms: Some(5_000.0),
                frame_rate: Some(25.0),
            }),
            waveform: None,
            duration_ms: 5_000.0,
            notes: Vec::new(),
        });
        let _ = app.update(Message::RunVideoOcr);
        assert!(app.ocr_video_error.contains("no timed cues"));

        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("placeholder".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:00,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:01,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        let _ = app.update(Message::RunVideoOcr);

        assert!(app.ocr_video_busy);
        assert_eq!(app.ocr_video_generation, 1);
        assert!(app.ocr_video_error.is_empty());
        assert!(app.status.contains("Reading captions"));

        let generation = app.ocr_video_generation;
        let _ = app.update(Message::RunVideoOcr);
        assert_eq!(app.ocr_video_generation, generation);
        assert!(app.status.contains("already in progress"));
    }

    fn sync_analysis(offset_ms: i64) -> audio_engine::SyncAnalysis {
        audio_engine::SyncAnalysis {
            offset_ms,
            coverage: 0.96,
            baseline: 0.42,
            margin: 0.54,
            cues: 2,
            ignored_cues: 0,
            speech_ms: 2_000.0,
            audio_ms: 5_000.0,
            truncated: false,
        }
    }

    fn two_cue_app() -> DesktopApp {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("First".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:00,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:01,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("Second".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:02,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:03,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        app
    }

    fn cue_times(app: &DesktopApp) -> Vec<(f64, f64)> {
        app.document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| {
                (
                    paragraph.start_time.total_milliseconds(),
                    paragraph.end_time.total_milliseconds(),
                )
            })
            .collect()
    }

    /// Deliver a sync result as the background task would, against the current
    /// cue times.
    fn deliver_sync_result(app: &mut DesktopApp, analysis: audio_engine::SyncAnalysis) {
        app.sync_busy = true;
        app.sync_generation = app.sync_generation.wrapping_add(1);
        app.sync_timing = app.timing_fingerprint();
        let generation = app.sync_generation;
        let _ = app.update(Message::SyncDetectionLoaded(generation, Ok(analysis)));
    }

    #[test]
    fn sync_detection_requires_media_and_two_timed_cues() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunSyncDetection);
        assert!(app.sync_error.contains("open a video"));
        assert!(!app.sync_busy);

        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::RunSyncDetection);
        assert!(app.sync_error.contains("two timed cues"));
        assert!(!app.sync_busy);

        let mut app = two_cue_app();
        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::RunSyncDetection);
        assert!(app.sync_busy);
        assert_eq!(app.sync_generation, 1);
        assert_eq!(app.sync_timing.len(), 2);
        assert!(app.status.contains("Comparing"));
    }

    #[test]
    fn applying_a_sync_offset_moves_every_cue_in_one_undo_step() {
        let mut app = two_cue_app();
        deliver_sync_result(&mut app, sync_analysis(1_500));
        assert!(app.sync_result.is_some());
        assert!(app.status.contains("+1.500 s"));

        let history = app.document.history_len();
        let _ = app.update(Message::ApplySyncOffset);
        assert_eq!(
            cue_times(&app),
            vec![(1_500.0, 2_500.0), (3_500.0, 4_500.0)]
        );
        assert_eq!(
            app.document.history_len(),
            history + 1,
            "the whole shift is one undo step"
        );
        assert!(app.sync_result.is_none());
        assert!(app.sync_error.is_empty());
        assert!(app.sync_timing.is_empty());
        assert!(app.status.contains("Shifted every cue"));

        let _ = app.update(Message::Undo);
        assert_eq!(cue_times(&app), vec![(0.0, 1_000.0), (2_000.0, 3_000.0)]);
    }

    #[test]
    fn a_refused_shift_keeps_the_valid_suggestion() {
        let mut app = two_cue_app();
        deliver_sync_result(&mut app, sync_analysis(-1_500));
        let before = cue_times(&app);
        let history = app.document.history_len();

        let _ = app.update(Message::ApplySyncOffset);

        assert_eq!(
            cue_times(&app),
            before,
            "a negative shift cannot cross zero"
        );
        assert_eq!(app.document.history_len(), history, "no undo step is taken");
        assert!(
            app.sync_result.is_some(),
            "the untouched document still matches the suggestion"
        );
        assert!(app.sync_error.contains("supported time range"));
        assert!(app.status.contains("Sync analysis"));
    }

    #[test]
    fn a_zero_sync_offset_takes_no_undo_step() {
        let mut app = two_cue_app();
        deliver_sync_result(&mut app, sync_analysis(0));
        let history = app.document.history_len();
        let before = cue_times(&app);

        let _ = app.update(Message::ApplySyncOffset);

        assert_eq!(cue_times(&app), before);
        assert_eq!(app.document.history_len(), history);
        assert!(app.sync_result.is_none());
        assert!(app.status.contains("already aligned"));
    }

    #[test]
    fn a_sync_result_is_refused_after_the_cue_times_change() {
        let mut app = two_cue_app();
        deliver_sync_result(&mut app, sync_analysis(1_500));
        let _ = app.update(Message::ShiftAllTiming(100));
        let shifted = cue_times(&app);
        let history = app.document.history_len();

        let _ = app.update(Message::ApplySyncOffset);

        assert_eq!(
            cue_times(&app),
            shifted,
            "a stale suggestion must not move the cues"
        );
        assert_eq!(app.document.history_len(), history, "no undo step is taken");
        assert!(app.sync_error.contains("changed since"));
        assert!(app.sync_result.is_none());
        assert!(app.status.contains("Sync analysis"));
    }

    #[test]
    fn a_sync_result_that_arrives_after_a_timing_edit_is_dropped() {
        let mut app = two_cue_app();
        app.sync_busy = true;
        app.sync_generation = 7;
        app.sync_timing = app.timing_fingerprint();
        let _ = app.update(Message::ShiftAllTiming(100));

        let _ = app.update(Message::SyncDetectionLoaded(7, Ok(sync_analysis(1_500))));

        assert!(app.sync_result.is_none());
        assert!(!app.sync_busy);
        assert!(app.sync_error.contains("changed"));
        assert!(app.status.contains("Sync analysis"));
    }

    #[test]
    fn a_stale_sync_result_does_not_replace_the_run_in_flight() {
        let mut app = two_cue_app();
        app.sync_busy = true;
        app.sync_generation = 2;

        let _ = app.update(Message::SyncDetectionLoaded(1, Ok(sync_analysis(1_500))));

        assert!(app.sync_busy, "the newer run is still in flight");
        assert!(app.sync_result.is_none());
    }

    #[test]
    fn a_sync_failure_is_reported_and_clears_the_busy_flag() {
        let mut app = two_cue_app();
        app.sync_busy = true;
        app.sync_generation = 3;

        let _ = app.update(Message::SyncDetectionLoaded(
            3,
            Err("no clear offset was found".to_string()),
        ));

        assert!(!app.sync_busy);
        assert!(app.sync_result.is_none());
        assert_eq!(app.sync_error, "no clear offset was found");
        assert!(app.status.contains("Sync analysis failed"));
    }

    #[test]
    fn a_new_document_cancels_the_sync_analysis() {
        let mut app = two_cue_app();
        let cancel = Cancel::new();
        app.sync_busy = true;
        app.sync_cancel = Some(cancel.clone());
        app.sync_result = Some(sync_analysis(1_500));
        app.sync_timing = app.timing_fingerprint();

        let _ = app.update(Message::New);

        assert!(!app.sync_busy);
        assert!(cancel.is_cancelled());
        assert!(app.sync_result.is_none());
        assert!(app.sync_timing.is_empty());
    }

    #[test]
    fn opening_a_document_cancels_the_sync_analysis() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let subtitle = directory.path().join("opened.srt");
        std::fs::write(&subtitle, "1\n00:00:00,000 --> 00:00:01,000\nhello\n")
            .expect("a subtitle file");
        let mut app = two_cue_app();
        app.recent_path = Some(directory.path().join("recent.json"));
        app.recovery = None;
        let cancel = Cancel::new();
        app.sync_busy = true;
        app.sync_cancel = Some(cancel.clone());
        app.sync_result = Some(sync_analysis(1_500));
        app.sync_timing = app.timing_fingerprint();

        app.apply_opened(Some(subtitle));

        assert!(!app.sync_busy);
        assert!(cancel.is_cancelled());
        assert!(app.sync_result.is_none());
        assert!(app.sync_timing.is_empty());
    }

    #[test]
    fn restoring_a_draft_cancels_the_sync_analysis() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let store = RecoveryStore::new(directory.path().join("recovery"));
        let mut app = two_cue_app();
        let bytes = app
            .document
            .serialize_for_recovery()
            .expect("the draft serializes");
        let meta = RecoveryMeta {
            original: Some("draft.srt".to_string()),
            format: app.document.format().name().to_string(),
            extension: app.document.format().extension().to_string(),
            binary: app.document.is_binary(),
        };
        store
            .snapshot(Some(Path::new("draft.srt")), &bytes, &meta)
            .expect("a recovery snapshot");
        app.recovery = Some(store.clone());
        app.recoveries = store.list();
        let cancel = Cancel::new();
        app.sync_busy = true;
        app.sync_cancel = Some(cancel.clone());
        app.sync_result = Some(sync_analysis(1_500));
        app.sync_timing = app.timing_fingerprint();

        let _ = app.update(Message::RestoreDraft);

        assert!(!app.sync_busy);
        assert!(cancel.is_cancelled());
        assert!(app.sync_result.is_none());
        assert!(app.sync_timing.is_empty());
    }

    #[test]
    fn cancelling_a_sync_analysis_drops_its_late_result() {
        let mut app = two_cue_app();
        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::RunSyncDetection);
        let generation = app.sync_generation;
        let cancel = app.sync_cancel.clone().expect("a cancellation flag");

        let _ = app.update(Message::CancelSyncDetection);
        let _ = app.update(Message::SyncDetectionLoaded(
            generation,
            Ok(sync_analysis(1_500)),
        ));

        assert!(!app.sync_busy);
        assert!(cancel.is_cancelled());
        assert!(app.sync_cancel.is_none());
        assert!(app.sync_result.is_none());
        assert!(app.status.contains("cancelled"));
    }

    #[test]
    fn a_text_edit_does_not_invalidate_a_sync_suggestion() {
        let mut app = two_cue_app();
        app.sync_busy = true;
        app.sync_generation = 9;
        app.sync_timing = app.timing_fingerprint();
        let _ = app.update(Message::Edit("changed text".to_string()));

        let _ = app.update(Message::SyncDetectionLoaded(9, Ok(sync_analysis(1_500))));

        assert!(app.sync_result.is_some(), "text is not part of the timing");
        assert!(app.sync_error.is_empty());
        let _ = app.update(Message::ApplySyncOffset);
        assert_eq!(
            cue_times(&app),
            vec![(1_500.0, 2_500.0), (3_500.0, 4_500.0)]
        );
        assert_eq!(
            app.document.subtitle().paragraphs[1].text,
            "changed text",
            "the text edit survives the timing shift"
        );
    }

    #[test]
    fn a_media_switch_cancels_the_sync_analysis() {
        let mut app = two_cue_app();
        let cancel = Cancel::new();
        app.sync_busy = true;
        app.sync_cancel = Some(cancel.clone());
        app.sync_result = Some(sync_analysis(1_500));
        app.sync_timing = app.timing_fingerprint();

        let _ = app.analyse_media(PathBuf::from("another.wav"));

        assert!(!app.sync_busy);
        assert!(cancel.is_cancelled());
        assert!(app.sync_result.is_none());
        assert!(app.sync_timing.is_empty());
    }

    #[test]
    fn a_second_sync_run_is_refused_while_one_is_in_flight() {
        let mut app = two_cue_app();
        app.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = app.update(Message::RunSyncDetection);
        let generation = app.sync_generation;

        let _ = app.update(Message::RunSyncDetection);

        assert_eq!(app.sync_generation, generation, "the running pass is kept");
        assert!(app.sync_busy);
        assert!(app.status.contains("already running"));
    }

    #[test]
    fn a_finished_video_ocr_pass_replaces_text_in_one_undo_step() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("first".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:00,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:01,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("second".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:02,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:03,000".to_string()));
        let _ = app.update(Message::ApplyTiming);

        let mut recognized = app.document.subtitle().clone();
        recognized.paragraphs[0].text = "read first".to_string();
        recognized.paragraphs[1].text = String::new();
        let summary = media_pipeline::OcrTimelineSummary {
            cues: 2,
            sampled: 2,
            recognized: 1,
            empty: 1,
            skipped: 0,
        };
        let pass = || ocr::TimelineOcr {
            subtitle: recognized.clone(),
            summary,
        };

        app.ocr_video_busy = true;
        app.ocr_video_generation = 3;
        app.ocr_video_sources = vec![(0, "first".to_string()), (1, "second".to_string())];
        let history = app.document.history_len();
        let _ = app.update(Message::VideoOcrLoaded(2, Ok(pass())));
        assert!(app.ocr_video_busy, "a stale pass is ignored");
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "first");

        let _ = app.update(Message::VideoOcrLoaded(3, Ok(pass())));
        assert!(!app.ocr_video_busy);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "read first");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "");
        assert_eq!(
            app.document.history_len(),
            history + 1,
            "both cue texts are changed by one undo snapshot"
        );
        assert!(app.status.contains("one undo step"));
        assert!(app.ocr_video_summary.contains("1 with text"));
        assert!(app.ocr_video_summary.contains("1 empty"));

        app.document.undo().expect("the pass is undoable");
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "first");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "second");
    }

    #[test]
    fn a_cue_edited_during_a_video_ocr_pass_keeps_the_users_text() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("first".to_string()));
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("second".to_string()));

        let mut recognized = app.document.subtitle().clone();
        recognized.paragraphs[0].text = "read first".to_string();
        recognized.paragraphs[1].text = "read second".to_string();
        let summary = media_pipeline::OcrTimelineSummary {
            cues: 2,
            sampled: 2,
            recognized: 2,
            empty: 0,
            skipped: 0,
        };

        app.ocr_video_busy = true;
        app.ocr_video_generation = 1;
        app.ocr_video_sources = vec![(0, "first".to_string()), (1, "second".to_string())];
        app.document.set_paragraph_text(0, "edited by the user");
        let history = app.document.history_len();

        let _ = app.update(Message::VideoOcrLoaded(
            1,
            Ok(ocr::TimelineOcr {
                subtitle: recognized,
                summary,
            }),
        ));

        assert_eq!(
            app.document.paragraph(0).expect("row 0").text,
            "edited by the user"
        );
        assert_eq!(
            app.document.paragraph(1).expect("row 1").text,
            "read second"
        );
        assert_eq!(
            app.document.history_len(),
            history + 1,
            "only the untouched cue is written, as one undo step"
        );
        assert!(app.status.contains("1 edited during the run"));
    }

    #[test]
    fn a_new_document_cancels_an_in_flight_video_ocr_pass() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("first".to_string()));
        app.ocr_video_busy = true;
        app.ocr_video_generation = 7;
        app.ocr_video_sources = vec![(0, "first".to_string())];
        let cancel = Cancel::new();
        app.ocr_video_cancel = Some(cancel.clone());

        let mut recognized = app.document.subtitle().clone();
        recognized.paragraphs[0].text = "from the old video".to_string();
        let summary = media_pipeline::OcrTimelineSummary {
            cues: 1,
            sampled: 1,
            recognized: 1,
            empty: 0,
            skipped: 0,
        };

        let _ = app.update(Message::New);

        assert!(!app.ocr_video_busy);
        assert_eq!(app.ocr_video_generation, 8);
        assert!(cancel.is_cancelled());
        assert!(app.ocr_video_sources.is_empty());
        assert!(app.ocr_video_summary.is_empty());

        let _ = app.update(Message::VideoOcrLoaded(
            7,
            Ok(ocr::TimelineOcr {
                subtitle: recognized,
                summary,
            }),
        ));
        assert_eq!(app.document.paragraph_count(), 0);
    }

    #[test]
    fn a_video_ocr_pass_that_samples_nothing_says_so() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("first".to_string()));
        let recognized = app.document.subtitle().clone();
        let summary = media_pipeline::OcrTimelineSummary {
            cues: 1,
            sampled: 0,
            recognized: 0,
            empty: 0,
            skipped: 1,
        };
        app.ocr_video_busy = true;
        app.ocr_video_generation = 1;
        app.ocr_video_sources = vec![(0, "first".to_string())];

        let _ = app.update(Message::VideoOcrLoaded(
            1,
            Ok(ocr::TimelineOcr {
                subtitle: recognized,
                summary,
            }),
        ));

        assert!(app.status.contains("no cue fell inside the video"));
        assert!(app.ocr_video_summary.contains("0 of 1"));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "first");
    }

    #[test]
    fn a_failed_video_ocr_pass_reports_and_keeps_the_document() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("kept".to_string()));
        app.ocr_video_busy = true;
        app.ocr_video_generation = 1;

        let _ = app.update(Message::VideoOcrLoaded(
            1,
            Err("tesseract is unavailable".to_string()),
        ));

        assert!(!app.ocr_video_busy);
        assert_eq!(app.ocr_video_error, "tesseract is unavailable");
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "kept");
        assert!(app.status.contains("Video OCR failed"));
    }

    #[test]
    fn a_finished_burn_is_reported_and_a_stale_one_is_ignored() {
        let mut app = DesktopApp::new();
        app.burn_busy = true;
        app.burn_generation = 2;
        let _ = app.update(Message::BurnFinished(
            1,
            Ok(BurnReport {
                output: PathBuf::from("stale.mp4"),
                cues: 1,
            }),
        ));
        assert!(app.burn_busy, "the newer export is still running");
        assert!(app.burn_output.is_none());

        let _ = app.update(Message::BurnFinished(
            2,
            Ok(BurnReport {
                output: PathBuf::from("done.mp4"),
                cues: 3,
            }),
        ));
        assert!(!app.burn_busy);
        assert_eq!(app.burn_output.as_deref(), Some(Path::new("done.mp4")));
        assert!(app.status.contains("Burned 3 cue"));

        app.burn_busy = true;
        let _ = app.update(Message::BurnFinished(
            2,
            Err("ffmpeg has no subtitles filter".to_string()),
        ));
        assert!(!app.burn_busy);
        assert!(app.burn_error.contains("no subtitles filter"));
        assert!(app.status.contains("Burn failed"));
    }

    #[test]
    fn saving_preferences_validates_and_persists_the_panel() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());

        let _ = app.update(Message::PreferenceAutosaveChanged("120".to_string()));
        let _ = app.update(Message::PreferenceShortcutChanged(
            "save".to_string(),
            "Alt+S".to_string(),
        ));
        let _ = app.update(Message::SavePreferences);

        assert!(app.preferences_error.is_empty());
        assert_eq!(app.preferences.autosave_secs, 120);
        assert_eq!(
            app.preferences.shortcut("save"),
            preferences::parse_shortcut("Alt+S").ok()
        );
        assert!(
            app.preferences
                .action_for(
                    iced::keyboard::Modifiers::ALT,
                    iced::keyboard::Key::Character("s".into())
                )
                .and_then(message_for_action)
                .is_some_and(|message| matches!(message, Message::Save))
        );
        assert!(path.is_file());
        assert!(app.status.contains("Preferences saved"));
    }

    #[test]
    fn fixing_issues_repairs_the_document_as_one_undo_step() {
        use subtitle_engine::validation::ValidationIssueKind;

        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.insert_after(1);
        app.document.insert_after(2);
        // Row one is far too short, row two is too short, row three is too long.
        app.document.set_paragraph_text(0, "Hi");
        app.document
            .set_timing_ms(0, 0.0, 200.0)
            .expect("the timing is valid");
        app.document.set_paragraph_text(1, "General Kenobi");
        app.document
            .set_timing_ms(1, 4_000.0, 4_200.0)
            .expect("the timing is valid");
        app.document
            .set_paragraph_text(2, "Hello there and general kenobi");
        app.document
            .set_timing_ms(2, 8_000.0, 20_000.0)
            .expect("the timing is valid");
        let before = validate_with(app.document.subtitle(), &app.validation_rules());
        assert!(
            before
                .iter()
                .any(|issue| matches!(issue.kind, ValidationIssueKind::TooShort { .. })),
            "the cue is too short to start with: {before:?}"
        );

        let _ = app.update(Message::FixIssues);
        assert!(app.status.starts_with("Repaired"), "{}", app.status);
        assert!(app.document.is_dirty());

        let after = validate_with(app.document.subtitle(), &app.validation_rules());
        assert!(
            after
                .iter()
                .all(|issue| !matches!(issue.kind, ValidationIssueKind::TooShort { .. })),
            "the short cue was extended: {after:?}"
        );

        // One undo step restores the whole document, repairs included.
        app.document.undo();
        assert!(
            app.document
                .subtitle()
                .paragraphs
                .iter()
                .any(|paragraph| paragraph.end_time.total_milliseconds() == 200.0),
            "the short cue is short again: {:?}",
            app.document.subtitle().paragraphs
        );
        let undone = validate_with(app.document.subtitle(), &app.validation_rules());
        assert_eq!(undone.len(), before.len());
    }

    #[test]
    fn a_clean_document_reports_nothing_to_repair_and_takes_no_snapshot() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document
            .set_paragraph_text(0, "Hello there and general kenobi");
        // Thirty-one characters read as 2480 ms, so the cue is already at its
        // own optimal time and no repair applies.
        app.document
            .set_timing_ms(0, 0.0, 2_480.0)
            .expect("the timing is valid");
        let before = app.document.subtitle().clone();

        let _ = app.update(Message::FixIssues);
        assert_eq!(app.status, "No findings to repair");
        assert_eq!(app.document.subtitle(), &before);
    }

    #[test]
    fn a_document_with_nothing_repairable_says_so() {
        // Two cues back to back with no room to move either one.
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.insert_after(1);
        app.document.set_paragraph_text(0, "Hello there");
        app.document
            .set_timing_ms(0, 0.0, 1_000.0)
            .expect("the timing is valid");
        app.document.set_paragraph_text(1, "General Kenobi is here");
        // The later cue starts fifteen milliseconds before the first ends, so
        // the near-equal-time branch does not apply and neither cue can give
        // up the millisecond without falling under its own minimum.
        app.document
            .set_timing_ms(1, 985.0, 1_985.0)
            .expect("the timing is valid");

        let _ = app.update(Message::FixIssues);
        assert!(
            app.status.contains("could not be repaired"),
            "{}",
            app.status
        );
    }

    #[test]
    fn validation_preferences_drive_the_live_checks_and_persist() {
        use subtitle_engine::validation::ValidationIssueKind;

        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.document.insert_after(0);
        let text = "x".repeat(30);
        app.document.set_paragraph_text(0, &text);
        assert!(
            validate_with(app.document.subtitle(), &app.validation_rules()).is_empty(),
            "30 characters fit the default limits"
        );

        let _ = app.update(Message::ValidationLineLengthChanged("20".to_string()));
        let _ = app.update(Message::CycleValidationStrategy);
        let _ = app.update(Message::SavePreferences);
        assert!(
            app.preferences_error.is_empty(),
            "{}",
            app.preferences_error
        );
        assert_eq!(app.preferences.validation.max_line_length, 20);
        assert_eq!(
            app.preferences.validation.strategy(),
            CharacterCountStrategy::NoSpaceCpsOnly
        );

        let issues = validate_with(app.document.subtitle(), &app.validation_rules());
        assert!(
            issues.iter().any(|issue| matches!(
                issue.kind,
                ValidationIssueKind::LineTooLong { line: 1, length, maximum }
                    if (length - 30.0).abs() < f64::EPSILON
                        && (maximum - 20.0).abs() < f64::EPSILON
            )),
            "the saved line limit reaches the checks: {issues:?}"
        );

        let loaded = Preferences::load(&path);
        assert_eq!(loaded.validation.max_line_length, 20);
        assert_eq!(
            loaded.validation.strategy(),
            CharacterCountStrategy::NoSpaceCpsOnly
        );

        let _ = app.update(Message::ValidationCpsChanged("0".to_string()));
        let _ = app.update(Message::SavePreferences);
        assert!(
            app.preferences_error.contains("between 1 and 200"),
            "{}",
            app.preferences_error
        );
        assert_eq!(app.preferences.validation.max_characters_per_second, 25);

        // Brace blocks are comments only in an ASSA/SSA document.
        let assa_path = directory.path().join("sample.ass");
        std::fs::write(
            &assa_path,
            "[Script Info]\nScriptType: v4.00+\n\n[Events]\n\
             Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
             Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,{a note}Hello\n",
        )
        .expect("the ASSA fixture writes");
        app.document = crate::document::Document::load(&assa_path).expect("the ASSA file loads");
        assert!(app.document.is_asssa());
        assert!(app.validation_rules().ignore_assa_comment_blocks);
    }

    #[test]
    fn invalid_preferences_are_reported_without_writing_the_file() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());

        let _ = app.update(Message::PreferenceAutosaveChanged("0".to_string()));
        let _ = app.update(Message::SavePreferences);
        assert!(app.preferences_error.contains("between 10 and 3600"));
        assert!(!path.exists());

        let _ = app.update(Message::PreferenceAutosaveChanged("60".to_string()));
        let _ = app.update(Message::PreferenceShortcutChanged(
            "save".to_string(),
            "nonsense".to_string(),
        ));
        let _ = app.update(Message::SavePreferences);
        assert!(app.preferences_error.contains("one letter or digit"));
        assert!(!path.exists());
        assert_eq!(
            app.preferences.shortcut("save"),
            preferences::default_shortcut("save")
        );
    }

    #[test]
    fn restoring_defaults_rewrites_the_file_and_the_live_theme() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.dark = false;
        app.preferences.dark = false;

        let _ = app.update(Message::ResetPreferences);
        assert!(app.dark);
        assert_eq!(app.preferences, Preferences::default());
        assert!(path.is_file());
        assert_eq!(
            Preferences::load(&path),
            Preferences::default(),
            "the file on disk matches the live defaults"
        );
        assert!(app.status.contains("defaults"));
    }

    #[test]
    fn the_ai_panel_shares_the_right_side_with_preferences_ocr_and_media() {
        let mut app = DesktopApp::new();
        assert!(app.show_media);
        let _ = app.update(Message::ToggleAi);
        assert!(app.show_ai);
        assert!(!app.show_media);
        assert!(!app.show_ocr);
        assert!(!app.show_preferences);

        let _ = app.update(Message::TogglePreferences);
        assert!(app.show_preferences);
        assert!(!app.show_ai);

        let _ = app.update(Message::ToggleAi);
        assert!(app.show_ai);

        let _ = app.update(Message::ToggleOcr);
        assert!(app.show_ocr);
        assert!(!app.show_ai);

        let _ = app.update(Message::ToggleMedia);
        assert!(app.show_media);
        assert!(!app.show_ocr);
    }

    #[test]
    fn translating_the_selection_without_one_is_refused() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        let _ = app.update(Message::TranslateSelected);
        assert!(!app.ai_busy);
        assert!(app.ai_error.contains("select a cue"), "{}", app.ai_error);
    }

    #[test]
    fn an_empty_endpoint_stops_a_translation_before_a_task_starts() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        let _ = app.update(Message::TranslateDocument);
        assert!(!app.ai_busy);
        assert!(app.ai_error.contains("endpoint"), "{}", app.ai_error);
    }

    #[test]
    fn a_finished_translation_applies_as_one_undo_and_a_stale_run_is_ignored() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.document.insert_after(0);
        app.document.set_paragraph_text(1, "goodbye");
        let undo_before = app.document.history_len();

        app.ai_generation = 4;
        app.ai_busy = true;
        app.ai_selection = None;
        app.ai_sources = vec![(0, "hello".to_string()), (1, "goodbye".to_string())];
        let report = TranslationReport {
            translations: vec![(0, "مرحبا".to_string()), (1, "وداعا".to_string())],
            model: "test-model".to_string(),
            calls: 2,
        };
        let _ = app.ai_finished(4, Ok(report));
        assert!(!app.ai_busy);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "مرحبا");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "وداعا");
        assert_eq!(app.ai_applied, 2);
        assert_eq!(
            app.document.history_len(),
            undo_before + 1,
            "the batch is one undo step"
        );
        assert!(app.status.contains("test-model"));

        app.ai_busy = true;
        app.ai_generation = 8;
        let _ = app.ai_finished(
            7,
            Ok(TranslationReport {
                translations: vec![(0, "stale".to_string())],
                model: "stale".to_string(),
                calls: 1,
            }),
        );
        assert!(app.ai_busy, "a stale result leaves the current run alone");
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "مرحبا");

        let undo = app.document.undo().expect("one undo restores both cues");
        assert_eq!(undo, 1);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "goodbye");
    }

    #[test]
    fn a_selected_cue_translation_replaces_only_that_cue() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "first");
        app.document.insert_after(0);
        app.document.set_paragraph_text(1, "second");

        app.ai_generation = 2;
        app.ai_busy = true;
        app.ai_selection = Some(1);
        app.ai_sources = vec![(1, "second".to_string())];
        let _ = app.ai_finished(
            2,
            Ok(TranslationReport {
                translations: vec![(0, "الثاني".to_string())],
                model: "test-model".to_string(),
                calls: 1,
            }),
        );
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "first");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "الثاني");
        assert_eq!(app.ai_applied, 1);
    }

    #[test]
    fn a_cue_edited_during_a_run_keeps_the_edit_and_is_not_overwritten() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.document.insert_after(0);
        app.document.set_paragraph_text(1, "goodbye");

        app.ai_generation = 5;
        app.ai_busy = true;
        app.ai_selection = None;
        app.ai_sources = vec![(0, "hello".to_string()), (1, "goodbye".to_string())];
        app.document.set_paragraph_text(1, "my own edit");
        let _ = app.ai_finished(
            5,
            Ok(TranslationReport {
                translations: vec![(0, "مرحبا".to_string()), (1, "وداعا".to_string())],
                model: "test-model".to_string(),
                calls: 2,
            }),
        );
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "مرحبا");
        assert_eq!(
            app.document.paragraph(1).expect("row 1").text,
            "my own edit",
            "an edit made during the run wins over the stale translation"
        );
        assert_eq!(app.ai_applied, 1);
        assert!(app.status.contains("kept its text"), "{}", app.status);
    }

    #[test]
    fn a_new_document_forgets_a_translation_run_that_is_still_in_flight() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.ai_generation = 11;
        app.ai_busy = true;
        app.ai_sources = vec![(0, "hello".to_string())];
        app.ai_selection = Some(0);
        app.new_document();
        assert!(!app.ai_busy);
        assert!(app.ai_sources.is_empty());
        assert_ne!(app.ai_generation, 11);

        let _ = app.ai_finished(
            11,
            Ok(TranslationReport {
                translations: vec![(0, "stale".to_string())],
                model: "stale".to_string(),
                calls: 1,
            }),
        );
        assert_eq!(app.ai_applied, 0);
        assert_eq!(app.document.paragraph_count(), 0);
    }

    #[test]
    fn cancelling_a_run_ignores_the_result_that_arrives_later() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.ai_generation = 9;
        app.ai_busy = true;
        app.ai_sources = vec![(0, "hello".to_string())];
        let _ = app.update(Message::CancelTranslation);
        assert!(!app.ai_busy);
        assert!(app.ai_sources.is_empty());
        assert!(app.status.contains("cancelled"));

        let _ = app.ai_finished(
            9,
            Ok(TranslationReport {
                translations: vec![(0, "مرحبا".to_string())],
                model: "test-model".to_string(),
                calls: 1,
            }),
        );
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello");
        assert_eq!(app.ai_applied, 0);
    }

    #[test]
    fn a_failed_translation_reports_the_error_and_changes_nothing() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.ai_generation = 3;
        app.ai_busy = true;
        let _ = app.ai_finished(3, Err("the endpoint refused the request".to_string()));
        assert!(!app.ai_busy);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello");
        assert_eq!(app.ai_applied, 0);
        assert!(app.ai_error.contains("refused"));
    }

    #[test]
    fn an_acknowledged_disclosure_is_loaded_with_the_endpoint_it_names() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut stored = Preferences {
            ai_endpoint: "https://api.example.com/v1".to_string(),
            ..Preferences::default()
        };
        stored.acknowledge_disclosure(&stored.ai_endpoint.clone());
        stored.save(&path).expect("the preferences save");

        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.preferences = Preferences::load(&path);
        app.ai_endpoint = app.preferences.ai_endpoint.clone();
        app.ai_disclosure_acknowledged = app
            .preferences
            .disclosure_acknowledged_for(&app.ai_endpoint);
        assert!(
            app.ai_disclosure_acknowledged,
            "the acknowledgement is loaded with its provider identity"
        );
        // Cloud consent is a separate decision, and it was never given here.
        assert!(!app.ai_cloud_consent);
    }

    #[test]
    fn pointing_the_panel_at_another_endpoint_drops_the_acknowledgement() {
        let mut app = DesktopApp::new();
        app.preferences
            .acknowledge_disclosure("https://api.example.com/v1");
        app.ai_endpoint = "https://api.example.com/v1".to_string();
        app.ai_disclosure_acknowledged = app
            .preferences
            .disclosure_acknowledged_for(&app.ai_endpoint);
        assert!(app.ai_disclosure_acknowledged);

        app.ai_endpoint = "https://other.example.com/v1".to_string();
        let _ = app.update(Message::AiEndpointChanged(app.ai_endpoint.clone()));
        assert!(
            !app.ai_disclosure_acknowledged,
            "a different recipient is a different disclosure"
        );
    }

    #[test]
    fn the_disclosure_checkbox_is_its_own_decision_and_it_persists_on_save() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.ai_endpoint = "https://api.example.com/v1".to_string();
        app.ai_cloud_consent = true;
        assert!(!app.ai_disclosure_acknowledged);

        // Ticking the disclosure box is separate from ticking the consent box.
        let _ = app.update(Message::AiDisclosureToggled);
        assert!(app.ai_disclosure_acknowledged);
        let _ = app.update(Message::SaveAiSettings);
        assert!(app.ai_error.is_empty(), "{}", app.ai_error);

        let loaded = Preferences::load(&path);
        assert!(loaded.ai_cloud_consent, "the consent is kept");
        assert!(
            loaded.disclosure_acknowledged_for("https://api.example.com/v1"),
            "the acknowledgement names its provider and its policy version"
        );

        // Withdrawing it and saving removes it rather than leaving it stale.
        let _ = app.update(Message::AiDisclosureToggled);
        assert!(!app.ai_disclosure_acknowledged);
        let _ = app.update(Message::SaveAiSettings);
        let withdrawn = Preferences::load(&path);
        assert!(
            !withdrawn.disclosure_acknowledged_for("https://api.example.com/v1"),
            "a withdrawn acknowledgement is not a remembered one"
        );
    }

    #[test]
    fn a_track_listing_for_a_file_no_longer_open_is_dropped() {
        let mut app = DesktopApp::new();
        app.media = Some(media::MediaAsset {
            path: std::env::temp_dir().join("one.mp4"),
            video: None,
            waveform: None,
            duration_ms: 0.0,
            notes: Vec::new(),
        });
        // The user opens a second file while the first file's listing is still
        // running: the generation moves, so the first listing's answer belongs
        // to a file the panel no longer holds.
        app.media_generation = 1;
        let stale = video_engine::tracks::StreamInfo {
            index: 2,
            kind: video_engine::tracks::StreamKind::Subtitle,
            codec: "subrip".to_string(),
            language: None,
            title: None,
            channels: None,
            width: None,
            height: None,
            is_default: false,
        };

        // A listing for the current file is applied.
        let _ = app.update(Message::MediaTracksLoaded(1, Ok(vec![stale.clone()])));
        assert_eq!(app.media_tracks.len(), 1);

        app.media_generation = 2;
        let _ = app.update(Message::MediaTracksLoaded(1, Ok(vec![])));
        assert_eq!(
            app.media_tracks.len(),
            1,
            "the stale listing did not replace the panel's tracks"
        );

        // A current listing still lands.
        let _ = app.update(Message::MediaTracksLoaded(2, Ok(Vec::new())));
        assert!(app.media_tracks.is_empty());

        // And so does a stale keyframe listing's refusal to be applied.
        app.media_generation = 3;
        let _ = app.update(Message::MediaKeyframesLoaded(2, Ok(vec![0.0, 1.0])));
        assert!(app.media_keyframes.is_empty());
        let _ = app.update(Message::MediaKeyframesLoaded(3, Ok(vec![0.0])));
        assert_eq!(app.media_keyframes, vec![0.0]);
    }

    #[test]
    fn dismissing_or_accepting_an_empty_sweep_changes_nothing() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let before = app.document.paragraph_count();
        let snapshots = app.document.history_len();
        let status = app.status.clone();

        let _ = app.update(Message::DismissSweep);
        assert_eq!(app.status, status, "dismissing nothing says nothing");
        assert_eq!(app.document.history_len(), snapshots);

        let _ = app.update(Message::AcceptSweep);
        assert!(app.media_sweep.is_empty());
        assert_eq!(app.document.paragraph_count(), before);
        assert_eq!(app.document.history_len(), snapshots);
        assert_eq!(app.status, app.t("sweep.nothing_to_accept"));

        // Existing proposals are dismissed without touching the document.
        app.media = Some(video_asset("clip.mp4", 10_000.0));
        app.media_generation = 1;
        app.media_keyframes = vec![1.0];
        let _ = app.update(Message::SweepKeyframes);
        assert_eq!(app.media_sweep, vec![1_000.0]);
        let _ = app.update(Message::DismissSweep);
        assert!(app.media_sweep.is_empty());
        assert_eq!(app.document.paragraph_count(), before);
        assert_eq!(app.document.history_len(), snapshots);
        assert_eq!(app.status, app.t("sweep.dismissed"));
    }

    #[test]
    fn a_stale_sweep_is_refused_and_a_long_one_is_bounded() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        app.media = Some(video_asset("clip.mp4", 600_000.0));
        app.media_generation = 7;
        app.media_keyframes = (0..2_000).map(|step| step as f64 * 0.5).collect();

        let _ = app.update(Message::SweepKeyframes);
        assert_eq!(
            app.media_sweep.len(),
            media::MAX_SWEEP_PROPOSALS,
            "the sweep is bounded"
        );

        // The user opens another file before accepting.
        app.media_generation = 8;
        let before = app.document.paragraph_count();
        let snapshots = app.document.history_len();
        let _ = app.update(Message::AcceptSweep);
        assert_eq!(
            app.document.paragraph_count(),
            before,
            "a stale sweep inserts nothing"
        );
        assert_eq!(app.document.history_len(), snapshots);
        assert!(
            app.media_sweep.is_empty(),
            "the stale proposals are dropped"
        );
        assert_eq!(app.status, app.t("sweep.stale"));
    }

    #[test]
    fn a_sweep_needs_media_with_listed_keyframes() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::SweepKeyframes);
        assert!(app.media_sweep.is_empty());
        assert_eq!(app.status, app.t("sweep.needs_media"));

        app.media = Some(video_asset("clip.mp4", 5_000.0));
        let _ = app.update(Message::SweepKeyframes);
        assert!(app.media_sweep.is_empty());
        assert_eq!(app.status, app.t("sweep.no_keyframes"));
    }

    #[test]
    fn an_incomplete_token_is_refused_before_the_store_is_asked() {
        // The panel cannot store a token with no reference or no token, and
        // the answer names which is missing without contacting the machine's
        // keyring: the run of this test must not depend on one existing.
        let mut app = DesktopApp::new();
        app.credential_source = CredentialSourceKind::Keyring;
        app.ai_credential_env = "  ".to_string();

        let _ = app.update(Message::StoreAiToken);
        assert_eq!(
            app.ai_credential_status,
            translate::CREDENTIAL_MISSING_REFERENCE
        );
        assert!(app.ai_token.is_empty());

        app.ai_credential_env = "SUBTITLE_RUST_AI_API_KEY".to_string();
        let _ = app.update(Message::StoreAiToken);
        assert_eq!(
            app.ai_credential_status,
            translate::CREDENTIAL_MISSING_TOKEN
        );

        // The same for the removal path with no reference.
        app.ai_credential_env = String::new();
        let _ = app.update(Message::RemoveAiToken);
        assert_eq!(
            app.ai_credential_status,
            translate::CREDENTIAL_MISSING_REFERENCE
        );
    }

    #[test]
    fn the_disclosure_box_writes_the_decision_when_it_is_ticked() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.ai_endpoint = "https://api.example.com/v1".to_string();

        // Ticking the box records the decision on disk, naming the provider.
        let _ = app.update(Message::AiDisclosureToggled);
        assert!(app.ai_disclosure_acknowledged);
        let stored = Preferences::load(&path);
        assert!(
            stored.disclosure_acknowledged_for("https://api.example.com/v1"),
            "the gate's approval comes from a record that exists on disk"
        );

        // Withdrawing it removes the record, so the next run asks again.
        let _ = app.update(Message::AiDisclosureToggled);
        assert!(!app.ai_disclosure_acknowledged);
        let withdrawn = Preferences::load(&path);
        assert!(!withdrawn.disclosure_acknowledged_for("https://api.example.com/v1"));
    }

    #[test]
    fn ai_settings_save_without_changing_the_other_preferences() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.dark = false;
        app.preferences.dark = false;
        let shortcuts_before = app.preferences.shortcuts.clone();

        app.ai_endpoint = "http://127.0.0.1:8080/v1".to_string();
        app.ai_model = "local-model".to_string();
        app.ai_source = "en".to_string();
        app.ai_target = "ar".to_string();
        app.ai_cloud_consent = false;
        let _ = app.update(Message::SaveAiSettings);
        assert!(app.ai_error.is_empty(), "{}", app.ai_error);
        assert!(app.status.contains("AI settings saved"));

        let loaded = Preferences::load(&path);
        assert_eq!(loaded.ai_endpoint, "http://127.0.0.1:8080/v1");
        assert_eq!(loaded.ai_model, "local-model");
        assert_eq!(loaded.ai_source, "en");
        assert_eq!(loaded.ai_target, "ar");
        assert!(!loaded.ai_cloud_consent);
        assert!(!loaded.dark);
        assert_eq!(loaded.shortcuts, shortcuts_before);

        app.ai_endpoint = "not a url".to_string();
        let _ = app.update(Message::SaveAiSettings);
        assert!(app.ai_endpoint.is_empty(), "an invalid endpoint is cleared");
        assert!(app.status.contains("AI settings saved"));
    }

    #[test]
    fn a_local_translation_saves_its_paths_and_starts_without_an_endpoint() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello");
        app.ai_endpoint.clear();
        app.ai_cloud_consent = false;

        let _ = app.update(Message::AiProviderPicked(TranslationProviderKind::Local));
        let _ = app.update(Message::AiLlamaBinaryChanged(
            "  /opt/llama.cpp/llama-completion  ".to_string(),
        ));
        let _ = app.update(Message::AiLlamaModelChanged(
            "  /models/qwen2.5.gguf  ".to_string(),
        ));
        let _ = app.update(Message::SaveAiSettings);
        assert!(app.ai_error.is_empty(), "{}", app.ai_error);

        let loaded = Preferences::load(&path);
        assert_eq!(loaded.ai_provider, TranslationProviderKind::Local);
        assert_eq!(loaded.ai_llama_binary, "/opt/llama.cpp/llama-completion");
        assert_eq!(loaded.ai_llama_model, "/models/qwen2.5.gguf");

        // No endpoint, consent or disclosure is needed for the local backend.
        let _ = app.update(Message::TranslateDocument);
        assert!(app.ai_busy, "the local run starts: {}", app.ai_error);
        assert!(app.ai_error.is_empty(), "{}", app.ai_error);
        assert!(app.ai_cancel.is_none());
        assert!(app.ai_local_cancel.is_some());

        let _ = app.update(Message::CancelTranslation);
        assert!(!app.ai_busy);
        assert!(app.ai_local_cancel.is_none());
        assert_eq!(app.status, app.t("ai.cancelled"));
    }

    #[test]
    fn a_local_cue_over_the_byte_limit_is_refused_before_a_task_starts() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::AiProviderPicked(TranslationProviderKind::Local));
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "a".repeat(4097));
        let _ = app.update(Message::TranslateDocument);
        assert!(!app.ai_busy);
        assert!(
            app.ai_error.contains("4097") && app.ai_error.contains("4096"),
            "{}",
            app.ai_error
        );
    }

    #[test]
    fn a_local_run_from_the_workspace_uses_the_same_configuration() {
        let mut app = two_cue_app();
        app.ai_provider = TranslationProviderKind::Local;
        app.ai_llama_binary = "/opt/llama.cpp/llama-completion".to_string();
        app.ai_llama_model = "/models/qwen2.5.gguf".to_string();
        app.workspace_translate = true;
        let _ = app.update(Message::RunWorkspace);
        assert!(app.workspace_run.is_some(), "{}", app.workspace_error);
        assert!(app.ai_busy, "{}", app.ai_error);
        assert!(app.ai_local_cancel.is_some());
        let _ = app.update(Message::CancelWorkspace);
        assert!(!app.ai_busy);
        assert!(app.ai_local_cancel.is_none());
        assert!(app.workspace_run.is_none());
    }

    #[test]
    fn the_preferences_panel_shares_the_right_side_with_ocr_and_media() {
        let mut app = DesktopApp::new();
        assert!(app.show_media);
        let _ = app.update(Message::TogglePreferences);
        assert!(app.show_preferences);
        assert!(!app.show_media);
        assert!(!app.show_ocr);

        let _ = app.update(Message::ToggleOcr);
        assert!(app.show_ocr);
        assert!(!app.show_preferences);

        let _ = app.update(Message::TogglePreferences);
        assert!(app.show_preferences);
        assert!(!app.show_ocr);

        let _ = app.update(Message::ToggleMedia);
        assert!(app.show_media);
        assert!(!app.show_preferences);
    }

    #[test]
    fn the_batch_panel_shares_the_right_side_with_the_other_panels() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleBatch);
        assert!(app.show_batch);
        assert!(!app.show_media);

        let _ = app.update(Message::TogglePreferences);
        assert!(app.show_preferences);
        assert!(!app.show_batch);

        let _ = app.update(Message::ToggleBatch);
        assert!(app.show_batch);
        assert!(!app.show_preferences);

        let _ = app.update(Message::ToggleOcr);
        assert!(app.show_ocr);
        assert!(!app.show_batch);
    }

    #[test]
    fn the_speech_panel_shares_the_right_side_with_the_other_panels() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleSpeech);
        assert!(app.show_speech);
        assert!(!app.show_media);

        let _ = app.update(Message::ToggleOcr);
        assert!(app.show_ocr);
        assert!(!app.show_speech);

        let _ = app.update(Message::ToggleSpeech);
        assert!(app.show_speech);
        assert!(!app.show_ocr);
        assert!(!app.show_preferences);
        assert!(!app.show_ai);
        assert!(!app.show_batch);

        app.show_ai = true;
        app.set_speech_audio(PathBuf::from("/tmp/interview.wav"));
        assert!(app.show_speech);
        assert!(!app.show_ai);
        assert_eq!(
            app.asr_audio.as_deref(),
            Some(Path::new("/tmp/interview.wav"))
        );
    }

    #[test]
    fn transcription_without_audio_model_and_language_is_refused_before_a_task_starts() {
        let mut app = DesktopApp::new();
        app.asr_model = "/tmp/model.bin".to_string();
        let _ = app.update(Message::RunAsr);
        assert!(!app.asr_busy);
        assert!(app.asr_error.contains("audio"), "{}", app.asr_error);

        app.set_speech_audio(PathBuf::from("/tmp/interview.wav"));
        app.asr_model.clear();
        let _ = app.update(Message::RunAsr);
        assert!(!app.asr_busy);
        assert!(app.asr_error.contains("model"), "{}", app.asr_error);

        app.asr_model = "/tmp/model.bin".to_string();
        app.asr_language.clear();
        let _ = app.update(Message::RunAsr);
        assert!(!app.asr_busy);
        assert!(app.asr_error.contains("language"), "{}", app.asr_error);

        app.asr_language = "ar".to_string();
        app.asr_gap_ms = "-5".to_string();
        let _ = app.update(Message::RunAsr);
        assert!(!app.asr_busy);
        assert!(app.asr_error.contains("gap"), "{}", app.asr_error);
    }

    fn transcribed_cues() -> speech::Transcription {
        let mut subtitle = core::Subtitle::empty();
        subtitle.add_paragraph(core::Paragraph::new(
            1,
            "hello world",
            core::TimeCode::new(0.0),
            core::TimeCode::new(800.0),
        ));
        subtitle.add_paragraph(core::Paragraph::new(
            2,
            "again",
            core::TimeCode::new(2000.0),
            core::TimeCode::new(2400.0),
        ));
        speech::Transcription {
            audio_path: PathBuf::from("/tmp/interview.wav"),
            language: "en".to_string(),
            gap_ms: 800.0,
            words: 3,
            subtitle,
        }
    }

    #[test]
    fn transcription_cues_insert_after_the_selection_and_replace_the_document() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "existing");

        app.asr = Some(transcribed_cues());
        let _ = app.update(Message::AsrInsertCues);
        assert_eq!(app.document.paragraph_count(), 3);
        assert_eq!(app.selected, Some(1));
        assert_eq!(
            app.document.paragraph(1).map(|p| p.text.as_str()),
            Some("hello world")
        );
        assert_eq!(
            app.document.paragraph(2).map(|p| p.text.as_str()),
            Some("again")
        );

        let _ = app.update(Message::AsrReplaceDocument);
        assert_eq!(app.document.paragraph_count(), 2);
        assert_eq!(
            app.document.paragraph(0).map(|p| p.text.as_str()),
            Some("hello world")
        );
        assert_eq!(app.selected, None);

        let _ = app.update(Message::Undo);
        assert_eq!(app.document.paragraph_count(), 3);
    }

    #[test]
    fn a_stale_transcription_result_is_ignored() {
        let mut app = DesktopApp::new();
        app.asr_busy = true;
        app.asr_generation = 2;
        let _ = app.update(Message::AsrFinished(1, Err("late failure".to_string())));
        assert!(app.asr_busy);
        assert!(!app.asr_error.contains("late"), "{}", app.asr_error);

        let _ = app.update(Message::AsrFinished(2, Ok(transcribed_cues())));
        assert!(!app.asr_busy);
        assert!(app.asr.is_some());
        assert!(app.status.contains("Transcribed"), "{}", app.status);
    }

    fn aligned_cues() -> speech::Alignment {
        let mut subtitle = core::Subtitle::empty();
        subtitle.add_paragraph(core::Paragraph::new(
            1,
            "hello world",
            core::TimeCode::new(100.0),
            core::TimeCode::new(900.0),
        ));
        speech::Alignment {
            audio_path: PathBuf::from("/tmp/interview.wav"),
            language: "en".to_string(),
            words: 2,
            subtitle,
        }
    }

    #[test]
    fn alignment_without_audio_model_language_or_document_text_is_refused_before_a_task_starts() {
        let mut app = DesktopApp::new();
        app.asr_model = "/tmp/model.bin".to_string();
        let _ = app.update(Message::RunAlign);
        assert!(!app.align_busy);
        assert!(app.align_error.contains("audio"), "{}", app.align_error);

        app.set_speech_audio(PathBuf::from("/tmp/interview.wav"));
        app.asr_model.clear();
        let _ = app.update(Message::RunAlign);
        assert!(!app.align_busy);
        assert!(app.align_error.contains("model"), "{}", app.align_error);

        app.asr_model = "/tmp/model.bin".to_string();
        let _ = app.update(Message::RunAlign);
        assert!(!app.align_busy);
        assert!(app.align_error.contains("text"), "{}", app.align_error);

        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "hello world");
        app.asr_language.clear();
        let _ = app.update(Message::RunAlign);
        assert!(!app.align_busy);
        assert!(app.align_error.contains("language"), "{}", app.align_error);
    }

    #[test]
    fn aligned_cues_insert_after_the_selection_and_replace_the_document() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "existing");
        app.alignment = Some(aligned_cues());

        let _ = app.update(Message::AsrInsertCues);
        assert_eq!(app.document.paragraph_count(), 2);
        assert_eq!(app.selected, Some(1));
        assert_eq!(
            app.document.paragraph(1).map(|p| p.text.as_str()),
            Some("hello world")
        );

        let _ = app.update(Message::AsrReplaceDocument);
        assert_eq!(app.document.paragraph_count(), 1);
        assert_eq!(
            app.document.paragraph(0).map(|p| p.text.as_str()),
            Some("hello world")
        );
        assert_eq!(app.selected, None);
    }

    #[test]
    fn a_stale_alignment_result_is_ignored() {
        let mut app = DesktopApp::new();
        app.align_busy = true;
        app.align_generation = 3;
        let _ = app.update(Message::AlignFinished(2, Err("late failure".to_string())));
        assert!(app.align_busy);
        assert!(!app.align_error.contains("late"), "{}", app.align_error);

        let _ = app.update(Message::AlignFinished(3, Ok(aligned_cues())));
        assert!(!app.align_busy);
        assert!(app.alignment.is_some());
        assert!(app.status.contains("Aligned"), "{}", app.status);
    }

    #[test]
    fn cancelling_alignment_clears_busy_and_ignores_the_late_result() {
        let mut app = DesktopApp::new();
        let cancel = Cancel::new();
        app.align_busy = true;
        app.align_cancel = Some(cancel.clone());
        app.align_generation = 4;

        let _ = app.update(Message::CancelAlign);
        assert!(!app.align_busy);
        assert!(cancel.is_cancelled());
        assert_eq!(app.status, app.t("speech.align.cancelled"));

        let _ = app.update(Message::AlignFinished(4, Ok(aligned_cues())));
        assert!(app.alignment.is_none());
    }

    #[test]
    fn synthesis_is_refused_without_text_or_output() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunTts);
        assert!(!app.tts_busy);
        assert!(app.tts_error.contains("text"), "{}", app.tts_error);

        app.tts_text = "مرحبا".to_string();
        let _ = app.update(Message::RunTts);
        assert!(!app.tts_busy);
        assert!(app.tts_error.contains("output"), "{}", app.tts_error);
    }

    #[test]
    fn the_selected_cue_text_fills_the_synthesis_field() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::TtsFromSelectedCue);
        assert!(app.status.contains("select a cue"), "{}", app.status);

        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "  مرحبا بالعالم  ");
        app.selected = Some(0);
        let _ = app.update(Message::TtsFromSelectedCue);
        assert_eq!(app.tts_text, "مرحبا بالعالم");
    }

    #[test]
    fn a_batch_run_without_inputs_or_output_is_refused_before_a_task_starts() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::BatchRun);
        assert!(!app.batch_busy);
        assert!(
            app.batch_error.contains("at least one input"),
            "{}",
            app.batch_error
        );

        let directory = tempfile::tempdir().expect("a temp directory");
        let input = directory.path().join("one.srt");
        std::fs::write(&input, "1\n00:00:01,000 --> 00:00:02,000\nHi\n")
            .expect("the fixture is written");
        app.batch_inputs = vec![input];
        app.batch_output_dir = "   ".to_string();
        let _ = app.update(Message::BatchRun);
        assert!(!app.batch_busy);
        assert!(
            app.batch_error.contains("output folder"),
            "{}",
            app.batch_error
        );
    }

    #[test]
    fn a_batch_run_writes_its_settings_to_the_preferences() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let preferences_path = directory.path().join("preferences.json");
        let input = directory.path().join("one.srt");
        std::fs::write(&input, "1\n00:00:01,000 --> 00:00:02,000\nHi\n")
            .expect("the fixture is written");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(preferences_path.clone());
        app.batch_inputs = vec![input];
        app.batch_output_dir = "  /tmp/converted  ".to_string();
        app.batch_target = " vtt ".to_string();
        app.batch_overwrite = true;

        let _ = app.update(Message::BatchRun);

        assert!(app.batch_busy);
        let saved = Preferences::load(&preferences_path);
        assert_eq!(saved.batch_output_dir, "/tmp/converted");
        assert_eq!(saved.batch_target, "vtt");
        assert!(saved.batch_overwrite);
    }

    #[test]
    fn a_finished_batch_fills_the_report_and_a_stale_one_is_dropped() {
        let report = BatchReport {
            outcomes: vec![
                BatchOutcome::Converted {
                    input: PathBuf::from("in.srt"),
                    output: PathBuf::from("out.vtt"),
                    cues: 2,
                },
                BatchOutcome::Skipped {
                    input: PathBuf::from("kept.srt"),
                    output: PathBuf::from("kept.vtt"),
                    reason: BatchSkip::OutputExists,
                },
                BatchOutcome::Failed {
                    input: PathBuf::from("broken.srt"),
                    output: PathBuf::from("broken.vtt"),
                    reason: BatchFailure::NotDetected,
                },
            ],
        };
        let mut app = DesktopApp::new();
        app.batch_generation = 1;
        app.batch_busy = true;

        let _ = app.update(Message::BatchFinished(1, Ok(report.clone())));
        assert!(!app.batch_busy);
        assert_eq!(app.batch_report, Some(report.clone()));
        assert!(app.status.contains("1 converted"), "{}", app.status);
        assert!(app.status.contains("1 skipped"), "{}", app.status);
        assert!(app.status.contains("1 failed"), "{}", app.status);

        // A newer run owns the panel: the old report must not replace it.
        app.batch_generation = 2;
        app.batch_busy = true;
        let _ = app.update(Message::BatchFinished(1, Ok(BatchReport::default())));
        assert!(app.batch_busy, "the stale result changed no state");
        assert_eq!(app.batch_report, Some(report));
    }

    #[test]
    fn the_queue_drops_entries_and_an_out_of_range_index_is_harmless() {
        let mut app = DesktopApp::new();
        app.batch_inputs = vec![PathBuf::from("a.srt"), PathBuf::from("b.vtt")];

        let _ = app.update(Message::BatchRemoveInput(0));
        assert_eq!(app.batch_inputs, vec![PathBuf::from("b.vtt")]);

        let _ = app.update(Message::BatchRemoveInput(9));
        assert_eq!(app.batch_inputs, vec![PathBuf::from("b.vtt")]);

        let _ = app.update(Message::BatchClearInputs);
        assert!(app.batch_inputs.is_empty());
    }

    #[test]
    fn the_report_lines_are_localized_in_both_languages() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        // The language change persists the preferences: point the save at a
        // temp file so this test never rewrites the user's real settings.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        let outcome = BatchOutcome::Converted {
            input: PathBuf::from("in.srt"),
            output: PathBuf::from("out.vtt"),
            cues: 2,
        };
        let english = app.batch_outcome_line(&outcome);
        assert!(english.contains("2 cues"), "{english}");

        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));
        let arabic = app.batch_outcome_line(&outcome);
        assert!(arabic.contains("مقطعاً"), "{arabic}");
        assert_ne!(english, arabic);
    }

    #[test]
    fn a_failed_media_load_reports_the_error_and_keeps_no_asset() {
        let mut app = DesktopApp::new();
        app.media_busy = true;
        let _ = app.update(Message::MediaLoaded(
            0,
            Err("ffmpeg was not found".to_string()),
        ));

        assert!(!app.media_busy);
        assert!(app.media.is_none());
        assert_eq!(app.media_error, "ffmpeg was not found");
        assert!(app.status.contains("Could not open media"));
    }

    #[test]
    fn opening_audio_only_media_seeks_to_the_selected_cue_without_a_preview() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("A cue".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:05,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:06,000".to_string()));
        let _ = app.update(Message::ApplyTiming);

        let _ = app.update(Message::MediaLoaded(
            0,
            Ok(audio_asset("voice.wav", 10_000.0)),
        ));

        assert!(app.media.is_some());
        assert!(app.media_error.is_empty());
        assert_eq!(app.media_position_ms, 5_000.0);
        assert!(app.media_preview.is_none(), "audio-only media has no frame");
        assert!(app.status.starts_with("Media: voice.wav"));
    }

    #[test]
    fn a_malformed_preview_frame_is_reported_instead_of_drawn() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::PreviewLoaded(
            0,
            Err("ffmpeg exited with 1".to_string()),
        ));

        assert!(app.media_preview.is_none());
        assert!(app.media_preview_error.contains("ffmpeg exited"));

        let _ = app.update(Message::PreviewLoaded(
            0,
            Ok(video_engine::Frame {
                width: 2,
                height: 2,
                pixels: vec![0; 15],
                time_ms: 0.0,
            }),
        ));

        assert!(app.media_preview.is_none());
        assert!(app.media_preview_error.contains("incomplete frame"));
    }

    #[test]
    fn a_complete_preview_frame_becomes_a_drawable_handle() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::PreviewLoaded(
            0,
            Ok(video_engine::Frame {
                width: 2,
                height: 2,
                pixels: vec![255; 16],
                time_ms: 1_500.0,
            }),
        ));

        assert!(app.media_preview.is_some());
        assert!(app.media_preview_error.is_empty());
        assert_eq!(app.status, "Preview at 00:01.500");
    }

    #[test]
    fn a_result_from_an_abandoned_load_or_seek_is_ignored() {
        let mut app = DesktopApp::new();
        app.media_busy = true;
        app.media_generation = 2;
        let _ = app.update(Message::MediaLoaded(
            1,
            Ok(audio_asset("stale.wav", 1_000.0)),
        ));
        assert!(app.media.is_none(), "a stale analysis must not appear");
        assert!(app.media_busy, "the newer analysis is still running");

        app.preview_generation = 3;
        let _ = app.update(Message::PreviewLoaded(
            2,
            Ok(video_engine::Frame {
                width: 1,
                height: 1,
                pixels: vec![255; 4],
                time_ms: 100.0,
            }),
        ));
        assert!(
            app.media_preview.is_none(),
            "a stale frame must not replace the newer preview"
        );
    }

    fn ocr_asset(lines: &[(&str, i32)]) -> OcrAsset {
        OcrAsset {
            path: PathBuf::from("captions.png"),
            language: "eng".to_string(),
            result: ocr_engine::OcrResult {
                image_width: 720,
                image_height: 180,
                regions: lines
                    .iter()
                    .map(|(text, y)| ocr_engine::OcrRegion {
                        text: text.to_string(),
                        bounding_box: (0, *y, 20, 10),
                        confidence: 0.9,
                    })
                    .collect(),
            },
        }
    }

    #[test]
    fn ocr_cues_insert_after_the_selected_row_with_the_entered_times() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("First".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:00,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:01,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("Second".to_string()));
        let _ = app.update(Message::TimingStartChanged("00:00:02,000".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:03,000".to_string()));
        let _ = app.update(Message::ApplyTiming);
        let _ = app.update(Message::Select(0));

        app.ocr_busy = true;
        let _ = app.update(Message::OcrLoaded(
            0,
            Ok(ocr_asset(&[("third visually", 40), ("first visually", 0)])),
        ));
        assert!(!app.ocr_busy);
        assert!(app.ocr.is_some());
        assert_eq!(
            app.ocr_start, "00:00:00,000",
            "the start follows the selected cue"
        );

        let _ = app.update(Message::OcrStartChanged("00:00:10,000".to_string()));
        let _ = app.update(Message::OcrCueDurationChanged("1000".to_string()));
        let _ = app.update(Message::OcrInsert);

        assert_eq!(app.document.paragraph_count(), 4);
        let texts: Vec<&str> = app
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(
            texts,
            vec!["First", "first visually", "third visually", "Second"]
        );
        assert_eq!(app.selected, Some(1));
        let first = app.document.paragraph(1).expect("the first OCR cue");
        assert_eq!(first.start_time.total_milliseconds(), 10_000.0);
        assert_eq!(first.end_time.total_milliseconds(), 11_000.0);
        assert_eq!(
            app.document
                .paragraph(2)
                .expect("the second OCR cue")
                .start_time
                .total_milliseconds(),
            11_000.0
        );
        assert!(app.status.contains("Inserted 2 OCR cue"));
    }

    #[test]
    fn replacing_the_selected_cue_uses_the_bounded_ocr_text() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("old text".to_string()));
        let _ = app.update(Message::OcrLoaded(
            0,
            Ok(ocr_asset(&[("first", 0), ("second", 20)])),
        ));
        assert_eq!(app.selected, Some(0));

        let _ = app.update(Message::OcrReplaceSelected);
        assert_eq!(
            app.document.paragraph(0).expect("row 0").text,
            "first\nsecond"
        );
        assert_eq!(app.editing, "first\nsecond");
        assert!(app.status.contains("2 OCR line"));
    }

    #[test]
    fn an_ocr_failure_is_reported_and_a_stale_result_is_ignored() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::OcrLoaded(
            0,
            Err("Tesseract is unavailable".to_string()),
        ));
        assert!(app.ocr.is_none());
        assert!(app.ocr_error.contains("unavailable"));
        assert!(app.status.contains("OCR failed"));

        app.ocr_busy = true;
        app.ocr_generation = 2;
        let _ = app.update(Message::OcrLoaded(1, Ok(ocr_asset(&[("stale", 0)]))));
        assert!(app.ocr.is_none(), "a stale result must not appear");
        assert!(app.ocr_busy, "the newer run is still in flight");
    }

    #[test]
    fn the_ocr_and_media_panels_share_the_right_side_one_at_a_time() {
        let mut app = DesktopApp::new();
        assert!(app.show_media);
        assert!(!app.show_ocr);

        let _ = app.update(Message::ToggleOcr);
        assert!(app.show_ocr);
        assert!(!app.show_media);

        let _ = app.update(Message::ToggleMedia);
        assert!(app.show_media);
        assert!(!app.show_ocr);
    }

    #[test]
    fn a_track_listing_and_a_keyframe_listing_do_not_cancel_each_other() {
        let mut app = DesktopApp::new();
        let _tracks = app.list_media_tracks(Path::new("media.mp4"));
        let _keyframes = app.list_media_keyframes(Path::new("media.mp4"));

        // The two listings start together when a file opens. One shared flag
        // would cancel the listing that started first, so each carries its own.
        assert!(
            app.tracks_cancel
                .as_ref()
                .is_some_and(|cancel| !cancel.is_cancelled()),
            "the keyframe listing cancelled the track listing's probe"
        );
        assert!(
            app.keyframes_cancel
                .as_ref()
                .is_some_and(|cancel| !cancel.is_cancelled()),
            "the keyframe listing is not live"
        );
    }

    #[test]
    fn a_new_analysis_cancels_the_analysis_before_it() {
        let mut app = DesktopApp::new();
        let _first = app.analyse_media(PathBuf::from("one.mp4"));
        let first = app.media_cancel.clone().expect("the analysis arms a flag");
        let _second = app.analyse_media(PathBuf::from("two.mp4"));

        assert!(
            first.is_cancelled(),
            "the superseded analysis is still running"
        );
    }

    /// Switching the UI language re-localizes the string the shell resolves
    /// through the catalogue and persists the code, without touching the
    /// loaded document.
    #[test]
    fn switching_the_ui_language_localizes_the_status_and_persists_the_code() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        assert_eq!(app.localization.current_language(), Language::En);
        let english_status = app.status.clone();
        assert!(app.document.paragraph(0).is_none());

        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));

        assert_eq!(app.localization.current_language(), Language::Ar);
        assert_eq!(app.preferences.language, "ar");
        assert_ne!(
            app.status, english_status,
            "the picker must change the visible status, not only the catalogue"
        );
        assert!(app.preferences_error.is_empty());
        assert_eq!(preferences::Preferences::load(&path).language, "ar");
    }

    /// The menu, search, editor and status strings resolve through the
    /// catalogue: after switching to Arabic the shell reads Arabic, not the
    /// English literals. A hardcoded literal would stay English here.
    #[test]
    fn the_shell_strings_resolve_through_the_catalogue_after_a_language_switch() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        // Never write the developer's real preferences.json from a test.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        let _ = app.update(Message::PreferenceLanguageChanged(Language::En));
        assert_eq!(app.t("menu.file"), "File");
        assert_eq!(app.t("search.find_next"), "Find next");

        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));

        assert_eq!(app.t("menu.file"), "ملف");
        assert_eq!(app.t("search.find_next"), "البحث التالي");
        assert!(
            app.title().contains("بدون عنوان"),
            "the window title is localized: {}",
            app.title()
        );
        assert_eq!(app.tf("editor.row_label", &[("number", "3")]), "الصف 3");
        // Plural messages select the Arabic form, not the English template.
        assert_eq!(
            app.tf("toolbar.paragraphs", &[("count", "1")]),
            "فقرة واحدة"
        );
        assert_eq!(
            app.tf("statusbar.recovery_files", &[("count", "1")]),
            "ملف استرداد واحد"
        );
    }

    /// Restoring the defaults returns the interface to English.
    #[test]
    fn restoring_the_defaults_returns_the_interface_to_english() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(path.clone());
        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));
        assert_eq!(app.preferences.language, "ar");

        let _ = app.update(Message::ResetPreferences);

        assert_eq!(app.localization.current_language(), Language::En);
        assert_eq!(app.preferences.language, "en");
        assert_eq!(preferences::Preferences::load(&path).language, "en");
    }

    /// A panic inside a blocking task must survive as its payload in the error
    /// the user sees, instead of being flattened to `JoinError`'s generic
    /// "a task joined on panicked" display text.
    #[test]
    fn a_panicking_blocking_task_carries_its_payload_into_the_error() {
        let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
        let error = runtime.block_on(async {
            tokio::task::spawn_blocking(|| panic!("boom in the media pool"))
                .await
                .unwrap_err()
        });
        let message = blocking_task_error("the extraction did not finish", error);
        assert!(
            message.contains("boom in the media pool"),
            "the panic payload should be carried into the error: {message}"
        );
        assert!(
            !message.contains("task has been cancelled"),
            "a panic must not be reported as cancellation: {message}"
        );
    }

    /// A cancelled blocking task keeps the existing generic message: cancellation
    /// semantics are unchanged by the diagnosability fix.
    #[test]
    fn a_cancelled_blocking_task_keeps_the_generic_message() {
        // A current-thread runtime with one blocking thread guarantees the
        // second task is still queued when it is aborted; otherwise a fast
        // machine can finish the empty task first and the join returns Ok
        // instead of the cancellation this test pins (observed once on macOS
        // CI).
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .enable_all()
            .build()
            .expect("a tokio runtime");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let blocker = runtime.spawn_blocking(move || {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
        });
        started_rx.recv().expect("the blocking thread starts");
        let handle = runtime.spawn_blocking(|| {});
        handle.abort();
        // Release the blocker first: the single blocking thread only picks up
        // (and drops) the cancelled task once it is free, which is what
        // completes the join handle with the cancellation error.
        let _ = release_tx.send(());
        runtime.block_on(blocker).expect("the blocker finishes");
        let error = runtime
            .block_on(handle)
            .expect_err("the aborted task is cancelled");
        let message = blocking_task_error("the extraction did not finish", error);
        assert!(
            message.contains("the extraction did not finish"),
            "the cancelled task still reports the operation: {message}"
        );
    }

    /// Every desktop blocking operation reports its panic payload through the
    /// helper. The set is the register's own list (D-088's five sites plus
    /// D-089's four), so a site that falls back to `JoinError`'s generic text
    /// is caught here rather than in a user's error dialog.
    #[test]
    fn every_blocking_operation_carries_a_panic_payload() {
        let operations = [
            "the media analysis did not finish",
            "the track listing did not finish",
            "the keyframe listing did not finish",
            "the frame extraction did not finish",
            "the extraction did not finish",
            "the recognition did not finish",
            "the video OCR pass did not finish",
            "the export did not finish",
            "the sync analysis did not finish",
            "the drift analysis did not finish",
        ];
        let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
        for operation in operations {
            let error = runtime.block_on(async {
                tokio::task::spawn_blocking(|| panic!("boom in the media pool"))
                    .await
                    .unwrap_err()
            });
            let message = blocking_task_error(operation, error);
            assert!(
                message.starts_with(operation),
                "the message must name the operation: {message}"
            );
            assert!(
                message.contains("boom in the media pool"),
                "the panic payload should be carried for {operation}: {message}"
            );
        }
    }

    fn four_cue_app() -> DesktopApp {
        let mut app = two_cue_app();
        for (start, end, label) in [
            ("00:00:04,000", "00:00:05,000", "Third"),
            ("00:00:06,000", "00:00:07,000", "Fourth"),
        ] {
            let _ = app.update(Message::Insert);
            let _ = app.update(Message::Edit(label.to_string()));
            let _ = app.update(Message::TimingStartChanged(start.to_string()));
            let _ = app.update(Message::TimingEndChanged(end.to_string()));
            let _ = app.update(Message::ApplyTiming);
        }
        app
    }

    fn drift_analysis(
        start_offset_ms: i64,
        end_offset_ms: i64,
        anchor_start_ms: i64,
        anchor_end_ms: i64,
    ) -> audio_engine::DriftAnalysis {
        audio_engine::DriftAnalysis {
            start_offset_ms,
            end_offset_ms,
            anchor_start_ms,
            anchor_end_ms,
            constant_offset_ms: (start_offset_ms + end_offset_ms) / 2,
            coverage: 0.97,
            constant_coverage: 0.61,
            improvement: 0.36,
            baseline: 0.4,
            early_coverage: 0.97,
            early_margin: 0.55,
            late_coverage: 0.97,
            late_margin: 0.55,
            cues: 4,
            ignored_cues: 0,
            speech_ms: 12_000.0,
            audio_ms: 80_000.0,
            truncated: false,
        }
    }

    /// Deliver a drift result as the background task would, against the
    /// current cue times.
    fn deliver_drift_result(app: &mut DesktopApp, analysis: audio_engine::DriftAnalysis) {
        app.drift_busy = true;
        app.drift_generation = app.drift_generation.wrapping_add(1);
        app.drift_timing = app.timing_fingerprint();
        let generation = app.drift_generation;
        let _ = app.update(Message::DriftDetectionLoaded(generation, Ok(analysis)));
    }

    #[test]
    fn drift_detection_requires_media_and_four_timed_cues() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunDriftDetection);
        assert!(app.drift_error.contains("open a video"));
        assert!(!app.drift_busy);

        let mut two = two_cue_app();
        two.media = Some(audio_asset("voice.wav", 5_000.0));
        let _ = two.update(Message::RunDriftDetection);
        assert!(two.drift_error.contains("four timed cues"));
        assert!(!two.drift_busy);

        let mut app = four_cue_app();
        app.media = Some(audio_asset("voice.wav", 8_000.0));
        let _ = app.update(Message::RunDriftDetection);
        assert!(app.drift_busy);
        assert_eq!(app.drift_generation, 1);
        assert_eq!(app.drift_timing.len(), 4);
        assert!(app.drift_error.is_empty());
        assert!(app.drift_result.is_none());
        assert!(app.status.contains("drifts"));

        let generation = app.drift_generation;
        let _ = app.update(Message::RunSyncDetection);
        assert!(
            !app.sync_busy,
            "the sync run must wait for the drift run to finish"
        );
        assert!(app.status.contains("Wait for the drift analysis"));
        let _ = app.update(Message::RunDriftDetection);
        assert_eq!(app.drift_generation, generation);
        assert!(app.status.contains("already running"));
    }

    #[test]
    fn applying_a_drift_correction_shifts_cues_in_one_undo_step() {
        let mut app = four_cue_app();
        assert_eq!(
            cue_times(&app),
            vec![
                (0.0, 1_000.0),
                (2_000.0, 3_000.0),
                (4_000.0, 5_000.0),
                (6_000.0, 7_000.0),
            ]
        );
        deliver_drift_result(&mut app, drift_analysis(100, 300, 1_000, 6_000));
        assert!(app.drift_result.is_some());
        assert!(app.status.contains("correcting drift"));

        let history = app.document.history_len();
        let _ = app.update(Message::ApplyDriftCorrection);

        assert_eq!(
            cue_times(&app),
            vec![
                (100.0, 1_100.0),
                (2_140.0, 3_180.0),
                (4_220.0, 5_260.0),
                (6_300.0, 7_300.0),
            ]
        );
        assert_eq!(
            app.document.history_len(),
            history + 1,
            "the whole correction is one undo step"
        );
        assert!(app.drift_result.is_none());
        assert!(app.drift_error.is_empty());
        assert!(app.drift_timing.is_empty());
        assert!(app.status.contains("Corrected drift"));

        let _ = app.update(Message::Undo);
        assert_eq!(
            cue_times(&app),
            vec![
                (0.0, 1_000.0),
                (2_000.0, 3_000.0),
                (4_000.0, 5_000.0),
                (6_000.0, 7_000.0),
            ]
        );
    }

    #[test]
    fn a_refused_drift_correction_keeps_the_valid_suggestion() {
        let mut app = two_cue_app();
        deliver_drift_result(&mut app, drift_analysis(-500, -500, 500, 2_500));
        let before = cue_times(&app);
        let history = app.document.history_len();

        let _ = app.update(Message::ApplyDriftCorrection);

        assert_eq!(cue_times(&app), before, "a correction cannot cross zero");
        assert_eq!(app.document.history_len(), history, "no undo step is taken");
        assert!(
            app.drift_result.is_some(),
            "the untouched document still matches the suggestion"
        );
        assert!(app.drift_error.contains("supported time range"));
        assert!(app.status.contains("Drift analysis"));

        let mut aligned = two_cue_app();
        deliver_drift_result(&mut aligned, drift_analysis(0, 0, 500, 2_500));
        let history = aligned.document.history_len();
        let _ = aligned.update(Message::ApplyDriftCorrection);
        assert_eq!(cue_times(&aligned), before);
        assert_eq!(aligned.document.history_len(), history);
        assert!(aligned.drift_result.is_none());
        assert!(aligned.status.contains("already aligned"));
    }

    #[test]
    fn a_stale_drift_result_is_refused_after_the_cue_times_change() {
        let mut app = two_cue_app();
        deliver_drift_result(&mut app, drift_analysis(100, 300, 1_000, 6_000));
        let _ = app.update(Message::ShiftAllTiming(100));
        let shifted = cue_times(&app);
        let history = app.document.history_len();

        let _ = app.update(Message::ApplyDriftCorrection);

        assert_eq!(cue_times(&app), shifted);
        assert_eq!(app.document.history_len(), history);
        assert!(app.drift_error.contains("changed since"));
        assert!(app.drift_result.is_none());
        assert!(app.status.contains("Drift analysis"));
    }

    #[test]
    fn drift_results_arriving_after_an_edit_or_from_an_old_run_are_dropped() {
        let mut app = two_cue_app();
        app.drift_busy = true;
        app.drift_generation = 7;
        app.drift_timing = app.timing_fingerprint();
        let _ = app.update(Message::ShiftAllTiming(100));
        let _ = app.update(Message::DriftDetectionLoaded(
            7,
            Ok(drift_analysis(100, 300, 1_000, 6_000)),
        ));
        assert!(app.drift_result.is_none());
        assert!(!app.drift_busy);
        assert!(app.drift_error.contains("changed"));
        assert!(app.status.contains("Drift analysis"));

        app.drift_busy = true;
        app.drift_generation = 2;
        let _ = app.update(Message::DriftDetectionLoaded(
            1,
            Ok(drift_analysis(100, 300, 1_000, 6_000)),
        ));
        assert!(app.drift_busy, "the newer run is still in flight");
        assert!(app.drift_result.is_none());
    }

    #[test]
    fn a_drift_failure_is_reported_and_a_new_document_cancels_the_run() {
        let mut app = two_cue_app();
        app.drift_busy = true;
        app.drift_generation = 3;
        let _ = app.update(Message::DriftDetectionLoaded(
            3,
            Err("no clear drift was found".to_string()),
        ));
        assert!(!app.drift_busy);
        assert!(app.drift_result.is_none());
        assert_eq!(app.drift_error, "no clear drift was found");
        assert!(app.status.contains("Drift analysis failed"));

        let cancel = Cancel::new();
        app.drift_busy = true;
        app.drift_cancel = Some(cancel.clone());
        app.drift_result = Some(drift_analysis(100, 300, 1_000, 6_000));
        app.drift_timing = app.timing_fingerprint();
        let _ = app.update(Message::New);
        assert!(!app.drift_busy);
        assert!(cancel.is_cancelled());
        assert!(app.drift_result.is_none());
        assert!(app.drift_timing.is_empty());
    }

    #[test]
    fn cancelling_a_drift_analysis_drops_its_late_result() {
        let mut app = four_cue_app();
        app.media = Some(audio_asset("voice.wav", 8_000.0));
        let _ = app.update(Message::RunDriftDetection);
        let generation = app.drift_generation;
        let cancel = app.drift_cancel.clone().expect("a cancellation flag");

        let _ = app.update(Message::CancelDriftDetection);
        let _ = app.update(Message::DriftDetectionLoaded(
            generation,
            Ok(drift_analysis(100, 300, 1_000, 6_000)),
        ));

        assert!(!app.drift_busy);
        assert!(cancel.is_cancelled());
        assert!(app.drift_cancel.is_none());
        assert!(app.drift_result.is_none());
        assert!(app.status.contains("cancelled"));
    }

    #[test]
    fn switching_to_arabic_localizes_representative_shell_strings() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let preferences_path = directory.path().join("preferences.json");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(preferences_path.clone());
        let _ = app.update(Message::New);
        let _ = app.update(Message::Insert);
        let _ = app.update(Message::Edit("hello".to_string()));
        let _ = app.update(Message::ApplyTiming);

        let english_summary = app.validation_summary();
        let english_status = app.status.clone();
        let english_issue = app.localized_issue_summary(&[]);
        let english_history = app.localized_history_label();

        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));

        let arabic_summary = app.validation_summary();
        let arabic_status = app.status.clone();
        let arabic_issue = app.localized_issue_summary(&[]);
        let arabic_history = app.localized_history_label();

        for (label, english, arabic) in [
            ("validation summary", english_summary, arabic_summary),
            ("status", english_status, arabic_status),
            ("issue summary", english_issue, arabic_issue),
            ("history label", english_history, arabic_history),
        ] {
            assert_ne!(
                arabic, english,
                "{label} should change when switching to Arabic"
            );
            assert!(
                arabic.chars().any(|ch| ch > '\u{7f}'),
                "{label} should contain Arabic/non-ASCII text: {arabic}"
            );
        }

        let saved = preferences::Preferences::load(&preferences_path);
        assert_eq!(saved.language, "ar");
    }

    #[test]
    fn the_sort_command_reorders_the_document_and_undoes_in_one_step() {
        let mut app = DesktopApp::new();
        app.document.insert_after(0);
        app.document.set_paragraph_text(0, "late");
        app.document
            .set_timing_ms(0, 5000.0, 6000.0)
            .expect("the timing is valid");
        app.document.insert_after(1);
        app.document.set_paragraph_text(1, "early");
        app.document
            .set_timing_ms(1, 1000.0, 2000.0)
            .expect("the timing is valid");
        app.selected = Some(1);
        app.refresh_editor();

        let _ = app.update(Message::SortByStartTime);
        let texts: Vec<&str> = app
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["early", "late"]);
        assert!(app.status.contains("Sorted 2 paragraphs"), "{}", app.status);
        assert_eq!(
            app.editing, "late",
            "the selected row shows the cue now at that position"
        );

        let _ = app.update(Message::SortByStartTime);
        assert!(app.status.contains("already sorted"), "{}", app.status);

        let _ = app.update(Message::Undo);
        let restored: Vec<&str> = app
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(restored, vec!["late", "early"]);
    }

    #[test]
    fn non_test_ui_strings_are_localized_or_documented_technical_tokens() {
        let source = include_str!("app.rs");
        let non_test = source
            .split("#[cfg(test)]")
            .next()
            .expect("non-test source");

        let allowed_text_inputs = [
            "text_input(\"SUBTITLE_RUST_AI_API_KEY\"",
            "text_input(\"auto\"",
            "text_input(\"ar\"",
        ];

        let mut offenders = Vec::new();
        for (line_no, line) in non_test.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if line.contains("text(\"") || line.contains("button(\"") {
                offenders.push(format!("{}:{}", line_no + 1, trimmed));
            }
            if line.contains("text_input(\"")
                && !allowed_text_inputs
                    .iter()
                    .any(|allowed| line.contains(allowed))
            {
                offenders.push(format!("{}:{}", line_no + 1, trimmed));
            }
        }

        assert!(
            offenders.is_empty(),
            "found hardcoded user-facing UI literals in non-test app.rs (allowed technical text_input placeholders: SUBTITLE_RUST_AI_API_KEY, auto, ar):\n{}",
            offenders.join("\n")
        );
    }

    #[test]
    fn the_workspace_panel_shares_the_right_side_with_the_other_panels() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleWorkspace);
        assert!(app.show_workspace);
        assert!(!app.show_media);

        let _ = app.update(Message::ToggleAi);
        assert!(app.show_ai);
        assert!(!app.show_workspace);

        let _ = app.update(Message::ToggleWorkspace);
        assert!(app.show_workspace);
        assert!(!app.show_ai);

        app.set_speech_audio(PathBuf::from("/tmp/interview.wav"));
        assert!(app.show_speech);
        assert!(!app.show_workspace);

        app.show_workspace = true;
        app.set_ocr_image(PathBuf::from("/tmp/captions.png"));
        assert!(app.show_ocr);
        assert!(!app.show_workspace);
    }

    #[test]
    fn workspace_choices_update_the_plan() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::WorkspaceSource(workspace::Source::Speech));
        assert_eq!(app.workspace_source, workspace::Source::Speech);
        let _ = app.update(Message::WorkspaceTranslateToggled);
        assert!(app.workspace_translate);
        let _ = app.update(Message::WorkspaceTtsToggled);
        assert!(app.workspace_tts);
        let _ = app.update(Message::WorkspaceTranslateToggled);
        assert!(!app.workspace_translate);
    }

    #[test]
    fn a_workspace_run_without_a_stage_is_refused() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunWorkspace);
        assert!(app.workspace_run.is_none());
        assert_eq!(app.workspace_error, app.t("workspace.nothing_to_do"));
        assert_eq!(app.status, app.t("workspace.nothing_to_do"));
    }

    #[test]
    fn workspace_document_translation_reports_missing_ai_settings() {
        let mut app = two_cue_app();
        app.ai_endpoint.clear();
        app.workspace_translate = true;
        let _ = app.update(Message::RunWorkspace);
        assert!(app.workspace_run.is_none());
        assert!(!app.ai_busy);
        assert!(
            app.workspace_error.contains("endpoint"),
            "{}",
            app.workspace_error
        );
    }

    #[test]
    fn workspace_synthesis_refuses_an_empty_document() {
        let mut app = DesktopApp::new();
        let directory = tempfile::tempdir().expect("a temp directory");
        app.tts_output = directory.path().join("out.wav").display().to_string();
        app.workspace_tts = true;
        let _ = app.update(Message::RunWorkspace);
        assert!(app.workspace_run.is_none());
        assert!(!app.tts_busy);
        assert_eq!(app.workspace_error, app.t("speech.tts.needs_text"));
    }

    #[test]
    fn a_workspace_run_refuses_when_its_stage_is_already_busy() {
        let mut app = DesktopApp::new();
        app.asr_audio = Some(PathBuf::from("/tmp/interview.wav"));
        app.asr_model = "/tmp/model.bin".to_string();
        app.asr_language = "en".to_string();
        let _ = app.update(Message::RunAsr);
        assert!(app.asr_busy);

        app.workspace_source = workspace::Source::Speech;
        let _ = app.update(Message::RunWorkspace);
        assert!(app.workspace_run.is_none());
        assert!(app.asr_busy, "the standalone run keeps running");
        assert_eq!(app.workspace_error, app.t("workspace.stage_busy"));
    }

    #[test]
    fn a_speech_workspace_run_replaces_the_document_and_then_synthesizes() {
        let mut app = two_cue_app();
        let directory = tempfile::tempdir().expect("a temp directory");
        app.asr_audio = Some(PathBuf::from("/tmp/interview.wav"));
        app.asr_model = "/tmp/model.bin".to_string();
        app.asr_language = "en".to_string();
        app.asr_gap_ms = "800".to_string();
        app.workspace_source = workspace::Source::Speech;
        app.workspace_tts = true;
        app.tts_output = directory.path().join("out.wav").display().to_string();

        let _ = app.update(Message::RunWorkspace);
        assert!(app.asr_busy);
        assert_eq!(
            app.workspace_active_stage(),
            Some(workspace::Stage::Transcribe)
        );

        let asr_generation = app.asr_generation;
        let _ = app.update(Message::AsrFinished(asr_generation, Ok(transcribed_cues())));
        assert!(!app.asr_busy);
        assert_eq!(app.document.paragraph_count(), 2);
        assert_eq!(
            app.document.paragraph(0).map(|p| p.text.as_str()),
            Some("hello world")
        );
        assert_eq!(
            app.document.paragraph(1).map(|p| p.text.as_str()),
            Some("again")
        );
        assert_eq!(
            app.workspace_active_stage(),
            Some(workspace::Stage::Synthesize)
        );
        assert!(app.tts_busy);
        assert_eq!(app.workspace_error, "");
        assert!(app.status.contains("Synthesize"), "{}", app.status);

        let tts_generation = app.tts_generation;
        let _ = app.update(Message::TtsFinished(tts_generation, Ok(())));
        assert!(!app.tts_busy);
        assert!(app.workspace_run.is_none());
        assert_eq!(app.status, app.t("workspace.done"));

        let _ = app.update(Message::Undo);
        let texts: Vec<&str> = app
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(
            texts,
            vec!["First", "Second"],
            "the source stage replaces the document in one undo step"
        );
    }

    #[test]
    fn an_ocr_workspace_run_turns_recognised_lines_into_timed_cues() {
        let mut app = two_cue_app();
        app.selected = None;
        app.workspace_source = workspace::Source::Ocr;
        app.ocr_image = Some(PathBuf::from("/tmp/captions.png"));
        app.ocr_language = "eng".to_string();
        app.ocr_cue_ms = "500".to_string();

        let _ = app.update(Message::RunWorkspace);
        assert!(app.ocr_busy);
        assert_eq!(
            app.workspace_active_stage(),
            Some(workspace::Stage::Recognize)
        );

        let generation = app.ocr_generation;
        let _ = app.update(Message::OcrLoaded(
            generation,
            Ok(ocr_asset(&[("first line", 0), ("second line", 40)])),
        ));
        assert!(!app.ocr_busy);
        assert!(app.workspace_run.is_none());
        assert_eq!(app.status, app.t("workspace.done"));
        assert_eq!(app.document.paragraph_count(), 2);
        assert_eq!(
            app.document.paragraph(0).map(|p| p.text.as_str()),
            Some("first line")
        );
        assert_eq!(
            app.document.paragraph(1).map(|p| p.text.as_str()),
            Some("second line")
        );
        assert_eq!(cue_times(&app), vec![(0.0, 500.0), (500.0, 1000.0)]);

        let _ = app.update(Message::Undo);
        let texts: Vec<&str> = app
            .document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["First", "Second"]);
    }

    #[test]
    fn a_failed_workspace_stage_stops_the_sequence() {
        let mut app = DesktopApp::new();
        app.asr_audio = Some(PathBuf::from("/tmp/interview.wav"));
        app.asr_model = "/tmp/model.bin".to_string();
        app.asr_language = "en".to_string();
        app.workspace_source = workspace::Source::Speech;
        app.workspace_translate = true;

        let _ = app.update(Message::RunWorkspace);
        let generation = app.asr_generation;
        let _ = app.update(Message::AsrFinished(
            generation,
            Err("no speech".to_string()),
        ));
        assert!(app.workspace_run.is_none());
        assert!(
            !app.ai_busy,
            "translation must not start after a failed source"
        );
        assert!(app.workspace_error.contains("no speech"));
        assert!(app.status.contains("no speech"), "{}", app.status);
    }

    #[test]
    fn cancelling_the_workspace_stops_the_active_stage() {
        let mut app = DesktopApp::new();
        app.asr_audio = Some(PathBuf::from("/tmp/interview.wav"));
        app.asr_model = "/tmp/model.bin".to_string();
        app.asr_language = "en".to_string();
        app.workspace_source = workspace::Source::Speech;
        app.workspace_translate = true;

        let _ = app.update(Message::RunWorkspace);
        assert!(app.asr_busy);
        let _ = app.update(Message::CancelWorkspace);
        assert!(!app.asr_busy);
        assert!(app.workspace_run.is_none());
        assert_eq!(app.status, app.t("workspace.cancelled"));

        let _ = app.update(Message::RunWorkspace);
        assert!(app.asr_busy);
        let _ = app.update(Message::CancelAsr);
        assert!(!app.asr_busy);
        assert!(
            app.workspace_run.is_none(),
            "a standalone cancel ends the workspace run"
        );
        assert_eq!(app.status, app.t("workspace.cancelled"));
    }

    #[test]
    fn the_workspace_panel_is_dismissed_before_ai_and_speech() {
        let mut app = DesktopApp::new();
        app.show_workspace = true;
        app.show_ai = true;
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_workspace);
        assert!(app.show_ai);
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_ai);
    }

    #[test]
    fn tab_and_shift_tab_move_along_the_explicit_focus_ring() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::Search));
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::Replacement));
        let _ = app.update(Message::FocusPrevious);
        assert_eq!(app.focused_target, Some(FocusTarget::Search));
        let _ = app.update(Message::FocusPrevious);
        assert_eq!(
            app.focused_target,
            Some(FocusTarget::TimingEnd),
            "Shift-Tab wraps to the last ring item"
        );
        let _ = app.update(Message::SkipToEditor);
        assert_eq!(app.focused_target, Some(FocusTarget::Editor));

        let _ = app.update(Message::ToggleBatch);
        assert_eq!(app.focused_target, Some(FocusTarget::BatchOutputDir));
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::BatchTarget));
        let _ = app.update(Message::FocusNext);
        assert_eq!(
            app.focused_target,
            Some(FocusTarget::Search),
            "Tab wraps from the last panel input back to the search field"
        );
    }

    #[test]
    fn rtl_reverses_the_focus_ring_order() {
        let mut app = DesktopApp::new();
        app.localization.set_language(Language::Ar);
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::TimingEnd));
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::TimingStart));
        let _ = app.update(Message::FocusPrevious);
        assert_eq!(app.focused_target, Some(FocusTarget::TimingEnd));
    }

    #[test]
    fn closing_a_panel_returns_focus_to_the_cue_editor() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleAi);
        assert_eq!(app.focused_target, Some(FocusTarget::AiEndpoint));
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_ai);
        assert_eq!(app.focused_target, Some(FocusTarget::Editor));
        let _ = app.update(Message::FocusNext);
        assert_eq!(app.focused_target, Some(FocusTarget::TimingStart));
    }

    #[test]
    fn closing_a_native_dialog_restores_visible_focus_or_lands_in_the_editor() {
        let mut app = DesktopApp::new();
        app.focused_target = Some(FocusTarget::Search);
        let _ = app.focus_after_dialog(Some(FocusTarget::Search));
        assert_eq!(app.focused_target, Some(FocusTarget::Search));

        app.focused_target = Some(FocusTarget::AiEndpoint);
        let _ = app.focus_after_dialog(Some(FocusTarget::AiEndpoint));
        assert_eq!(
            app.focused_target,
            Some(FocusTarget::Editor),
            "a field of a closed panel cannot keep focus"
        );

        app.show_ai = true;
        app.focused_target = Some(FocusTarget::Search);
        let _ = app.focus_after_dialog(Some(FocusTarget::AiEndpoint));
        assert_eq!(app.focused_target, Some(FocusTarget::AiEndpoint));

        app.focused_target = None;
        let _ = app.focus_after_dialog(None);
        assert_eq!(app.focused_target, Some(FocusTarget::Editor));
    }

    fn key_press_event(
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> iced::Event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn overlay_keys_map_to_palette_and_menu_messages() {
        let status = iced::event::Status::Ignored;
        let window = iced::window::Id::unique();
        let named = |n| iced::keyboard::Key::Named(n);

        assert!(matches!(
            overlay_key_message(
                key_press_event(
                    named(iced::keyboard::key::Named::ArrowUp),
                    iced::keyboard::Modifiers::NONE
                ),
                status,
                window
            ),
            Some(Message::PaletteNavigate(-1))
        ));
        assert!(matches!(
            overlay_key_message(
                key_press_event(
                    named(iced::keyboard::key::Named::ArrowDown),
                    iced::keyboard::Modifiers::NONE
                ),
                status,
                window
            ),
            Some(Message::PaletteNavigate(1))
        ));
        assert!(matches!(
            overlay_key_message(
                key_press_event(
                    named(iced::keyboard::key::Named::Enter),
                    iced::keyboard::Modifiers::NONE
                ),
                status,
                window
            ),
            Some(Message::PaletteSubmit)
        ));
        assert!(matches!(
            overlay_key_message(
                key_press_event(
                    named(iced::keyboard::key::Named::Escape),
                    iced::keyboard::Modifiers::NONE
                ),
                status,
                window
            ),
            Some(Message::PaletteClose)
        ));
        assert!(matches!(
            overlay_key_message(
                key_press_event(
                    iced::keyboard::Key::Character("p".into()),
                    iced::keyboard::Modifiers::COMMAND | iced::keyboard::Modifiers::SHIFT
                ),
                status,
                window
            ),
            Some(Message::ToggleCommandPalette)
        ));
        assert!(
            overlay_key_message(
                key_press_event(
                    iced::keyboard::Key::Character("p".into()),
                    iced::keyboard::Modifiers::COMMAND
                ),
                status,
                window
            )
            .is_none(),
            "a plain Cmd+P must stay free for the user to bind"
        );
    }

    #[test]
    fn the_command_palette_filters_navigates_runs_and_closes() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(directory.path().join("preferences.json"));

        let _ = app.update(Message::ToggleCommandPalette);
        assert!(app.show_palette);
        assert_eq!(app.focused_target, Some(FocusTarget::PaletteQuery));
        let available = app.palette_results().len();
        assert_eq!(
            available,
            commands::COMMANDS
                .iter()
                .filter(|command| app.command_available(command.id))
                .count(),
            "the palette offers only the commands that can run now"
        );
        assert!(available > 0);
        assert!(
            available < commands::COMMANDS.len(),
            "state-bound commands are hidden while unavailable"
        );
        assert!(!app.command_available("file.restore-draft"));
        assert!(!app.command_available("video.play-pause"));
        assert!(!app.command_available("help.check-for-updates"));
        assert!(app.command_available("view.toggle-theme"));

        let _ = app.update(Message::PaletteNavigate(-1));
        assert_eq!(
            app.palette_selection,
            available - 1,
            "navigating up from the first row wraps to the last available command"
        );
        let _ = app.update(Message::PaletteNavigate(1));
        assert_eq!(app.palette_selection, 0);
        let _ = app.update(Message::PaletteClose);
        assert!(!app.show_palette);

        let _ = app.update(Message::ToggleCommandPalette);
        let _ = app.update(Message::PaletteQueryChanged("toggle theme".to_string()));
        let results = app.palette_results();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "view.toggle-theme");
        let before = app.dark;
        let _ = app.update(Message::PaletteSubmit);
        assert!(!app.show_palette, "submitting closes the palette");
        assert_ne!(app.dark, before, "submitting runs the command");

        let _ = app.update(Message::ToggleCommandPalette);
        let _ = app.update(Message::PaletteQueryChanged("spell check".to_string()));
        let _ = app.update(Message::PaletteRun(0));
        assert!(app.show_spellcheck, "clicking a row runs the command");
        assert!(!app.show_palette);
        assert_eq!(app.focused_target, Some(FocusTarget::SpellLanguage));

        let _ = app.update(Message::PaletteRun(0));
        assert!(
            !app.show_palette,
            "a stray row activation while closed is a no-op"
        );
    }

    #[test]
    fn a_palette_query_with_no_matches_submits_nothing() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleCommandPalette);
        let _ = app.update(Message::PaletteQueryChanged(
            "zzz-no-such-command".to_string(),
        ));
        assert!(app.palette_results().is_empty());
        let _ = app.update(Message::PaletteSubmit);
        assert!(
            app.show_palette,
            "an empty result list keeps the palette open"
        );
        assert!(!app.show_spellcheck);
    }

    #[test]
    fn every_registered_command_maps_to_a_shell_message() {
        for command in commands::COMMANDS {
            assert!(
                message_for_command(command.id).is_some(),
                "command {} has no message mapping",
                command.id
            );
        }
        assert!(message_for_command("no.such-command").is_none());
    }

    #[test]
    fn draft_commands_appear_only_when_a_recovery_exists() {
        let mut app = DesktopApp::new();
        let before = app.palette_results().len();
        assert!(!app.command_available("file.restore-draft"));
        assert!(!app.command_available("file.discard-draft"));
        assert!(app.command_available("file.new"));

        app.recoveries.push(RecoveryEntry {
            meta_path: PathBuf::from("/tmp/draft.meta.json"),
            payload_path: PathBuf::from("/tmp/draft.payload"),
            modified: std::time::SystemTime::UNIX_EPOCH,
        });
        assert!(app.command_available("file.restore-draft"));
        assert!(app.command_available("file.discard-draft"));
        assert_eq!(
            app.palette_results().len(),
            before + 2,
            "the two draft commands become available together"
        );
    }

    #[test]
    fn command_availability_follows_shell_state() {
        let mut app = DesktopApp::new();
        assert!(!app.command_available("edit.undo"));
        assert!(!app.command_available("edit.redo"));
        assert!(!app.command_available("subtitle.apply-timing"));
        assert!(!app.command_available("subtitle.shift-earlier"));
        assert!(!app.command_available("subtitle.shift-later"));
        assert!(!app.command_available("subtitle.spell-scan"));
        assert!(!app.command_available("video.play-pause"));
        assert!(!app.command_available("audio.detect-sync"));
        assert!(!app.command_available("ai.translate-selected"));
        assert!(
            app.command_available("window.dismiss-panel"),
            "the media panel opens by default, so a panel is dismissible"
        );
        assert!(!app.command_available("help.check-for-updates"));
        let _ = app.update(Message::RunCommand("window.dismiss-panel"));
        assert!(!app.show_media);
        assert!(!app.command_available("window.dismiss-panel"));

        let _ = app.update(Message::Insert);
        assert!(app.command_available("edit.undo"));
        assert!(!app.command_available("edit.redo"));
        assert!(app.command_available("subtitle.apply-timing"));
        assert!(app.command_available("subtitle.shift-earlier"));
        assert!(app.command_available("subtitle.shift-later"));
        assert!(app.command_available("subtitle.spell-scan"));
        assert!(app.command_available("ai.translate-selected"));
        assert!(
            !app.command_available("audio.run-asr"),
            "transcription needs speech audio loaded"
        );
        app.asr_audio = Some(PathBuf::from("/tmp/speech.wav"));
        assert!(app.command_available("audio.run-asr"));
        assert!(app.command_available("audio.run-align"));
        app.asr_busy = true;
        assert!(!app.command_available("audio.run-asr"));
        assert!(!app.command_available("audio.run-align"));
        assert!(app.command_available("audio.cancel-asr"));
        app.asr_busy = false;
        app.align_busy = true;
        assert!(!app.command_available("audio.run-asr"));
        assert!(!app.command_available("audio.run-align"));
        assert!(app.command_available("audio.cancel-align"));
        app.align_busy = false;

        let _ = app.update(Message::RunCommand("edit.undo"));
        assert!(!app.command_available("edit.undo"));
        assert!(app.command_available("edit.redo"));
        assert!(!app.command_available("subtitle.shift-earlier"));

        let _ = app.update(Message::ToggleSpellcheck);
        assert!(app.command_available("window.dismiss-panel"));
        let _ = app.update(Message::RunCommand("window.dismiss-panel"));
        assert!(!app.show_spellcheck);
        assert!(!app.command_available("window.dismiss-panel"));

        app.offline_mode = false;
        assert!(app.command_available("help.check-for-updates"));
        app.update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        assert!(!app.command_available("help.check-for-updates"));
    }

    #[test]
    fn spell_palette_query_orders_new_commands_by_menu_order() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleCommandPalette);
        let _ = app.update(Message::PaletteQueryChanged("spell check".to_string()));
        let results = app.palette_results();
        assert_eq!(
            results.len(),
            1,
            "without a document only the View panel matches"
        );
        assert_eq!(results[0].id, "view.toggle-spellcheck");

        let _ = app.update(Message::Insert);
        let results = app.palette_results();
        assert_eq!(
            results.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec!["subtitle.spell-scan", "view.toggle-spellcheck"],
            "new Subtitle commands precede View commands in registry order"
        );
    }

    #[test]
    fn every_registered_command_has_a_label_in_both_languages() {
        let mut app = DesktopApp::new();
        for command in commands::COMMANDS {
            let en = app.t(command.label_key);
            assert!(
                !en.trim().is_empty(),
                "command {} has an empty English label",
                command.id
            );
        }
        app.localization.set_language(Language::Ar);
        for command in commands::COMMANDS {
            let ar = app.t(command.label_key);
            assert!(
                !ar.trim().is_empty(),
                "command {} has an empty Arabic label",
                command.id
            );
        }
        for category in CommandCategory::ALL {
            assert!(!app.t(category.menu_key()).trim().is_empty());
        }
    }

    #[test]
    fn every_menu_category_opens_and_closes_independently() {
        let mut app = DesktopApp::new();
        for category in CommandCategory::ALL {
            let _ = app.update(Message::MenuToggled(category));
            assert_eq!(app.open_menu, Some(category));
            let _ = app.update(Message::MenuToggled(category));
            assert_eq!(app.open_menu, None, "{category:?} menu toggles closed");
        }
    }

    #[test]
    fn subtitle_menu_commands_shift_and_apply_through_the_registry() {
        let mut app = two_cue_app();
        let _ = app.update(Message::RunCommand("subtitle.shift-later"));
        assert_eq!(
            cue_times(&app),
            vec![(1000.0, 2000.0), (3000.0, 4000.0)],
            "shift later moves every cue one second"
        );
        let _ = app.update(Message::RunCommand("subtitle.shift-earlier"));
        assert_eq!(cue_times(&app), vec![(0.0, 1000.0), (2000.0, 3000.0)]);

        let _ = app.update(Message::Select(1));
        let _ = app.update(Message::TimingStartChanged("00:00:02,500".to_string()));
        let _ = app.update(Message::TimingEndChanged("00:00:03,500".to_string()));
        let _ = app.update(Message::RunCommand("subtitle.apply-timing"));
        assert_eq!(cue_times(&app), vec![(0.0, 1000.0), (2500.0, 3500.0)]);
    }

    #[test]
    fn direct_loop_menu_commands_reach_the_existing_handlers() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunCommand("audio.run-tts"));
        assert_eq!(
            app.tts_error,
            app.t("speech.tts.needs_text"),
            "the synthesis command is the real TTS handler"
        );
        let _ = app.update(Message::RunCommand("window.focus-next"));
        let _ = app.update(Message::RunCommand("window.focus-previous"));
        assert!(message_for_command("audio.run-tts").is_some());
    }

    #[test]
    fn the_menu_opens_switches_and_closes() {
        let dir = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        app.preferences_path = Some(dir.path().join("preferences.json"));

        let _ = app.update(Message::MenuToggled(CommandCategory::File));
        assert_eq!(app.open_menu, Some(CommandCategory::File));
        let _ = app.update(Message::MenuToggled(CommandCategory::Edit));
        assert_eq!(app.open_menu, Some(CommandCategory::Edit));
        let _ = app.update(Message::MenuToggled(CommandCategory::Edit));
        assert_eq!(app.open_menu, None, "clicking the open menu closes it");

        let _ = app.update(Message::MenuToggled(CommandCategory::Tools));
        let _ = app.update(Message::ToggleCommandPalette);
        assert!(app.show_palette);
        assert_eq!(app.open_menu, None, "the palette closes any open menu");

        let _ = app.update(Message::MenuClosed);
        assert_eq!(app.open_menu, None);
        assert!(
            app.show_palette,
            "closing an absent menu does not touch the palette"
        );
        let _ = app.update(Message::PaletteClose);
        assert!(!app.show_palette);

        let _ = app.update(Message::MenuToggled(CommandCategory::Help));
        let _ = app.update(Message::PaletteClose);
        assert_eq!(
            app.open_menu, None,
            "Escape closes the menu when no palette is open"
        );

        let _ = app.update(Message::MenuToggled(CommandCategory::View));
        let _ = app.update(Message::RunCommand("view.toggle-spellcheck"));
        assert!(app.show_spellcheck);
        assert_eq!(
            app.open_menu, None,
            "running a menu command closes the dropdown"
        );
        let _ = app.update(Message::RunCommand("no.such-command"));
        assert_eq!(
            app.status,
            app.tf("status.unknown_command", &[("id", "no.such-command")])
        );
    }

    #[test]
    fn update_actions_refuse_while_offline_and_validate_inputs() {
        let mut app = DesktopApp::new();
        assert!(app.offline_mode, "offline mode defaults on");

        let _ = app.update(Message::CheckForUpdate);
        assert!(!app.update_machine.is_busy());
        assert_eq!(app.update_error, app.t("update.offline_refused"));
        assert_eq!(app.status, app.t("update.offline_refused"));

        app.offline_mode = false;
        app.update_url = "http://insecure.example/manifest.json".to_string();
        let _ = app.update(Message::CheckForUpdate);
        assert!(!app.update_machine.is_busy());
        assert!(
            app.update_error.starts_with("Invalid manifest URL"),
            "{}",
            app.update_error
        );

        app.update_url = "https://example.com/manifest.json".to_string();
        app.update_trust_anchor = "not a key".to_string();
        let _ = app.update(Message::CheckForUpdate);
        assert!(!app.update_machine.is_busy());
        assert!(
            app.update_error.starts_with("Invalid trust anchor"),
            "{}",
            app.update_error
        );

        let _ = app.update(Message::DownloadUpdate);
        assert_eq!(app.update_error, app.t("update.nothing_to_install"));

        let _ = app.update(Message::RollbackUpdate);
        assert_eq!(app.update_error, app.t("update.no_backup"));
        assert!(!app.update_machine.is_busy());
    }

    #[test]
    fn update_state_transitions_guard_generations_and_clear_the_offer() {
        let mut app = DesktopApp::new();
        app.offline_mode = false;
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");

        let _ = app.update(Message::UpdateCheckFinished(
            generation.wrapping_sub(1),
            Ok(None),
        ));
        assert!(app.update_machine.is_busy(), "a stale result is ignored");

        let _ = app.update(Message::UpdateCheckFinished(generation, Ok(None)));
        assert!(!app.update_machine.is_busy());
        assert_eq!(
            app.update_status,
            app.tf(
                "update.up_to_date",
                &[("version", env!("CARGO_PKG_VERSION"))]
            )
        );
        assert!(app.update_available.is_none());

        let artifact = updater::Artifact {
            platform: updater::Platform::Linux,
            arch: updater::Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: "a".repeat(64),
            size: 1024,
            archive: String::new(),
        };
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let _ = app.update(Message::UpdateCheckFinished(
            generation,
            Ok(Some(UpdateOffer {
                version: "9.9.9".to_string(),
                notes: "Test notes".to_string(),
                artifact,
                mandatory: false,
            })),
        ));
        assert_eq!(app.update_status, "Version 9.9.9 is available");
        assert!(app.update_available.is_some());
        assert_eq!(
            app.update_machine.state(),
            updater::state::UpdateState::OfferReady
        );

        let _ = app.update(Message::UpdateChannelPicked(updater::Channel::Beta));
        assert_eq!(app.update_channel, updater::Channel::Beta);
        assert!(
            app.update_available.is_none(),
            "a channel change drops the offer"
        );
        assert!(app.update_status.is_empty());

        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Download)
            .expect("begin download");
        let _ = app.update(Message::UpdateDownloadFinished(
            generation,
            UpdateDownloadOutcome::Installed(PathBuf::from("/tmp/backup")),
        ));
        assert!(!app.update_machine.is_busy());
        assert_eq!(
            app.update_machine.state(),
            updater::state::UpdateState::Installed
        );
        assert_eq!(app.update_backup, Some(PathBuf::from("/tmp/backup")));
        assert!(
            app.update_status.contains("installed"),
            "{}",
            app.update_status
        );

        let _ = app.update(Message::UpdateRollbackFinished(Ok(())));
        assert!(app.update_backup.is_none());
        assert_eq!(app.update_status, app.t("update.rolled_back"));

        let _ = app.update(Message::UpdateRollbackFinished(Err(UpdateFlowError::Body(
            "disk error".to_string(),
        ))));
        assert!(
            app.update_error.starts_with("Could not roll back"),
            "{}",
            app.update_error
        );
        assert!(
            app.update_error.contains("disk error"),
            "raw I/O detail stays as fallback: {}",
            app.update_error
        );
    }

    #[test]
    fn the_update_center_and_spellcheck_share_the_side_panel() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::ToggleUpdateCenter);
        assert!(app.show_update_center);
        assert_eq!(app.focused_target, Some(FocusTarget::UpdateUrl));

        let _ = app.update(Message::ToggleSpellcheck);
        assert!(app.show_spellcheck);
        assert!(!app.show_update_center);
        assert_eq!(app.focused_target, Some(FocusTarget::SpellLanguage));

        let _ = app.update(Message::TogglePreferences);
        assert!(app.show_preferences);
        assert!(!app.show_spellcheck);

        let _ = app.update(Message::ToggleUpdateCenter);
        assert!(app.show_update_center);
        assert!(!app.show_preferences);
        assert_eq!(app.focused_target, Some(FocusTarget::UpdateUrl));

        let _ = app.update(Message::ToggleSpellcheck);
        assert!(app.show_spellcheck);
        assert!(!app.show_update_center);
        let _ = app.update(Message::DismissPanel);
        assert!(!app.show_spellcheck);
        assert_eq!(app.focused_target, Some(FocusTarget::Editor));
    }

    #[test]
    fn a_spell_scan_needs_a_document_and_refuses_to_guess() {
        let mut app = DesktopApp::new();
        let _ = app.update(Message::RunSpellcheck);
        assert!(!app.spell_busy);
        assert_eq!(app.spell_error, app.t("spell.needs_document"));
        assert!(app.spell_issues.is_empty());
    }

    #[test]
    fn spell_actions_edit_the_document_and_keep_findings_addressable() {
        let mut app = two_cue_app();
        app.document.set_paragraph_text(0, "helo wrld");
        app.document.set_paragraph_text(1, "helo again");
        app.spell_issues = vec![
            spell::SpellIssue {
                paragraph_index: 0,
                word: "helo".to_string(),
                char_index: 0,
                suggestions: vec!["hello".to_string()],
            },
            spell::SpellIssue {
                paragraph_index: 0,
                word: "wrld".to_string(),
                char_index: 5,
                suggestions: Vec::new(),
            },
            spell::SpellIssue {
                paragraph_index: 1,
                word: "helo".to_string(),
                char_index: 0,
                suggestions: Vec::new(),
            },
        ];

        let _ = app.update(Message::SpellApplySuggestion(0, "hello".to_string()));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello wrld");
        assert_eq!(app.spell_issues.len(), 2);
        assert_eq!(app.spell_issues[0].word, "wrld");
        assert_eq!(
            app.spell_issues[0].char_index, 6,
            "the later finding moves with the longer replacement"
        );
        assert_eq!(
            app.spell_status,
            app.tf(
                "spell.applied",
                &[("word", "helo"), ("replacement", "hello")]
            )
        );

        let _ = app.update(Message::SpellChangeAll(1, "hello".to_string()));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello wrld");
        assert_eq!(
            app.document.paragraph(1).expect("row 1").text,
            "hello again"
        );
        assert_eq!(app.spell_issues.len(), 1);
        assert_eq!(app.spell_issues[0].word, "wrld");
        assert!(app.spell_status.contains("helo"), "{}", app.spell_status);

        let _ = app.update(Message::SpellIgnore(0));
        assert!(app.spell_issues.is_empty());
        assert_eq!(
            app.spell_status,
            app.tf("spell.ignored", &[("word", "wrld")])
        );
    }

    #[test]
    fn spell_finished_applies_rewrites_and_skips_stale_paragraphs() {
        let mut app = two_cue_app();
        app.document.set_paragraph_text(0, "teh wrld");
        app.document.set_paragraph_text(1, "teh world");
        app.spell_generation = 7;
        app.spell_busy = true;
        let scan = spell::SpellScan {
            issues: vec![spell::SpellIssue {
                paragraph_index: 0,
                word: "wrld".to_string(),
                char_index: 4,
                suggestions: Vec::new(),
            }],
            rewrites: vec![
                spell::SpellRewrite {
                    paragraph_index: 0,
                    before: "teh wrld".to_string(),
                    after: "the wrld".to_string(),
                },
                spell::SpellRewrite {
                    paragraph_index: 1,
                    before: "a different old text".to_string(),
                    after: "the world".to_string(),
                },
            ],
            replacements: 1,
            use_always: vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }],
        };
        let _ = app.update(Message::SpellcheckFinished(7, Ok(scan)));
        assert!(!app.spell_busy);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "the wrld");
        assert_eq!(
            app.document.paragraph(1).expect("row 1").text,
            "teh world",
            "a paragraph edited since the scan is never overwritten"
        );
        assert_eq!(app.spell_issues.len(), 1);
        assert_eq!(
            app.spell_use_always,
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }]
        );
        assert_eq!(
            app.spell_status,
            app.tf(
                "spell.found_after_replacements",
                &[("count", "1"), ("replacements", "1")]
            )
        );

        app.spell_generation = 8;
        app.spell_busy = true;
        let clean = spell::SpellScan {
            replacements: 2,
            ..Default::default()
        };
        let _ = app.update(Message::SpellcheckFinished(8, Ok(clean)));
        assert_eq!(
            app.spell_status,
            app.tf("spell.clean_after_replacements", &[("count", "2")])
        );
    }

    #[test]
    fn spell_ignore_all_remembers_the_word_and_undo_restores_it() {
        let mut app = two_cue_app();
        app.spell_issues = vec![
            spell::SpellIssue {
                paragraph_index: 0,
                word: "helo".to_string(),
                char_index: 0,
                suggestions: Vec::new(),
            },
            spell::SpellIssue {
                paragraph_index: 0,
                word: "wrld".to_string(),
                char_index: 5,
                suggestions: Vec::new(),
            },
            spell::SpellIssue {
                paragraph_index: 1,
                word: "helo".to_string(),
                char_index: 0,
                suggestions: Vec::new(),
            },
        ];
        let _ = app.update(Message::SpellIgnoreAll(0));
        assert_eq!(app.spell_ignored, vec!["helo".to_string()]);
        assert_eq!(app.spell_issues.len(), 1);
        assert_eq!(app.spell_issues[0].word, "wrld");
        assert_eq!(
            app.spell_status,
            app.tf("spell.ignored_all", &[("word", "helo")])
        );

        let _ = app.update(Message::SpellUndo);
        assert!(app.spell_ignored.is_empty());
        assert_eq!(app.spell_issues.len(), 3);
        assert_eq!(
            app.spell_status,
            app.tf(
                "spell.undone",
                &[("action", "Ignored all occurrences of helo")]
            )
        );

        let _ = app.update(Message::SpellUndo);
        assert_eq!(app.spell_status, app.t("spell.nothing_to_undo"));
        assert_eq!(app.spell_issues.len(), 3);
    }

    #[test]
    fn spell_change_all_persists_use_always_and_undo_reverses_both() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let folder = directory.path().display().to_string();
        let mut app = two_cue_app();
        app.document.set_paragraph_text(0, "teh wrld");
        app.document.set_paragraph_text(1, "teh again");
        app.spell_folder = folder.clone();
        app.spell_language = "en_US".to_string();
        app.spell_remember_use_always = true;
        app.spell_issues = vec![
            spell::SpellIssue {
                paragraph_index: 0,
                word: "teh".to_string(),
                char_index: 0,
                suggestions: vec!["the".to_string()],
            },
            spell::SpellIssue {
                paragraph_index: 0,
                word: "wrld".to_string(),
                char_index: 4,
                suggestions: Vec::new(),
            },
        ];
        let _ = app.update(Message::SpellChangeAll(0, "the".to_string()));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "the wrld");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "the again");
        assert_eq!(app.spell_issues.len(), 1);
        assert_eq!(
            spell::load_use_always(&folder, "en_US").expect("reads pairs"),
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }]
        );
        assert_eq!(
            app.spell_use_always,
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }]
        );

        let _ = app.update(Message::SpellUndo);
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "teh wrld");
        assert_eq!(app.document.paragraph(1).expect("row 1").text, "teh again");
        assert_eq!(app.spell_issues.len(), 2);
        assert!(
            spell::load_use_always(&folder, "en_US")
                .expect("reads pairs")
                .is_empty()
        );
        assert!(app.spell_use_always.is_empty());
    }

    #[test]
    fn spell_use_always_editor_persists_only_when_remembered() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let folder = directory.path().display().to_string();
        let mut app = two_cue_app();
        // Toggling persists preferences: never touch the real settings file.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        app.spell_folder = folder.clone();
        app.spell_language = "en_US".to_string();
        app.spell_remember_use_always = true;
        app.preferences.spell_remember_use_always = true;
        let _ = app.update(Message::SpellUseAlwaysFromChanged("teh".to_string()));
        let _ = app.update(Message::SpellUseAlwaysToChanged("the".to_string()));
        let _ = app.update(Message::SpellAddUseAlways);
        assert_eq!(app.spell_use_always_from, "");
        assert_eq!(app.spell_use_always_to, "");
        assert_eq!(
            app.spell_use_always,
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }]
        );
        assert_eq!(
            spell::load_use_always(&folder, "en_US").expect("reads pairs"),
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }]
        );

        let _ = app.update(Message::SpellRememberToggled);
        assert!(!app.spell_remember_use_always);
        assert!(
            app.spell_use_always.is_empty(),
            "persisted pairs are hidden while remembering is off"
        );
        let _ = app.update(Message::SpellUseAlwaysFromChanged("recieve".to_string()));
        let _ = app.update(Message::SpellUseAlwaysToChanged("receive".to_string()));
        let _ = app.update(Message::SpellAddUseAlways);
        assert_eq!(
            app.spell_session_pairs,
            vec![spell::UseAlwaysPair {
                from: "recieve".to_string(),
                to: "receive".to_string(),
            }]
        );
        assert_eq!(
            app.spell_use_always,
            vec![spell::UseAlwaysPair {
                from: "recieve".to_string(),
                to: "receive".to_string(),
            }]
        );
        assert_eq!(
            spell::load_use_always(&folder, "en_US").expect("reads pairs"),
            vec![spell::UseAlwaysPair {
                from: "teh".to_string(),
                to: "the".to_string(),
            }],
            "a session-only pair is not written to disk"
        );

        let _ = app.update(Message::SpellRememberToggled);
        assert!(app.spell_remember_use_always);
        assert_eq!(app.spell_use_always.len(), 2);
        let _ = app.update(Message::SpellRemoveUseAlways("teh".to_string()));
        assert!(
            spell::load_use_always(&folder, "en_US")
                .expect("reads pairs")
                .is_empty()
        );
        assert_eq!(app.spell_use_always.len(), 1);
        assert_eq!(app.spell_use_always[0].from, "recieve");

        let _ = app.update(Message::SpellUseAlwaysFromChanged(" ".to_string()));
        let _ = app.update(Message::SpellUseAlwaysToChanged(" ".to_string()));
        let _ = app.update(Message::SpellAddUseAlways);
        assert_eq!(app.spell_error, app.t("spell.use_always_invalid"));
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Tests re-read the tiny files they just wrote.
    fn spell_add_name_and_word_are_written_and_undone() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let folder = directory.path().display().to_string();
        let mut app = two_cue_app();
        app.spell_folder = folder.clone();
        app.spell_language = "en_US".to_string();
        app.spell_issues = vec![spell::SpellIssue {
            paragraph_index: 0,
            word: "Zeidex".to_string(),
            char_index: 0,
            suggestions: Vec::new(),
        }];
        let _ = app.update(Message::SpellAddName(0));
        assert!(app.spell_issues.is_empty());
        let names_file = directory.path().join("en_names_user.xml");
        assert!(
            std::fs::read_to_string(&names_file)
                .expect("names file exists")
                .contains("Zeidex")
        );
        let _ = app.update(Message::SpellUndo);
        assert_eq!(app.spell_issues.len(), 1);
        assert!(
            !std::fs::read_to_string(&names_file)
                .expect("names file exists")
                .contains("Zeidex")
        );

        let _ = app.update(Message::SpellAddWord(0));
        let user_file = directory.path().join("en_US_user.xml");
        assert!(
            std::fs::read_to_string(&user_file)
                .expect("user dictionary exists")
                .contains("zeidex")
        );
        let _ = app.update(Message::SpellUndo);
        assert_eq!(app.spell_issues.len(), 1);
        assert!(
            !std::fs::read_to_string(&user_file)
                .expect("user dictionary exists")
                .contains("zeidex")
        );
    }

    #[test]
    fn stale_spell_findings_are_reported_not_applied() {
        let mut app = two_cue_app();
        app.document.set_paragraph_text(0, "hello wrld");
        app.spell_issues = vec![spell::SpellIssue {
            paragraph_index: 0,
            word: "helo".to_string(),
            char_index: 0,
            suggestions: vec!["hello".to_string()],
        }];
        let _ = app.update(Message::SpellApplySuggestion(0, "hello".to_string()));
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "hello wrld");
        assert!(app.spell_issues.is_empty());
        assert_eq!(app.spell_error, app.t("spell.stale"));
    }

    #[test]
    fn adding_a_spell_word_writes_the_dictionary_and_reports_failures() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = two_cue_app();
        app.document.set_paragraph_text(0, "zeidex wrld");
        app.spell_folder = directory.path().display().to_string();
        app.spell_language = "en_US".to_string();
        app.spell_issues = vec![spell::SpellIssue {
            paragraph_index: 0,
            word: "zeidex".to_string(),
            char_index: 0,
            suggestions: Vec::new(),
        }];
        let _ = app.update(Message::SpellAddWord(0));
        assert!(app.spell_issues.is_empty());
        assert_eq!(app.spell_error, "");
        assert!(app.spell_status.contains("zeidex"), "{}", app.spell_status);

        app.spell_folder.clear();
        app.spell_issues = vec![spell::SpellIssue {
            paragraph_index: 0,
            word: "wrld".to_string(),
            char_index: 7,
            suggestions: Vec::new(),
        }];
        let _ = app.update(Message::SpellAddWord(0));
        assert_eq!(app.spell_issues.len(), 1, "a failed add keeps the finding");
        assert!(
            app.spell_error.starts_with("Could not add the word"),
            "{}",
            app.spell_error
        );
    }

    #[test]
    fn spell_finished_updates_ignore_stale_generations_and_report_errors() {
        let mut app = DesktopApp::new();
        app.spell_generation = 2;
        app.spell_busy = true;
        let issue = spell::SpellIssue {
            paragraph_index: 0,
            word: "helo".to_string(),
            char_index: 0,
            suggestions: Vec::new(),
        };
        let _ = app.update(Message::SpellcheckFinished(
            1,
            Ok(spell::SpellScan {
                issues: vec![issue.clone()],
                ..Default::default()
            }),
        ));
        assert!(app.spell_busy, "a stale scan does not touch state");

        let _ = app.update(Message::SpellcheckFinished(
            2,
            Ok(spell::SpellScan {
                issues: vec![issue],
                ..Default::default()
            }),
        ));
        assert!(!app.spell_busy);
        assert_eq!(app.spell_issues.len(), 1);
        assert_eq!(app.spell_status, app.tf("spell.found", &[("count", "1")]));

        let _ = app.update(Message::SpellcheckFinished(
            2,
            Ok(spell::SpellScan::default()),
        ));
        assert!(app.spell_issues.is_empty());
        assert_eq!(app.spell_status, app.t("spell.clean"));

        let _ = app.update(Message::SpellcheckFinished(
            2,
            Err(spell::SpellFailure::MissingLanguage),
        ));
        assert!(app.spell_issues.is_empty());
        assert_eq!(
            app.spell_error,
            app.tf(
                "spell.error",
                &[("error", &app.t("spell.error.missing_language"))]
            )
        );
    }

    #[test]
    fn spell_errors_are_localized_in_arabic() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let mut app = DesktopApp::new();
        // Switching language persists the preferences: redirect the save so
        // this test never rewrites the user's real settings.
        app.preferences_path = Some(directory.path().join("preferences.json"));
        let _ = app.update(Message::PreferenceLanguageChanged(Language::Ar));
        app.spell_generation = 1;
        app.spell_busy = true;
        let _ = app.update(Message::SpellcheckFinished(
            1,
            Err(spell::SpellFailure::BinaryNotFile(PathBuf::from(
                "/tmp/missing",
            ))),
        ));
        assert_eq!(
            app.spell_error,
            app.tf(
                "spell.error",
                &[(
                    "error",
                    &app.tf("spell.error.binary_not_file", &[("path", "/tmp/missing")])
                )]
            )
        );
        assert!(
            !app.spell_error.contains("spell-checker path"),
            "no raw English helper text in Arabic UI: {}",
            app.spell_error
        );

        for (failure, key) in [
            (
                spell::SpellFailure::RemoveDictionary,
                "spell.error.remove_dictionary",
            ),
            (spell::SpellFailure::Names, "spell.error.names"),
            (spell::SpellFailure::UseAlways, "spell.error.use_always"),
        ] {
            app.spell_generation = app.spell_generation.wrapping_add(1);
            let generation = app.spell_generation;
            app.spell_busy = true;
            let _ = app.update(Message::SpellcheckFinished(generation, Err(failure)));
            assert_eq!(
                app.spell_error,
                app.tf("spell.error", &[("error", &app.t(key))])
            );
        }
    }

    #[test]
    fn update_and_spell_preferences_round_trip_and_sanitize() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        let mut prefs = Preferences::default();
        assert_eq!(prefs.update_channel, "stable");
        assert_eq!(prefs.spell_language, "en_US");
        prefs.update_manifest_url = "https://example.com/manifest.json".to_string();
        prefs.update_channel = "beta".to_string();
        prefs.update_trust_anchor = "test-key".to_string();
        prefs.spell_language = "ar".to_string();
        prefs.spell_dictionary_folder = "/tmp/dicts".to_string();
        prefs.spell_binary = "/usr/bin/hunspell".to_string();
        assert!(prefs.spell_remember_use_always);
        prefs.spell_remember_use_always = false;
        prefs.save(&path).expect("save preferences");
        let loaded = Preferences::load(&path);
        assert_eq!(loaded.update_manifest_url, prefs.update_manifest_url);
        assert_eq!(loaded.update_channel, "beta");
        assert_eq!(loaded.update_trust_anchor, "test-key");
        assert_eq!(loaded.spell_language, "ar");
        assert_eq!(loaded.spell_dictionary_folder, "/tmp/dicts");
        assert_eq!(loaded.spell_binary, "/usr/bin/hunspell");
        assert!(!loaded.spell_remember_use_always);
        assert!(loaded.offline_mode);

        let raw = Preferences {
            update_channel: "canary".to_string(),
            spell_language: "   ".to_string(),
            update_manifest_url: "  https://example.com/m.json  ".to_string(),
            ..Preferences::default()
        };
        let clean = raw.sanitized();
        assert_eq!(clean.update_channel, "stable");
        assert_eq!(clean.spell_language, "en_US");
        assert_eq!(clean.update_manifest_url, "https://example.com/m.json");
    }

    #[test]
    fn update_progress_and_install_phase_refresh_the_status_line() {
        let mut app = DesktopApp::new();
        app.update_machine
            .begin(updater::state::UpdateOperation::Download)
            .expect("begin download");
        app.update_pending_version = "9.9.9".to_string();
        app.update_pending_total = 1000;
        app.update_downloaded
            .store(250, std::sync::atomic::Ordering::Relaxed);
        app.update_phase
            .store(UPDATE_PHASE_DOWNLOAD, std::sync::atomic::Ordering::Relaxed);
        let _ = app.update(Message::UpdateProgressTick);
        assert_eq!(
            app.update_status,
            app.tf(
                "update.progress",
                &[("version", "9.9.9"), ("percent", "25")]
            )
        );
        app.update_downloaded
            .store(4000, std::sync::atomic::Ordering::Relaxed);
        let _ = app.update(Message::UpdateProgressTick);
        assert_eq!(
            app.update_status,
            app.tf(
                "update.progress",
                &[("version", "9.9.9"), ("percent", "100")]
            ),
            "progress is clamped at 100 percent"
        );
        app.update_phase
            .store(UPDATE_PHASE_INSTALL, std::sync::atomic::Ordering::Relaxed);
        let _ = app.update(Message::UpdateProgressTick);
        assert_eq!(
            app.update_status,
            app.tf("update.verifying", &[("version", "9.9.9")])
        );
        app.update_phase
            .store(UPDATE_PHASE_DOWNLOAD, std::sync::atomic::Ordering::Relaxed);
        let generation = app.update_machine.generation();
        app.update_machine
            .finish(generation, updater::state::UpdateOutcome::DownloadCancelled)
            .expect("finish download");
        app.update_pending_total = 0;
        app.update_status.clear();
        let _ = app.update(Message::UpdateProgressTick);
        assert!(app.update_status.is_empty());
    }

    #[test]
    fn remind_later_and_periodic_checks_respect_configuration_and_edits() {
        let mut app = two_cue_app();
        app.offline_mode = false;
        let artifact = updater::Artifact {
            platform: updater::Platform::Linux,
            arch: updater::Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: "a".repeat(64),
            size: 1024,
            archive: String::new(),
        };
        app.update_available = Some(UpdateOffer {
            version: "9.9.9".to_string(),
            notes: "Test notes".to_string(),
            artifact,
            mandatory: false,
        });
        let _ = app.update(Message::RemindUpdateLater);
        assert!(app.update_available.is_none());
        assert_eq!(app.update_status, app.t("update.reminded"));
        assert!(app.document.is_dirty());
        assert_eq!(app.document.paragraph(0).expect("row 0").text, "First");

        app.update_url.clear();
        app.update_trust_anchor.clear();
        let _ = app.update(Message::PeriodicUpdateCheck);
        assert!(!app.update_machine.is_busy());
        assert!(app.update_error.is_empty());

        app.update_url = "https://example.com/manifest.json".to_string();
        app.update_trust_anchor = "not a key".to_string();
        let _ = app.update(Message::PeriodicUpdateCheck);
        assert!(!app.update_machine.is_busy());
        assert!(
            app.update_error.starts_with("Invalid trust anchor"),
            "{}",
            app.update_error
        );

        app.offline_mode = true;
        app.update_error.clear();
        let _ = app.update(Message::PeriodicUpdateCheck);
        assert!(!app.update_machine.is_busy());
        assert!(
            app.update_error.is_empty(),
            "offline mode suppresses periodic checks"
        );
        assert!(app.document.is_dirty());
    }

    #[test]
    fn mandatory_updates_cannot_be_postponed_and_client_floor_is_localized() {
        let mut app = DesktopApp::new();
        app.offline_mode = false;
        let artifact = updater::Artifact {
            platform: updater::Platform::Linux,
            arch: updater::Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: "a".repeat(64),
            size: 1024,
            archive: String::new(),
        };
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let _ = app.update(Message::UpdateCheckFinished(
            generation,
            Ok(Some(UpdateOffer {
                version: "9.9.9".to_string(),
                notes: "Security fix".to_string(),
                artifact,
                mandatory: true,
            })),
        ));
        assert_eq!(
            app.update_status,
            app.tf("update.available_mandatory", &[("version", "9.9.9")])
        );
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(
                app.tf(
                    "update.history_available_mandatory",
                    &[("version", "9.9.9")]
                )
                .as_str()
            )
        );
        let _ = app.update(Message::RemindUpdateLater);
        assert!(
            app.update_available.is_some(),
            "a mandatory offer cannot be dismissed"
        );
        assert_eq!(app.update_status, app.t("update.mandatory_required"));

        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let error = UpdateFlowError::from(updater::UpdateError::ClientTooOld {
            current: "0.1.0".to_string(),
            min_supported: "0.2.0".to_string(),
        });
        let _ = app.update(Message::UpdateCheckFinished(generation, Err(error)));
        let detail = app.tf(
            "update.error.client_too_old",
            &[("current", "0.1.0"), ("min_supported", "0.2.0")],
        );
        assert_eq!(
            app.update_error,
            app.tf("update.error", &[("error", &detail)])
        );
    }

    #[test]
    fn update_history_keeps_the_newest_entries_and_records_outcomes() {
        let mut app = two_cue_app();
        app.offline_mode = false;
        let artifact = updater::Artifact {
            platform: updater::Platform::Linux,
            arch: updater::Arch::X8664,
            url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
            sha256: "a".repeat(64),
            size: 1024,
            archive: String::new(),
        };
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let _ = app.update(Message::UpdateCheckFinished(
            generation,
            Ok(Some(UpdateOffer {
                version: "9.9.9".to_string(),
                notes: "Test notes".to_string(),
                artifact,
                mandatory: false,
            })),
        ));
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(
                app.tf("update.history_available", &[("version", "9.9.9")])
                    .as_str()
            )
        );
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let _ = app.update(Message::UpdateCheckFinished(generation, Ok(None)));
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(
                app.tf(
                    "update.history_up_to_date",
                    &[("version", env!("CARGO_PKG_VERSION"))]
                )
                .as_str()
            )
        );
        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Check)
            .expect("begin check");
        let _ = app.update(Message::UpdateCheckFinished(
            generation,
            Err(UpdateFlowError::Updater(UpdateProblem::InvalidSignature)),
        ));
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(app.t("update.history_error").as_str())
        );

        let generation = app
            .update_machine
            .begin(updater::state::UpdateOperation::Download)
            .expect("begin download");
        app.update_available = Some(UpdateOffer {
            version: "9.9.9".to_string(),
            notes: "Test notes".to_string(),
            artifact: updater::Artifact {
                platform: updater::Platform::Linux,
                arch: updater::Arch::X8664,
                url: "https://example.com/subtitle-edit-desktop-linux-x64".to_string(),
                sha256: "a".repeat(64),
                size: 1024,
                archive: String::new(),
            },
            mandatory: false,
        });
        let _ = app.update(Message::UpdateDownloadFinished(
            generation,
            UpdateDownloadOutcome::Installed(PathBuf::from("/tmp/backup")),
        ));
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(
                app.tf("update.history_installed", &[("version", "9.9.9")])
                    .as_str()
            )
        );
        let _ = app.update(Message::UpdateRollbackFinished(Ok(())));
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(app.t("update.history_rollback").as_str())
        );

        for index in 0..10 {
            app.record_update_history(format!("entry {index}"));
        }
        assert_eq!(app.update_history.len(), UPDATE_HISTORY_CAP);
        assert_eq!(
            app.update_history.first().map(String::as_str),
            Some("entry 2")
        );
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some("entry 9")
        );
        assert!(app.document.is_dirty());
    }

    #[test]
    fn pending_update_trial_is_confirmed_after_the_health_window() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("subtitle-edit-desktop");
        let backup = updater::rollback_backup_path(&target);
        std::fs::write(&target, b"new binary").expect("target");
        std::fs::write(&backup, b"old binary").expect("backup");
        let pending = updater::write_pending_update_at(&target, "0.2.0", 100).expect("marker");
        let mut app = DesktopApp::new();
        let start = Instant::now();
        app.adopt_pending_update_launch_at(&target, &pending, start);
        assert_eq!(app.update_backup, Some(backup.clone()));
        assert_eq!(
            app.update_status,
            app.tf("update.health_trial", &[("version", "0.2.0")])
        );

        app.update_health_tick_at(start + UPDATE_HEALTH_WINDOW / 2);
        assert!(
            app.update_health.is_some(),
            "the update stays on trial before the window elapses"
        );
        assert!(backup.exists(), "the backup survives until confirmation");
        assert!(updater::pending_update_path(&target).exists());

        app.update_health_tick_at(start + UPDATE_HEALTH_WINDOW);
        assert!(app.update_health.is_none());
        assert!(app.update_backup.is_none());
        assert!(!backup.exists(), "confirmation discards the backup");
        assert!(!updater::pending_update_path(&target).exists());
        assert_eq!(
            app.update_status,
            app.tf("update.health_confirmed", &[("version", "0.2.0")])
        );
        assert_eq!(
            app.update_history.last().map(String::as_str),
            Some(
                app.tf("update.history_confirmed", &[("version", "0.2.0")])
                    .as_str()
            )
        );
    }

    #[test]
    fn failed_pending_confirmation_keeps_the_trial_and_retries() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("subtitle-edit-desktop");
        let backup = updater::rollback_backup_path(&target);
        std::fs::write(&target, b"new binary").expect("target");
        // A directory where the backup file should be makes discarding fail.
        std::fs::create_dir_all(&backup).expect("backup directory");
        let pending = updater::write_pending_update_at(&target, "0.2.0", 100).expect("marker");
        let mut app = DesktopApp::new();
        let start = Instant::now();
        app.adopt_pending_update_launch_at(&target, &pending, start);

        app.update_health_tick_at(start + UPDATE_HEALTH_WINDOW);
        assert!(
            app.update_health.is_some(),
            "a failed confirm stays on trial"
        );
        assert!(updater::pending_update_path(&target).exists());
        assert!(
            app.update_error
                .starts_with("Could not confirm the update:"),
            "{}",
            app.update_error
        );
        let deadline = app
            .update_health
            .as_ref()
            .map(|health| health.deadline)
            .expect("retry deadline");
        assert_eq!(
            deadline,
            start + UPDATE_HEALTH_WINDOW + UPDATE_HEALTH_RETRY_INTERVAL
        );
        app.update_health_tick_at(deadline - Duration::from_secs(1));
        assert_eq!(
            app.update_health.as_ref().map(|health| health.deadline),
            Some(deadline),
            "the retry waits for the retry interval"
        );
        std::fs::remove_dir_all(&backup).expect("remove blocking directory");
        app.update_health_tick_at(deadline);
        assert!(app.update_health.is_none());
        assert!(app.update_error.is_empty());
        assert!(!updater::pending_update_path(&target).exists());
    }
}
