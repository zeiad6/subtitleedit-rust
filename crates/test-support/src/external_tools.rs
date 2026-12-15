//! Decide what a test does when a tool it needs is not installed.
//!
//! Most developers do not have ffmpeg, ffprobe and Tesseract, so the media
//! tests skip when one is absent. CI installs them and promises that the tests
//! run, so it sets [`REQUIRE_EXTERNAL_TOOLS_ENV`] to make the same condition
//! fail the job instead of shrinking it. The decision is a pure function so
//! the policy is tested without depending on the host's `PATH`.

/// The environment variable that turns a missing external tool into a failure.
///
/// Only the exact value `1` enables it. Anything else, including an unset
/// variable, keeps the skip.
pub const REQUIRE_EXTERNAL_TOOLS_ENV: &str = "SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS";

/// What a test should do when a tool it needs cannot run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingTool {
    /// Print the reason and return from the test.
    Skip,
    /// Panic with the reason.
    Fail,
}

/// Choose [`MissingTool::Fail`] only for the exact opt-in value.
#[must_use]
pub fn missing_tool_decision(configured: Option<&str>) -> MissingTool {
    if configured == Some("1") {
        MissingTool::Fail
    } else {
        MissingTool::Skip
    }
}

/// Record why an external-tool test cannot run: fail in strict mode, skip otherwise.
///
/// The reason completes the sentence "skipping the ..."; the existing CI log
/// guard greps for that phrase, so every non-strict skip stays visible.
#[track_caller]
pub fn external_tool_unavailable(reason: &str) {
    let configured = std::env::var(REQUIRE_EXTERNAL_TOOLS_ENV).ok();
    match missing_tool_decision(configured.as_deref()) {
        MissingTool::Fail => panic!("external-tool test cannot run: {reason}"),
        MissingTool::Skip => eprintln!("skipping the {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_mode_is_the_exact_opt_in() {
        assert_eq!(missing_tool_decision(Some("1")), MissingTool::Fail);
        for value in [Some("0"), Some("true"), Some(""), None] {
            assert_eq!(
                missing_tool_decision(value),
                MissingTool::Skip,
                "{value:?} must not enable strict mode"
            );
        }
    }
}
