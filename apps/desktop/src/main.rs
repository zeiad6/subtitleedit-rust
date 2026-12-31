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
use std::path::{Path, PathBuf};

use app::DesktopApp;
use updater::PendingUpdate;

/// What the start-up pending-update check decided.
#[derive(Debug)]
enum StartupState {
    /// Boot normally, adopting a first-trial update when one was recorded.
    Boot(Option<PendingUpdate>),
    /// A prior trial launch never confirmed; restore the backup and relaunch.
    Rollback(PendingUpdate),
}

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

    // A pending marker is written by the last install and counted at the
    // first launch. A launch that never confirmed is rolled back and the
    // restored binary relaunched; anything that fails here keeps the current
    // binary running rather than refusing to start.
    let trial = match std::env::current_exe() {
        Ok(exe) => match startup_state(&exe) {
            StartupState::Boot(pending) => pending.map(|pending| (exe, pending)),
            StartupState::Rollback(pending) => {
                if rollback_and_relaunch(&exe) {
                    return Ok(());
                }
                eprintln!(
                    "subtitle-edit-desktop: could not roll back update {} and relaunch the pending update at {}",
                    pending.version,
                    exe.display()
                );
                None
            }
        },
        Err(_) => None,
    };

    let open_file = std::env::var_os("SUBTITLE_RUST_OPEN_FILE")
        .map(PathBuf::from)
        .or_else(|| first_file_argument(&args));

    iced::application(
        move || {
            let mut app = DesktopApp::boot(open_file.clone());
            if let Some((target, pending)) = &trial {
                app.adopt_pending_update_launch(target, pending);
            }
            app
        },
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

/// Classify the pending-update marker at start-up, counting a trial launch.
fn startup_state(target: &Path) -> StartupState {
    match updater::begin_pending_update_launch(target) {
        Ok(updater::PendingUpdateLaunch::None) => StartupState::Boot(None),
        Ok(updater::PendingUpdateLaunch::Trial(pending)) => StartupState::Boot(Some(pending)),
        Ok(updater::PendingUpdateLaunch::NeedsRollback(pending)) => StartupState::Rollback(pending),
        Err(_) => StartupState::Boot(None),
    }
}

/// Restore the previous binary and relaunch it with the same arguments.
///
/// Returns `true` when the restored binary was spawned and this process
/// should exit; `false` when the caller should keep running degraded.
fn rollback_and_relaunch(target: &Path) -> bool {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    rollback_and_relaunch_with(target, &args)
}

/// [`rollback_and_relaunch`] with explicit arguments, for tests.
fn rollback_and_relaunch_with(target: &Path, args: &[OsString]) -> bool {
    if updater::rollback_pending_update(target).is_err() {
        return false;
    }
    std::process::Command::new(target)
        .args(args)
        .spawn()
        .is_ok()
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

    #[test]
    fn startup_without_a_pending_marker_boots_normally() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("subtitle-edit-desktop");
        assert!(matches!(startup_state(&target), StartupState::Boot(None)));
    }

    #[test]
    fn startup_counts_a_trial_launch_and_requests_rollback_on_the_second() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("subtitle-edit-desktop");
        std::fs::write(&target, b"old binary").expect("fixture binary");
        updater::write_pending_update(&target, "0.2.0").expect("marker");
        match startup_state(&target) {
            StartupState::Boot(Some(pending)) => {
                assert_eq!(pending.version, "0.2.0");
                assert_eq!(pending.launch_attempts, 1);
            }
            other => panic!("expected a trial boot, got {other:?}"),
        }
        match startup_state(&target) {
            StartupState::Rollback(pending) => assert_eq!(pending.version, "0.2.0"),
            other => panic!("expected a rollback request, got {other:?}"),
        }
    }

    #[cfg(unix)]
    mod relaunch {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};

        /// Read a tiny file written by the test through the capped reader.
        fn read(path: &Path) -> Vec<u8> {
            fsutil::read_capped(path, fsutil::MAX_SIDECAR_BYTES).expect("read")
        }

        fn read_text(path: &Path) -> String {
            String::from_utf8(read(path)).expect("UTF-8")
        }

        fn script(path: &Path, body: &str) {
            std::fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("script");
            let mut permissions = std::fs::metadata(path)
                .expect("script metadata")
                .permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(path, permissions).expect("make script executable");
        }

        fn wait_for(path: &Path) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !path.exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        #[test]
        fn rollback_relaunches_the_restored_binary_with_its_arguments() {
            let directory = tempfile::tempdir().expect("a temp directory");
            let target = directory.path().join("subtitle-edit-desktop");
            let backup = updater::rollback_backup_path(&target);
            script(&target, "echo new > \"$(dirname \"$0\")/ran-new\"");
            script(
                &backup,
                "printf '%s' \"$1\" > \"$(dirname \"$0\")/ran-old\"",
            );
            updater::write_pending_update(&target, "0.2.0").expect("marker");
            let _ = updater::begin_pending_update_launch(&target).expect("trial launch");
            assert!(matches!(startup_state(&target), StartupState::Rollback(_)));

            assert!(rollback_and_relaunch_with(
                &target,
                &[OsString::from("movie.srt")]
            ));
            let restored = read_text(&target);
            assert!(restored.contains("ran-old"), "{restored}");
            assert!(!updater::pending_update_path(&target).exists());
            assert!(!backup.exists());

            wait_for(&directory.path().join("ran-old"));
            assert_eq!(read_text(&directory.path().join("ran-old")), "movie.srt");
            assert!(!directory.path().join("ran-new").exists());
        }

        #[test]
        fn rollback_reports_failure_when_the_restored_binary_cannot_spawn() {
            let directory = tempfile::tempdir().expect("a temp directory");
            let target = directory.path().join("subtitle-edit-desktop");
            let backup = updater::rollback_backup_path(&target);
            std::fs::write(&target, b"new").expect("target");
            std::fs::write(&backup, b"old").expect("backup");
            updater::write_pending_update(&target, "0.2.0").expect("marker");
            let _ = updater::begin_pending_update_launch(&target).expect("trial launch");

            assert!(!rollback_and_relaunch_with(&target, &[]));
            assert_eq!(read(&target), b"old");
            assert!(!updater::pending_update_path(&target).exists());
        }
    }
}
