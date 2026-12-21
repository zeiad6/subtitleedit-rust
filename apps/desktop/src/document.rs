//! The document the desktop shell edits.
//!
//! One file, one `Subtitle`, one dirty flag, and an undo stack of snapshots.
//! The shell owns a `Document` and hands it to the format crates; nothing here
//! knows about widgets, so the editing rules are testable without a window.

use std::path::{Path, PathBuf};

use audio_engine::DriftAnalysis;
use core::{Paragraph, Subtitle};
use subtitle_engine::{merge_paragraphs, repair, split_paragraph};
use subtitle_formats::text::decode_lines;
use subtitle_formats::{
    BinaryFormatRegistry, BinarySubtitleFormat, FormatRegistry, SubtitleFormat,
};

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

    /// Whether this is an ASSA/SSA document, where a brace block is a comment
    /// the renderer never draws.
    pub fn is_asssa(&self) -> bool {
        matches!(
            self.extension().to_ascii_lowercase().as_str(),
            "ass" | "ssa"
        ) || self
            .name()
            .to_ascii_lowercase()
            .contains("substation alpha")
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
    /// True when the file is a binary format, so saves must go through
    /// `to_bytes` rather than the text writer.
    binary: bool,
    dirty: bool,
    /// Snapshots for undo, oldest first. A snapshot is a whole `Subtitle`: a
    /// document is small (thousands of short lines) and a clone is cheaper
    /// than the bookkeeping a delta log would need.
    undo: Vec<Subtitle>,
    redo: Vec<Subtitle>,
}

/// A resolved writer: text formats serialize with `to_text`, binary formats
/// with `to_bytes`.
enum DocumentWriter {
    Text(Box<dyn SubtitleFormat>),
    Binary(Box<dyn BinarySubtitleFormat>),
}

impl DocumentWriter {
    fn name(&self) -> &str {
        match self {
            DocumentWriter::Text(format) => format.name(),
            DocumentWriter::Binary(format) => format.name(),
        }
    }

    fn extension(&self) -> &str {
        match self {
            DocumentWriter::Text(format) => format.extension(),
            DocumentWriter::Binary(format) => format.extension(),
        }
    }

    fn is_binary(&self) -> bool {
        matches!(self, DocumentWriter::Binary(_))
    }
}

impl Document {
    /// An empty document, SRT until the user picks a format on save.
    pub fn new() -> Self {
        Self {
            subtitle: Subtitle::empty(),
            path: None,
            format: DocumentFormat::New,
            binary: false,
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

    /// How many undo snapshots are kept. Each snapshot is the whole document,
    /// so the stack needs a ceiling: typing one character is one edit, and an
    /// unbounded stack would hold a full copy per keystroke.
    const MAX_UNDO: usize = 256;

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

    /// Load a file, detecting its format through the registries.
    pub fn load(path: &Path) -> Result<Self, DocumentError> {
        let bytes = Self::read_capped(path)?;
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();

        // Binary formats must be recognized before the bytes are decoded as
        // text: a valid STL header is not UTF-8 and decoding it would destroy
        // the fixed fields the reader needs.
        if let Some(format) = BinaryFormatRegistry::detect_best(&bytes, &file_name) {
            let mut subtitle = Subtitle::empty();
            format
                .load_subtitle_bytes(&mut subtitle, &bytes, &file_name)
                .map_err(|message| DocumentError::Load {
                    format: format.name().to_string(),
                    message: message.to_string(),
                })?;
            return Ok(Self {
                subtitle,
                path: Some(path.to_path_buf()),
                format: DocumentFormat::Detected {
                    name: format.name().to_string(),
                    extension: format.extension().to_string(),
                },
                binary: true,
                dirty: false,
                undo: Vec::new(),
                redo: Vec::new(),
            });
        }

        let (lines, _encoding) = decode_lines(&bytes);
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
            binary: false,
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

    /// Whether the open document is an ASSA/SSA file, where a brace block is a
    /// comment the renderer never draws.
    pub fn is_asssa(&self) -> bool {
        self.format.is_asssa()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Whether the document's format stores bytes rather than text.
    pub fn is_binary(&self) -> bool {
        self.binary
    }

    pub fn paragraph_count(&self) -> usize {
        self.subtitle.len()
    }

    /// The document's paragraphs, for a read-only check such as validation.
    pub fn subtitle(&self) -> &Subtitle {
        &self.subtitle
    }

    /// The paragraph at `index`, for the grid and the editor.
    pub fn paragraph(&self, index: usize) -> Option<&Paragraph> {
        self.subtitle.get_paragraph(index)
    }

    /// Replace a paragraph's text, as the text editor does.
    pub fn set_paragraph_text(&mut self, index: usize, text: impl Into<String>) {
        let Some(paragraph) = self.subtitle.paragraphs.get(index) else {
            return;
        };
        let text = text.into();
        if paragraph.text == text {
            return;
        }
        self.snapshot();
        if let Some(paragraph) = self.subtitle.paragraphs.get_mut(index) {
            paragraph.text = text;
        }
        self.dirty = true;
    }

    /// Replace several cue texts in one undo step.
    ///
    /// Out-of-range indices are ignored and a text equal to the current one is
    /// not a change. A call that would change nothing takes no snapshot.
    /// Returns the number of cues actually changed.
    pub fn replace_texts(&mut self, replacements: &[(usize, String)]) -> usize {
        let changed: Vec<(usize, &str)> = replacements
            .iter()
            .filter_map(|(index, text)| {
                self.subtitle
                    .paragraphs
                    .get(*index)
                    .filter(|paragraph| paragraph.text != *text)
                    .map(|_| (*index, text.as_str()))
            })
            .collect();
        if changed.is_empty() {
            return 0;
        }
        self.snapshot();
        for (index, text) in &changed {
            if let Some(paragraph) = self.subtitle.paragraphs.get_mut(*index) {
                paragraph.text = (*text).to_string();
            }
        }
        self.dirty = true;
        changed.len()
    }

    /// Replace the whole document with a generated subtitle, as one undo step.
    ///
    /// The incoming paragraphs are renumbered from one; their text and times
    /// are kept as the producer wrote them. A replacement that would leave the
    /// document unchanged takes no snapshot and returns zero. Returns the
    /// number of paragraphs the document now holds.
    pub fn replace_subtitle(&mut self, subtitle: Subtitle) -> usize {
        let unchanged = subtitle.paragraphs.len() == self.subtitle.paragraphs.len()
            && subtitle
                .paragraphs
                .iter()
                .zip(&self.subtitle.paragraphs)
                .all(|(next, current)| {
                    next.text == current.text
                        && next.start_time.total_milliseconds()
                            == current.start_time.total_milliseconds()
                        && next.end_time.total_milliseconds()
                            == current.end_time.total_milliseconds()
                });
        if unchanged {
            return 0;
        }
        self.snapshot();
        self.subtitle = subtitle;
        self.renumber();
        self.dirty = true;
        self.subtitle.paragraphs.len()
    }

    /// Insert a paragraph after `index`.
    ///
    /// An empty document accepts its first paragraph at index 0; an index past
    /// the end appends rather than panicking on the vector insert.
    pub fn insert_after(&mut self, index: usize) {
        self.snapshot();
        let count = self.subtitle.paragraphs.len();
        let position = if count == 0 {
            0
        } else {
            index.saturating_add(1).min(count)
        };
        let start = position
            .checked_sub(1)
            .and_then(|previous| self.subtitle.get_paragraph(previous))
            .map(|paragraph| paragraph.end_time)
            .unwrap_or_else(|| core::TimeCode::new(0.0));
        let end = core::TimeCode::new(start.total_milliseconds() + 2000.0);
        self.subtitle
            .paragraphs
            .insert(position, Paragraph::new(0, "", start, end));
        self.renumber();
        self.dirty = true;
    }

    /// Insert a batch of timed cues after `index` (or at the end when no row
    /// is selected), as one undo step.
    ///
    /// Returns the index of the first inserted cue, or `None` when the batch is
    /// empty. Times are sanitised here as well as in the caller: a non-finite
    /// start becomes zero, an end before the start is raised to the start, and
    /// the end is capped at the largest supported time. That keeps an OCR
    /// result or any other generated batch from writing an invalid document.
    pub fn insert_cues(
        &mut self,
        after: Option<usize>,
        cues: &[(String, f64, f64)],
    ) -> Option<usize> {
        if cues.is_empty() {
            return None;
        }
        let count = self.subtitle.paragraphs.len();
        let position = match after {
            Some(index) if count > 0 => index.saturating_add(1).min(count),
            _ => count,
        };
        self.snapshot();
        let mut first = None;
        for (offset, (text, start, end)) in cues.iter().enumerate() {
            let start = if start.is_finite() {
                start.clamp(0.0, core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
            } else {
                0.0
            };
            let end = if end.is_finite() {
                end.clamp(start, core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS)
            } else {
                start
            };
            let paragraph = Paragraph::new(
                0,
                text.clone(),
                core::TimeCode::new(start),
                core::TimeCode::new(end),
            );
            self.subtitle
                .paragraphs
                .insert(position + offset, paragraph);
            if first.is_none() {
                first = Some(position);
            }
        }
        self.renumber();
        self.dirty = true;
        first
    }

    /// The length given to the last swept cue, and to a cue whose next
    /// proposal is missing.
    ///
    /// Two seconds is the usual reading length of one subtitle line, so an
    /// accepted sweep produces rows a user can edit straight away.
    const SWEPT_CUE_DEFAULT_MS: f64 = 2_000.0;

    /// Insert one empty cue at each swept time as one undo step.
    ///
    /// The cues are boundaries a user fills in: each starts at its proposal
    /// and ends at the next one, or [`Self::SWEPT_CUE_DEFAULT_MS`] after the
    /// last. Times that are not finite or negative are skipped, the rest are
    /// sorted and deduplicated first, and [`Self::insert_cues`] sanitises the
    /// ranges it writes. Returns the index of the first inserted cue, or
    /// `None` when nothing is proposed.
    ///
    /// This is the same one-snapshot path as the OCR batch: accepting a sweep
    /// is one undo step no matter how many cues it creates.
    pub fn insert_swept_cues(&mut self, after: Option<usize>, times_ms: &[f64]) -> Option<usize> {
        let mut times: Vec<f64> = times_ms
            .iter()
            .copied()
            .filter(|time| time.is_finite() && *time >= 0.0)
            .collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|left, right| *left == *right);
        let entries: Vec<(String, f64, f64)> = times
            .iter()
            .enumerate()
            .map(|(index, start)| {
                let end = times
                    .get(index + 1)
                    .copied()
                    .unwrap_or(start + Self::SWEPT_CUE_DEFAULT_MS);
                (String::new(), *start, end)
            })
            .collect();
        self.insert_cues(after, &entries)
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

    /// Find the next paragraph whose text contains `needle`, starting at
    /// `from` and wrapping at the end. The match is exact-case text.
    pub fn find_next(&self, needle: &str, from: usize) -> Option<usize> {
        if needle.is_empty() {
            return None;
        }
        let count = self.subtitle.paragraphs.len();
        if count == 0 {
            return None;
        }
        (0..count)
            .map(|step| (from + step) % count)
            .find(|index| self.subtitle.paragraphs[*index].text.contains(needle))
    }

    /// Replace every occurrence of `needle` in every paragraph, returning how
    /// many were replaced. The match is exact-case text.
    pub fn replace_all(&mut self, needle: &str, replacement: &str) -> usize {
        if needle.is_empty() {
            return 0;
        }
        let matches: usize = self
            .subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.matches(needle).count())
            .sum();
        if matches == 0 {
            return 0;
        }
        self.snapshot();
        for paragraph in &mut self.subtitle.paragraphs {
            paragraph.text = paragraph.text.replace(needle, replacement);
        }
        self.dirty = true;
        matches
    }

    /// Replace occurrences in one paragraph, returning whether it changed.
    pub fn replace_in(&mut self, index: usize, needle: &str, replacement: &str) -> bool {
        if needle.is_empty() {
            return false;
        }
        let Some(paragraph) = self.subtitle.paragraphs.get(index) else {
            return false;
        };
        if !paragraph.text.contains(needle) {
            return false;
        }
        self.snapshot();
        if let Some(paragraph) = self.subtitle.paragraphs.get_mut(index) {
            paragraph.text = paragraph.text.replace(needle, replacement);
        }
        self.dirty = true;
        true
    }

    /// Move a paragraph's start and end by the same amount, preserving its
    /// duration. A shift that would leave the supported range is refused.
    pub fn shift_timing(&mut self, index: usize, milliseconds: f64) -> bool {
        let Some(paragraph) = self.subtitle.paragraphs.get(index) else {
            return false;
        };
        if !milliseconds.is_finite() {
            return false;
        }
        let start = paragraph.start_time.total_milliseconds() + milliseconds;
        let end = paragraph.end_time.total_milliseconds() + milliseconds;
        if start < 0.0 || end < start || end > core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return false;
        }
        self.snapshot();
        if let Some(paragraph) = self.subtitle.paragraphs.get_mut(index) {
            paragraph.start_time = core::TimeCode::new(start);
            paragraph.end_time = core::TimeCode::new(end);
        }
        self.dirty = true;
        true
    }

    /// Move every paragraph by the same amount, preserving each duration.
    /// The shift is all-or-nothing: if any cue would cross zero or the
    /// supported ceiling, nothing changes and the caller is told why.
    pub fn shift_all_timing(&mut self, milliseconds: f64) -> bool {
        if !milliseconds.is_finite() || self.subtitle.paragraphs.is_empty() {
            return false;
        }
        let earliest = self
            .subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.start_time.total_milliseconds())
            .fold(f64::INFINITY, f64::min);
        let latest = self
            .subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.end_time.total_milliseconds())
            .fold(f64::NEG_INFINITY, f64::max);
        // Strict inequalities allow an exact zero start and the exact supported
        // ceiling; TimeCode::new accepts both.
        if earliest + milliseconds < 0.0
            || latest + milliseconds > core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
        {
            return false;
        }
        self.snapshot();
        for paragraph in &mut self.subtitle.paragraphs {
            paragraph.start_time =
                core::TimeCode::new(paragraph.start_time.total_milliseconds() + milliseconds);
            paragraph.end_time =
                core::TimeCode::new(paragraph.end_time.total_milliseconds() + milliseconds);
        }
        self.dirty = true;
        true
    }

    /// Apply a measured linear drift correction to every cue in one undo step.
    ///
    /// Each cue's start and end take the shift [`DriftAnalysis::offsets_for_span`]
    /// interpolates at its own time. The correction is all-or-nothing: if any
    /// cue would leave the supported range or end before it starts, nothing
    /// changes and the reason is returned.
    pub fn shift_drift(&mut self, analysis: &DriftAnalysis) -> Result<(), String> {
        if self.subtitle.paragraphs.is_empty() {
            return Err("there are no rows to shift".to_string());
        }
        let mut shifted = Vec::with_capacity(self.subtitle.paragraphs.len());
        for paragraph in &self.subtitle.paragraphs {
            let start_ms = paragraph.start_time.total_milliseconds();
            let end_ms = paragraph.end_time.total_milliseconds();
            if !start_ms.is_finite() || !end_ms.is_finite() {
                return Err("the correction is not finite".to_string());
            }
            // Offsets are whole milliseconds; look them up at the nearest
            // millisecond so fractional Timespans from frame rates still work.
            let (start_offset, end_offset) =
                analysis.offsets_for_span(start_ms.round() as i64, end_ms.round() as i64);
            let new_start = start_ms + start_offset as f64;
            let new_end = end_ms + end_offset as f64;
            if !new_start.is_finite() || !new_end.is_finite() {
                return Err("the correction is not finite".to_string());
            }
            if new_start < 0.0 || new_end > core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
                return Err(
                    "the correction would move a cue outside the supported time range".to_string(),
                );
            }
            if new_end < new_start {
                return Err("the correction would end a cue before it starts".to_string());
            }
            shifted.push((new_start, new_end));
        }
        self.snapshot();
        for (paragraph, (new_start, new_end)) in self.subtitle.paragraphs.iter_mut().zip(shifted) {
            paragraph.start_time = core::TimeCode::new(new_start);
            paragraph.end_time = core::TimeCode::new(new_end);
        }
        self.dirty = true;
        Ok(())
    }

    /// Sort the paragraphs and renumber them, as one undo step.
    ///
    /// The order is the C# `SubtitleSortCriteria` order; renumbering after the
    /// sort mirrors the C# UI's `SortSubtitlesBy`
    /// (`src/ui/Features/Main/MainViewModel.cs:16960-16968`). A sort that
    /// leaves the order unchanged takes no snapshot and returns `false`.
    pub fn sort(&mut self, criteria: subtitle_engine::sort::SubtitleSortCriteria) -> bool {
        let mut sorted = self.subtitle.clone();
        subtitle_engine::sort::sort_subtitle(&mut sorted, criteria);
        if sorted.paragraphs == self.subtitle.paragraphs {
            return false;
        }
        self.snapshot();
        self.subtitle = sorted;
        self.renumber();
        self.dirty = true;
        true
    }

    /// Merge a paragraph with the one after it, joining their text with a line
    /// break and spanning both time ranges. The last paragraph has no successor.
    pub fn merge_with_next(&mut self, index: usize) -> bool {
        let Some(first) = self.subtitle.paragraphs.get(index) else {
            return false;
        };
        let Some(second) = self.subtitle.paragraphs.get(index + 1).cloned() else {
            return false;
        };
        let merged = merge_paragraphs(first, &second);
        self.snapshot();
        self.subtitle.paragraphs[index] = merged;
        self.subtitle.paragraphs.remove(index + 1);
        self.renumber();
        self.dirty = true;
        true
    }

    /// Set a paragraph's start and end exactly. A negative start or an end
    /// before the start is refused with the reason.
    pub fn set_timing_ms(&mut self, index: usize, start: f64, end: f64) -> Result<(), String> {
        if !start.is_finite() || !end.is_finite() {
            return Err("the time must be a finite number".to_string());
        }
        if start < 0.0 {
            return Err("the start cannot be before zero".to_string());
        }
        if end < start {
            return Err("the end cannot be before the start".to_string());
        }
        if end > core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS {
            return Err("the end is beyond the largest supported time".to_string());
        }
        if index >= self.subtitle.paragraphs.len() {
            return Err("no row is selected".to_string());
        }
        self.snapshot();
        if let Some(paragraph) = self.subtitle.paragraphs.get_mut(index) {
            paragraph.start_time = core::TimeCode::new(start);
            paragraph.end_time = core::TimeCode::new(end);
        }
        self.dirty = true;
        Ok(())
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

    /// How many undo snapshots the bounded history holds.
    #[cfg(test)]
    pub fn history_len(&self) -> usize {
        self.undo.len()
    }

    /// Repair the document's timing and text findings in one undo step.
    ///
    /// The rules decide what a finding is, so the same thresholds the checks
    /// panel reports are the ones the repairs answer. Cue numbers are rewritten
    /// after a repair, because removing an empty cue moves every cue after it.
    /// A repair that changes nothing takes no snapshot.
    pub fn repair_issues(
        &mut self,
        rules: &subtitle_engine::validation::ValidationRules,
    ) -> repair::RepairReport {
        // The repairs run on a copy, so the undo stack holds the document as it
        // was before them rather than the repaired result.
        let mut working = self.subtitle.clone();
        let report = repair::repair(&mut working, rules);
        if report.is_empty() {
            return report;
        }
        self.snapshot();
        self.subtitle = working;
        self.renumber();
        self.dirty = true;
        report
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

    /// The registered format for this document, by the name and extension it
    /// loaded with.
    ///
    /// The registry is the authority; a document remembers what it loaded so a
    /// save writes the format the file came in as, not whatever detection
    /// guesses from an empty body.
    fn writer(&self) -> Result<DocumentWriter, DocumentError> {
        let extension = self.format.extension();
        if self.binary {
            return Self::binary_writer_named(extension, self.format.name())
                .or_else(|| Self::binary_writer(extension))
                .map(DocumentWriter::Binary)
                .ok_or(DocumentError::NotDetected);
        }
        match &self.format {
            // The name is the identity. Several formats share `.sub` or
            // `.txt`, so looking up only by extension would rewrite an
            // MPlayer2 file as MicroDVD after a save.
            DocumentFormat::Detected { name, .. } => FormatRegistry::all()
                .into_iter()
                .find(|format| {
                    format.name() == name && format.extension().eq_ignore_ascii_case(extension)
                })
                .map(DocumentWriter::Text)
                .or_else(|| Self::writer_for_extension(extension).ok())
                .ok_or(DocumentError::NotDetected),
            DocumentFormat::New => Self::writer_for_extension(extension),
        }
    }

    /// The registered binary writer for an extension, case-insensitively.
    fn binary_writer(extension: &str) -> Option<Box<dyn BinarySubtitleFormat>> {
        BinaryFormatRegistry::all()
            .into_iter()
            .find(|format| format.extension().eq_ignore_ascii_case(extension))
    }

    /// The registered binary writer for a format name and extension.
    ///
    /// Avid STL and EBU STL share `.stl`, so a loaded document keeps the
    /// binary format it came in as instead of being rewritten as whichever
    /// reader the registry lists first.
    fn binary_writer_named(extension: &str, name: &str) -> Option<Box<dyn BinarySubtitleFormat>> {
        BinaryFormatRegistry::all().into_iter().find(|format| {
            format.name() == name && format.extension().eq_ignore_ascii_case(extension)
        })
    }

    /// The registered writer for a file extension, case-insensitively.
    ///
    /// Binary formats are tried first because they are detected by bytes, not
    /// lines. `.ssa` is the same Substation Alpha family as `.ass`, and `.dfxp`
    /// is the older name for the TTML document the same handler writes; the
    /// registry carries one handler per family, so both aliases resolve there.
    fn writer_for_extension(extension: &str) -> Result<DocumentWriter, DocumentError> {
        // `.stl` resolves to the binary STL family (Avid STL is first in the
        // binary registry). Other extensions shared with a text format — most
        // visibly `.sub`, which IaiSub also claims — keep their first text
        // writer, because C# lists the binary formats separately from the
        // text formats the Save As extension lookup draws from.
        const BINARY_FIRST: &[&str] = &["stl"];
        let binary_first = BINARY_FIRST
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(extension));
        if binary_first && let Some(format) = Self::binary_writer(extension) {
            return Ok(DocumentWriter::Binary(format));
        }
        let extension = if extension.eq_ignore_ascii_case("ssa") {
            "ass"
        } else if extension.eq_ignore_ascii_case("dfxp") {
            "ttml"
        } else {
            extension
        };
        if let Some(format) = FormatRegistry::all()
            .into_iter()
            .find(|format| format.extension().eq_ignore_ascii_case(extension))
        {
            return Ok(DocumentWriter::Text(format));
        }
        Self::binary_writer(extension)
            .map(DocumentWriter::Binary)
            .ok_or(DocumentError::NotDetected)
    }

    /// Serialize the subtitle with `writer`, without writing anything.
    fn serialize_with(
        subtitle: &Subtitle,
        writer: &DocumentWriter,
    ) -> Result<Vec<u8>, DocumentError> {
        match writer {
            DocumentWriter::Text(format) => format
                .to_text(subtitle, String::new())
                .map(String::into_bytes),
            DocumentWriter::Binary(format) => format.to_bytes(subtitle),
        }
        .map_err(|message| DocumentError::Save {
            format: writer.name().to_string(),
            message: message.to_string(),
        })
    }

    /// The writer a save to `path` would use.
    ///
    /// A document keeps its own format when the target shares its extension;
    /// otherwise the extension decides. [`Self::save_as`] and the batch
    /// converter both go through this, so a conversion writes what a Save-As
    /// would.
    fn writer_for_target(&self, path: &Path) -> Result<DocumentWriter, DocumentError> {
        let target_extension = path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .filter(|extension| !extension.is_empty())
            .ok_or_else(|| {
                DocumentError::Write("the file name has no extension to save as".to_string())
            })?;
        match &self.format {
            DocumentFormat::Detected { extension, .. }
                if extension.eq_ignore_ascii_case(target_extension) =>
            {
                self.writer()
            }
            _ => Self::writer_for_extension(target_extension),
        }
    }

    /// Serialize the document for `path`, choosing the writer the way
    /// [`Self::save_as`] does, without writing anything.
    pub(crate) fn serialize_for(&self, path: &Path) -> Result<Vec<u8>, DocumentError> {
        let writer = self.writer_for_target(path)?;
        Self::serialize_with(&self.subtitle, &writer)
    }

    /// Serialize with `writer` and replace `path` with the result.
    fn write_with(&mut self, path: &Path, writer: &DocumentWriter) -> Result<(), DocumentError> {
        let bytes = Self::serialize_with(&self.subtitle, writer)?;
        std::fs::write(path, bytes).map_err(|error| DocumentError::Write(error.to_string()))?;
        self.dirty = false;
        Ok(())
    }

    /// Write the document back to its path, through the registered format.
    pub fn save(&mut self) -> Result<(), DocumentError> {
        let path = self.path.clone().ok_or(DocumentError::Write(
            "the document has no path yet".to_string(),
        ))?;
        let writer = self.writer()?;
        self.write_with(&path, &writer)
    }

    /// Write the document to a new path, choosing the format from its
    /// extension. The path and format change only after the write succeeds.
    pub fn save_as(&mut self, path: &Path) -> Result<(), DocumentError> {
        let writer = self.writer_for_target(path)?;
        self.write_with(path, &writer)?;
        self.path = Some(path.to_path_buf());
        self.binary = writer.is_binary();
        self.format = DocumentFormat::Detected {
            name: writer.name().to_string(),
            extension: writer.extension().to_string(),
        };
        Ok(())
    }

    /// Serialize the document in its own format for an autosave snapshot.
    ///
    /// This is deliberately not [`Self::save`]: it writes nothing to the
    /// document's path and changes no state, so a failed snapshot cannot leave
    /// the document looking saved.
    pub fn serialize_for_recovery(&self) -> Result<Vec<u8>, DocumentError> {
        let writer = self.writer()?;
        match &writer {
            DocumentWriter::Text(format) => format
                .to_text(&self.subtitle, String::new())
                .map(String::into_bytes),
            DocumentWriter::Binary(format) => format.to_bytes(&self.subtitle),
        }
        .map_err(|message| DocumentError::Save {
            format: writer.name().to_string(),
            message: message.to_string(),
        })
    }

    /// Rebuild a document from a recovery snapshot.
    ///
    /// The recorded format name is the identity; the extension disambiguates
    /// formats that share one. The restored document is dirty, because its
    /// changes exist only in the recovery file until the user saves.
    pub fn from_recovery(
        source: Option<PathBuf>,
        format_name: &str,
        extension: &str,
        binary: bool,
        bytes: &[u8],
    ) -> Result<Self, DocumentError> {
        let (name, stored_extension, subtitle) = if binary {
            let registry = BinaryFormatRegistry::all();
            let format = registry
                .iter()
                .find(|format| {
                    format.name() == format_name
                        && format.extension().eq_ignore_ascii_case(extension)
                })
                .or_else(|| registry.iter().find(|format| format.name() == format_name))
                .or_else(|| {
                    registry
                        .iter()
                        .find(|format| format.extension().eq_ignore_ascii_case(extension))
                })
                .ok_or(DocumentError::NotDetected)?;
            let mut subtitle = Subtitle::empty();
            format
                .load_subtitle_bytes(&mut subtitle, bytes, "")
                .map_err(|message| DocumentError::Load {
                    format: format.name().to_string(),
                    message: message.to_string(),
                })?;
            (
                format.name().to_string(),
                format.extension().to_string(),
                subtitle,
            )
        } else {
            let (lines, _encoding) = decode_lines(bytes);
            let registry = FormatRegistry::all();
            let format = registry
                .iter()
                .find(|format| {
                    format.name() == format_name
                        && format.extension().eq_ignore_ascii_case(extension)
                })
                .or_else(|| registry.iter().find(|format| format.name() == format_name))
                .or_else(|| {
                    registry
                        .iter()
                        .find(|format| format.extension().eq_ignore_ascii_case(extension))
                })
                .ok_or(DocumentError::NotDetected)?;
            let mut subtitle = Subtitle::empty();
            format
                .load_subtitle(&mut subtitle, &lines, "")
                .map_err(|message| DocumentError::Load {
                    format: format.name().to_string(),
                    message: message.to_string(),
                })?;
            (
                format.name().to_string(),
                format.extension().to_string(),
                subtitle,
            )
        };

        Ok(Self {
            subtitle,
            path: source,
            format: DocumentFormat::Detected {
                name,
                extension: stored_extension,
            },
            binary,
            dirty: true,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// Take a snapshot for undo, dropping the redo stack: a new edit makes the
    /// old future unreachable.
    fn snapshot(&mut self) {
        if self.undo.len() >= Self::MAX_UNDO {
            self.undo.remove(0);
        }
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
    fn repairing_issues_takes_one_snapshot_and_renumbers() {
        use subtitle_engine::validation::ValidationRules;

        let mut document = Document::new();
        document.insert_after(0);
        document.insert_after(1);
        document.insert_after(2);
        for index in 0..3 {
            document.set_paragraph_text(index, format!("Cue number {index}"));
        }
        // A too-short cue, an empty one in the middle, and a long one at the
        // end. The long cue holds five seconds, so the first pass takes it
        // straight to its optimal time rather than capping it at the maximum
        // and leaving a second pass to do the rest.
        document
            .set_timing_ms(0, 0.0, 200.0)
            .expect("the timing is valid");
        document
            .set_timing_ms(1, 4_000.0, 4_500.0)
            .expect("the timing is valid");
        document
            .set_timing_ms(2, 8_000.0, 13_000.0)
            .expect("the timing is valid");
        document.set_paragraph_text(1, "");
        let snapshots_before = document.history_len();

        let report = document.repair_issues(&ValidationRules::default());
        assert!(report.applied_count() >= 2, "{report:?}");
        assert_eq!(document.history_len(), snapshots_before + 1);
        assert!(document.is_dirty());
        // Removing the empty cue renumbers the ones after it.
        assert_eq!(document.paragraph_count(), 2);
        let numbers: Vec<i32> = document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.number)
            .collect();
        assert_eq!(numbers, vec![1, 2]);

        // A second repair changes nothing and takes no snapshot.
        let snapshots = document.history_len();
        let second = document.repair_issues(&ValidationRules::default());
        assert!(second.is_empty());
        assert_eq!(document.history_len(), snapshots);
    }

    #[test]
    fn an_asssa_format_is_recognized_by_its_extension_or_name() {
        let by_extension = DocumentFormat::Detected {
            name: "a name the registry chose".to_string(),
            extension: "ASS".to_string(),
        };
        assert!(by_extension.is_asssa());

        let by_name = DocumentFormat::Detected {
            name: "Advanced SubStation Alpha".to_string(),
            extension: "txt".to_string(),
        };
        assert!(by_name.is_asssa());

        assert!(!DocumentFormat::New.is_asssa());
        let srt = DocumentFormat::Detected {
            name: "SubRip".to_string(),
            extension: "srt".to_string(),
        };
        assert!(!srt.is_asssa());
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
    fn an_empty_document_accepts_its_first_paragraph_and_a_far_index_appends() {
        let mut document = Document::new();
        document.insert_after(0);
        assert_eq!(document.paragraph_count(), 1);
        assert_eq!(document.paragraph(0).expect("row 0").number, 1);
        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            0.0
        );

        document.insert_after(999);
        assert_eq!(document.paragraph_count(), 2);
        assert_eq!(
            document
                .paragraph(1)
                .expect("row 1")
                .start_time
                .total_milliseconds(),
            2000.0
        );
    }

    #[test]
    fn a_text_recovery_snapshot_restores_the_edited_document_in_its_format() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");
        document.set_paragraph_text(0, "Recovered edit");
        let bytes = document
            .serialize_for_recovery()
            .expect("the snapshot serializes");

        let restored = Document::from_recovery(
            Some(path.to_path_buf()),
            document.format().name(),
            document.format().extension(),
            document.is_binary(),
            &bytes,
        )
        .expect("the snapshot restores");

        assert_eq!(restored.paragraph_count(), 3);
        assert_eq!(restored.paragraph(0).expect("row 0").text, "Recovered edit");
        assert_eq!(restored.format().name(), "SubRip");
        assert!(restored.is_dirty(), "recovered work is not yet saved");
        assert_eq!(
            restored.path().and_then(|path| path.file_name()),
            path.file_name()
        );
    }

    #[test]
    fn an_untitled_recovery_snapshot_restores_without_a_path() {
        let mut document = Document::new();
        document.insert_after(0);
        document.set_paragraph_text(0, "Draft line");
        let bytes = document
            .serialize_for_recovery()
            .expect("the snapshot serializes");

        let restored = Document::from_recovery(
            None,
            document.format().name(),
            document.format().extension(),
            document.is_binary(),
            &bytes,
        )
        .expect("the snapshot restores");

        assert!(restored.path().is_none());
        assert_eq!(restored.paragraph(0).expect("row 0").text, "Draft line");
        assert_eq!(restored.format().name(), "SubRip");
        assert!(restored.is_dirty());
    }

    #[test]
    fn a_binary_recovery_snapshot_keeps_the_frame_exact_bytes() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Ça va",
            core::TimeCode::new(1042.0),
            core::TimeCode::new(3042.0),
        ));
        let bytes = subtitle_formats::binary_formats::AvidStl
            .to_bytes(&subtitle)
            .expect("the binary fixture serializes");

        let restored = Document::from_recovery(
            Some(PathBuf::from("/clips/clip.stl")),
            "Avid STL",
            "stl",
            true,
            &bytes,
        )
        .expect("the binary snapshot restores");

        assert!(restored.is_binary());
        assert_eq!(restored.format().name(), "Avid STL");
        assert_eq!(restored.paragraph(0).expect("row 0").text, "Ça va");
        assert_eq!(
            restored
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            1042.0
        );
    }

    #[test]
    fn a_recovery_with_an_unknown_format_is_refused() {
        assert!(matches!(
            Document::from_recovery(None, "No Such Format", "zzz", false, b"x"),
            Err(DocumentError::NotDetected)
        ));
    }

    #[test]
    fn a_new_document_is_empty_and_srt_until_the_user_chooses() {
        let document = Document::new();
        assert_eq!(document.paragraph_count(), 0);
        assert_eq!(document.format().name(), "SubRip");
        assert_eq!(document.format().extension(), "srt");
        assert!(document.path().is_none());
    }

    #[test]
    fn a_search_wraps_and_marks_only_the_matching_rows() {
        let path = write_fixture();
        let document = Document::load(&path).expect("the fixture loads");

        assert_eq!(document.find_next("subtitle", 0), Some(1));
        assert_eq!(document.find_next("Hello", 1), Some(0), "the search wraps");
        assert_eq!(document.find_next("", 0), None);
        assert_eq!(document.find_next("absent", 0), None);
    }

    #[test]
    fn replace_all_changes_every_occurrence_and_undo_restores_it() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        // Two rows mention "test", one is "Testing" (exact-case is different).
        assert_eq!(document.replace_all("test", "cue"), 1);
        assert!(document.is_dirty());
        assert_eq!(
            document.paragraph(1).expect("row 1").text,
            "This is a cue subtitle."
        );

        document.undo().expect("the replacement is undoable");
        assert_eq!(
            document.paragraph(1).expect("row 1").text,
            "This is a test subtitle."
        );
        assert_eq!(document.replace_all("", "x"), 0);
    }

    #[test]
    fn replacing_one_row_leaves_the_others_alone() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        assert!(document.replace_in(0, "World", "محرر"));
        assert_eq!(document.paragraph(0).expect("row 0").text, "Hello, محرر!");
        assert_eq!(
            document.paragraph(1).expect("row 1").text,
            "This is a test subtitle."
        );
        assert!(!document.replace_in(0, "absent", "x"));
    }

    #[test]
    fn timing_can_be_shifted_exactly_and_refuses_to_cross_zero() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        assert!(document.shift_timing(1, 500.0));
        assert_eq!(
            document
                .paragraph(1)
                .expect("row 1")
                .start_time
                .total_milliseconds(),
            5500.0
        );
        assert_eq!(
            document
                .paragraph(1)
                .expect("row 1")
                .end_time
                .total_milliseconds(),
            8500.0
        );

        // The first row starts at 1 s; a two-second shift would cross zero.
        assert!(!document.shift_timing(0, -2000.0));
        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            1000.0
        );

        assert!(!document.shift_timing(0, f64::NAN));
        assert!(!document.shift_timing(0, core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS));
    }

    #[test]
    fn merging_joins_the_next_row_and_undo_restores_it() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        assert!(document.merge_with_next(0));
        assert_eq!(document.paragraph_count(), 2);
        let merged = document.paragraph(0).expect("the merged row");
        assert_eq!(
            merged.text, "Hello, World!\nThis is a test subtitle.",
            "the two texts are joined with a line break"
        );
        assert_eq!(merged.start_time.total_milliseconds(), 1000.0);
        assert_eq!(merged.end_time.total_milliseconds(), 8000.0);
        assert_eq!(merged.number, 1);
        assert_eq!(document.paragraph(1).expect("row 1").number, 2);
        assert!(document.is_dirty());

        assert!(
            !document.merge_with_next(1),
            "the last row has no successor to merge"
        );

        document.undo().expect("the merge is undoable");
        assert_eq!(document.paragraph_count(), 3);
        assert_eq!(document.paragraph(0).expect("row 0").text, "Hello, World!");
    }

    #[test]
    fn shifting_every_row_is_all_or_nothing() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        assert!(document.shift_all_timing(500.0));
        let starts = [1000.0, 5000.0, 10_000.0];
        let ends = [4000.0, 8000.0, 13_000.0];
        for (index, (start, end)) in starts.iter().zip(ends).enumerate() {
            let paragraph = document.paragraph(index).expect("a row");
            assert_eq!(
                paragraph.start_time.total_milliseconds(),
                start + 500.0,
                "row {index} starts 500 ms later"
            );
            assert_eq!(
                paragraph.end_time.total_milliseconds(),
                end + 500.0,
                "row {index} ends 500 ms later"
            );
        }

        // The first row now starts at 1.5 s; two seconds back would cross zero,
        // so the whole operation is refused and nothing moves.
        assert!(!document.shift_all_timing(-2000.0));
        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            1500.0
        );
        assert!(!document.shift_all_timing(f64::NAN));
        assert!(!document.shift_all_timing(core::TimeCode::MAX_SUPPORTED_TOTAL_MILLIS));
        assert!(!Document::new().shift_all_timing(100.0));
    }

    fn drift_fixture(
        start_offset_ms: i64,
        end_offset_ms: i64,
        anchor_start_ms: i64,
        anchor_end_ms: i64,
    ) -> DriftAnalysis {
        DriftAnalysis {
            start_offset_ms,
            end_offset_ms,
            anchor_start_ms,
            anchor_end_ms,
            constant_offset_ms: 0,
            coverage: 0.95,
            constant_coverage: 0.6,
            improvement: 0.35,
            baseline: 0.2,
            early_coverage: 0.95,
            early_margin: 0.5,
            late_coverage: 0.95,
            late_margin: 0.5,
            cues: 3,
            ignored_cues: 0,
            speech_ms: 9_000.0,
            audio_ms: 14_000.0,
            truncated: false,
        }
    }

    fn timing_rows(document: &Document) -> Vec<(f64, f64)> {
        (0..document.paragraph_count())
            .map(|index| {
                let paragraph = document.paragraph(index).expect("a row");
                (
                    paragraph.start_time.total_milliseconds(),
                    paragraph.end_time.total_milliseconds(),
                )
            })
            .collect()
    }

    #[test]
    fn a_drift_correction_shifts_each_cue_by_its_own_offset_in_one_step() {
        let mut document = Document::load(&write_fixture()).expect("the fixture loads");
        let before = timing_rows(&document);
        let analysis = drift_fixture(100, 300, 4_000, 10_000);

        document
            .shift_drift(&analysis)
            .expect("the correction applies");

        assert_eq!(
            document.history_len(),
            1,
            "one undo step for the correction"
        );
        let expected: Vec<(f64, f64)> = before
            .iter()
            .map(|&(start, end)| {
                let (start_offset, end_offset) =
                    analysis.offsets_for_span(start as i64, end as i64);
                (start + start_offset as f64, end + end_offset as f64)
            })
            .collect();
        assert_eq!(timing_rows(&document), expected);
        assert_ne!(timing_rows(&document), before);

        document.undo().expect("the correction is undoable");
        assert_eq!(timing_rows(&document), before);
    }

    #[test]
    fn a_drift_correction_is_all_or_nothing() {
        let mut document = Document::load(&write_fixture()).expect("the fixture loads");
        let before = timing_rows(&document);

        let out_of_range = drift_fixture(2_000, -2_000, 1_500, 3_500);
        let error = document
            .shift_drift(&out_of_range)
            .expect_err("the first cue would end before it starts");
        assert!(error.contains("before it starts"), "{error}");
        assert_eq!(timing_rows(&document), before);
        assert_eq!(
            document.history_len(),
            0,
            "a refused correction takes no snapshot"
        );

        let negative = drift_fixture(-2_000, -2_000, 4_000, 10_000);
        let error = document
            .shift_drift(&negative)
            .expect_err("the first cue would start before zero");
        assert!(error.contains("supported time range"), "{error}");
        assert_eq!(timing_rows(&document), before);
        assert_eq!(document.history_len(), 0);

        let error = Document::new()
            .shift_drift(&negative)
            .expect_err("an empty document has nothing to shift");
        assert!(error.contains("no rows"), "{error}");
    }

    #[test]
    fn save_as_with_a_shared_extension_keeps_the_documents_format() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("clip.txt");
        std::fs::write(&path, "00:00:01:one\n00:00:02:two\n").expect("the fixture is written");

        let mut document = Document::load(&path).expect("the TMPlayer file loads");
        assert_eq!(document.format().name(), "TMPlayer");

        let target = directory.path().join("copy.txt");
        document.save_as(&target).expect("the save works");
        assert_eq!(document.format().name(), "TMPlayer");

        let reloaded = Document::load(&target).expect("the written file loads");
        assert_eq!(reloaded.format().name(), "TMPlayer");
    }

    #[test]
    fn a_saved_adobe_encore_file_keeps_its_own_format() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("clip.txt");
        std::fs::write(&path, "00:00:01:00 00:00:02:00 First\nSecond\n")
            .expect("the fixture is written");

        let mut document = Document::load(&path).expect("the Adobe Encore file loads");
        assert_eq!(document.format().name(), "Adobe Encore");

        let target = directory.path().join("copy.txt");
        document.save_as(&target).expect("the save works");
        assert_eq!(document.format().name(), "Adobe Encore");

        let reloaded = Document::load(&target).expect("the written file loads");
        assert_eq!(reloaded.format().name(), "Adobe Encore");
        assert_eq!(reloaded.paragraph(0).expect("row 0").text, "First\nSecond");
    }

    #[test]
    fn save_as_writes_the_format_its_extension_names() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("out.vtt");

        document.save_as(&target).expect("the WebVTT save works");
        assert_eq!(document.format().name(), "WebVTT");
        assert_eq!(document.format().extension(), "vtt");

        let text = String::from_utf8(Document::read_capped(&target).expect("the file reads"))
            .expect("the writer emits UTF-8");
        assert!(text.contains("WEBVTT"), "the written file declares WebVTT");

        let reloaded = Document::load(&target).expect("the written file loads");
        assert_eq!(reloaded.paragraph_count(), 3);
        assert_eq!(reloaded.format().name(), "WebVTT");

        // The save dialog offers `.ssa`, which the same ASS handler writes.
        let ssa = directory.path().join("out.ssa");
        document.save_as(&ssa).expect("the .ssa save works");
        assert_eq!(document.format().name(), "Advanced SubStation Alpha");
        assert!(Document::load(&ssa).is_ok());
    }

    #[test]
    fn save_as_reaches_the_new_formats_and_the_dfxp_alias() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");
        let directory = tempfile::tempdir().expect("a temp directory");
        let cases = [
            ("out.smi", "SAMI"),
            ("out.xml", "EBU-TT-D"),
            ("out.ttml", "Timed Text 1.0"),
            ("out.dfxp", "Timed Text 1.0"),
            ("out.rt", "RealTime"),
            ("out.sub", "SubViewer 2.0"),
            ("out.stl", "Avid STL"),
            // `.txt` is the most crowded extension in the catalogue. The writer
            // is the first registered reader for it, so a new `.txt` family
            // must be registered after these, or a Save-As to `.txt` would
            // silently change format.
            ("out.txt", "Scenarist"),
        ];
        for (name, expected) in cases {
            let target = directory.path().join(name);
            document.save_as(&target).expect("the save works");
            assert_eq!(document.format().name(), expected, "{name}");

            let reloaded = Document::load(&target).expect("the written file loads");
            assert_eq!(reloaded.paragraph_count(), 3, "{name}");
            assert_eq!(reloaded.format().name(), expected, "{name}");
        }
    }

    #[test]
    fn a_binary_stl_round_trips_and_refuses_unwritable_text_on_save() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("clip.stl");

        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Ça va",
            core::TimeCode::new(1042.0),
            core::TimeCode::new(3042.0),
        ));
        let bytes = subtitle_formats::binary_formats::AvidStl
            .to_bytes(&subtitle)
            .expect("the cue writes");
        std::fs::write(&path, bytes).expect("the fixture is written");

        let mut document = Document::load(&path).expect("the binary file loads");
        assert_eq!(document.format().name(), "Avid STL");
        assert_eq!(document.paragraph(0).expect("row 0").text, "Ça va");

        document.set_paragraph_text(0, "مرحبا");
        assert!(
            document.save().is_err(),
            "the Windows-1252 field cannot carry Arabic"
        );
        assert!(
            document.is_dirty(),
            "a refused save leaves the document dirty"
        );

        document.set_paragraph_text(0, "Très bien");
        document.save().expect("the representable cue saves");

        let reloaded = Document::load(&path).expect("the saved file loads");
        assert_eq!(reloaded.format().name(), "Avid STL");
        assert_eq!(reloaded.paragraph(0).expect("row 0").text, "Très bien");
        assert_eq!(
            reloaded
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            1042.0
        );
    }

    #[test]
    fn a_scenarist_caption_round_trips_through_save_as() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let srt = directory.path().join("clip.srt");
        std::fs::write(&srt, "1\n00:00:01,000 --> 00:00:03,000\nHello, world!\n")
            .expect("the fixture is written");

        let mut document = Document::load(&srt).expect("the fixture loads");
        let scc = directory.path().join("clip.scc");
        document.save_as(&scc).expect("the SCC save works");
        assert_eq!(
            document.format().name(),
            "Scenarist Closed Captions",
            "the save switched the writer to SCC"
        );

        let reloaded = Document::load(&scc).expect("the SCC file loads");
        assert_eq!(reloaded.format().name(), "Scenarist Closed Captions");
        let paragraph = reloaded.paragraph(0).expect("row 0");
        assert_eq!(paragraph.text, "Hello, world!");
        assert_eq!(paragraph.start_time.total_milliseconds(), 1000.0);
        assert_eq!(paragraph.end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn an_ebu_stl_keeps_its_own_writer_when_it_shares_the_stl_extension() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("ebu.stl");

        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "C'est ça",
            core::TimeCode::new(1040.0),
            core::TimeCode::new(3040.0),
        ));
        let bytes = subtitle_formats::binary_formats::EbuStl
            .to_bytes(&subtitle)
            .expect("the cue writes");
        std::fs::write(&path, bytes).expect("the fixture is written");

        let mut document = Document::load(&path).expect("the EBU file loads");
        assert_eq!(document.format().name(), "EBU STL");
        assert_eq!(document.paragraph(0).expect("row 0").text, "C'est ça");

        document.set_paragraph_text(0, "Très bien");
        document.save().expect("the cue saves");

        let reloaded = Document::load(&path).expect("the saved file loads");
        assert_eq!(
            reloaded.format().name(),
            "EBU STL",
            "the save did not fall back to Avid STL"
        );
        assert_eq!(reloaded.paragraph(0).expect("row 0").text, "Très bien");
        assert_eq!(
            reloaded
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            1040.0
        );
    }

    #[test]
    fn a_failed_save_as_leaves_the_path_and_format_alone() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");
        let before_path = document.path().expect("a path").to_path_buf();
        let before_format = document.format().clone();
        let directory = tempfile::tempdir().expect("a temp directory");

        assert!(
            document
                .save_as(&directory.path().join("out.unknown"))
                .is_err()
        );
        assert_eq!(document.path(), Some(before_path.as_path()));
        assert_eq!(document.format(), &before_format);
        assert!(
            document
                .save_as(&directory.path().join("no-extension"))
                .is_err()
        );
        assert_eq!(document.path(), Some(before_path.as_path()));
    }

    #[test]
    fn a_saved_mplayer2_file_keeps_its_own_format() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("clip.sub");
        std::fs::write(&path, "[0][24]First line|second line\n").expect("the fixture is written");

        let mut document = Document::load(&path).expect("the fixture loads");
        assert_eq!(document.format().name(), "MPlayer2");
        document.save().expect("the save works");

        let reloaded = Document::load(&path).expect("the written file loads");
        assert_eq!(reloaded.format().name(), "MPlayer2");
        assert_eq!(
            reloaded.paragraph(0).expect("row 0").text,
            "First line\nsecond line"
        );
    }

    #[test]
    fn the_undo_stack_is_bounded_and_a_no_op_does_not_grow_it() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        document.set_paragraph_text(0, "Hello, World!");
        assert!(!document.can_undo(), "writing the same text is not an edit");

        for step in 0..Document::MAX_UNDO + 7 {
            document.set_paragraph_text(1, format!("version {step}"));
        }
        let mut undone = 0;
        while document.undo().is_some() {
            undone += 1;
        }
        assert_eq!(undone, Document::MAX_UNDO);
    }

    #[test]
    fn exact_timing_is_validated_before_it_is_written() {
        let path = write_fixture();
        let mut document = Document::load(&path).expect("the fixture loads");

        document
            .set_timing_ms(0, 1200.0, 3900.0)
            .expect("a valid span is accepted");
        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .end_time
                .total_milliseconds(),
            3900.0
        );

        assert!(document.set_timing_ms(0, -1.0, 100.0).is_err());
        assert!(document.set_timing_ms(0, 2000.0, 1000.0).is_err());
        assert!(document.set_timing_ms(99, 0.0, 1000.0).is_err());
        assert!(document.set_timing_ms(0, 0.0, f64::INFINITY).is_err());
    }

    #[test]
    fn a_translated_batch_replaces_texts_as_one_undo_step() {
        let mut document = Document::new();
        document.insert_after(0);
        document.set_paragraph_text(0, "hello");
        document.insert_after(0);
        document.set_paragraph_text(1, "goodbye");
        let undo_before = document.history_len();

        let changed = document.replace_texts(&[
            (0, "مرحبا".to_string()),
            (1, "وداعا".to_string()),
            (9, "ignored".to_string()),
        ]);
        assert_eq!(changed, 2);
        assert_eq!(document.paragraph(0).expect("row 0").text, "مرحبا");
        assert_eq!(document.paragraph(1).expect("row 1").text, "وداعا");
        assert_eq!(
            document.history_len(),
            undo_before + 1,
            "one snapshot covers the whole batch"
        );

        document.undo().expect("one undo restores both texts");
        assert_eq!(document.paragraph(0).expect("row 0").text, "hello");
        assert_eq!(document.paragraph(1).expect("row 1").text, "goodbye");

        assert_eq!(
            document.replace_texts(&[(0, "hello".to_string())]),
            0,
            "an unchanged text is not a change"
        );
    }

    #[test]
    fn a_cue_batch_inserts_after_the_selection_as_one_undo_step() {
        let mut document = Document::new();
        document.insert_after(0);
        document.set_paragraph_text(0, "first");
        document
            .set_timing_ms(0, 0.0, 1000.0)
            .expect("the first span");
        document.insert_after(0);
        document.set_paragraph_text(1, "second");
        document
            .set_timing_ms(1, 2000.0, 3000.0)
            .expect("the second span");

        let cues = vec![
            ("A".to_string(), 10_000.0, 11_000.0),
            ("B".to_string(), 11_000.0, 12_000.0),
        ];
        let first = document
            .insert_cues(Some(0), &cues)
            .expect("the batch inserts");
        assert_eq!(first, 1);
        assert_eq!(document.paragraph_count(), 4);
        let texts: Vec<&str> = document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["first", "A", "B", "second"]);
        assert_eq!(document.paragraph(1).expect("row 1").number, 2);
        assert_eq!(document.paragraph(3).expect("row 3").number, 4);
        assert!(document.is_dirty());

        document.undo().expect("one undo step reverses the batch");
        assert_eq!(document.paragraph_count(), 2);
        assert_eq!(document.paragraph(1).expect("row 1").text, "second");
    }

    #[test]
    fn a_generated_cue_batch_is_time_sanitised() {
        let mut document = Document::new();
        let cues = vec![
            ("negative".to_string(), -50.0, 500.0),
            ("nan".to_string(), f64::NAN, f64::INFINITY),
            ("inverted".to_string(), 2000.0, 1000.0),
        ];
        document
            .insert_cues(None, &cues)
            .expect("the batch inserts");

        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .start_time
                .total_milliseconds(),
            0.0
        );
        assert_eq!(
            document
                .paragraph(0)
                .expect("row 0")
                .end_time
                .total_milliseconds(),
            500.0
        );
        let nan = document.paragraph(1).expect("row 1");
        assert_eq!(nan.start_time.total_milliseconds(), 0.0);
        assert_eq!(nan.end_time.total_milliseconds(), 0.0);
        let inverted = document.paragraph(2).expect("row 2");
        assert_eq!(inverted.start_time.total_milliseconds(), 2000.0);
        assert_eq!(inverted.end_time.total_milliseconds(), 2000.0);
        assert!(document.insert_cues(None, &[]).is_none());
    }

    #[test]
    fn a_swept_batch_inserts_as_one_undo_step() {
        let mut document = Document::new();
        document.insert_after(0);
        let before = document.paragraph_count();
        let snapshots = document.history_len();

        let first = document
            .insert_swept_cues(None, &[2_000.0, 500.0, f64::NAN, -1.0, 500.0])
            .expect("the batch inserts");
        assert_eq!(first, before, "the batch appends after the last cue");
        assert_eq!(document.paragraph_count(), before + 2);
        assert_eq!(document.history_len(), snapshots + 1, "one undo step");
        let inserted: Vec<(f64, f64)> = (first..document.paragraph_count())
            .map(|index| {
                let paragraph = document.paragraph(index).expect("an inserted row");
                (
                    paragraph.start_time.total_milliseconds(),
                    paragraph.end_time.total_milliseconds(),
                )
            })
            .collect();
        assert_eq!(
            inserted,
            vec![(500.0, 2_000.0), (2_000.0, 4_000.0)],
            "each cue runs to the next proposal, the last a default length"
        );

        document.undo().expect("the batch undoes in one step");
        assert_eq!(document.paragraph_count(), before);

        // Nothing proposed is nothing done: no snapshot, no rows.
        let snapshots = document.history_len();
        assert_eq!(document.insert_swept_cues(None, &[]), None);
        assert_eq!(document.insert_swept_cues(None, &[f64::NAN, -5.0]), None);
        assert_eq!(document.history_len(), snapshots);
    }

    #[test]
    fn sorting_reorders_renumbers_and_is_one_undo_step() {
        use subtitle_engine::sort::SubtitleSortCriteria;

        let mut document = Document::new();
        document.insert_after(0);
        document.set_paragraph_text(0, "late");
        document
            .set_timing_ms(0, 5000.0, 6000.0)
            .expect("the timing is valid");
        document.insert_after(1);
        document.set_paragraph_text(1, "early");
        document
            .set_timing_ms(1, 1000.0, 2000.0)
            .expect("the timing is valid");
        document.insert_after(2);
        document.set_paragraph_text(2, "middle");
        document
            .set_timing_ms(2, 3000.0, 4000.0)
            .expect("the timing is valid");
        // Save the baseline so the sort leaves the document dirty and its
        // history grows by exactly one snapshot.
        document.dirty = false;
        let history_before = document.history_len();

        assert!(document.sort(SubtitleSortCriteria::StartTime));
        let texts: Vec<&str> = document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(texts, vec!["early", "middle", "late"]);
        assert_eq!(
            document
                .subtitle()
                .paragraphs
                .iter()
                .map(|paragraph| paragraph.number)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(document.is_dirty());
        assert_eq!(document.history_len(), history_before + 1);

        let after_sort = document.history_len();
        assert!(
            !document.sort(SubtitleSortCriteria::StartTime),
            "an already sorted document is not a new edit"
        );
        assert_eq!(document.history_len(), after_sort);

        document
            .undo()
            .expect("one undo restores the previous order");
        let restored: Vec<&str> = document
            .subtitle()
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(restored, vec!["late", "early", "middle"]);
    }

    #[test]
    fn sorting_an_empty_or_single_paragraph_document_is_a_no_op() {
        use subtitle_engine::sort::SubtitleSortCriteria;

        let mut empty = Document::new();
        assert!(!empty.sort(SubtitleSortCriteria::StartTime));
        assert!(!empty.is_dirty());

        let mut single = Document::new();
        single.insert_after(0);
        single.set_paragraph_text(0, "only");
        single.dirty = false;
        let history = single.history_len();
        assert!(!single.sort(SubtitleSortCriteria::StartTime));
        assert!(!single.is_dirty());
        assert_eq!(single.history_len(), history);
    }
}
