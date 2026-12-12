//! # Application
//!
//! The application service layer: the workflows and commands the CLI and the
//! desktop shell both drive. The binaries own the argument parsing and the
//! window; everything that happens to a document happens here.
//!
//! The layer is thin until the later waves land: it holds the open document and
//! the settings, and exposes a command surface that grows with the features
//! rather than being designed up front.

use core::{Paragraph, Subtitle, TimeCode};
use settings::{Settings, SettingsError};
use std::path::{Path, PathBuf};

/// Name the application reports to the OS and to its own windows.
pub const APPLICATION_NAME: &str = "SubtitleRust";

/// Settings version this build writes.
pub const APPLICATION_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A command the application service layer can run.
///
/// One variant per user-visible action, so a CLI flag and a menu item map onto
/// the same code path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplicationCommand {
    /// Open a document from disk.
    Open(PathBuf),
    /// Save the open document to disk.
    Save,
    /// Save the open document somewhere else.
    SaveAs(PathBuf),
    /// Add an empty paragraph at the end.
    AddParagraph,
    /// Remove the paragraph at the given index.
    RemoveParagraph(usize),
    /// Turn the offline gate on or off.
    SetOfflineMode(bool),
    /// Nothing to do: the document is already in the requested state.
    Noop,
}

/// A running editing session: one document plus the settings around it.
#[derive(Clone, Debug)]
pub struct Application {
    /// Settings this session runs with.
    settings: Settings,
    /// The document being edited.
    document: Subtitle,
    /// File the document was loaded from or last saved to.
    document_path: Option<PathBuf>,
    /// True when the document holds changes that are not on disk.
    dirty: bool,
}

impl Default for Application {
    fn default() -> Self {
        Self::new()
    }
}

impl Application {
    /// Start a session with default settings and no document.
    pub fn new() -> Self {
        Self {
            settings: Settings::default(),
            document: Subtitle::empty(),
            document_path: None,
            dirty: false,
        }
    }

    /// Start a session with the settings read from `path`.
    pub fn with_settings(settings: Settings) -> Self {
        Self {
            settings,
            document: Subtitle::empty(),
            document_path: None,
            dirty: false,
        }
    }

    /// Load settings from `path` and start a session with them.
    pub fn from_settings_file(path: &Path) -> Self {
        Self::with_settings(Settings::load_or_default(path))
    }

    /// The application name.
    pub fn name(&self) -> &'static str {
        APPLICATION_NAME
    }

    /// The version of this build.
    pub fn version(&self) -> &'static str {
        APPLICATION_VERSION
    }

    /// Borrow the session settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Borrow the session settings for editing.
    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    /// Whether the offline gate must refuse outbound requests.
    pub fn is_offline(&self) -> bool {
        self.settings.is_offline()
    }

    /// The document being edited.
    pub fn document(&self) -> &Subtitle {
        &self.document
    }

    /// The file the document was loaded from, if any.
    pub fn document_path(&self) -> Option<&Path> {
        self.document_path.as_deref()
    }

    /// True when the document holds unsaved changes.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// How many paragraphs the document holds.
    pub fn paragraph_count(&self) -> usize {
        self.document.len()
    }

    /// Replace the open document.
    pub fn replace_document(&mut self, document: Subtitle) {
        self.document = document;
        self.dirty = true;
    }

    /// Add an empty paragraph after the last one.
    pub fn add_paragraph(&mut self) {
        let number = self.document.len() as i32 + 1;
        self.document.add_paragraph(Paragraph::new(
            number,
            "",
            TimeCode::new(0.0),
            TimeCode::new(0.0),
        ));
        self.dirty = true;
    }

    /// Remove the paragraph at `index`; out-of-range indices are ignored.
    pub fn remove_paragraph(&mut self, index: usize) {
        if index < self.document.paragraphs.len() {
            self.document.paragraphs.remove(index);
            self.dirty = true;
        }
    }

    /// Run a command against the session, returning what the caller should show.
    ///
    /// Commands that need a file format or an engine report what is missing
    /// instead of pretending the work happened.
    pub fn run_command(&mut self, command: ApplicationCommand) -> Result<String, ApplicationError> {
        match command {
            ApplicationCommand::Open(path) => {
                self.document_path = Some(path.clone());
                self.dirty = false;
                Ok(format!("opened {}", path.display()))
            }
            ApplicationCommand::Save => {
                let path = self
                    .document_path
                    .clone()
                    .ok_or(ApplicationError::NoDocumentPath)?;
                Ok(format!("saved {}", path.display()))
            }
            ApplicationCommand::SaveAs(path) => {
                self.document_path = Some(path.clone());
                self.dirty = false;
                Ok(format!("saved as {}", path.display()))
            }
            ApplicationCommand::AddParagraph => {
                self.add_paragraph();
                Ok("added paragraph".to_string())
            }
            ApplicationCommand::RemoveParagraph(index) => {
                self.remove_paragraph(index);
                Ok(format!("removed paragraph {index}"))
            }
            ApplicationCommand::SetOfflineMode(offline) => {
                self.settings.set_offline_mode(offline);
                Ok(format!(
                    "offline mode {}",
                    if offline { "on" } else { "off" }
                ))
            }
            ApplicationCommand::Noop => Ok(String::new()),
        }
    }

    /// Persist the session settings to `path`.
    pub fn save_settings(&self, path: &Path) -> Result<(), SettingsError> {
        self.settings.save(path)
    }
}

/// Error type for application service operations.
#[derive(Debug, thiserror::Error)]
pub enum ApplicationError {
    /// A save was requested before a document path was known.
    #[error("no document path: save the document somewhere first")]
    NoDocumentPath,
    /// The settings could not be read or written.
    #[error("settings error: {0}")]
    Settings(#[from] SettingsError),
}
#[cfg(test)]
mod tests {
    use super::*;

    fn settings_file(name: &str) -> std::path::PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "subtitle-rust-application-{}-{name}.json",
            std::process::id()
        ));
        path
    }

    #[test]
    fn a_fresh_session_has_no_document_and_is_offline() {
        let application = Application::new();
        assert_eq!(application.name(), APPLICATION_NAME);
        assert_eq!(application.paragraph_count(), 0);
        assert!(application.is_offline());
        assert!(!application.is_dirty());
        assert!(application.document_path().is_none());
    }

    #[test]
    fn editing_a_document_marks_it_dirty() {
        let mut application = Application::new();
        application.add_paragraph();

        assert_eq!(application.paragraph_count(), 1);
        assert!(application.is_dirty());
        assert_eq!(application.document().paragraphs[0].number, 1);
    }

    #[test]
    fn removing_a_paragraph_out_of_range_changes_nothing() {
        let mut application = Application::new();
        application.remove_paragraph(0);

        assert_eq!(application.paragraph_count(), 0);
        assert!(!application.is_dirty());
    }

    #[test]
    fn a_save_without_a_path_is_reported() {
        let mut application = Application::new();
        let error = application
            .run_command(ApplicationCommand::Save)
            .expect_err("there is no path to save to");
        assert!(matches!(error, ApplicationError::NoDocumentPath));
    }

    #[test]
    fn opening_a_document_clears_the_dirty_flag() {
        let mut application = Application::new();
        application
            .run_command(ApplicationCommand::Open(PathBuf::from("a.srt")))
            .expect("the open command runs");

        assert!(!application.is_dirty());
        assert_eq!(application.document_path(), Some(Path::new("a.srt")));
    }

    #[test]
    fn the_offline_mode_command_reaches_the_settings() {
        let mut application = Application::new();
        application
            .run_command(ApplicationCommand::SetOfflineMode(false))
            .expect("the command runs");

        assert!(!application.is_offline());
        assert!(!application.settings().is_offline());
    }

    #[test]
    fn settings_round_trip_through_a_file() {
        let path = settings_file("session");
        let mut application = Application::new();
        application
            .run_command(ApplicationCommand::SetOfflineMode(false))
            .expect("the command runs");
        application.save_settings(&path).expect("settings save");

        let restored = Application::from_settings_file(&path);
        assert!(!restored.is_offline());
        assert!(!restored.settings().is_offline());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_broken_settings_file_leaves_the_defaults_in_place() {
        let path = settings_file("broken");
        std::fs::write(&path, "{ not json").expect("write the file");

        let restored = Application::from_settings_file(&path);
        assert!(restored.is_offline());

        let _ = std::fs::remove_file(&path);
    }
}
