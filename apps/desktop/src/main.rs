//! # ZeidexSoft Subtitle Edit — desktop binary
//!
//! The production desktop shell, built on iced after the framework decision in
//! `AUDIT/UI_FRAMEWORK_DECISION.md`.
//!
//! Ways in:
//!
//! - with no arguments, it opens the empty editor;
//! - with a positional `FILE`, it opens that subtitle file, which is what a
//!   file association or a desktop launcher passes;
//! - with `SUBTITLE_RUST_OPEN_FILE=<path>`, it opens that subtitle file when
//!   no positional argument is given, which is what the smoke tests use;
//! - `--version` / `-V` prints the version and exits, and `--help` / `-h`
//!   prints usage and exits, without opening a window.

mod a11y;
mod app;
mod batch;
mod burn;
mod commands;
mod document;
mod fsutil;
mod media;
mod ocr;
mod preferences;
mod recent;
mod recovery;
mod speech;
mod spell;
mod theme;
mod translate;
mod workspace;

use std::ffi::OsString;
use std::path::PathBuf;

use app::DesktopApp;

fn main() -> iced::Result {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("subtitle-edit-desktop {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return Ok(());
    }

    let open_file = std::env::var_os("SUBTITLE_RUST_OPEN_FILE")
        .map(PathBuf::from)
        .or_else(|| first_file_argument(&args));

    iced::application(
        move || DesktopApp::boot(open_file.clone()),
        DesktopApp::update,
        DesktopApp::view,
    )
    .title(DesktopApp::title)
    .theme(DesktopApp::theme)
    .subscription(DesktopApp::subscription)
    .window(window_settings())
    .window_size(iced::Size::new(1280.0, 820.0))
    .antialiasing(true)
    .default_font(theme::ui_font())
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSans-Medium.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSansArabic-Regular.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSansArabic-Medium.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexSansArabic-SemiBold.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf")[..])
    .font(&include_bytes!("../../../assets/fonts/IBMPlexMono-Medium.ttf")[..])
    .run()
}

/// The first positional argument, which a file association or a terminal
/// launch passes as the subtitle to open. Options are skipped, and everything
/// after `--` is positional so a file name beginning with a dash still opens.
fn first_file_argument(args: &[OsString]) -> Option<PathBuf> {
    let mut positional_only = false;
    for arg in args {
        if positional_only {
            return (!arg.is_empty()).then(|| PathBuf::from(arg));
        }
        if arg == "--" {
            positional_only = true;
            continue;
        }
        if arg.is_empty() || arg.to_string_lossy().starts_with('-') {
            continue;
        }
        return Some(PathBuf::from(arg));
    }
    None
}

fn print_help() {
    println!(
        "ZeidexSoft Subtitle Edit {}\n\nUsage: subtitle-edit-desktop [FILE]\n\nOpens FILE in the editor, or the empty editor when no file is given.\n\nEnvironment:\n  SUBTITLE_RUST_OPEN_FILE  file to open when no FILE argument is given\n\nOptions:\n  -h, --help     print this help\n  -V, --version  print the version",
        env!("CARGO_PKG_VERSION")
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_argument_opens_no_file() {
        assert_eq!(first_file_argument(&args(&[])), None);
    }

    #[test]
    fn file_argument_is_opened() {
        assert_eq!(
            first_file_argument(&args(&["movie.srt"])),
            Some(PathBuf::from("movie.srt"))
        );
    }

    #[test]
    fn options_are_skipped_before_the_file() {
        assert_eq!(
            first_file_argument(&args(&["--verbose", "movie.srt"])),
            Some(PathBuf::from("movie.srt"))
        );
    }

    #[test]
    fn double_dash_lets_a_dashed_name_through() {
        assert_eq!(
            first_file_argument(&args(&["--", "-movie.srt"])),
            Some(PathBuf::from("-movie.srt"))
        );
        assert_eq!(first_file_argument(&args(&["--"])), None);
    }

    #[test]
    fn empty_argument_is_ignored() {
        assert_eq!(
            first_file_argument(&args(&["", "movie.srt"])),
            Some(PathBuf::from("movie.srt"))
        );
    }
}
