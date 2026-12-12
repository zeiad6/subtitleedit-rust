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
    /// Undo the last edit.
    Undo,
    /// Redo it.
    Redo,
    /// Light and dark.
    ToggleTheme,
    /// The grid scrolled.
    Scrolled(Viewport),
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
        format!("Subtitle Edit Rust — {name}{dirty}")
    }

    pub fn theme(&self) -> Theme {
        if self.dark { Theme::Dark } else { Theme::Light }
    }

    /// The update half of the Elm loop.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Open => {
                // A native modal picker. It blocks until the user answers,
                // which is what a modal dialog does.
                let picked = rfd::FileDialog::new()
                    .add_filter("Subtitles", &["srt", "vtt", "ass", "ssa", "txt"])
                    .set_title("Open a subtitle file")
                    .pick_file();
                self.apply_opened(picked);
            }
            Message::Save => match self.document.save() {
                Ok(()) => self.status = "Saved".to_string(),
                Err(error) => self.status = describe(&error),
            },
            Message::SaveAs => {
                let picked = rfd::FileDialog::new()
                    .add_filter("Subtitles", &["srt", "vtt", "ass", "ssa"])
                    .set_title("Save as")
                    .save_file();
                if let Some(path) = picked {
                    self.apply_save_as(path);
                }
            }
            Message::New => {
                self.document = Document::new();
                self.selected = None;
                self.editing.clear();
                self.status = "New document".to_string();
            }
            Message::Select(index) => {
                self.selected = Some(index);
                self.editing = self
                    .document
                    .paragraph(index)
                    .map(|paragraph| paragraph.text.clone())
                    .unwrap_or_default();
            }
            Message::Edit(text) => {
                self.editing = text.clone();
                if let Some(index) = self.selected {
                    self.document.set_paragraph_text(index, text);
                    self.status = format!("Edited row {}", index + 1);
                }
            }
            Message::Insert => {
                if let Some(index) = self.selected {
                    self.document.insert_after(index);
                    self.selected = Some(index + 1);
                    self.editing = self
                        .document
                        .paragraph(index + 1)
                        .map(|paragraph| paragraph.text.clone())
                        .unwrap_or_default();
                    self.status = "Inserted a paragraph".to_string();
                } else {
                    self.status = "Select a row first".to_string();
                }
            }
            Message::Delete => match self.selected {
                Some(index) => {
                    self.document.delete(index);
                    self.selected = None;
                    self.editing.clear();
                    self.status = "Deleted a paragraph".to_string();
                }
                None => self.status = "Select a row first".to_string(),
            },
            Message::Split => {
                // Split at the midpoint of the selection's text: the command's
                // real work is the timing split, which the engine owns.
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
            Message::Undo => match self.document.undo() {
                Some(index) => {
                    self.selected = Some(index);
                    self.editing = self
                        .document
                        .paragraph(index)
                        .map(|paragraph| paragraph.text.clone())
                        .unwrap_or_default();
                    self.status = "Undid the last edit".to_string();
                }
                None => self.status = "Nothing to undo".to_string(),
            },
            Message::Redo => match self.document.redo() {
                Some(index) => {
                    self.selected = Some(index);
                    self.editing = self
                        .document
                        .paragraph(index)
                        .map(|paragraph| paragraph.text.clone())
                        .unwrap_or_default();
                    self.status = "Redid the edit".to_string();
                }
                None => self.status = "Nothing to redo".to_string(),
            },
            Message::ToggleTheme => self.dark = !self.dark,
            Message::Scrolled(viewport) => {
                self.offset_y = viewport.absolute_offset().y;
                self.viewport_h = viewport.bounds().height;
            }
        }
    }

    fn apply_opened(&mut self, path: Option<PathBuf>) {
        match path {
            Some(path) => match Document::load(&path) {
                Ok(document) => {
                    self.document = document;
                    self.selected = None;
                    self.editing.clear();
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
        let grid = self.grid();
        let editor = self.editor_panel();
        let status = self.status_bar();

        column![menu, toolbar, grid, editor, status]
            .width(Length::Fill)
            .height(Length::Fill)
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

        container(
            column![
                row![
                    text(selected_label).size(13),
                    space::horizontal(),
                    text(format!("{} characters", self.editing.chars().count())).size(12),
                ]
                .spacing(8),
                editor,
                text("Arabic sample (shaping and direction):").size(11),
                text(ARABIC_SAMPLE).size(14),
            ]
            .spacing(6),
        )
        .padding(8)
        .width(Length::Fill)
        .height(Length::Fixed(180.0))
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

/// "hh:mm:ss,fff", the shape the grid shows.
fn time_code_text(time_code: &core::TimeCode) -> String {
    let total = time_code.total_milliseconds();
    let ms = (total % 1000.0) as i64;
    let seconds = (total / 1000.0) as i64 % 60;
    let minutes = (total / 60_000.0) as i64 % 60;
    let hours = (total / 3_600_000.0) as i64;
    format!("{hours:02}:{minutes:02}:{seconds:02},{ms:03}")
}
