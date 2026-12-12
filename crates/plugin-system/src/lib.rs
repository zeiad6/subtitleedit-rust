//! # Plugin system
//!
//! Dynamic loading and composition of plugins that extend the subtitle editor's
//! functionality (format readers/writers, processing steps, UI extensions).
//!
//! ## Interface contract
//! - Plugin discovery (scan directories for plugin modules)
//! - Plugin lifecycle (load, initialize, unload)
//! - Trait-based plugin API so new features can be added without modifying the
//!   core codebase

use std::path::{Path, PathBuf};

/// A plugin that adds a new subtitle format (reader/writer).
///
/// Implementors can register new `SubtitleFormat` implementations by placing a
/// shared library or Rust binary that exposes the format plugin traits in a
/// configured plugin directory.
pub trait FormatPlugin: Send + Sync + 'static {
    /// Return the file extensions this plugin handles (without leading dot).
    fn extensions(&self) -> &[String];

    /// Return the human-readable name of the format.
    fn name(&self) -> &str;

    /// Called once when the plugin is loaded, to perform any initialization.
    fn initialize(&mut self) -> Result<(), plugin_error::Error>;

    /// Called when the plugin is being unloaded.
    fn shutdown(&mut self) -> Result<(), plugin_error::Error>;
}

/// Error type for plugin system operations.
pub mod plugin_error {
    /// The plugin binary could not be loaded.
    #[derive(Debug, thiserror::Error)]
    pub enum Error {
        /// The plugin binary could not be loaded (missing, wrong architecture, etc.).
        #[error("Plugin load error: {0}")]
        Load(String),
        /// The plugin initialization failed.
        #[error("Plugin init error: {0}")]
        Initialization(String),
        /// The plugin format was not recognized.
        #[error("Format not recognized: {0}")]
        FormatNotRecognized(String),
    }
}

/// Discover plugin files in a directory.
///
/// Scans the given directory for shared libraries or Rust object files that
/// implement the `FormatPlugin` trait (or other plugin traits). Extraction of a
/// plugin archive is deliberately not part of this function: the hardened
/// extractor runs before discovery so a zip-slip can never reach here.
pub fn discover_plugins(dir: &Path) -> Vec<PathBuf> {
    let mut plugins = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_plugin_file(&path) {
                plugins.push(path);
            }
        }
    }
    plugins
}

/// Whether a path is a loadable plugin artefact on this platform.
fn is_plugin_file(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(extension, "so" | "dll" | "dylib" | "rlib" | "wasm") && path.is_file()
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin directory that exists and is emptied again by the test.
    fn plugin_dir(name: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "subtitle-rust-plugins-{}-{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the plugin directory");
        dir
    }

    #[test]
    fn only_loadable_artefacts_are_plugins() {
        let dir = plugin_dir("artefacts");
        std::fs::write(dir.join("a.so"), "lib").expect("write the plugin");
        std::fs::write(dir.join("a.txt"), "text").expect("write the note");

        let found = discover_plugins(&dir);
        assert_eq!(found, vec![dir.join("a.so")]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_directory_holds_no_plugins() {
        let missing = std::env::temp_dir().join("subtitle-rust-no-such-plugin-dir");
        let _ = std::fs::remove_dir_all(&missing);
        assert!(discover_plugins(&missing).is_empty());
    }

    #[test]
    fn a_plugin_trait_can_be_implemented() {
        struct Stub;
        impl FormatPlugin for Stub {
            fn extensions(&self) -> &[String] {
                &[]
            }
            fn name(&self) -> &str {
                "Stub"
            }
            fn initialize(&mut self) -> Result<(), plugin_error::Error> {
                Ok(())
            }
            fn shutdown(&mut self) -> Result<(), plugin_error::Error> {
                Ok(())
            }
        }

        let mut stub = Stub;
        assert_eq!(stub.name(), "Stub");
        assert!(stub.initialize().is_ok());
        assert!(stub.shutdown().is_ok());
    }
}
