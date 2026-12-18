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
use std::path::{Path, PathBuf};
use std::time::Instant;

use iced::widget::canvas::{self, Canvas, Frame as CanvasFrame, Geometry};
use iced::widget::image::Handle as ImageHandle;
use iced::widget::scrollable::Viewport;
use iced::widget::space;
use iced::widget::{
    Column, Space, button, checkbox, column, container, image as image_widget, pick_list, row,
    scrollable, slider, text, text_input,
};
use iced::{Alignment, Element, Length, Point, Size, Subscription, Task, Theme};

use crate::burn::{self, BurnReport};
use crate::document::{Document, DocumentError};
use crate::media::{self, MediaAsset};
use crate::ocr::{self, OcrAsset};
use crate::preferences::{
    self, CredentialSourceKind, Preferences, ValidationFields, ValidationSettings,
};
use crate::recent::{RecentFiles, recent_path};
use crate::recovery::{Autosave, DEFAULT_INTERVAL, RecoveryEntry, RecoveryMeta, RecoveryStore};
use crate::translate::{self, TranslationConfig, TranslationReport};
use subtitle_engine::repair::RepairReport;
use subtitle_engine::validation::{
    CharacterCountStrategy, ValidationIssue, ValidationRules, ValidationSeverity, validate_with,
};
use ui_components::locale::{Language, Localization, MessageId};

/// Rows above which the grid stops building all of them.
///
/// The 10,000-row prototype number kept here: a real subtitle file is smaller,
/// but a converted batch file is not, and building 10,000 widgets is where an
/// unvirtualized list falls over.
const ROW_HEIGHT: f32 = 26.0;

/// An Arabic sample, so the editor's shaping and direction are visible.
const ARABIC_SAMPLE: &str = "مرحبا بالعالم — هذا نص تجربة للترجمة العربية";

/// The extensions both file dialogs offer, aliases included.
///
/// The registry is the source of truth for what can be opened and saved; a
/// registered extension that is missing here is a file the dialogs cannot
/// show, which is the defect this constant exists to prevent. Aliases the
/// registry does not register (`.ssa` for the Substation Alpha family) are
/// offered so a Save-As to them still resolves a writer.
const DIALOG_SUBTITLE_EXTENSIONS: &[&str] = &[
    "srt", "vtt", "ass", "ssa", "sbv", "sub", "smi", "xml", "ttml", "dfxp", "rt", "lrc", "txt",
    "scc", "stl", "csv", "json", "ytt", "jss", "fcpxml", "spt", "sptx", "pac", "fpc", "imscr",
];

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
    /// Whether the AI panel occupies the right side.
    show_ai: bool,
    /// The AI endpoint, model, credential variable and language pair.
    ai_endpoint: String,
    ai_model: String,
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
    /// The stop flag for the run in flight, if any.
    ai_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// How many cues the last successful run changed.
    ai_applied: usize,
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
    /// Show or hide the media panel.
    ToggleMedia,
    /// Show or hide the OCR panel.
    ToggleOcr,
    /// Show or hide the preferences panel.
    TogglePreferences,
    /// Show or hide the AI panel.
    ToggleAi,
    /// The AI endpoint, model, credential variable or language pair changed.
    AiEndpointChanged(String),
    AiModelChanged(String),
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
}

/// Turn a blocking task's `JoinError` into the user-visible error string.
///
/// A panic inside the closure keeps its payload; a cancelled task keeps the
/// existing generic message so cancellation semantics are unchanged.
fn blocking_task_error(operation: &str, error: tokio::task::JoinError) -> String {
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
        let ai_endpoint = preferences.ai_endpoint.clone();
        let ai_model = preferences.ai_model.clone();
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
            media_generation: 0,
            media_cancel: None,
            tracks_cancel: None,
            keyframes_cancel: None,
            preview_generation: 0,
            preview_cancel: None,
            media_tracks: Vec::new(),
            media_keyframes: Vec::new(),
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
            show_ai: false,
            ai_endpoint,
            ai_model,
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
            ai_applied: 0,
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
            app.status = format!(
                "A recovered draft is available ({}). File → Restore draft opens it.",
                app.recoveries.len()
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
                app.status = format!("Opened {}", path.display());
            }
            Err(error) => app.status = format!("Could not open {}: {error}", path.display()),
        }
        app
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
        if self.dark { Theme::Dark } else { Theme::Light }
    }

    /// The update half of the Elm loop.
    ///
    /// Commands that run a tool (media analysis, still-frame extraction) return
    /// an iced [`Task`], so ffmpeg never blocks the render loop. A command with
    /// no background work returns [`Task::none`].
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open => {
                self.open();
                Task::none()
            }
            Message::Save => {
                self.save();
                Task::none()
            }
            Message::SaveAs => {
                self.save_as();
                Task::none()
            }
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
                }
                Task::none()
            }
            Message::PreviewAtPosition => self.preview_at(self.media_position_ms),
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
                match result {
                    Ok(times) => self.media_keyframes = times,
                    Err(_) => self.media_keyframes.clear(),
                }
                Task::none()
            }
            Message::ExtractSubtitleTrack(stream_index) => {
                self.extract_subtitle_track(stream_index)
            }
            Message::SubtitleTrackExtracted(result) => {
                match result {
                    Ok(path) => {
                        self.media_extract_status = format!("Extracted to {}", path.display());
                        self.status = self.media_extract_status.clone();
                    }
                    Err(error) => {
                        self.media_extract_status = error.clone();
                        self.status = format!("Extraction failed: {error}");
                    }
                }
                Task::none()
            }
            Message::ToggleMedia => {
                self.show_media = !self.show_media;
                if self.show_media {
                    self.show_ocr = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                }
                Task::none()
            }
            Message::ToggleOcr => {
                self.show_ocr = !self.show_ocr;
                if self.show_ocr {
                    self.show_media = false;
                    self.show_preferences = false;
                    self.show_ai = false;
                }
                Task::none()
            }
            Message::TogglePreferences => {
                self.show_preferences = !self.show_preferences;
                if self.show_preferences {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_ai = false;
                    self.shortcut_edits = self.preferences.shortcuts.clone();
                    self.preferences_autosave = self.preferences.autosave_secs.to_string();
                    self.reload_validation_fields();
                    self.preferences_error.clear();
                }
                Task::none()
            }
            Message::ToggleAi => {
                self.show_ai = !self.show_ai;
                if self.show_ai {
                    self.show_media = false;
                    self.show_ocr = false;
                    self.show_preferences = false;
                }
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
                self.ai_credential_status = status.clone();
                self.status = status;
                Task::none()
            }
            Message::TranslateDocument => self.start_translation(None),
            Message::TranslateSelected => match self.selected {
                Some(index) => self.start_translation(Some(index)),
                None => {
                    self.ai_error = "select a cue before translating one".to_string();
                    self.status = self.ai_error.clone();
                    Task::none()
                }
            },
            Message::AiFinished(generation, result) => {
                self.ai_finished(generation, result);
                Task::none()
            }
            Message::CancelTranslation => {
                if self.ai_busy {
                    self.ai_generation = self.ai_generation.wrapping_add(1);
                    self.ai_busy = false;
                    self.ai_selection = None;
                    self.ai_sources.clear();
                    if let Some(cancel) = self.ai_cancel.take() {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.status =
                        "Translation cancelled; the in-flight result will be ignored".to_string();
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
        }
    }

    /// A native modal picker. It blocks until the user answers, which is what
    /// a modal dialog does.
    fn open(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Subtitles", DIALOG_SUBTITLE_EXTENSIONS)
            .set_title(self.t("dialog.open_subtitle"))
            .pick_file();
        self.apply_opened(picked);
    }

    fn save(&mut self) {
        match self.document.save() {
            Ok(()) => {
                if let Some(path) = self.document.path().map(Path::to_path_buf) {
                    self.remember_recent(&path);
                    self.discard_recovery_for(Some(&path));
                }
                self.autosave_status.clear();
                self.status = "Saved".to_string();
            }
            Err(error) => self.status = describe(&error),
        }
    }

    fn save_as(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Subtitles", DIALOG_SUBTITLE_EXTENSIONS)
            .set_title(self.t("dialog.save_as"))
            .save_file();
        if let Some(path) = picked {
            self.apply_save_as(path);
        }
    }

    fn new_document(&mut self) {
        self.document = Document::new();
        self.selected = None;
        self.forget_ai_run();
        self.forget_video_ocr_run();
        self.forget_sync_run();
        self.refresh_editor();
        self.autosave_status.clear();
        self.status = "New document".to_string();
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.refresh_editor();
    }

    fn edit(&mut self, text: String) {
        self.editing = text.clone();
        if let Some(index) = self.selected {
            self.document.set_paragraph_text(index, text);
            self.status = format!("Edited row {}", index + 1);
        }
    }

    fn insert(&mut self) {
        if self.document.paragraph_count() == 0 {
            self.document.insert_after(0);
            self.selected = Some(0);
            self.refresh_editor();
            self.status = "Inserted the first paragraph".to_string();
            return;
        }
        match self.selected {
            Some(index) => {
                self.document.insert_after(index);
                self.selected = Some((index + 1).min(self.document.paragraph_count() - 1));
                self.refresh_editor();
                self.status = "Inserted a paragraph".to_string();
            }
            None => {
                // No selection appends rather than refusing: a new row is the
                // one editing action that always has an unambiguous place.
                let last = self.document.paragraph_count() - 1;
                self.document.insert_after(last);
                self.selected = Some(last + 1);
                self.refresh_editor();
                self.status = "Inserted a paragraph at the end".to_string();
            }
        }
    }

    fn delete(&mut self) {
        match self.selected {
            Some(index) => {
                self.document.delete(index);
                self.selected = None;
                self.refresh_editor();
                self.status = "Deleted a paragraph".to_string();
            }
            None => self.status = "Select a row first".to_string(),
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
                self.status = "Split the paragraph".to_string();
            } else {
                self.status = "The row has nothing to split".to_string();
            }
        } else {
            self.status = "Select a row first".to_string();
        }
    }

    fn merge(&mut self) {
        match self.selected {
            Some(index) if self.document.merge_with_next(index) => {
                self.refresh_editor();
                self.status = format!("Merged row {} into the next row", index + 1);
            }
            Some(_) => self.status = "The last row has nothing below it to merge".to_string(),
            None => self.status = "Select a row first".to_string(),
        }
    }

    fn undo(&mut self) {
        match self.document.undo() {
            Some(fallback) => self.after_history_move(fallback, "Undid the last edit"),
            None => self.status = "Nothing to undo".to_string(),
        }
    }

    fn redo(&mut self) {
        match self.document.redo() {
            Some(fallback) => self.after_history_move(fallback, "Redid the edit"),
            None => self.status = "Nothing to redo".to_string(),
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
            self.status = "Type something to find".to_string();
        } else {
            let from = self.selected.map(|index| index + 1).unwrap_or(0);
            match self.document.find_next(&self.search, from) {
                Some(index) => {
                    self.selected = Some(index);
                    self.refresh_editor();
                    self.status = format!("Found in row {}", index + 1);
                }
                None => self.status = format!("No match for {:?}", self.search),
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
                    self.status = format!("Replaced in row {}", index + 1);
                } else {
                    self.status = "The selected row has no match".to_string();
                }
            }
            None => self.status = "Select a row first".to_string(),
        }
    }

    fn replace_all(&mut self) {
        if self.search.is_empty() {
            self.status = "Type something to replace".to_string();
        } else {
            let count = self.document.replace_all(&self.search, &self.replacement);
            if count > 0 {
                self.refresh_editor();
                self.status = format!("Replaced {count} occurrence(s)");
            } else {
                self.status = "No match to replace".to_string();
            }
        }
    }

    fn apply_timing(&mut self) {
        let Some(index) = self.selected else {
            self.status = "Select a row first".to_string();
            return;
        };
        let (Some(start), Some(end)) = (
            parse_time_code(&self.timing_start),
            parse_time_code(&self.timing_end),
        ) else {
            self.status = "The time must read hh:mm:ss,fff, mm:ss.fff or milliseconds".to_string();
            return;
        };
        match self.document.set_timing_ms(index, start, end) {
            Ok(()) => {
                self.refresh_editor();
                self.status = format!("Set the times of row {}", index + 1);
            }
            Err(reason) => self.status = reason,
        }
    }

    fn shift_timing(&mut self, delta: i64) {
        match self.selected {
            Some(index) => {
                if self.document.shift_timing(index, delta as f64) {
                    self.refresh_editor();
                    self.status = format!("Shifted row {} by {delta} ms", index + 1);
                } else {
                    self.status = "The shift would leave the supported time range".to_string();
                }
            }
            None => self.status = "Select a row first".to_string(),
        }
    }

    fn shift_all_timing(&mut self, delta: i64) {
        if self.document.shift_all_timing(delta as f64) {
            self.refresh_editor();
            self.status = format!("Shifted every row by {delta} ms");
        } else if self.document.paragraph_count() == 0 {
            self.status = "There are no rows to shift".to_string();
        } else {
            self.status = "The shift would leave the supported time range".to_string();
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
                    self.status = format!(
                        "Opened {} — {} paragraphs, {}",
                        path.display(),
                        self.document.paragraph_count(),
                        self.document.format().name()
                    );
                }
                Err(error) => self.status = format!("Could not open {}: {error}", path.display()),
            },
            None => self.status = "Open cancelled".to_string(),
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
                self.status = format!("Saved {}", path.display());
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
            self.status = format!(
                "{} no longer exists — removed from the recent list",
                path.display()
            );
            return;
        }
        self.apply_opened(Some(path));
    }

    fn clear_recent(&mut self) {
        if self.recent.clear() {
            self.persist_recent();
            self.status = "Cleared the recent list".to_string();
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
            self.status = format!(
                "{} — the recent list could not be saved: {error}",
                self.status
            );
        }
    }

    /// Save the active preference set without touching the panel fields.
    fn persist_preferences(&mut self) {
        let Some(path) = self.preferences_path.clone() else {
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.preferences_error = format!("the preferences could not be saved: {error}");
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
            self.status = "No findings to repair".to_string();
            return;
        }
        let report: RepairReport = self.document.repair_issues(&rules);
        if report.is_empty() {
            self.status = format!(
                "{} finding(s) stayed: nothing could be repaired",
                before.len()
            );
            return;
        }
        self.refresh_editor();
        let mut status = format!("Repaired {} finding(s)", report.applied_count());
        let unresolved = report.unresolved_count();
        if unresolved > 0 {
            status.push_str(&format!(
                "; {unresolved} could not be repaired automatically"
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
                self.preferences_error =
                    "the autosave interval must be a whole number of seconds".to_string();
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
                self.preferences_error = error;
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
                self.preferences_error = error;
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
        built.language = self.localization.current_language().code().to_string();
        let Some(path) = self.preferences_path.clone() else {
            self.preferences_error =
                "the configuration directory is unknown, so preferences cannot be saved"
                    .to_string();
            return;
        };
        if let Err(error) = built.save(&path) {
            self.preferences_error = format!("the preferences could not be saved: {error}");
            return;
        }
        self.autosave = Autosave::new(std::time::Duration::from_secs(built.autosave_secs));
        self.preferences_autosave = built.autosave_secs.to_string();
        self.shortcut_edits = built.shortcuts.clone();
        self.preferences = built;
        self.reload_validation_fields();
        self.preferences_error.clear();
        self.status = format!("Preferences saved to {}", path.display());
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
                Ok(()) => self.status = "Preferences restored to their defaults".to_string(),
                Err(error) => {
                    self.preferences_error = format!("the defaults could not be saved: {error}");
                    self.status = self.preferences_error.clone();
                }
            },
            None => {
                self.status =
                    "Preferences restored for this session; the configuration directory is unknown"
                        .to_string();
            }
        }
    }

    /// Forget a translation that belongs to a document that is no longer open.
    ///
    /// The generation bump makes a result already in flight harmless even if it
    /// arrives after the new document has loaded.
    fn forget_ai_run(&mut self) {
        self.ai_generation = self.ai_generation.wrapping_add(1);
        self.ai_busy = false;
        self.ai_selection = None;
        self.ai_sources.clear();
        self.ai_applied = 0;
        self.ai_error.clear();
        if let Some(cancel) = self.ai_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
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
            let status = translate::store_token(&reference, &token);
            self.ai_credential_status = status.clone();
            self.status = status;
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || translate::store_token(&reference, &token))
                    .await
                    .unwrap_or_else(|error| {
                        format!("the credential store could not be reached: {error}")
                    })
            },
            Message::TokenOperationFinished,
        )
    }

    /// Remove the token the OS credential store holds for this reference.
    fn remove_token(&mut self) -> Task<Message> {
        let reference = self.ai_credential_env.trim().to_string();
        if reference.is_empty() {
            self.ai_credential_status = translate::CREDENTIAL_MISSING_REFERENCE.to_string();
            self.status = self.ai_credential_status.clone();
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || translate::remove_token(&reference))
                    .await
                    .unwrap_or_else(|error| {
                        format!("the credential store could not be reached: {error}")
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
            self.status = "A translation run is already in progress".to_string();
            return Task::none();
        }
        let subtitle = match selection {
            Some(index) => {
                let Some(paragraph) = self.document.paragraph(index) else {
                    self.ai_error = "select a cue before translating one".to_string();
                    self.status = self.ai_error.clone();
                    return Task::none();
                };
                core::Subtitle::new(vec![paragraph.clone()])
            }
            None => self.document.subtitle().clone(),
        };
        if subtitle.paragraphs.is_empty() {
            self.ai_error = "the document has no cues to translate".to_string();
            self.status = self.ai_error.clone();
            return Task::none();
        }
        let config = TranslationConfig {
            endpoint: self.ai_endpoint.clone(),
            model: self.ai_model.clone(),
            credential_env: self.ai_credential_env.clone(),
            source: self.ai_source.clone(),
            target: self.ai_target.clone(),
            allow_cloud: self.ai_cloud_consent,
            disclosure_acknowledged: self.ai_disclosure_acknowledged,
            offline_mode: self.offline_mode,
            credential_source: self.credential_source,
        };
        if let Err(error) = translate::validate(&subtitle, &config) {
            self.ai_error = error.to_string();
            self.status = format!("Translation not started: {}", self.ai_error);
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
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.ai_cancel = Some(cancel.clone());
        let scope = if selection.is_some() {
            "the selected cue".to_string()
        } else {
            format!("{} cue(s)", subtitle.paragraphs.len())
        };
        self.status = format!("Translating {scope} to {}…", config.target);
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
    fn ai_finished(&mut self, generation: u64, result: Result<TranslationReport, String>) {
        if generation != self.ai_generation {
            return;
        }
        self.ai_busy = false;
        self.ai_cancel = None;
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
                    format!("{skipped} cue(s) changed during the run, so nothing was applied")
                } else if skipped > 0 {
                    format!(
                        "Translated {changed} cue(s) with {}; {skipped} edited during the run kept its text",
                        report.model
                    )
                } else if changed == 0 {
                    "The provider returned no changed text".to_string()
                } else {
                    format!("Translated {changed} cue(s) with {}", report.model)
                };
            }
            Err(error) => {
                self.ai_error = error.clone();
                self.status = format!("Translation failed: {error}");
            }
        }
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
            self.preferences_error =
                "the configuration directory is unknown, so the acknowledgement cannot be saved"
                    .to_string();
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.preferences_error = format!("the acknowledgement could not be saved: {error}");
        }
    }

    /// Validate and write the AI panel fields without touching the other
    /// preference fields.
    fn save_ai_settings(&mut self) {
        let mut preferences = self.preferences.clone();
        preferences.ai_endpoint = self.ai_endpoint.clone();
        preferences.ai_model = self.ai_model.clone();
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
        self.ai_endpoint = preferences.ai_endpoint.clone();
        self.ai_model = preferences.ai_model.clone();
        self.ai_credential_env = preferences.ai_credential_env.clone();
        self.ai_source = preferences.ai_source.clone();
        self.ai_target = preferences.ai_target.clone();
        self.ai_cloud_consent = preferences.ai_cloud_consent;
        self.preferences = preferences;
        let Some(path) = self.preferences_path.clone() else {
            self.ai_error =
                "the configuration directory is unknown, so AI settings cannot be saved"
                    .to_string();
            self.status = self.ai_error.clone();
            return;
        };
        if let Err(error) = self.preferences.save(&path) {
            self.ai_error = format!("the AI settings could not be saved: {error}");
            self.status = self.ai_error.clone();
            return;
        }
        self.ai_error.clear();
        self.status = format!("AI settings saved to {}", path.display());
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
                self.autosave_status = format!("draft not saved: {error}");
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
                self.autosave_status = "draft autosaved".to_string();
                self.refresh_recoveries();
            }
            Err(error) => {
                self.autosave_status = "draft not saved".to_string();
                self.status = format!("Could not autosave a recovery draft: {error}");
            }
        }
    }

    fn restore_draft(&mut self) {
        let Some(store) = self.recovery.clone() else {
            self.status =
                "Recovery is unavailable: the configuration directory is unknown".to_string();
            return;
        };
        let Some(entry) = self.recoveries.first().cloned() else {
            self.status = "There is no autosaved draft to restore".to_string();
            return;
        };
        let (meta, bytes) = match store.read(&entry) {
            Ok(read) => read,
            Err(error) => {
                self.status = format!("The autosaved draft could not be read: {error}");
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
                self.status = format!("The autosaved draft could not be restored: {error}");
                return;
            }
        };
        let name = document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "untitled".to_string());
        self.document = document;
        self.selected = None;
        self.forget_ai_run();
        self.forget_video_ocr_run();
        self.forget_sync_run();
        self.refresh_editor();
        let _ = store.remove(&entry);
        self.refresh_recoveries();
        self.autosave_status.clear();
        self.status =
            format!("Restored the autosaved draft of {name} — save it to keep the changes");
    }

    fn discard_drafts(&mut self) {
        let Some(store) = self.recovery.clone() else {
            self.status =
                "Recovery is unavailable: the configuration directory is unknown".to_string();
            return;
        };
        match store.clear() {
            Ok(count) => {
                self.refresh_recoveries();
                self.autosave_status.clear();
                self.status = format!("Discarded {count} recovery file(s)");
            }
            Err(error) => {
                self.status = format!("The recovery drafts could not be discarded: {error}")
            }
        }
    }

    /// Ask for a media file, then analyse it off the render thread.
    fn open_media(&mut self) -> Task<Message> {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "Media",
                &[
                    "mp4", "m4v", "mkv", "mov", "webm", "avi", "wmv", "flv", "m4a", "mp3", "wav",
                    "flac", "ogg", "opus", "aac",
                ],
            )
            .set_title(self.t("dialog.open_media"))
            .pick_file();
        let Some(path) = picked else {
            self.status = "Media open cancelled".to_string();
            return Task::none();
        };
        self.analyse_media(path)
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
        self.media_busy = true;
        self.media_error.clear();
        self.media_preview_error.clear();
        self.media_generation = self.media_generation.wrapping_add(1);
        let generation = self.media_generation;
        self.show_media = true;
        self.show_ocr = false;
        self.show_preferences = false;
        self.show_ai = false;
        self.status = format!("Analysing {}…", path.display());
        let cancel = Self::replace_cancel(&mut self.media_cancel);
        Task::perform(
            async move {
                // ffprobe is an external process: a blocking call on an async
                // worker would stall every other task sharing it, so it runs
                // on the blocking pool where a long probe belongs.
                tokio::task::spawn_blocking(move || media::load_media(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| {
                        Err(blocking_task_error(
                            "the media analysis did not finish",
                            error,
                        ))
                    })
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
                let summary = asset.summary();
                let duration = asset.duration_ms();
                let has_video = asset.video.is_some();
                let note = asset.notes.first().cloned();
                self.media_tracks_error.clear();
                self.media_extract_status.clear();
                // The previous file's tracks and keyframes are dropped before
                // the new file's listings land, so a panel never shows what
                // another media file held.
                self.media_tracks.clear();
                self.media_keyframes.clear();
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
                    Some(note) => format!("Media: {name} — {summary} ({note})"),
                    None => format!("Media: {name} — {summary}"),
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
                self.media_tracks_error.clear();
                self.media_extract_status.clear();
                self.media_preview = None;
                self.media_error = error.clone();
                self.status = format!("Could not open media: {error}");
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
        let cancel = Self::replace_cancel(&mut self.tracks_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || media::list_tracks(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| {
                        Err(blocking_task_error(
                            "the track listing did not finish",
                            error,
                        ))
                    })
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
        let cancel = Self::replace_cancel(&mut self.keyframes_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || media::keyframes(&path, &cancel))
                    .await
                    .unwrap_or_else(|error| {
                        Err(blocking_task_error(
                            "the keyframe listing did not finish",
                            error,
                        ))
                    })
            },
            move |result| Message::MediaKeyframesLoaded(generation, result),
        )
    }

    /// Extract an embedded subtitle track to a file beside the media.
    fn extract_subtitle_track(&mut self, stream_index: u32) -> Task<Message> {
        let Some(asset) = self.media.as_ref() else {
            return Task::none();
        };
        let path = asset.path.clone();
        self.media_extract_status = format!("Extracting track #{stream_index}…");
        let cancel = Self::replace_cancel(&mut self.media_cancel);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    media::extract_track(&path, stream_index, None, &cancel)
                })
                .await
                .unwrap_or_else(|error| {
                    Err(blocking_task_error("the extraction did not finish", error))
                })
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
        if has_video {
            self.preview_at(position)
        } else {
            Task::none()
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
        let cancel = Self::replace_cancel(&mut self.preview_cancel);
        Task::perform(
            async move {
                // ffmpeg is an external process; see the analysis path above.
                tokio::task::spawn_blocking(move || {
                    media::load_preview_path(&path, time_ms, &cancel)
                })
                .await
                .unwrap_or_else(|error| {
                    Err(blocking_task_error(
                        "the frame extraction did not finish",
                        error,
                    ))
                })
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
                self.status = format!("Preview at {}", media::format_time(frame.time_ms));
            }
            Ok(_) => {
                self.media_preview_error =
                    "the preview tool returned an incomplete frame".to_string();
                self.status = self.media_preview_error.clone();
            }
            Err(error) => {
                self.media_preview_error = error.clone();
                self.status = format!("Preview failed: {error}");
            }
        }
    }

    /// Pick one image for OCR. A run already in flight is invalidated, so its
    /// result cannot land under the newly chosen file.
    fn open_ocr_image(&mut self) -> Task<Message> {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "Images",
                &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"],
            )
            .set_title(self.t("dialog.open_ocr_image"))
            .pick_file();
        let Some(path) = picked else {
            self.status = "OCR image open cancelled".to_string();
            return Task::none();
        };
        self.set_ocr_image(path);
        Task::none()
    }

    /// Record the chosen OCR image and invalidate a run for the old one.
    fn set_ocr_image(&mut self, path: PathBuf) {
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        self.ocr_busy = false;
        self.ocr = None;
        self.ocr_error.clear();
        self.show_ocr = true;
        self.show_media = false;
        self.show_preferences = false;
        self.show_ai = false;
        self.status = format!("OCR image: {}", path.display());
        self.ocr_image = Some(path);
    }

    /// A file dropped on the window: route it by kind and perform the same
    /// operation the matching dialog would.
    fn open_dropped(&mut self, path: PathBuf) -> Task<Message> {
        if path.is_dir() {
            self.status = "Drop a subtitle, image or media file, not a folder".to_string();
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
            self.ocr_error = "choose an image first".to_string();
            self.status = self.ocr_error.clone();
            return Task::none();
        };
        let language = self.ocr_language.trim().to_string();
        if language.is_empty() {
            self.ocr_error = "enter a Tesseract language code such as eng or ara".to_string();
            self.status = self.ocr_error.clone();
            return Task::none();
        }
        self.ocr_busy = true;
        self.ocr_error.clear();
        self.ocr_generation = self.ocr_generation.wrapping_add(1);
        let generation = self.ocr_generation;
        let cancel = Self::replace_cancel(&mut self.ocr_cancel);
        self.status = format!("Recognising {}…", path.display());
        Task::perform(
            async move {
                // Tesseract is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || ocr::recognize(&path, &language, &cancel))
                    .await
                    .unwrap_or_else(|error| {
                        Err(blocking_task_error("the recognition did not finish", error))
                    })
            },
            move |result| Message::OcrLoaded(generation, result),
        )
    }

    fn ocr_loaded(&mut self, generation: u64, result: Result<OcrAsset, String>) -> Task<Message> {
        if generation != self.ocr_generation {
            return Task::none();
        }
        self.ocr_busy = false;
        match result {
            Ok(asset) => {
                let name = asset.display_name();
                let summary = asset.summary();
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
                    format!("OCR: {name} — {summary}; the image has no recognised text")
                } else {
                    format!("OCR: {name} — {summary}")
                };
            }
            Err(error) => {
                self.ocr = None;
                self.ocr_error = error.clone();
                self.status = format!("OCR failed: {error}");
            }
        }
        Task::none()
    }

    /// Insert every recognised line as its own cue after the selected row.
    fn insert_ocr_cues(&mut self) {
        let Some(asset) = self.ocr.as_ref() else {
            self.status = "Run OCR before inserting cues".to_string();
            return;
        };
        let Some(start) = parse_time_code(&self.ocr_start) else {
            self.status = "The OCR start must be a time such as 00:00:05,000".to_string();
            return;
        };
        let duration = match self.ocr_cue_ms.trim().parse::<f64>() {
            Ok(duration) if duration.is_finite() && duration > 0.0 => duration,
            _ => {
                self.status =
                    "The OCR cue duration must be a positive number of milliseconds".to_string();
                return;
            }
        };

        let cues = ocr::cue_plan(asset, start, duration);
        if cues.is_empty() {
            self.status = "The OCR result has no text to insert".to_string();
            return;
        }
        let entries: Vec<(String, f64, f64)> = cues
            .iter()
            .map(|cue| (cue.text.clone(), cue.start_ms, cue.end_ms))
            .collect();
        let total = asset.line_count();
        let first_start = cues[0].start_ms;
        let Some(index) = self.document.insert_cues(self.selected, &entries) else {
            self.status = "The OCR result has no text to insert".to_string();
            return;
        };
        self.selected = Some(index);
        self.refresh_editor();
        self.status = if total > entries.len() {
            format!(
                "Inserted the first {} of {total} OCR line(s) at {}",
                entries.len(),
                media::format_time(first_start)
            )
        } else {
            format!(
                "Inserted {} OCR cue(s) at {}",
                entries.len(),
                media::format_time(first_start)
            )
        };
    }

    /// Replace the selected cue's text with the bounded OCR text.
    fn replace_selected_with_ocr(&mut self) {
        let Some(index) = self.selected else {
            self.status = "Select a row before replacing its text".to_string();
            return;
        };
        let Some(asset) = self.ocr.as_ref() else {
            self.status = "Run OCR before replacing text".to_string();
            return;
        };
        let text = asset.replacement_text();
        if text.is_empty() {
            self.status = "The OCR result has no text to use".to_string();
            return;
        }
        let lines = text.lines().count();
        self.document.set_paragraph_text(index, text);
        self.refresh_editor();
        self.status = format!("Replaced row {} with {lines} OCR line(s)", index + 1);
    }

    /// Read the loaded video at every cue's midpoint and replace the cue texts.
    ///
    /// The document and the media path are cloned for the background task; the
    /// result is applied only if it still belongs to the current generation.
    /// A failed or cancelled pass leaves the editor's document untouched.
    fn run_video_ocr(&mut self) -> Task<Message> {
        if self.ocr_video_busy {
            self.status = "A video OCR pass is already in progress".to_string();
            return Task::none();
        }
        let Some(media) = self.media.as_ref() else {
            self.ocr_video_error =
                "open a video in the media panel before reading its captions".to_string();
            self.status = self.ocr_video_error.clone();
            return Task::none();
        };
        if media.video.is_none() {
            self.ocr_video_error =
                "the loaded media has no video stream to read captions from".to_string();
            self.status = self.ocr_video_error.clone();
            return Task::none();
        }
        if self.document.paragraph_count() == 0 {
            self.ocr_video_error =
                "the document has no timed cues to sample from the video".to_string();
            self.status = self.ocr_video_error.clone();
            return Task::none();
        }
        let language = self.ocr_language.trim().to_string();
        if language.is_empty() {
            self.ocr_video_error = "enter a Tesseract language code such as eng or ara".to_string();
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
        let cancel = Self::replace_cancel(&mut self.ocr_video_cancel);
        self.status = format!("Reading captions from {}…", path.display());
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    ocr::recognize_timeline(&subtitle, &path, &language, &cancel)
                })
                .await
                .unwrap_or_else(|error| {
                    Err(blocking_task_error(
                        "the video OCR pass did not finish",
                        error,
                    ))
                })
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
                let text = format!(
                    "{} of {} cue(s) sampled: {} with text, {} empty, {} skipped",
                    summary.sampled,
                    summary.cues,
                    summary.recognized,
                    summary.empty,
                    summary.skipped
                );
                self.ocr_video_summary = text.clone();
                self.ocr_video_error.clear();
                self.status = if summary.sampled == 0 {
                    format!("Video OCR: {text}; no cue fell inside the video")
                } else if changed == 0 && edited > 0 {
                    format!(
                        "Video OCR: {text}; {edited} cue(s) changed during the run, so nothing was applied"
                    )
                } else if edited > 0 {
                    format!(
                        "Video OCR: {text}; {changed} cue text(s) replaced, {edited} edited during the run kept its text"
                    )
                } else if changed == 0 {
                    format!("Video OCR: {text}; the document already matched")
                } else {
                    format!("Video OCR: {text}; {changed} cue text(s) replaced as one undo step")
                };
            }
            Err(error) => {
                self.ocr_video_sources.clear();
                self.ocr_video_error = error.clone();
                self.ocr_video_summary.clear();
                self.status = format!("Video OCR failed: {error}");
            }
        }
        Task::none()
    }

    /// Ask for an output file, then burn the document into a copy of the
    /// loaded video off the render thread.
    fn start_burn(&mut self) -> Task<Message> {
        let Some(media) = self.media.as_ref() else {
            self.burn_error =
                "open a video in the media panel before burning subtitles".to_string();
            self.status = self.burn_error.clone();
            return Task::none();
        };
        if media.video.is_none() {
            self.burn_error = "the loaded media has no video stream to burn into".to_string();
            self.status = self.burn_error.clone();
            return Task::none();
        }
        if self.document.subtitle().paragraphs.is_empty() {
            self.burn_error = "the document has no cues to burn".to_string();
            self.status = self.burn_error.clone();
            return Task::none();
        }
        let input = media.path.clone();
        let stem = input
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "video".to_string());
        let picked = rfd::FileDialog::new()
            .add_filter("Video", &["mp4", "mkv", "mov", "webm"])
            .set_file_name(format!("{stem}-subtitled.mp4"))
            .set_title(self.t("dialog.burn_subtitles"))
            .save_file();
        let Some(mut output) = picked else {
            self.status = "Burn cancelled".to_string();
            return Task::none();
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
        let cancel = Self::replace_cancel(&mut self.burn_cancel);
        self.status = format!("Burning subtitles into {}…", output.display());
        Task::perform(
            async move {
                // ffmpeg is an external process; see the analysis path.
                tokio::task::spawn_blocking(move || burn::burn(&subtitle, &input, &output, &cancel))
                    .await
                    .unwrap_or_else(|error| {
                        Err(blocking_task_error("the export did not finish", error))
                    })
            },
            move |result| Message::BurnFinished(generation, result),
        )
    }

    fn burn_finished(&mut self, generation: u64, result: Result<BurnReport, String>) {
        if generation != self.burn_generation {
            return;
        }
        self.burn_busy = false;
        match result {
            Ok(report) => {
                self.burn_error.clear();
                self.status = format!(
                    "Burned {} cue(s) into {}",
                    report.cues,
                    report.output.display()
                );
                self.burn_output = Some(report.output);
            }
            Err(error) => {
                self.burn_error = error.clone();
                self.status = format!("Burn failed: {error}");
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
            self.status = "A sync analysis is already running".to_string();
            return Task::none();
        }
        if self.drift_busy {
            self.status = "Wait for the drift analysis to finish".to_string();
            return Task::none();
        }
        self.drift_result = None;
        self.drift_error.clear();
        self.drift_timing.clear();
        let Some(asset) = self.media.as_ref() else {
            self.sync_result = None;
            self.sync_error =
                "open a video or audio file before detecting a sync offset".to_string();
            self.status = self.sync_error.clone();
            return Task::none();
        };
        if self.timed_cue_count() < 2 {
            self.sync_result = None;
            self.sync_error = "at least two timed cues are needed to detect an offset".to_string();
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
        let cancel = Self::replace_cancel(&mut self.sync_cancel);
        self.status = "Comparing the cue times with the audio…".to_string();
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
                .unwrap_or_else(|error| {
                    Err(blocking_task_error(
                        "the sync analysis did not finish",
                        error,
                    ))
                })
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
        self.status = "Sync analysis cancelled; the in-flight result will be ignored".to_string();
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
                    self.sync_error = "the cue times changed while the audio was analysed; \
                                       run the analysis again"
                        .to_string();
                    self.status = format!("Sync analysis: {}", self.sync_error);
                    return;
                }
                self.sync_error.clear();
                self.status = format!(
                    "Audio suggests shifting every cue by {}",
                    media::format_offset(analysis.offset_ms)
                );
                self.sync_result = Some(analysis);
            }
            Err(error) => {
                self.sync_result = None;
                self.sync_error = error.clone();
                self.status = format!("Sync analysis failed: {error}");
            }
        }
    }

    /// Apply the suggested constant shift to every cue in one undo step.
    fn apply_sync_offset(&mut self) {
        if self.sync_busy {
            self.status = "Wait for the sync analysis to finish".to_string();
            return;
        }
        let Some(analysis) = self.sync_result else {
            self.status = "Run an audio sync analysis before applying a shift".to_string();
            return;
        };
        if self.timing_fingerprint() != self.sync_timing {
            self.sync_result = None;
            self.sync_error =
                "the cue times changed since the analysis; run it again before applying a shift"
                    .to_string();
            self.status = format!("Sync analysis: {}", self.sync_error);
            return;
        }
        if analysis.offset_ms == 0 {
            self.sync_result = None;
            self.sync_error.clear();
            self.status = "The cues are already aligned with the audio".to_string();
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
            self.status = format!(
                "Shifted every cue by {} to match the audio",
                media::format_offset(analysis.offset_ms)
            );
        } else {
            // The document did not change, so the suggestion is still valid and
            // stays on screen for a second attempt.
            self.sync_error =
                "the shift would move a cue outside the supported time range".to_string();
            self.status = format!("Sync analysis: {}", self.sync_error);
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
            self.status = "A drift analysis is already running".to_string();
            return Task::none();
        }
        if self.sync_busy {
            self.status = "Wait for the sync analysis to finish".to_string();
            return Task::none();
        }
        self.sync_result = None;
        self.sync_error.clear();
        self.sync_timing.clear();
        let Some(asset) = self.media.as_ref() else {
            self.drift_result = None;
            self.drift_error = "open a video or audio file before measuring drift".to_string();
            self.status = self.drift_error.clone();
            return Task::none();
        };
        if self.timed_cue_count() < 4 {
            self.drift_result = None;
            self.drift_error = "at least four timed cues are needed to measure drift".to_string();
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
        let cancel = Self::replace_cancel(&mut self.drift_cancel);
        self.status = "Measuring whether the sync offset drifts…".to_string();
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
                .unwrap_or_else(|error| {
                    Err(blocking_task_error(
                        "the drift analysis did not finish",
                        error,
                    ))
                })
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
        self.status = "Drift analysis cancelled; the in-flight result will be ignored".to_string();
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
                    self.drift_error = "the cue times changed while the audio was analysed; \
                                        run the analysis again"
                        .to_string();
                    self.status = format!("Drift analysis: {}", self.drift_error);
                    return;
                }
                self.drift_error.clear();
                self.status = format!(
                    "Audio suggests correcting drift from {} to {}",
                    media::format_offset(analysis.start_offset_ms),
                    media::format_offset(analysis.end_offset_ms)
                );
                self.drift_result = Some(analysis);
            }
            Err(error) => {
                self.drift_result = None;
                self.drift_error = error.clone();
                self.status = format!("Drift analysis failed: {error}");
            }
        }
    }

    /// Apply the measured drift correction to every cue in one undo step.
    fn apply_drift_correction(&mut self) {
        if self.drift_busy {
            self.status = "Wait for the drift analysis to finish".to_string();
            return;
        }
        let Some(analysis) = self.drift_result else {
            self.status = "Measure drift before applying a correction".to_string();
            return;
        };
        if self.timing_fingerprint() != self.drift_timing {
            self.drift_result = None;
            self.drift_timing.clear();
            self.drift_error =
                "the cue times changed since the analysis; run it again before applying a correction"
                    .to_string();
            self.status = format!("Drift analysis: {}", self.drift_error);
            return;
        }
        if analysis.start_offset_ms == 0 && analysis.end_offset_ms == 0 {
            self.drift_result = None;
            self.drift_error.clear();
            self.status = "The cues are already aligned with the audio".to_string();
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
                self.status = format!(
                    "Corrected drift from {} to {} in one undo step",
                    media::format_offset(analysis.start_offset_ms),
                    media::format_offset(analysis.end_offset_ms)
                );
            }
            Err(reason) => {
                self.drift_error = reason.clone();
                self.status = format!("Drift analysis: {reason}");
            }
        }
    }

    /// The application subscription: keyboard shortcuts and the autosave
    /// clock. The shortcuts dispatch the same messages the buttons do, and the
    /// clock writes only while the document is dirty.
    pub fn subscription(&self) -> Subscription<Message> {
        // `.with` carries the bindings into the stream: `filter_map` itself
        // must stay non-capturing, which iced enforces at compile time.
        Subscription::batch([
            iced::keyboard::listen()
                .with(self.preferences.clone())
                .filter_map(|(preferences, event)| match event {
                    iced::keyboard::Event::KeyPressed { key, modifiers, .. } => preferences
                        .action_for(modifiers, key)
                        .and_then(message_for_action),
                    _ => None,
                }),
            iced::window::events().filter_map(|(_window, event)| match event {
                iced::window::Event::FileDropped(path) => Some(Message::FileDropped(path)),
                _ => None,
            }),
            iced::time::every(DEFAULT_INTERVAL).map(|_| Message::AutosaveTick),
        ])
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
            .width(Length::Fill)
            .height(Length::Fill);
        let body: Element<'_, Message> = if self.show_preferences {
            row![editor_area, self.preferences_panel()]
                .spacing(6)
                .height(Length::Fill)
                .into()
        } else if self.show_ai {
            row![editor_area, self.ai_panel()]
                .spacing(6)
                .height(Length::Fill)
                .into()
        } else if self.show_ocr {
            row![editor_area, self.ocr_panel()]
                .spacing(6)
                .height(Length::Fill)
                .into()
        } else if self.show_media {
            row![editor_area, self.media_panel()]
                .spacing(6)
                .height(Length::Fill)
                .into()
        } else {
            editor_area.into()
        };
        layout = layout.push(body);
        if self.show_issues {
            layout = layout.push(self.issues_panel(&issues));
        }
        layout = layout.push(self.status_bar());
        layout.width(Length::Fill).height(Length::Fill).into()
    }

    /// The recent-files strip, one button per remembered file.
    fn recent_bar(&self) -> Element<'_, Message> {
        let mut entries = row![text(self.t("recent.label")).size(12)]
            .spacing(6)
            .align_y(Alignment::Center);
        for path in self.recent.paths().iter().take(6) {
            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            entries = entries.push(button(text(label)).on_press(Message::OpenRecent(path.clone())));
        }
        entries = entries.push(button(text(self.t("recent.clear"))).on_press(Message::ClearRecent));
        container(entries)
            .padding([2, 10])
            .width(Length::Fill)
            .into()
    }

    /// Find and replace over the whole document. The match is exact-case text.
    fn search_bar(&self) -> Element<'_, Message> {
        let find_placeholder = self.t("search.find_placeholder");
        let replace_placeholder = self.t("search.replace_placeholder");
        container(
            row![
                text_input(&find_placeholder, &self.search)
                    .on_input(Message::SearchChanged)
                    .width(Length::Fixed(240.0)),
                text_input(&replace_placeholder, &self.replacement)
                    .on_input(Message::ReplacementChanged)
                    .width(Length::Fixed(240.0)),
                button(text(self.t("search.find_next"))).on_press(Message::FindNext),
                button(text(self.t("search.replace"))).on_press(Message::ReplaceCurrent),
                button(text(self.t("search.replace_all"))).on_press(Message::ReplaceAll),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .into()
    }

    fn menu_bar(&self) -> Element<'_, Message> {
        let mut file = row![
            button(text(self.t("file.open"))).on_press(Message::Open),
            button(text(self.t("file.save"))).on_press(Message::Save),
            button(text(self.t("file.save_as"))).on_press(Message::SaveAs),
            button(text(self.t("file.new"))).on_press(Message::New),
            button(text(self.t("file.burn"))).on_press(Message::BurnSubtitles),
        ]
        .spacing(4);
        if !self.recoveries.is_empty() {
            file = file
                .push(button(text(self.t("file.restore_draft"))).on_press(Message::RestoreDraft));
            file = file
                .push(button(text(self.t("file.discard_draft"))).on_press(Message::DiscardDrafts));
        }

        let edit = row![
            button(text(self.t("edit.undo"))).on_press(Message::Undo),
            button(text(self.t("edit.redo"))).on_press(Message::Redo),
            button(text(self.t("edit.insert"))).on_press(Message::Insert),
            button(text(self.t("edit.delete"))).on_press(Message::Delete),
            button(text(self.t("edit.split"))).on_press(Message::Split),
            button(text(self.t("edit.merge"))).on_press(Message::Merge),
        ]
        .spacing(4);

        let theme_id = if self.dark {
            "view.light_theme"
        } else {
            "view.dark_theme"
        };
        let media_id = if self.show_media {
            "view.hide_media"
        } else {
            "view.show_media"
        };
        let ocr_id = if self.show_ocr {
            "view.hide_ocr"
        } else {
            "view.ocr_panel"
        };
        let preferences_id = if self.show_preferences {
            "view.hide_preferences"
        } else {
            "view.preferences"
        };
        let ai_id = if self.show_ai {
            "view.hide_ai"
        } else {
            "view.ai_panel"
        };
        let view = row![
            button(text(self.t(theme_id))).on_press(Message::ToggleTheme),
            button(text(self.t(media_id))).on_press(Message::ToggleMedia),
            button(text(self.t(ocr_id))).on_press(Message::ToggleOcr),
            button(text(self.t(preferences_id))).on_press(Message::TogglePreferences),
            button(text(self.t(ai_id))).on_press(Message::ToggleAi),
        ]
        .spacing(4);

        container(
            row![
                text(self.t("menu.file")).width(40),
                file,
                space::horizontal(),
                text(self.t("menu.edit")).width(40),
                edit,
                space::horizontal(),
                text(self.t("menu.view")).width(40),
                view,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(6)
        .width(Length::Fill)
        .style(container::rounded_box)
        .into()
    }

    fn toolbar(&self, issues: &[ValidationIssue]) -> Element<'_, Message> {
        let count = self.document.paragraph_count();
        let paragraphs = self.tf("toolbar.paragraphs", &[("count", &count.to_string())]);
        let summary = issue_summary(issues);
        let checks = self.tf("toolbar.checks", &[("summary", &summary)]);
        let history = history_label(&self.document);
        container(
            row![
                text(paragraphs).size(13),
                space::horizontal(),
                button(text(checks)).on_press(Message::ToggleIssues),
                button(text(self.t("toolbar.ocr"))).on_press(Message::ToggleOcr),
                button(text(self.t("toolbar.ai"))).on_press(Message::ToggleAi),
                button(text(self.t("toolbar.preferences"))).on_press(Message::TogglePreferences),
                space::horizontal(),
                text(self.document.format().name().to_string()).size(13),
                space::horizontal(),
                text(history).size(12),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .into()
    }

    /// Timing and text findings under the default rules. A finding button
    /// selects its row, so the panel is a way into the document, not a report
    /// that sits beside it.
    fn issues_panel(&self, issues: &[ValidationIssue]) -> Element<'_, Message> {
        let mut body = column![].spacing(3);
        if issues.is_empty() {
            body = body.push(text(self.t("issues.no_findings")).size(12));
        } else {
            body = body.push(text(self.t("issues.select_finding")).size(11));
            for issue in issues.iter().take(12) {
                let severity = match issue.severity() {
                    ValidationSeverity::Error => self.t("issues.error"),
                    ValidationSeverity::Warning => self.t("issues.warning"),
                };
                body = body.push(
                    button(text(format!("{severity}: {}", issue.message())).size(12))
                        .on_press(Message::Select(issue.paragraph_index))
                        .width(Length::Fill),
                );
            }
            if issues.len() > 12 {
                let more = (issues.len() - 12).to_string();
                body = body.push(text(self.tf("issues.and_more", &[("count", &more)])).size(11));
            }
        }

        container(
            column![
                row![
                    text(self.t("issues.title")).size(13),
                    space::horizontal(),
                    text(issue_summary(issues)).size(12),
                    button(text(self.t("issues.fix_all"))).on_press(Message::FixIssues),
                    button(text(self.t("issues.close"))).on_press(Message::ToggleIssues),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(self.validation_summary()).size(11),
                scrollable(body).height(Length::Fill),
            ]
            .spacing(4),
        )
        .padding(8)
        .width(Length::Fill)
        .height(Length::Fixed(200.0))
        .style(container::rounded_box)
        .into()
    }

    /// One line naming the active rules and count strategy.
    fn validation_summary(&self) -> String {
        let rules = self.validation_rules();
        format!(
            "{}: {} cps, {} per line, {} lines, {:.0}–{:.0} ms, {:.0} ms gap, overlaps and repeats.",
            rules.character_count.label(),
            format_number(rules.max_characters_per_second),
            format_number(rules.max_line_length),
            rules.max_lines,
            rules.min_duration_ms,
            rules.max_duration_ms,
            rules.min_gap_ms,
        )
    }

    /// The subtitle grid: a virtualized list, so 10,000 rows cost the widgets
    /// that are on screen and no more.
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

        let mut rows = column![].spacing(0);
        for index in start..end {
            let paragraph = match self.document.paragraph(index) {
                Some(paragraph) => paragraph,
                None => continue,
            };
            let selected = self.selected == Some(index);
            let timing = self.tf(
                "grid.time_format",
                &[
                    ("start", &time_code_text(&paragraph.start_time)),
                    ("end", &time_code_text(&paragraph.end_time)),
                ],
            );
            let number = format!("{:>4}", paragraph.number);
            let row_text = paragraph.text.replace('\n', " ⏎ ");
            let label = text(self.tf(
                "grid.row_text",
                &[
                    ("number", &number),
                    ("timing", &timing),
                    ("text", &row_text),
                ],
            ))
            .size(13);
            let row_button = button(
                container(label)
                    .width(Length::Fill)
                    .height(Length::Fixed(ROW_HEIGHT))
                    .align_y(Alignment::Center),
            )
            .on_press(Message::Select(index))
            .width(Length::Fill)
            .style(move |theme: &Theme, status| row_style(theme, status, selected));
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

        container(list)
            .padding(6)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(container::rounded_box)
            .into()
    }

    fn editor_panel(&self) -> Element<'_, Message> {
        let selected_label = match self.selected {
            Some(index) => self.tf("editor.row_label", &[("number", &(index + 1).to_string())]),
            None => self.t("editor.no_row_selected"),
        };
        let editor_placeholder = self.t("editor.text_placeholder");
        let editor = text_input(&editor_placeholder, &self.editing)
            .on_input(Message::Edit)
            .size(15)
            .padding(8);

        let time_placeholder = self.t("editor.time_placeholder");
        let timing = row![
            text(self.t("editor.start")).size(12),
            text_input(&time_placeholder, &self.timing_start)
                .on_input(Message::TimingStartChanged)
                .width(Length::Fixed(150.0)),
            text(self.t("editor.end")).size(12),
            text_input(&time_placeholder, &self.timing_end)
                .on_input(Message::TimingEndChanged)
                .width(Length::Fixed(150.0)),
            button(text(self.t("editor.apply_timing"))).on_press(Message::ApplyTiming),
            button(text(self.t("editor.minus_100ms"))).on_press(Message::ShiftTiming(-100)),
            button(text(self.t("editor.plus_100ms"))).on_press(Message::ShiftTiming(100)),
            button(text(self.t("editor.all_minus_100ms"))).on_press(Message::ShiftAllTiming(-100)),
            button(text(self.t("editor.all_plus_100ms"))).on_press(Message::ShiftAllTiming(100)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let characters = self.tf(
            "editor.char_count",
            &[("count", &self.editing.chars().count().to_string())],
        );
        container(
            column![
                row![
                    text(selected_label).size(13),
                    space::horizontal(),
                    text(characters).size(12),
                ]
                .spacing(8),
                editor,
                timing,
                text(self.t("grid.arabic_sample")).size(11),
                text(ARABIC_SAMPLE).size(14),
            ]
            .spacing(6),
        )
        .padding(8)
        .width(Length::Fill)
        .height(Length::Fixed(220.0))
        .style(container::rounded_box)
        .into()
    }

    /// The right-hand preferences panel: theme, autosave cadence and every
    /// configurable shortcut, with one Save for the validated set.
    /// The right-hand AI panel: an OpenAI-compatible endpoint behind the
    /// privacy gate, translating the whole document or the selected cue.
    fn ai_panel(&self) -> Element<'_, Message> {
        let header = row![
            text(self.t("ai.title")).size(14),
            space::horizontal(),
            button(text(self.t("ai.close"))).on_press(Message::ToggleAi),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut body = column![header].spacing(6);

        body = body.push(
            row![
                text("Endpoint").size(12).width(Length::Fixed(110.0)),
                text_input("http://127.0.0.1:8080/v1", &self.ai_endpoint)
                    .on_input(Message::AiEndpointChanged)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Model").size(12).width(Length::Fixed(110.0)),
                text_input("gpt-4o-mini", &self.ai_model)
                    .on_input(Message::AiModelChanged)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Token variable").size(12).width(Length::Fixed(110.0)),
                text_input("SUBTITLE_RUST_AI_API_KEY", &self.ai_credential_env)
                    .on_input(Message::AiCredentialChanged)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Languages").size(12).width(Length::Fixed(110.0)),
                text_input("auto", &self.ai_source)
                    .on_input(Message::AiSourceChanged)
                    .width(Length::Fixed(80.0)),
                text("→").size(12),
                text_input("ar", &self.ai_target)
                    .on_input(Message::AiTargetChanged)
                    .width(Length::Fixed(80.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            checkbox(self.ai_cloud_consent)
                .label("This endpoint is remote; I allow cue text to leave this machine")
                .on_toggle(|_| Message::AiConsentToggled)
                .size(14)
                .text_size(11),
        );
        // The disclosure acknowledgement is only meaningful for a remote
        // endpoint: a local one answers on this machine and needs no cloud
        // disclosure, so the checkbox appears when the endpoint leaves the
        // machine and stays out of the way when it does not.
        let remote_endpoint =
            ai_orchestrator::privacy::classify_destination(Some(self.ai_endpoint.trim()), None)
                .is_remote();
        if remote_endpoint {
            body = body.push(
                checkbox(self.ai_disclosure_acknowledged)
                    .label(
                        "I have read this provider's data-handling disclosure: it may send cue text and its metadata outside this machine",
                    )
                    .on_toggle(|_| Message::AiDisclosureToggled)
                    .size(14)
                    .text_size(11),
            );
        }
        body = body.push(
            checkbox(self.offline_mode)
                .label("Stay offline: no cue text leaves this machine")
                .on_toggle(|_| Message::OfflineToggled)
                .size(14)
                .text_size(11),
        );
        body = body.push(
            pick_list(
                [
                    CredentialSourceKind::Environment,
                    CredentialSourceKind::Keyring,
                ]
                .as_slice(),
                Some(self.credential_source),
                Message::CredentialSourcePicked,
            )
            .width(Length::Fixed(220.0))
            .text_size(11),
        );
        // The credential lifecycle, for the store option: without it the
        // choice is a promise the application cannot keep, because nothing in
        // the product could put a token where a run reads one from.
        if self.credential_source == CredentialSourceKind::Keyring {
            body = body.push(
                row![
                    text("Token").size(12).width(Length::Fixed(110.0)),
                    text_input("paste the token", &self.ai_token)
                        .secure(true)
                        .on_input(Message::AiTokenChanged)
                        .width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            body = body.push(
                row![
                    button("Save token").on_press(Message::StoreAiToken),
                    button("Remove token").on_press(Message::RemoveAiToken),
                ]
                .spacing(6),
            );
        }
        // Name where the token actually comes from, so the choice is visible
        // rather than implied by a pick list.
        body = body.push(text(match self.credential_source {
            CredentialSourceKind::Environment => format!(
                "The token is read from the {} environment variable when a call is made.",
                self.ai_credential_env.trim()
            ),
            CredentialSourceKind::Keyring => format!(
                "The token is read from this machine's OS credential store under the \"{}\" account."
                ,
                self.ai_credential_env.trim()
            ),
        })
        .size(11));

        let selected = self
            .selected
            .map(|index| format!("cue {}", index + 1))
            .unwrap_or_else(|| "no cue selected".to_string());
        let busy = self.ai_busy;
        body = body.push(
            row![
                button("Translate document")
                    .on_press_maybe((!busy).then_some(Message::TranslateDocument)),
                button("Translate selected")
                    .on_press_maybe((!busy).then_some(Message::TranslateSelected)),
                button("Cancel").on_press_maybe(busy.then_some(Message::CancelTranslation)),
                button("Save AI settings").on_press(Message::SaveAiSettings),
            ]
            .spacing(6),
        );
        body = body.push(text(format!("Selection: {selected}")).size(11));
        if self.ai_busy {
            body = body.push(text("A translation run is in progress…").size(11));
        }
        if !self.ai_credential_status.is_empty() {
            body = body.push(text(self.ai_credential_status.clone()).size(11));
        }
        if !self.ai_error.is_empty() {
            body = body.push(text(&self.ai_error).size(11));
        }
        if self.ai_applied > 0 && !self.ai_busy {
            body = body
                .push(text(format!("The last run changed {} cue(s).", self.ai_applied)).size(11));
        }
        body = body.push(
            text(
                "A loopback endpoint such as 127.0.0.1 runs under Local Only and sends nothing \
                 off this machine. A remote endpoint needs the box above. The token variable is \
                 a name, never a token: its value is read when a call is made and is not stored. \
                 Leave it empty for a local server that needs no token. One run translates at \
                 most 200 non-empty cues, and a failed run applies nothing.",
            )
            .size(10),
        );

        container(scrollable(body))
            .width(Length::Fixed(400.0))
            .height(Length::Fill)
            .padding(8)
            .style(container::rounded_box)
            .into()
    }

    fn preferences_panel(&self) -> Element<'_, Message> {
        let header = row![
            text(self.t("prefs.title")).size(14),
            space::horizontal(),
            button(text(self.t("prefs.close"))).on_press(Message::TogglePreferences),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut body = column![header].spacing(8);

        body = body.push(
            row![
                text("Theme").size(12),
                space::horizontal(),
                button(if self.dark {
                    "Use light theme"
                } else {
                    "Use dark theme"
                })
                .on_press(Message::ToggleTheme),
            ]
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Language").size(12),
                space::horizontal(),
                pick_list(
                    [Language::En, Language::Ar].as_slice(),
                    Some(self.localization.current_language()),
                    Message::PreferenceLanguageChanged,
                )
                .width(Length::Fixed(120.0))
                .text_size(11),
            ]
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Autosave seconds").size(12),
                space::horizontal(),
                text_input("60", &self.preferences_autosave)
                    .on_input(Message::PreferenceAutosaveChanged)
                    .width(Length::Fixed(80.0)),
            ]
            .align_y(Alignment::Center),
        );
        body = body.push(text("Timing and text checks").size(13));
        body = body.push(
            row![
                text("Counting").size(12).width(Length::Fixed(110.0)),
                button(self.validation_strategy.label()).on_press(Message::CycleValidationStrategy),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("CPS").size(11),
                text_input("25", &self.validation_cps)
                    .on_input(Message::ValidationCpsChanged)
                    .width(Length::Fixed(55.0)),
                text("Line").size(11),
                text_input("43", &self.validation_line_length)
                    .on_input(Message::ValidationLineLengthChanged)
                    .width(Length::Fixed(55.0)),
                text("Lines").size(11),
                text_input("2", &self.validation_lines)
                    .on_input(Message::ValidationLinesChanged)
                    .width(Length::Fixed(45.0)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        body = body.push(
            row![
                text("Min ms").size(11),
                text_input("1000", &self.validation_min_duration)
                    .on_input(Message::ValidationMinDurationChanged)
                    .width(Length::Fixed(70.0)),
                text("Max ms").size(11),
                text_input("8000", &self.validation_max_duration)
                    .on_input(Message::ValidationMaxDurationChanged)
                    .width(Length::Fixed(70.0)),
                text("Gap").size(11),
                text_input("0", &self.validation_gap)
                    .on_input(Message::ValidationGapChanged)
                    .width(Length::Fixed(60.0)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        body = body.push(
            text(
                "The counting strategy applies to line length and reading speed. A CJK \
                 character weighs one and other characters a half. Every field is checked \
                 before anything is written.",
            )
            .size(10),
        );
        body = body.push(text("Shortcuts").size(13));
        for &(action, label) in preferences::ACTIONS {
            let value = self
                .shortcut_edits
                .get(action)
                .map(String::as_str)
                .unwrap_or("");
            let message_action = action.to_string();
            body = body.push(
                row![
                    text(label).size(12).width(Length::Fixed(110.0)),
                    text_input("Cmd+S", value)
                        .on_input(move |value| Message::PreferenceShortcutChanged(
                            message_action.clone(),
                            value
                        ))
                        .width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        if !self.preferences_error.is_empty() {
            body = body.push(text(&self.preferences_error).size(11));
        }
        body = body.push(
            row![
                button("Save preferences").on_press(Message::SavePreferences),
                button("Restore defaults").on_press(Message::ResetPreferences),
            ]
            .spacing(6),
        );
        body = body.push(
            text(
                "Each binding is Cmd/Ctrl, Shift and Alt in any order plus one letter or digit, \
                 for example Cmd+Shift+S. Cmd+Y stays a redo alias. Nothing is written until you \
                 press Save preferences.",
            )
            .size(10),
        );

        container(scrollable(body))
            .width(Length::Fixed(400.0))
            .height(Length::Fill)
            .padding(8)
            .style(container::rounded_box)
            .into()
    }

    /// The right-hand OCR panel: choose an image, run local Tesseract, review
    /// the text, then insert timed cues or replace the selected cue.
    fn ocr_panel(&self) -> Element<'_, Message> {
        let header = row![
            text(self.t("ocr.title")).size(14),
            space::horizontal(),
            button(text(self.t("ocr.close"))).on_press(Message::ToggleOcr),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut body = column![header].spacing(6);

        let image_label = self
            .ocr_image
            .as_ref()
            .map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string())
            })
            .unwrap_or_else(|| "No image selected".to_string());
        body = body.push(text(image_label).size(12));
        body = body.push(button("Open image…").on_press(Message::OpenOcrImage));
        body = body.push(
            row![
                text("Language").size(11),
                text_input("eng or ara", &self.ocr_language)
                    .on_input(Message::OcrLanguageChanged)
                    .width(Length::Fixed(110.0)),
                button("Recognise").on_press(Message::RunOcr),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );

        if self.ocr_busy {
            body = body.push(text("Running Tesseract…").size(12));
        } else if !self.ocr_error.is_empty() {
            body = body.push(text(&self.ocr_error).size(12));
        } else if let Some(asset) = &self.ocr {
            body = body.push(text(asset.summary()).size(11));
            let preview = asset.preview();
            if preview.is_empty() {
                body = body.push(text("No text was recognised in this image.").size(12));
            } else {
                body = body.push(text("Recognised text").size(11));
                body = body.push(
                    container(scrollable(text(preview).size(12)))
                        .width(Length::Fill)
                        .height(Length::Fixed(150.0))
                        .padding(4)
                        .style(container::rounded_box),
                );
            }
            body = body.push(
                row![
                    text("Start").size(11),
                    text_input("00:00:00,000", &self.ocr_start)
                        .on_input(Message::OcrStartChanged)
                        .width(Length::Fixed(130.0)),
                    text("Cue ms").size(11),
                    text_input("2500", &self.ocr_cue_ms)
                        .on_input(Message::OcrCueDurationChanged)
                        .width(Length::Fixed(70.0)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            body = body.push(
                row![
                    button("Insert cues").on_press(Message::OcrInsert),
                    button("Replace selected").on_press(Message::OcrReplaceSelected),
                ]
                .spacing(6),
            );
            body = body.push(
                text(format!(
                    "One cue per recognised line; at most {} lines and {} characters per line. \
                     Nothing is written to the document until you press Insert or Replace.",
                    ocr::MAX_CUES,
                    ocr::MAX_CUE_CHARS
                ))
                .size(10),
            );
        } else {
            body = body.push(
                text(
                    "Open an image with burned-in subtitles, set the Tesseract language, then \
                     recognise. The image and text stay on this machine.",
                )
                .size(12),
            );
        }

        body = body.push(text("Loaded video").size(11));
        if self.ocr_video_busy {
            body = body.push(text("Sampling one frame per cue…").size(12));
        } else if !self.ocr_video_error.is_empty() {
            body = body.push(text(&self.ocr_video_error).size(11));
        } else if !self.ocr_video_summary.is_empty() {
            body = body.push(text(&self.ocr_video_summary).size(11));
        }
        if self
            .media
            .as_ref()
            .is_some_and(|media| media.video.is_some())
        {
            body = body.push(
                button("Read cues from video")
                    .on_press_maybe((!self.ocr_video_busy).then_some(Message::RunVideoOcr)),
            );
            body = body.push(
                text(format!(
                    "Samples the loaded video at each cue's midpoint and replaces that cue's \
                     text, at most {} cues and {} characters per cue. One undo step; an empty \
                     read clears that cue's text.",
                    media_pipeline::MAX_EMBEDDED_OCR_CUES,
                    media_pipeline::MAX_EMBEDDED_OCR_CHARS
                ))
                .size(10),
            );
        } else {
            body = body.push(
                text(
                    "Open a video in the media panel to read its burned-in captions at the \
                     document's cue times.",
                )
                .size(10),
            );
        }

        container(scrollable(body))
            .width(Length::Fixed(370.0))
            .height(Length::Fill)
            .padding(8)
            .style(container::rounded_box)
            .into()
    }

    /// Add the details of a loaded media asset to the panel.
    fn add_loaded_media<'a>(
        &'a self,
        asset: &'a MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        body = body.push(text(asset.display_name()).size(13));
        body = body.push(text(asset.summary()).size(11));
        if self.burn_busy {
            body = body.push(text("Burning subtitles into a new video…").size(12));
        } else if !self.burn_error.is_empty() {
            body = body.push(text(&self.burn_error).size(11));
        } else if let Some(output) = &self.burn_output {
            body = body.push(text(format!("Exported {}", output.display())).size(11));
        }

        body = self.add_media_preview(asset, body);
        body = self.add_media_timeline(asset, body);
        body = self.add_media_waveform(asset, body);
        body = self.add_media_tracks(body);

        for note in asset.notes.iter().take(2) {
            body = body.push(text(format!("Note: {note}")).size(10));
        }
        // The sync section goes last on purpose: applying a shift removes its
        // suggestion rows, and no other control may move under a double-click.
        body = self.add_media_sync(body);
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
        if !self.media_tracks_error.is_empty() {
            body = body.push(text(format!("Tracks: {}", self.media_tracks_error)).size(10));
            return body;
        }
        if self.media_tracks.is_empty() {
            return body;
        }
        body = body.push(text("Tracks").size(12));
        if !self.media_keyframes.is_empty() {
            body = body.push(
                text(format!(
                    "{} keyframe(s) — seeking lands on these",
                    self.media_keyframes.len()
                ))
                .size(10),
            );
        }
        for track in &self.media_tracks {
            let label = text(track.label()).size(10);
            if track.kind == video_engine::tracks::StreamKind::Subtitle {
                let index = track.index;
                body = body.push(
                    row![
                        label,
                        space::horizontal(),
                        button("Extract").on_press(Message::ExtractSubtitleTrack(index))
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            } else {
                body = body.push(label);
            }
        }
        if !self.media_extract_status.is_empty() {
            body = body.push(text(&self.media_extract_status).size(10));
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
            body = body.push(text("Audio only — no video stream to preview").size(12));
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
                    container(text("No still frame yet").size(12))
                        .width(Length::Fill)
                        .height(Length::Fixed(180.0))
                        .center(Length::Fill)
                        .style(container::rounded_box),
                );
            }
        }
        if !self.media_preview_error.is_empty() {
            body = body.push(text(&self.media_preview_error).size(11));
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
        body = body.push(
            row![
                text(media::format_time(self.media_position_ms)).size(11),
                space::horizontal(),
                text(media::format_time(duration)).size(11),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        let mut controls = row![].spacing(6);
        if asset.video.is_some() {
            controls = controls.push(button("Frame here").on_press(Message::PreviewAtPosition));
        }
        controls = controls.push(
            button(if asset.video.is_some() {
                "Frame at selected cue"
            } else {
                "Seek to selected cue"
            })
            .on_press(Message::PreviewAtCue),
        );
        body.push(controls)
    }

    /// Add the waveform and its cue markers.
    fn add_media_waveform<'a>(
        &'a self,
        asset: &'a MediaAsset,
        mut body: Column<'a, Message>,
    ) -> Column<'a, Message> {
        if let Some(waveform) = &asset.waveform {
            let cues = media::cue_fractions(self.document.subtitle(), asset.duration_ms());
            body = body.push(text("Waveform and cue starts").size(11));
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
            body = body.push(text("No waveform was decoded").size(11));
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
        body = body.push(text("Sync and drift from audio").size(11));
        let analysis_busy = self.sync_busy || self.drift_busy;
        body = body.push(
            row![
                button("Detect sync offset")
                    .on_press_maybe((!analysis_busy).then_some(Message::RunSyncDetection)),
                button("Measure drift")
                    .on_press_maybe((!analysis_busy).then_some(Message::RunDriftDetection)),
            ]
            .spacing(6),
        );
        if self.sync_busy {
            body = body.push(
                row![
                    text("Comparing cue times with detected speech…").size(11),
                    space::horizontal(),
                    button("Cancel").on_press(Message::CancelSyncDetection),
                ]
                .align_y(Alignment::Center),
            );
        } else if self.drift_busy {
            body = body.push(
                row![
                    text("Measuring whether the sync offset drifts…").size(11),
                    space::horizontal(),
                    button("Cancel").on_press(Message::CancelDriftDetection),
                ]
                .align_y(Alignment::Center),
            );
        } else if !self.sync_error.is_empty() {
            body = body.push(text(&self.sync_error).size(11));
        } else if !self.drift_error.is_empty() {
            body = body.push(text(&self.drift_error).size(11));
        }
        if let Some(analysis) = &self.sync_result {
            if self.sync_result_is_current() {
                body = body.push(
                    text(format!(
                        "Suggested shift {} — {:.0}% of cue time on speech \
                         (baseline {:.0}%, margin {:.0}%)",
                        media::format_offset(analysis.offset_ms),
                        analysis.coverage * 100.0,
                        analysis.baseline * 100.0,
                        analysis.margin * 100.0,
                    ))
                    .size(11),
                );
                body = body.push(button("Shift all cues").on_press(Message::ApplySyncOffset));
                let ignored_note = if analysis.ignored_cues > 0 {
                    " Ignored cues are invalid, outside the audio, or past the 5,000-cue cap."
                } else {
                    ""
                };
                let truncated_note = if analysis.truncated {
                    " The audio was decoded only up to its 12-hour cap."
                } else {
                    ""
                };
                body = body.push(
                    text(format!(
                        "One undo step. {} cue(s) compared, {} ignored.{}{}",
                        analysis.cues, analysis.ignored_cues, ignored_note, truncated_note
                    ))
                    .size(10),
                );
            } else if !analysis_busy {
                body = body
                    .push(text("The cue times changed; analyse again before shifting.").size(11));
            }
        } else if let Some(analysis) = &self.drift_result {
            if self.drift_result_is_current() {
                body = body.push(
                    text(format!(
                        "Suggested drift correction {} at {:.2} s → {} at {:.2} s — \
                         {:.0}% of cue time on speech (constant {:.0}%, improvement +{:.0}%)",
                        media::format_offset(analysis.start_offset_ms),
                        analysis.anchor_start_ms as f64 / 1_000.0,
                        media::format_offset(analysis.end_offset_ms),
                        analysis.anchor_end_ms as f64 / 1_000.0,
                        analysis.coverage * 100.0,
                        analysis.constant_coverage * 100.0,
                        analysis.improvement * 100.0,
                    ))
                    .size(11),
                );
                body = body.push(button("Correct drift").on_press(Message::ApplyDriftCorrection));
                let ignored_note = if analysis.ignored_cues > 0 {
                    " Ignored cues are invalid, outside the audio, or past the 5,000-cue cap."
                } else {
                    ""
                };
                let truncated_note = if analysis.truncated {
                    " The audio was decoded only up to its 12-hour cap."
                } else {
                    ""
                };
                body = body.push(
                    text(format!(
                        "One undo step; shifts interpolate between the anchors and clamp outside \
                         them. {} cue(s) compared, {} ignored.{}{}",
                        analysis.cues, analysis.ignored_cues, ignored_note, truncated_note
                    ))
                    .size(10),
                );
            } else if !analysis_busy {
                body = body.push(text("The cue times changed; measure drift again.").size(11));
            }
        } else if !analysis_busy {
            body = body.push(
                text(
                    "Detect finds one constant shift that puts the most cue time on speech. \
                     Measure drift compares the early and late halves and suggests a linear \
                     correction only when it clearly beats that constant shift. These are aids, \
                     not word-level alignments.",
                )
                .size(10),
            );
        }
        body
    }

    /// The right-hand media panel: a still frame, the seek timeline, the cue
    /// markers and the decoded waveform.
    fn media_panel(&self) -> Element<'_, Message> {
        let header = row![
            text(self.t("media.title")).size(14),
            space::horizontal(),
            button("Open…").on_press(Message::OpenMedia),
            button("Burn…").on_press(Message::BurnSubtitles),
            button("Hide").on_press(Message::ToggleMedia),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut body = column![header].spacing(6);

        if self.media_busy {
            body = body.push(text("Analysing media…").size(12));
        } else if !self.media_error.is_empty() {
            body = body.push(text(&self.media_error).size(12));
            body = body.push(button("Choose another…").on_press(Message::OpenMedia));
        } else if let Some(asset) = &self.media {
            body = self.add_loaded_media(asset, body);
        } else {
            body = body.push(
                text(
                    "No media loaded. Open a video or audio file to see a still frame \
                     at the selected cue and its waveform.",
                )
                .size(12),
            );
            body = body.push(button("Open media…").on_press(Message::OpenMedia));
        }

        container(scrollable(body))
            .width(Length::Fixed(370.0))
            .height(Length::Fill)
            .padding(8)
            .style(container::rounded_box)
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let dirty = if self.document.is_dirty() {
            self.t("statusbar.unsaved")
        } else {
            self.t("statusbar.saved")
        };
        let mut line = row![text(&self.status).size(12), space::horizontal()];
        if !self.autosave_status.is_empty() {
            line = line.push(text(&self.autosave_status).size(12));
        }
        if !self.recoveries.is_empty() {
            let count = self.recoveries.len().to_string();
            line =
                line.push(text(self.tf("statusbar.recovery_files", &[("count", &count)])).size(12));
        }
        line = line.push(text(dirty).size(12));
        container(line.spacing(8).align_y(Alignment::Center))
            .padding([4, 10])
            .width(Length::Fill)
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
        let palette = theme.palette();
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), palette.background);
        let middle = bounds.height / 2.0;
        frame.fill_rectangle(
            Point::new(0.0, middle),
            Size::new(bounds.width, 1.0),
            iced::Color {
                a: 0.25,
                ..palette.text
            },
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
                    palette.primary,
                );
            }
        }

        for cue in &self.cues {
            let x = cue.clamp(0.0, 1.0) * bounds.width;
            frame.fill_rectangle(
                Point::new(x, 0.0),
                Size::new(1.0, bounds.height),
                iced::Color {
                    a: 0.22,
                    ..palette.text
                },
            );
        }

        let playhead = self.position.clamp(0.0, 1.0) * bounds.width;
        frame.fill_rectangle(
            Point::new(playhead - 1.0, 0.0),
            Size::new(2.0, bounds.height),
            palette.danger,
        );

        vec![frame.into_geometry()]
    }
}

/// Blend two colors, so a hover can be derived from the theme rather than
/// hard-coded for one of the two themes.
fn mix(from: iced::Color, to: iced::Color, amount: f32) -> iced::Color {
    iced::Color {
        r: from.r + (to.r - from.r) * amount,
        g: from.g + (to.g - from.g) * amount,
        b: from.b + (to.b - from.b) * amount,
        a: 1.0,
    }
}

/// Text that reads on `background`: the theme's own text when it contrasts,
/// white or black otherwise.
fn contrast_against(background: iced::Color) -> iced::Color {
    let luminance = 0.299 * background.r + 0.587 * background.g + 0.114 * background.b;
    if luminance > 0.5 {
        iced::Color::BLACK
    } else {
        iced::Color::WHITE
    }
}

/// "1 warning", "2 errors", "no issues": the toolbar and panel summary.
fn issue_summary(issues: &[ValidationIssue]) -> String {
    let errors = issues
        .iter()
        .filter(|issue| issue.severity() == ValidationSeverity::Error)
        .count();
    let warnings = issues.len() - errors;
    match (errors, warnings) {
        (0, 0) => "no issues".to_string(),
        (0, warnings) => plural(warnings, "warning"),
        (errors, 0) => plural(errors, "error"),
        (errors, warnings) => format!(
            "{}, {}",
            plural(errors, "error"),
            plural(warnings, "warning")
        ),
    }
}

fn format_number(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

fn plural(count: usize, singular: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {singular}s")
    }
}

/// What the toolbar says about the undo history.
fn history_label(document: &Document) -> String {
    match (document.can_undo(), document.can_redo()) {
        (true, true) => "undo and redo available".to_string(),
        (true, false) => "undo available".to_string(),
        (false, true) => "redo available".to_string(),
        (false, false) => String::new(),
    }
}

/// A row's style: the selection is the row's own background, the way a grid
/// marks its current cell.
fn row_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let palette = theme.palette();
    let background = if selected {
        palette.primary
    } else {
        match status {
            // A hover is the theme's primary washed toward the background, so
            // it reads on both themes without a second palette entry.
            button::Status::Hovered => mix(palette.primary, palette.background, 0.18),
            button::Status::Pressed => mix(palette.primary, palette.background, 0.32),
            _ => iced::Color::TRANSPARENT,
        }
    };
    button::Style {
        background: Some(iced::Background::Color(background)),
        text_color: if selected {
            contrast_against(palette.primary)
        } else {
            palette.text
        },
        border: iced::Border::default(),
        shadow: iced::Shadow::default(),
        snap: false,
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
            action(Modifiers::COMMAND | Modifiers::SHIFT, key("s")),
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
            action(Modifiers::COMMAND | Modifiers::SHIFT, key("z")),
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
            action(Modifiers::NONE, key("s")).is_none(),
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
        assert_eq!(issue_summary(&issues), "1 error");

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
            issue_summary(&validate_with(
                app.document.subtitle(),
                &app.validation_rules()
            )),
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

        assert_eq!(issue_summary(&[]), "no issues");
        assert_eq!(
            issue_summary(&[finding(ValidationSeverity::Warning)]),
            "1 warning"
        );
        assert_eq!(
            issue_summary(&[
                finding(ValidationSeverity::Error),
                finding(ValidationSeverity::Warning),
                finding(ValidationSeverity::Warning),
            ]),
            "1 error, 2 warnings"
        );
        assert_eq!(
            issue_summary(&[finding(ValidationSeverity::Error)]),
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
        app.ai_finished(4, Ok(report));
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
        app.ai_finished(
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
        app.ai_finished(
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
        app.ai_finished(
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

        app.ai_finished(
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

        app.ai_finished(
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
        app.ai_finished(3, Err("the endpoint refused the request".to_string()));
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
        let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
        let error = runtime.block_on(async {
            let handle = tokio::task::spawn_blocking(|| {});
            handle.abort();
            handle.await.unwrap_err()
        });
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
}
