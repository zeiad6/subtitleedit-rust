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

/// How many times [`retry_while_text_busy`] re-runs an operation.
pub const TEXT_BUSY_ATTEMPTS: u32 = 8;

/// How long [`retry_while_text_busy`] waits between attempts.
pub const TEXT_BUSY_BACKOFF_MS: u64 = 100;

/// Re-run an operation that a hosted runner's overlay filesystem refused with
/// `ETXTBSY` ("Text file busy").
///
/// A test writes a fake tool script and execs it moments later. On a hosted
/// runner's overlay filesystem that exec can still be refused as text-busy
/// even after the file is synced and closed, which reads as a spawn error
/// rather than the behaviour the test came to prove. The product reports that
/// refusal honestly as a typed error; only a test that needs a real child
/// running retries the transient, and only when the caller's `is_text_busy`
/// classifies it as exactly that. The bound is small so a genuine refusal is
/// still surfaced as one, and every other error passes through untouched.
pub fn retry_while_text_busy<T, E>(
    mut attempt: impl FnMut() -> Result<T, E>,
    is_text_busy: impl Fn(&E) -> bool,
) -> Result<T, E> {
    let mut last_error = None;
    for attempt_index in 0..TEXT_BUSY_ATTEMPTS {
        match attempt() {
            Ok(value) => return Ok(value),
            Err(error) => {
                if !is_text_busy(&error) {
                    return Err(error);
                }
                if attempt_index + 1 < TEXT_BUSY_ATTEMPTS {
                    std::thread::sleep(std::time::Duration::from_millis(TEXT_BUSY_BACKOFF_MS));
                }
                last_error = Some(error);
            }
        }
    }
    Err(last_error.expect("at least one attempt ran"))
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

    #[test]
    fn a_text_busy_refusal_is_retried_until_it_clears() {
        let attempts = std::cell::Cell::new(0);
        let answer = retry_while_text_busy(
            || {
                attempts.set(attempts.get() + 1);
                if attempts.get() < 3 {
                    Err("Text file busy (os error 26)")
                } else {
                    Ok("spawned")
                }
            },
            |message: &&str| message.contains("Text file busy"),
        );
        assert_eq!(answer, Ok("spawned"));
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn a_text_busy_refusal_that_never_clears_is_surfaced_once_bounded() {
        let attempts = std::cell::Cell::new(0);
        let answer = retry_while_text_busy(
            || {
                attempts.set(attempts.get() + 1);
                Err::<(), _>("Text file busy (os error 26)")
            },
            |message: &&str| message.contains("Text file busy"),
        );
        assert_eq!(answer, Err("Text file busy (os error 26)"));
        assert_eq!(attempts.get(), TEXT_BUSY_ATTEMPTS);
    }

    #[test]
    fn any_other_error_passes_through_without_a_retry() {
        let attempts = std::cell::Cell::new(0);
        let answer = retry_while_text_busy(
            || {
                attempts.set(attempts.get() + 1);
                Err::<(), _>("permission denied")
            },
            |message: &&str| message.contains("Text file busy"),
        );
        assert_eq!(answer, Err("permission denied"));
        assert_eq!(attempts.get(), 1);
    }
}
