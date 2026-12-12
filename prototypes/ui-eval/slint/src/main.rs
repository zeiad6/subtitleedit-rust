// UI framework evaluation prototype — Slint 1.19.1.
//
// The UI lives in ui.slint (declarative); this file wires the model and
// callbacks. Startup instrumentation: prints EVENT_LOOP_FIRST_TICK_MS=<elapsed>
// from a zero-delay timer that fires inside the event loop right after the
// window is shown (proxy for "first frame shown"; Slint's runtime does not
// expose a public first-present callback). Measured from the first line of
// main(), before window creation.

use slint::{ComponentHandle, ModelRc, VecModel};
use std::io::Write as _;
use std::rc::Rc;
use std::time::Instant;

slint::include_modules!();

const N_ROWS: usize = 10_000;

fn subtitle_row(i: usize) -> RowData {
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
    let text = if i % 3 == 0 {
        format!("{i:>5} | {tc} | سطر الترجمة العربي رقم {i}")
    } else {
        format!("{i:>5} | {tc} | Subtitle line number {i} for evaluation")
    };
    RowData { index: i as i32, text: text.into() }
}

fn main() -> Result<(), slint::PlatformError> {
    let start = Instant::now();
    let ui = MainWindow::new()?;

    let rows: Vec<RowData> = (0..N_ROWS).map(subtitle_row).collect();
    ui.set_rows(ModelRc::from(Rc::new(VecModel::from(rows))));

    let handle = ui.as_weak();
    ui.on_row_selected(move |i| {
        let ui = handle.upgrade().unwrap();
        ui.set_selected(i);
    });

    let handle = ui.as_weak();
    ui.on_toggle_theme(move || {
        let ui = handle.upgrade().unwrap();
        let dark = !ui.get_dark();
        ui.set_dark(dark);
        ui.global::<Palette>()
            .set_color_scheme(if dark { ColorScheme::Dark } else { ColorScheme::Light });
    });

    slint::Timer::single_shot(std::time::Duration::from_millis(0), move || {
        println!("EVENT_LOOP_FIRST_TICK_MS={}", start.elapsed().as_millis());
        let _ = std::io::stdout().flush();
    });

    ui.run()
}
