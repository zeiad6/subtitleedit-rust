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

use std::path::PathBuf;

use iced::widget::scrollable::Viewport;
use iced::widget::space;
use iced::widget::{Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length, Theme};

use crate::document::{Document, DocumentError};

/// Rows above which the grid stops building all of them.
///
/// The 10,000-row prototype number kept here: a real subtitle file is smaller,
/// but a converted batch file is not, and building 10,000 widgets is where an
/// unvirtualized list falls over.
const ROW_HEIGHT: f32 = 26.0;

/// An Arabic sample, so the editor's shaping and direction are visible.
const ARABIC_SAMPLE: &str = "مرحبا بالعالم — هذا نص تجربة للترجمة العربية";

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
}

impl DesktopApp {
    pub fn new() -> Self {
        Self {
            document: Document::new(),
            selected: None,
            editing: String::new(),
            dark: true,
            status: "Ready — open a subtitle file to begin".to_string(),
            offset_y: 0.0,
            viewport_h: 0.0,
            search: String::new(),
            replacement: String::new(),
            timing_start: String::new(),
            timing_end: String::new(),
        }
    }

    /// The boot function: the state the application starts in.
    ///
    /// `SUBTITLE_RUST_OPEN_FILE` names a file to open at launch, which is what
    /// a smoke test and a file-association launch both need.
    pub fn boot(open_file: Option<std::path::PathBuf>) -> Self {
        match open_file {
            Some(path) => Self::with_open(&path),
            None => Self::new(),
        }
    }

    /// The subtitle file the `SUBTITLE_RUST_OPEN_FILE` variable names, opened at
    /// start-up. A shell that cannot be handed a file at launch cannot be
    /// scripted or tested.
    pub fn with_open(path: &std::path::Path) -> Self {
        let mut app = Self::new();
        match Document::load(path) {
            Ok(document) => {
                app.document = document;
                app.status = format!("Opened {}", path.display());
            }
            Err(error) => app.status = format!("Could not open {}: {error}", path.display()),
        }
        app
    }

    pub fn title(&self) -> String {
        let name = self
            .document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "untitled".to_string());
        let dirty = if self.document.is_dirty() { " •" } else { "" };
        format!("ZeidexSoft Subtitle Edit — {name}{dirty}")
    }

    pub fn theme(&self) -> Theme {
        if self.dark { Theme::Dark } else { Theme::Light }
    }

    /// The update half of the Elm loop.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Open => self.open(),
            Message::Save => self.save(),
            Message::SaveAs => self.save_as(),
            Message::New => self.new_document(),
            Message::Select(index) => self.select(index),
            Message::Edit(text) => self.edit(text),
            Message::Insert => self.insert(),
            Message::Delete => self.delete(),
            Message::Split => self.split(),
            Message::Merge => self.merge(),
            Message::Undo => self.undo(),
            Message::Redo => self.redo(),
            Message::ToggleTheme => self.dark = !self.dark,
            Message::Scrolled(viewport) => self.scrolled(viewport),
            Message::SearchChanged(value) => self.search = value,
            Message::ReplacementChanged(value) => self.replacement = value,
            Message::FindNext => self.find_next(),
            Message::ReplaceCurrent => self.replace_current(),
            Message::ReplaceAll => self.replace_all(),
            Message::TimingStartChanged(value) => self.timing_start = value,
            Message::TimingEndChanged(value) => self.timing_end = value,
            Message::ApplyTiming => self.apply_timing(),
            Message::ShiftTiming(delta) => self.shift_timing(delta),
            Message::ShiftAllTiming(delta) => self.shift_all_timing(delta),
        }
    }

    /// A native modal picker. It blocks until the user answers, which is what
    /// a modal dialog does.
    fn open(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "Subtitles",
                &[
                    "srt", "vtt", "ass", "ssa", "sbv", "sub", "smi", "xml", "ttml", "dfxp", "rt",
                    "lrc", "txt", "scc", "stl",
                ],
            )
            .set_title("Open a subtitle file")
            .pick_file();
        self.apply_opened(picked);
    }

    fn save(&mut self) {
        match self.document.save() {
            Ok(()) => self.status = "Saved".to_string(),
            Err(error) => self.status = describe(&error),
        }
    }

    fn save_as(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "Subtitles",
                &[
                    "srt", "vtt", "ass", "ssa", "sbv", "sub", "smi", "xml", "ttml", "dfxp", "rt",
                    "lrc", "txt", "scc", "stl",
                ],
            )
            .set_title("Save as")
            .save_file();
        if let Some(path) = picked {
            self.apply_save_as(path);
        }
    }

    fn new_document(&mut self) {
        self.document = Document::new();
        self.selected = None;
        self.refresh_editor();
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
        if let Some(index) = self.selected {
            self.document.insert_after(index);
            self.selected = Some(index + 1);
            self.refresh_editor();
            self.status = "Inserted a paragraph".to_string();
        } else {
            self.status = "Select a row first".to_string();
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
                    self.refresh_editor();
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
        match self.document.save_as(&path) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(error) => self.status = describe(&error),
        }
    }

    /// The view half of the Elm loop.
    pub fn view(&self) -> Element<'_, Message> {
        let menu = self.menu_bar();
        let toolbar = self.toolbar();
        let search = self.search_bar();
        let grid = self.grid();
        let editor = self.editor_panel();
        let status = self.status_bar();

        column![menu, toolbar, search, grid, editor, status]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Find and replace over the whole document. The match is exact-case text.
    fn search_bar(&self) -> Element<'_, Message> {
        container(
            row![
                text_input("Find text (case-sensitive)…", &self.search)
                    .on_input(Message::SearchChanged)
                    .width(Length::Fixed(240.0)),
                text_input("Replace with…", &self.replacement)
                    .on_input(Message::ReplacementChanged)
                    .width(Length::Fixed(240.0)),
                button("Find next").on_press(Message::FindNext),
                button("Replace").on_press(Message::ReplaceCurrent),
                button("Replace all").on_press(Message::ReplaceAll),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .into()
    }

    fn menu_bar(&self) -> Element<'_, Message> {
        let file = row![
            button("Open").on_press(Message::Open),
            button("Save").on_press(Message::Save),
            button("Save as").on_press(Message::SaveAs),
            button("New").on_press(Message::New),
        ]
        .spacing(4);

        let edit = row![
            button("Undo").on_press(Message::Undo),
            button("Redo").on_press(Message::Redo),
            button("Insert").on_press(Message::Insert),
            button("Delete").on_press(Message::Delete),
            button("Split").on_press(Message::Split),
            button("Merge").on_press(Message::Merge),
        ]
        .spacing(4);

        let view = row![
            button(if self.dark {
                "Light theme"
            } else {
                "Dark theme"
            })
            .on_press(Message::ToggleTheme)
        ]
        .spacing(4);

        container(
            row![
                text("File").width(40),
                file,
                space::horizontal(),
                text("Edit").width(40),
                edit,
                space::horizontal(),
                text("View").width(40),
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

    fn toolbar(&self) -> Element<'_, Message> {
        let count = self.document.paragraph_count();
        container(
            row![
                text(format!("{} paragraphs", count)).size(13),
                space::horizontal(),
                text(self.document.format().name().to_string()).size(13),
                space::horizontal(),
                text(history_label(&self.document)).size(12),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .into()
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
            let timing = format!(
                "{} --> {}",
                time_code_text(&paragraph.start_time),
                time_code_text(&paragraph.end_time)
            );
            let label = text(format!(
                "{:>4}  {timing}  {}",
                paragraph.number,
                paragraph.text.replace('\n', " ⏎ ")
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
            Some(index) => format!("Row {}", index + 1),
            None => "No row selected".to_string(),
        };
        let editor = text_input("Type the subtitle text here…", &self.editing)
            .on_input(Message::Edit)
            .size(15)
            .padding(8);

        let timing = row![
            text("Start").size(12),
            text_input("hh:mm:ss,fff", &self.timing_start)
                .on_input(Message::TimingStartChanged)
                .width(Length::Fixed(150.0)),
            text("End").size(12),
            text_input("hh:mm:ss,fff", &self.timing_end)
                .on_input(Message::TimingEndChanged)
                .width(Length::Fixed(150.0)),
            button("Apply timing").on_press(Message::ApplyTiming),
            button("-100 ms").on_press(Message::ShiftTiming(-100)),
            button("+100 ms").on_press(Message::ShiftTiming(100)),
            button("All -100 ms").on_press(Message::ShiftAllTiming(-100)),
            button("All +100 ms").on_press(Message::ShiftAllTiming(100)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        container(
            column![
                row![
                    text(selected_label).size(13),
                    space::horizontal(),
                    text(format!("{} characters", self.editing.chars().count())).size(12),
                ]
                .spacing(8),
                editor,
                timing,
                text("Arabic sample (shaping and direction):").size(11),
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

    fn status_bar(&self) -> Element<'_, Message> {
        let dirty = if self.document.is_dirty() {
            "unsaved changes"
        } else {
            "saved"
        };
        container(
            row![
                text(&self.status).size(12),
                space::horizontal(),
                text(dirty).size(12),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .width(Length::Fill)
        .into()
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
}
