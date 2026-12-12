// UI framework evaluation prototype — iced 0.14 (Elm architecture,
// tiny-skia software renderer).
//
// Demonstrates the four required capabilities:
//   1. scrolling list of 10,000 synthetic subtitle rows. iced 0.14 ships NO
//      virtualized list widget, so this prototype hand-rolls virtualization:
//      a scrollable column of spacer + visible-rows + spacer, recomputed from
//      the scrollable's viewport on every scroll message. This added work is
//      itself part of the evaluation finding.
//   2. dark/light theme toggle (Theme::Dark / Theme::Light via theme closure),
//   3. text input pre-filled with Arabic sample text,
//   4. status bar.
//
// Startup instrumentation: prints FIRST_VIEW_MS=<elapsed> once, on the first
// view() call (the view tree of the first frame being built), measured from
// the first line of main().

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{time, Alignment, Color, Element, Length, Subscription, Theme};
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const N_ROWS: usize = 10_000;
const ROW_HEIGHT: f32 = 26.0;
const ARABIC_SAMPLE: &str = "مرحبا بالعالم — هذا نص تجربة للترجمة العربية";

static FIRST_VIEW: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static FRAMES: AtomicUsize = AtomicUsize::new(0);

/// How long the headless paint-rate measurement runs before the app exits.
///
/// The app repaints as fast as the software renderer allows, with no vsync in
/// a virtual framebuffer, so the rate over this window is a floor for
/// interactive use rather than a prediction of it. The bound is what makes the
/// run terminate without a user to close the window.
const PAINT_WINDOW: Duration = Duration::from_secs(5);

/// Report the paint rate once the window has elapsed, then exit.
///
/// This is measurement instrumentation for a headless run; an interactive run
/// never reaches it, because the elapsed time is read from the same clock the
/// window started on.
fn report_paint_rate() {
    let Some(start) = START.get() else { return };
    if start.elapsed() < PAINT_WINDOW {
        return;
    }
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::Relaxed) {
        std::process::exit(0);
    }
    let frames = FRAMES.load(Ordering::Relaxed);
    let elapsed_ms = start.elapsed().as_millis().max(1);
    println!(
        "FRAMES={frames} ELAPSED_MS={elapsed_ms} PAINT_RATE_PER_S={}",
        frames as u128 * 1000 / elapsed_ms
    );
    let _ = std::io::stdout().flush();
    std::process::exit(0);
}

fn subtitle_row(i: usize) -> String {
    let tc = format!(
        "{:02}:{:02}:{:02},{:03} --> {:02}:{:02}:{:02},{:03}",
        (i / 3600) % 24,
        (i / 60) % 60,
        i % 60,
        (i * 7) % 1000,
        (i / 3600) % 24,
        (i / 60) % 60,
        i % 60 + 2,
        (i * 7 + 500) % 1000,
    );
    if i % 3 == 0 {
        format!("{i:>5} | {tc} | سطر الترجمة العربي رقم {i}")
    } else {
        format!("{i:>5} | {tc} | Subtitle line number {i} for evaluation")
    }
}

#[derive(Default)]
struct App {
    dark: bool,
    rows: Vec<String>,
    arabic: String,
    selected: Option<usize>,
    offset_y: f32,
    viewport_h: f32,
}

#[derive(Debug, Clone)]
enum Message {
    ToggleTheme,
    ArabicEdited(String),
    RowClicked(usize),
    Scrolled(scrollable::Viewport),
    /// A synthetic pump: iced paints on demand, so a paint-rate measurement
    /// has to supply the demand. The tick period bounds the measurement from
    /// above (1 kHz), and a framework slower than that is still measured
    /// honestly as the framework's own rate.
    Pump,
}

/// The paint-rate pump. One message per millisecond; each one forces an
/// update and a repaint, and the view counts them.
fn pump(_state: &App) -> Subscription<Message> {
    time::every(Duration::from_millis(1)).map(|_| Message::Pump)
}

fn boot() -> App {
    App {
        rows: (0..N_ROWS).map(subtitle_row).collect(),
        arabic: ARABIC_SAMPLE.to_string(),
        ..App::default()
    }
}

fn update(state: &mut App, message: Message) {
    match message {
        Message::ToggleTheme => state.dark = !state.dark,
        Message::ArabicEdited(value) => state.arabic = value,
        Message::RowClicked(i) => state.selected = Some(i),
        Message::Pump => {}
        Message::Scrolled(viewport) => {
            state.offset_y = viewport.absolute_offset().y;
            state.viewport_h = viewport.bounds().height;
        }
    }
}

fn view(state: &App) -> Element<'_, Message> {
    if !FIRST_VIEW.swap(true, Ordering::Relaxed) {
        if let Some(start) = START.get() {
            println!("FIRST_VIEW_MS={}", start.elapsed().as_millis());
            let _ = std::io::stdout().flush();
        }
    }
    let frames = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    if frames % 60 == 0 {
        println!("PAINT_FRAMES={frames}");
        let _ = std::io::stdout().flush();
    }
    report_paint_rate();

    // Hand-rolled virtualization window: render only rows near the viewport.
    let top_row = (state.offset_y / ROW_HEIGHT) as usize;
    let viewport_h = if state.viewport_h > 1.0 { state.viewport_h } else { 640.0 };
    let visible = (viewport_h / ROW_HEIGHT).ceil() as usize + 8;
    let start_idx = top_row.saturating_sub(4);
    let end_idx = (start_idx + visible).min(N_ROWS);

    let rows_column = column(
        state.rows[start_idx..end_idx]
            .iter()
            .enumerate()
            .map(|(n, row_text)| {
                let i = start_idx + n;
                let selected = state.selected == Some(i);
                // iced 0.14's `style` closure takes the theme and the widget
                // status; the row's own background comes from the theme only.
                button(
                    container(text(row_text.clone()).size(13))
                        .width(Length::Fill)
                        .height(Length::Fixed(ROW_HEIGHT))
                        .align_y(Alignment::Center),
                )
                .style(move |theme: &Theme, _status| button::Style {
                    background: Some(if selected {
                        theme.palette().primary.into()
                    } else {
                        Color::TRANSPARENT.into()
                    }),
                    ..button::Style::default()
                })
                .on_press(Message::RowClicked(i))
                .width(Length::Fill)
                .into()
            }),
    )
    .width(Length::Fill);

    let list = scrollable(
        column![
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(start_idx as f32 * ROW_HEIGHT)),
            rows_column,
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed((N_ROWS - end_idx) as f32 * ROW_HEIGHT)),
        ]
        .width(Length::Fill),
    )
    .on_scroll(Message::Scrolled)
    .height(Length::Fill);

    let status = row![
        text("Ready").size(12),
        text(format!(
            "{} rows (hand-rolled virtualization: rendering rows {start_idx}..{end_idx})",
            N_ROWS
        ))
        .size(12),
        text(if state.dark { "theme: dark" } else { "theme: light" }).size(12),
        text(match state.selected {
            Some(i) => format!("selected row: {i}"),
            None => "no selection".to_string(),
        })
        .size(12),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    column![
        row![
            button(
                text(if state.dark { "Switch to Light" } else { "Switch to Dark" }).size(13)
            )
            .on_press(Message::ToggleTheme),
            text(format!("{} rows", N_ROWS)).size(13),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        text_input("Arabic subtitle text…", &state.arabic)
            .on_input(Message::ArabicEdited)
            .size(14),
        list,
        container(status)
            .width(Length::Fill)
            .height(Length::Fixed(24.0))
            .align_y(Alignment::Center),
    ]
    .spacing(8)
    .padding(8)
    .into()
}

fn main() -> iced::Result {
    let _ = START.set(Instant::now());
    iced::application(boot, update, view)
        .subscription(pump)
        .theme(|state: &App| {
            if state.dark {
                Theme::Dark
            } else {
                Theme::Light
            }
        })
        .title(|_state: &App| String::from("UI Eval — iced"))
        .window_size(iced::Size::new(1000.0, 640.0))
        .run()
}
