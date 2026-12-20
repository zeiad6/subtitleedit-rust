//! Measure the cost of `validate_with` on documents of several sizes.
//!
//! This is the repeatable measurement D-053 asks for before deciding whether
//! the desktop shell needs to cache validation between renders. Run it in
//! release mode for the number that represents the application:
//!
//! ```text
//! cargo run --release -p subtitle-engine --example validation_cost
//! ```
//!
//! Each size builds a deterministic subtitle with a mix of ordinary cues,
//! two-line cues, HTML-tagged cues and a few violations, so the walk performs
//! the same work a real document does instead of measuring empty strings.

use std::hint::black_box;
use std::time::{Duration, Instant};

use core::{Paragraph, Subtitle, TimeCode};
use subtitle_engine::validation::{ValidationRules, validate_with};

fn sample_subtitle(count: usize) -> Subtitle {
    let texts = [
        "Hello there, general kenobi.",
        "<i>Italic line</i> and plain text",
        "A two-line cue\nwith a second line",
        "This cue is deliberately a little too long to fit on one line",
        "Short",
        "مرحبا بالعالم",
    ];
    let mut paragraphs = Vec::with_capacity(count);
    let mut start = 0.0;
    for index in 0..count {
        let duration = match index % 10 {
            0 => 500.0,   // too short
            1 => 9_500.0, // too long
            _ => 2_000.0,
        };
        let text = texts[index % texts.len()];
        paragraphs.push(Paragraph::new(
            index as i32 + 1,
            text,
            TimeCode::new(start),
            TimeCode::new(start + duration),
        ));
        // Every seventh cue overlaps the next one by a small amount.
        start += if index % 7 == 6 {
            duration - 100.0
        } else {
            duration
        };
    }
    Subtitle::new(paragraphs)
}

fn measure(subtitle: &Subtitle, rules: &ValidationRules, iterations: usize) -> (Duration, f64) {
    let mut best = Duration::MAX;
    let mut total = Duration::ZERO;
    let mut last = 0usize;
    for _ in 0..iterations {
        let started = Instant::now();
        last = black_box(validate_with(black_box(subtitle), rules)).len();
        let elapsed = started.elapsed();
        best = best.min(elapsed);
        total += elapsed;
    }
    assert!(
        last > 0,
        "the sample document must report findings or the walk is not measured"
    );
    (best, total.as_secs_f64() * 1000.0 / iterations as f64)
}

fn main() {
    let rules = ValidationRules::default();
    println!("validate_with cost (default rules), release build:");
    println!(
        "{:>8}  {:>7}  {:>14}  {:>14}",
        "cues", "runs", "best (ms)", "mean (ms)"
    );
    for (count, iterations) in [(1_000usize, 200usize), (10_000, 30), (50_000, 10)] {
        let subtitle = sample_subtitle(count);
        // Warm up so allocation and lazy initialization are not the first run.
        let _ = measure(&subtitle, &rules, 1);
        let (best, mean) = measure(&subtitle, &rules, iterations);
        let findings = validate_with(&subtitle, &rules).len();
        println!(
            "{:>8}  {:>7}  {:>14.3}  {:>14.3}  ({} findings)",
            count,
            iterations,
            best.as_secs_f64() * 1000.0,
            mean,
            findings
        );
    }
}
