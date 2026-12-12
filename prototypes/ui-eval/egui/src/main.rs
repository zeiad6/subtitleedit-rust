// UI framework evaluation prototype — egui 0.38 via eframe (glow renderer).
//
// Demonstrates the four required capabilities:
//   1. scrolling list of 10,000 synthetic subtitle rows (virtualized via
//      ScrollArea::show_rows — only visible rows are built/painted),
//   2. dark/light theme toggle,
//   3. text input pre-filled with Arabic sample text,
//   4. status bar.
//
// Startup instrumentation: prints FIRST_FRAME_MS=<elapsed> once, on the first
// App::ui() call (first frame drawn), measured from the first line of main().
//
// Note: egui 0.38 (2026-12-01) reworked the App trait — `App::update(ctx, …)`
// became `App::ui(&mut self, ui: &mut egui::Ui, …)` — and merged
// TopBottomPanel/SidePanel into `egui::Panel` whose `show` now takes `&mut Ui`
// instead of `&mut Context`. This prototype uses the new API.

use eframe::egui;
use std::io::Write as _;
use std::time::Instant;

const N_ROWS: usize = 10_000;
const ROW_HEIGHT: f32 = 24.0;
const ARABIC_SAMPLE: &str = "مرحبا بالعالم — هذا نص تجربة للترجمة العربية";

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

struct SubtitleApp {
    start: Instant,
    printed: bool,
    frames: u64,
    dark: bool,
    rows: Vec<String>,
    arabic: String,
    selected: Option<usize>,
}

impl SubtitleApp {
    fn new(start: Instant) -> Self {
        Self {
            start,
            printed: false,
            frames: 0,
            dark: true,
            rows: (0..N_ROWS).map(subtitle_row).collect(),
            arabic: ARABIC_SAMPLE.to_string(),
            selected: None,
        }
    }
}

impl eframe::App for SubtitleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.printed {
            self.printed = true;
            println!("FIRST_FRAME_MS={}", self.start.elapsed().as_millis());
            let _ = std::io::stdout().flush();
        }
        // egui does NOT repaint an idle window: with no input and nothing
        // animating, a headless run painted once and stopped. So the paint
        // rate is measured by asking for a repaint every frame, which is the
        // framework's ceiling for this UI - the rate a continuously-animating
        // surface (a playing video's timeline, a live waveform) would get.
        self.frames += 1;
        if self.frames % 60 == 0 {
            println!("PAINT_FRAMES={}", self.frames);
            let _ = std::io::stdout().flush();
        }
        let ctx = ui.ctx().clone();
        ctx.request_repaint();

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .button(if self.dark {
                        "Switch to Light"
                    } else {
                        "Switch to Dark"
                    })
                    .clicked()
                {
                    self.dark = !self.dark;
                    ctx.set_theme(if self.dark {
                        egui::Theme::Dark
                    } else {
                        egui::Theme::Light
                    });
                }
                ui.separator();
                ui.label(format!(
                    "{} rows (virtualized: only visible rows are built)",
                    self.rows.len()
                ));
            });
            ui.add_space(2.0);
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Ready");
                ui.separator();
                ui.label(match self.selected {
                    Some(i) => format!("selected row: {i}"),
                    None => "no selection".to_string(),
                });
                ui.separator();
                ui.label(if self.dark { "theme: dark" } else { "theme: light" });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("egui 0.38 — 10,000-row virtualized list");
                });
            });
            ui.add_space(2.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_sized(
                [ui.available_width(), 0.0],
                egui::TextEdit::singleline(&mut self.arabic),
            );
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, ROW_HEIGHT, self.rows.len(), |ui, range| {
                    for i in range {
                        if ui
                            .selectable_label(self.selected == Some(i), &self.rows[i])
                            .clicked()
                        {
                            self.selected = Some(i);
                        }
                    }
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    let start = Instant::now();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "UI Eval — egui",
        options,
        Box::new(|_cc| Ok(Box::new(SubtitleApp::new(start)))),
    )
}
