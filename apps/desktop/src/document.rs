//! The document the desktop shell edits.
//!
//! One file, one `Subtitle`, one dirty flag, and an undo stack of snapshots.
//! The shell owns a `Document` and hands it to the format crates; nothing here
//! knows about widgets, so the editing rules are testable without a window.

use std::path::{Path, PathBuf};

use core::{Paragraph, Subtitle};
use subtitle_engine::split_paragraph;
use subtitle_formats::text::decode_lines;
use subtitle_formats::{FormatRegistry, SubtitleFormat};

/// Which format a document is stored in, and what the extension says.
///
/// The registry's detection is authoritative; this is the document's memory of
/// what it loaded, so a save writes the format the file came in as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentFormat {
    /// Loaded by the registry, named as the registry names it.
    Detected { name: String, extension: String },
    /// A new, unsaved document: SRT until the user chooses otherwise.
    New,
}

impl DocumentFormat {
    pub fn name(&self) -> &str {
        match self {
            DocumentFormat::Detected { name, .. } => name,
            DocumentFormat::New => "SubRip",
        }
    }

    pub fn extension(&self) -> &str {
        match self {
            DocumentFormat::Detected { extension, .. } => extension,
            DocumentFormat::New => "srt",
        }
    }
}

/// What went wrong touching a document.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DocumentError {
    #[error("the file could not be read: {0}")]
    Read(String),

    #[error("the file could not be written: {0}")]
    Write(String),

    #[error("no registered format recognises this file")]
    NotDetected,

    #[error("{format} could not load the file: {message}")]
    Load { format: String, message: String },

    #[error("{format} could not write the file: {message}")]
    Save { format: String, message: String },
}

/// One open document.
#[derive(Clone, Debug)]
pub struct Document {
    subtitle: Subtitle,
    path: Option<PathBuf>,
    format: DocumentFormat,
    dirty: bool,
    /// Snapshots for undo, oldest first. A snapshot is a whole `Subtitle`: a
    /// document is small (thousands of short lines) and a clone is cheaper
    /// than the bookkeeping a delta log would need.
    undo: Vec<Subtitle>,
    redo: Vec<Subtitle>,
}

impl Document {
    /// An empty document, SRT until the user picks a format on save.
    pub fn new() -> Self {
        Self {
            subtitle: Subtitle::empty(),
            path: None,
            format: DocumentFormat::New,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// The largest subtitle file the shell reads.
    ///
    /// A subtitle file is untrusted input, so the read is bounded: the
    /// workspace's input policy disallows unbounded `fs::read`, and a corrupt
    /// or oversized file must not exhaust memory. 64 MiB is far above any real
    /// subtitle (a two-hour film is a few hundred KiB) and below what a
    /// memory-exhausting file would need.
    const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

    /// Read a file the way the input policy requires: in bounded chunks, with a
    /// total cap.
    fn read_capped(path: &Path) -> Result<Vec<u8>, DocumentError> {
        use std::io::Read as _;

        let mut file =
            std::fs::File::open(path).map_err(|error| DocumentError::Read(error.to_string()))?;
        let mut bytes = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        let mut remaining = Self::MAX_FILE_BYTES;
        while remaining > 0 {
            let want = remaining.min(chunk.len() as u64) as usize;
            let read = file
                .read(&mut chunk[..want])
                .map_err(|error| DocumentError::Read(error.to_string()))?;
            if read == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&chunk[..read]);
            remaining -= read as u64;
        }
        // The file filled the cap: one more read to tell whether there is more.
        let mut probe = [0u8; 1];
        match file
            .read(&mut probe)
            .map_err(|error| DocumentError::Read(error.to_string()))?
        {
            0 => Ok(bytes),
            _ => Err(DocumentError::Read(format!(
                "the file is larger than {} bytes",
                Self::MAX_FILE_BYTES
            ))),
        }
    }

    /// Load a file, detecting its format through the registry.
    pub fn load(path: &Path) -> Result<Self, DocumentError> {
        let bytes = Self::read_capped(path)?;
        let (lines, _encoding) = decode_lines(&bytes);
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let format = subtitle_formats::FormatRegistry::detect_best(&lines, &file_name)
            .ok_or(DocumentError::NotDetected)?;

        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines, &file_name)
            .map_err(|message| DocumentError::Load {
                format: format.name().to_string(),
                message: message.to_string(),
            })?;

        Ok(Self {
            subtitle,
            path: Some(path.to_path_buf()),
            format: DocumentFormat::Detected {
                name: format.name().to_string(),
                extension: format.extension().to_string(),
            },
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn format(&self) -> &DocumentFormat {
        &self.format
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn paragraph_count(&self) -> usize {
        self.subtitle.len()
    }

    /// The paragraph at `index`, for the grid and the editor.
    pub fn paragraph(&self, index: usize) -> Option<&Paragraph> {
        self.subtitle.get_paragraph(index)
    }

    /// Replace a paragraph's text, as the text editor does.
    pub fn set_paragraph_text(&mut self, index: usize, text: impl Into<String>) {
        self.snapshot();
        if let Some(paragraph) = self.subtitle.paragraphs.get_mut(index) {
            paragraph.text = text.into();
            self.dirty = true;
        }
    }

    /// Insert a paragraph after `index`.
    pub fn insert_after(&mut self, index: usize) {
        self.snapshot();
        let start = self
            .subtitle
            .get_paragraph(index)
            .map(|paragraph| paragraph.end_time)
            .unwrap_or_else(|| core::TimeCode::new(0.0));
        let end = core::TimeCode::new(start.total_milliseconds() + 2000.0);
        self.subtitle
            .paragraphs
            .insert(index + 1, Paragraph::new(0, "", start, end));
        self.renumber();
        self.dirty = true;
    }

    /// Delete the paragraph at `index`.
    pub fn delete(&mut self, index: usize) {
        self.snapshot();
        if index < self.subtitle.paragraphs.len() {
            self.subtitle.paragraphs.remove(index);
            self.renumber();
            self.dirty = true;
        }
    }

    /// Split the paragraph at `index` at a character offset, as a split command.
    pub fn split(&mut self, index: usize, char_index: usize) {
        self.snapshot();
        if let Some((first, second)) = self
            .subtitle
            .get_paragraph(index)
            .and_then(|paragraph| split_paragraph(paragraph, char_index))
        {
            self.subtitle.paragraphs[index] = first;
            self.subtitle.paragraphs.insert(index + 1, second);
            self.renumber();
            self.dirty = true;
        }
    }

    /// Undo the last edit, returning the index the caller should select.
    pub fn undo(&mut self) -> Option<usize> {
        let previous = self.undo.pop()?;
        let current = std::mem::replace(&mut self.subtitle, previous);
        self.redo.push(current);
        self.dirty = true;
        Some(self.subtitle.len().saturating_sub(1))
    }

    /// Redo the last undone edit.
    pub fn redo(&mut self) -> Option<usize> {
        let next = self.redo.pop()?;
        let current = std::mem::replace(&mut self.subtitle, next);
        self.undo.push(current);
        self.dirty = true;
        Some(self.subtitle.len().saturating_sub(1))
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The registered format for this document, by the extension it loaded with.
    ///
    /// The registry is the authority; a document remembers what it loaded so a
    /// save writes the format the file came in as, not whatever detection
    /// guesses from an empty body.
    fn writer(&self) -> Result<Box<dyn SubtitleFormat>, DocumentError> {
        let extension = self.format.extension();
        FormatRegistry::all()
            .into_iter()
            .find(|format| format.extension() == extension)
            .ok_or(DocumentError::NotDetected)
    }

    /// Write the document back to its path, through the registered format.
    pub fn save(&mut self) -> Result<(), DocumentError> {
        let path = self.path.clone().ok_or(DocumentError::Write(
            "the document has no path yet".to_string(),
        ))?;
        let format = self.writer()?;
        let text = format
            .to_text(&self.subtitle, String::new())
            .map_err(|message| DocumentError::Save {
                format: format.name().to_string(),
                message: message.to_string(),
            })?;
        std::fs::write(&path, text).map_err(|error| DocumentError::Write(error.to_string()))?;
        self.dirty = false;
        Ok(())
    }

    /// Write the document to a new path, remembering it.
    pub fn save_as(&mut self, path: &Path) -> Result<(), DocumentError> {
        self.path = Some(path.to_path_buf());
        self.save()
    }

    /// Take a snapshot for undo, dropping the redo stack: a new edit makes the
    /// old future unreachable.
    fn snapshot(&mut self) {
        self.undo.push(self.subtitle.clone());
        self.redo.clear();
    }

    /// Renumber from one, the way the C# `Subtitle.Renumber` does.
    fn renumber(&mut self) {
        for (index, paragraph) in self.subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> &'static str {
        "1
00:00:01,000 --> 00:00:04,000
Hello, World!

2
00:00:05,000 --> 00:00:08,000
This is a test subtitle.

3
00:00:10,000 --> 00:00:13,000
Testing SeConv subtitle converter.
"
    }

    fn write_fixture() -> tempfile::TempPath {
        let file = tempfile::NamedTempFile::new().expect("a temp file");
        std::fs::write(file.path(), fixture()).expect("the fixture is written");
        file.into_temp_path()
    }

    #[test]
    fn loading_the_original_fixture_reads_every_paragraph() {
        let path = write_fixture();
        let document = Document::load(&path).expect("the fixture loads");

        assert_eq!(document.paragraph_count(), 3);
        assert_eq!(document.paragraph(0).expect("row 0").number, 1);
        assert_eq!(document.paragraph(0).expect("row 0").text, "Hello, World!");
        assert_eq!(document.format().name(), "SubRip");
        assert!(!document.is_dirty(), "a fresh load is not dirty");
    }

    #[test]
    fn a_round_trip_rewrites_what_was_read() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        document.save().expect("the save works");

        // What comes back must be the same subtitle: the reader's own view of
        // the written file, not a byte comparison against a hand-written
        // fixture. (The writer ends the body with two line breaks, the way the
        // original's own fixtures do; a one-break fixture is not byte-equal and
        // that is the fixture's shape, not a writer defect.)
        let reloaded = Document::load(&path).expect("the written file loads");
        assert_eq!(reloaded.paragraph_count(), document.paragraph_count());
        for index in 0..document.paragraph_count() {
            let before = document.paragraph(index).expect("a row");
            let after = reloaded.paragraph(index).expect("a row");
            assert_eq!(before.number, after.number, "row {index} keeps its number");
            assert_eq!(before.text, after.text, "row {index} keeps its text");
            assert_eq!(
                before.start_time.total_milliseconds(),
                after.start_time.total_milliseconds(),
                "row {index} keeps its start"
            );
            assert_eq!(
                before.end_time.total_milliseconds(),
                after.end_time.total_milliseconds(),
                "row {index} keeps its end"
            );
        }

        // And the write is idempotent: saving again changes nothing.
        let first_write = Document::read_capped(&path).expect("the file is readable");
        document.save().expect("the second save works");
        let second_write = Document::read_capped(&path).expect("the file is readable");
        assert_eq!(
            first_write, second_write,
            "a second save writes the same bytes"
        );
        assert!(!document.is_dirty());
    }

    #[test]
    fn an_edit_marks_the_document_dirty_and_changes_the_paragraph() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        document.set_paragraph_text(1, "مرحبا بالعالم");

        assert!(document.is_dirty());
        assert_eq!(document.paragraph(1).expect("row 1").text, "مرحبا بالعالم");
    }

    #[test]
    fn undo_restores_the_previous_text_and_redo_reapplies_it() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");
        let original = document.paragraph(1).expect("row 1").text.clone();

        document.set_paragraph_text(1, "changed");
        assert!(document.can_undo());
        document.undo().expect("an edit is undone");
        assert_eq!(document.paragraph(1).expect("row 1").text, original);

        assert!(document.can_redo());
        document.redo().expect("the undone edit is redone");
        assert_eq!(document.paragraph(1).expect("row 1").text, "changed");
    }

    #[test]
    fn an_insert_renumbers_and_a_delete_closes_the_gap() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        document.insert_after(1);
        assert_eq!(document.paragraph_count(), 4);
        assert_eq!(document.paragraph(2).expect("row 2").number, 3);

        document.delete(0);
        assert_eq!(document.paragraph_count(), 3);
        assert_eq!(document.paragraph(0).expect("row 0").number, 1);
    }

    #[test]
    fn a_new_document_is_empty_and_srt_until_the_user_chooses() {
        let document = Document::new();
        assert_eq!(document.paragraph_count(), 0);
        assert_eq!(document.format().name(), "SubRip");
        assert_eq!(document.format().extension(), "srt");
        assert!(document.path().is_none());
    }
}
