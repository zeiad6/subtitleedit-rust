//! Smoke fuzz target for the core data model.
//!
//! Property under test: every `TimeCode` displays as `HH:MM:SS,mmm` and that
//! display round-trips through a minimal parser back to the same truncated
//! millisecond value. Arbitrary f64 bit patterns must not panic in Display or
//! in the parse path.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 8 {
        return;
    }
    let bits = u64::from_le_bytes(data[0..8].try_into().unwrap());
    let millis = f64::from_bits(bits);
    if !millis.is_finite() {
        return;
    }

    let tc = core::TimeCode::from_millis(millis);
    let rendered = format!("{tc}");
    let reparsed = parse_display(&rendered).expect("displayed time code must re-parse");
    assert_eq!(reparsed, tc.total_milliseconds().trunc());
});

fn parse_display(s: &str) -> Option<f64> {
    let mut parts = s.split(|c| c == ':' || c == ',');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    let millis: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3_600_000.0 + minutes * 60_000.0 + seconds * 1_000.0 + millis)
}