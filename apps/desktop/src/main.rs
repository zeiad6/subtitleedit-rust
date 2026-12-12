//! # Desktop binary
//!
//! The desktop shell: the window that owns the event loop and forwards user
//! actions to the application service layer. No GUI framework is chosen yet, so
//! the binary starts a session and reports it; the widgets and view models land
//! with the framework decision.

use anyhow::Context;
use application::Application;
use settings::Settings;

fn main() -> anyhow::Result<()> {
    let application = match settings_path() {
        Some(path) => {
            let settings = Settings::load(&path)
                .with_context(|| format!("reading settings from {}", path.display()))?;
            Application::with_settings(settings)
        }
        None => Application::new(),
    };

    println!(
        "{} {} (session with {} paragraphs, offline mode {})",
        application.name(),
        application.version(),
        application.paragraph_count(),
        if application.is_offline() {
            "on"
        } else {
            "off"
        }
    );

    Ok(())
}

/// Where the settings file lives, when the user pointed the shell at one.
///
/// The settings directory is not relocated, matching the C# behaviour; without
/// the variable the session runs on defaults and writes nothing to disk.
fn settings_path() -> Option<std::path::PathBuf> {
    std::env::var_os("SUBTITLE_RUST_SETTINGS").map(std::path::PathBuf::from)
}
