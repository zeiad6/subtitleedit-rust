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
mod update_task;
mod workspace;

#[cfg(test)]
mod update_e2e;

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
    if args.iter().any(|arg| arg == "--update-health-check") {
        // Bounded post-install probe used by the updater transaction. It must
        // not open a window or touch the network; it only proves the binary
        // starts, reports its version matches, and can load configuration.
        let config_loaded =
            health_check_config_loaded_at(preferences::preferences_path().as_deref());
        println!("{}", update_health_check_json(config_loaded));
        if !config_loaded {
            return exit_health_check_failed();
        }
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

/// Report a failed `--update-health-check` through a non-zero process exit
/// before any window starts, which is the contract the updater's bounded
/// health probe reads alongside stdout.
#[allow(clippy::disallowed_methods)] // The health-probe CLI must return a non-zero exit code; no UI or parser runs here.
fn exit_health_check_failed() -> iced::Result {
    std::process::exit(1);
}

/// The JSON report printed by `--update-health-check` and validated by the
/// updater's bounded post-install health probe.
fn update_health_check_json(config_loaded: bool) -> String {
    serde_json::json!({
        "status": if config_loaded { "ok" } else { "error" },
        "version": env!("CARGO_PKG_VERSION"),
        "config_loaded": config_loaded,
    })
    .to_string()
}

/// Whether the preferences at `path` can be loaded for the health probe.
///
/// A missing file is a fresh profile and still counts as loaded defaults; a
/// present but unreadable or malformed file fails the probe closed.
fn health_check_config_loaded_at(path: Option<&Path>) -> bool {
    let Some(path) = path else {
        return false;
    };
    match fsutil::read_capped(path, fsutil::MAX_SIDECAR_BYTES) {
        Ok(bytes) => serde_json::from_slice::<preferences::Preferences>(&bytes).is_ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

/// Classify the pending-update marker at start-up, counting a trial launch.
///
/// The durable transaction journal is recovered first so a crash between the
/// two renames, before the marker, or during a rollback is completed before
/// the trial-launch counter runs.
fn startup_state(target: &Path) -> StartupState {
    if updater::transaction::recover_interrupted_update(target).is_err() {
        return StartupState::Boot(None);
    }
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

/// Restore the previous executable for an unconfirmed trial launch.
///
/// A journaled transaction is rolled back through the digest-verified
/// transactional path; a legacy install that only wrote the pending marker
/// falls back to the pre-journal rollback.
fn rollback_previous_installation(target: &Path) -> bool {
    let journal = match updater::transaction::read_update_journal(target) {
        Ok(journal) => journal,
        Err(_) => return false,
    };
    match journal {
        Some(journal) => updater::transaction::rollback_transactional(
            target,
            journal.generation,
            "trial launch was not confirmed before the next start",
            updater::now_unix_seconds(),
        )
        .is_ok(),
        None => updater::rollback_pending_update(target).is_ok(),
    }
}

/// [`rollback_and_relaunch`] with explicit arguments, for tests.
fn rollback_and_relaunch_with(target: &Path, args: &[OsString]) -> bool {
    if !rollback_previous_installation(target) {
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
        "ZeidexSoft Subtitle Edit {}\n\nUsage: subtitle-edit-desktop [FILE]\n\nOpens FILE in the editor, or the empty editor when no file is given.\n\nEnvironment:\n  SUBTITLE_RUST_OPEN_FILE  file to open when no FILE argument is given\n\nOptions:\n  -h, --help                 print this help\n  -V, --version              print the version\n  --update-health-check      print a JSON startup health report and exit",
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

    #[test]
    fn health_check_reports_version_and_config_load_result() {
        let ok = update_health_check_json(true);
        let report = updater::transaction::parse_health_report(&ok, env!("CARGO_PKG_VERSION"))
            .expect("the ok report parses");
        assert_eq!(report.status, "ok");
        assert!(report.config_loaded);
        let failed = update_health_check_json(false);
        assert!(
            updater::transaction::parse_health_report(&failed, env!("CARGO_PKG_VERSION")).is_err(),
            "a failed config load must not satisfy the health contract"
        );

        let directory = tempfile::tempdir().expect("a temp directory");
        let path = directory.path().join("preferences.json");
        assert!(
            health_check_config_loaded_at(Some(&path)),
            "a fresh profile without a config file loads defaults"
        );
        assert!(
            !health_check_config_loaded_at(None),
            "an unresolved config directory fails the probe"
        );
        std::fs::write(&path, b"{ not json").expect("malformed config");
        assert!(
            !health_check_config_loaded_at(Some(&path)),
            "a malformed config file fails the probe"
        );
        let preferences = preferences::Preferences::default();
        preferences.save(&path).expect("save preferences");
        assert!(health_check_config_loaded_at(Some(&path)));
    }

    #[test]
    fn journaled_install_is_adopted_as_a_trial_and_rolled_back_transactionally() {
        let directory = tempfile::tempdir().expect("a temp directory");
        let target = directory.path().join("subtitle-edit-desktop");
        let source = directory.path().join("artifact.bin");
        let old_binary = b"old binary".to_vec();
        let new_binary = b"new binary with new behaviour".to_vec();
        std::fs::write(&target, &old_binary).expect("old binary");
        std::fs::write(&source, &new_binary).expect("new artifact");
        let artifact = updater::Artifact {
            platform: updater::Platform::current().expect("platform"),
            arch: updater::Arch::current().expect("arch"),
            url: "https://example.com/subtitle-edit-desktop".to_string(),
            sha256: updater::sha256_hex(&new_binary),
            size: new_binary.len() as u64,
            archive: String::new(),
        };
        let options = updater::transaction::InstallOptions {
            now_unix: 100,
            verify_health: false,
            ..updater::transaction::InstallOptions::default()
        };
        let journal = updater::transaction::install_transactional(
            &target,
            &source,
            &artifact,
            "0.2.0",
            7,
            &updater::download::CancellationToken::new(),
            &options,
        )
        .expect("transactional install");
        assert_eq!(
            journal.phase,
            updater::transaction::JournalPhase::AwaitingHealth
        );
        assert_eq!(
            fsutil::read_capped(&target, fsutil::MAX_SIDECAR_BYTES).expect("installed"),
            new_binary
        );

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
        assert!(
            rollback_previous_installation(&target),
            "the journaled rollback restores the backup"
        );
        assert_eq!(
            fsutil::read_capped(&target, fsutil::MAX_SIDECAR_BYTES).expect("restored"),
            old_binary
        );
        assert!(!updater::pending_update_path(&target).exists());
        let recovered = updater::transaction::read_update_journal(&target)
            .expect("read journal")
            .expect("journal");
        assert_eq!(
            recovered.phase,
            updater::transaction::JournalPhase::RolledBack
        );
        assert_eq!(recovered.rollback_result.as_deref(), Some("ok"));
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
