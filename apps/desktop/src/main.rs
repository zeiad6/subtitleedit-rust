//! # ZeidexSoft Subtitle Edit — desktop binary
//!
//! The production desktop shell, built on iced after the framework decision in
//! `AUDIT/UI_FRAMEWORK_DECISION.md`.
//!
//! Two ways in:
//!
//! - with no arguments, it opens the empty editor;
//! - with `SUBTITLE_RUST_OPEN_FILE=<path>`, it opens that subtitle file, which
//!   is what a smoke test and a file-association launch both need.

mod app;
mod document;

use app::{DesktopApp, Message};

fn main() -> iced::Result {
    let open_file = std::env::var_os("SUBTITLE_RUST_OPEN_FILE").map(std::path::PathBuf::from);

    iced::application(
        move || DesktopApp::boot(open_file.clone()),
        DesktopApp::update,
        DesktopApp::view,
    )
    .title(DesktopApp::title)
    .theme(DesktopApp::theme)
    .window(window_settings())
    .window_size(iced::Size::new(1280.0, 820.0))
    .antialiasing(true)
    .run()
}

/// The window icon is the checked-in brand export, embedded so an installed
/// binary does not depend on the source tree.
fn window_settings() -> iced::window::Settings {
    let icon = iced::window::icon::from_rgba(
        include_bytes!("../../../assets/branding/logo-64.rgba").to_vec(),
        64,
        64,
    )
    .ok();
    iced::window::Settings {
        icon,
        ..iced::window::Settings::default()
    }
}

/// The shell's subscription: nothing yet.
///
/// The AI panels will need one (download and transcription progress), and the
/// media engine will need another (playback position); the shell reserves the
/// shape rather than adding it before there is something to stream.
fn _reserved_for_subscriptions() -> iced::Subscription<Message> {
    iced::Subscription::none()
}
