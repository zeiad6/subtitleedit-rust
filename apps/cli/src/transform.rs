//! Timing and cleanup transforms for the `convert` command.
//!
//! Mirrors the C# `seconv` options that operate on a loaded subtitle before
//! it is written: `--offset`, `--fps`/`--target-fps`, `--change-speed`,
//! `--adjust-duration`, `--delete-first`, `--delete-last`,
//! `--delete-contains` and `--renumber`. The order follows C#
//! `SubtitleConverter.ApplyTransformsAndSaveAsync`: offset first, then frame
//! rate, speed, duration, deletions, and `--renumber` last so cleanup steps
//! cannot discard the requested start number.
//!
//! # Intentional differences from C# `seconv`
//!
//! - `--fps` is accepted only together with `--target-fps`: Rust writers do
//!   not read a global "current frame rate" at save time, so `--fps` alone
//!   would be a silent no-op. It names the source frame rate for
//!   `--target-fps`; when omitted the source is `general.currentFrameRate`
//!   from `--settings`, or 23.976 (the C# `GeneralSettings` default).
//! - `--fps` and `--target-fps` must be finite and greater than zero, and the
//!   conversion ratio must be representable; C# accepts any double and
//!   silently ignores a non-positive `--target-fps`.

use subtitle_formats::Subtitle;
use subtitle_timing::{
    DisplayTimeLimits, adjust_display_time_seconds, change_frame_rate_whole_milliseconds,
    change_speed_percent, offset_subtitle,
};

use crate::CliError;

/// C# `GeneralSettings.DefaultFrameRate` (`23.976`), the source frame rate
/// for `--target-fps` when neither `--fps` nor `general.currentFrameRate` is
/// set.
pub const DEFAULT_FRAME_RATE: f64 = 23.976;

/// The timing transforms plus the `--settings` overlay values they consume.
///
/// Bundles the three inputs to
/// [`convert_with_transforms`](crate::convert_with_transforms) so callers pass
/// the validated transforms, the display-time limits and the default source
/// frame rate together.
#[derive(Clone, Copy, Debug)]
pub struct ConvertTiming<'a> {
    /// Validated timing and cleanup options.
    pub transforms: &'a ConvertTransforms,
    /// `general.*` display-time limits applied by `--adjust-duration`.
    pub limits: &'a DisplayTimeLimits,
    /// `general.currentFrameRate` from `--settings`, the default source rate
    /// for `--target-fps` when `--fps` is omitted.
    pub settings_frame_rate: Option<f64>,
}

/// The `convert` timing and cleanup options, in raw user units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConvertTransforms {
    /// `--offset`: milliseconds added to every start and end (already parsed
    /// from the `[+|-]hh:mm:ss:ms` spelling).
    pub offset_ms: Option<f64>,
    /// `--fps`: source frame rate for `--target-fps`.
    pub source_fps: Option<f64>,
    /// `--target-fps`: destination frame rate.
    pub target_fps: Option<f64>,
    /// `--change-speed`: percent; 100 is a no-op.
    pub change_speed_percent: Option<f64>,
    /// `--adjust-duration`: milliseconds added to every cue's end.
    pub adjust_duration_ms: Option<i64>,
    /// `--delete-first`: number of leading cues removed.
    pub delete_first: Option<i64>,
    /// `--delete-last`: number of trailing cues removed.
    pub delete_last: Option<i64>,
    /// `--delete-contains`: cues containing this text are removed.
    pub delete_contains: Option<String>,
    /// `--renumber`: number assigned to the first remaining cue.
    pub renumber: Option<i32>,
}

impl ConvertTransforms {
    /// Whether any transform was requested.
    pub fn is_empty(&self) -> bool {
        self.offset_ms.is_none()
            && self.source_fps.is_none()
            && self.target_fps.is_none()
            && self.change_speed_percent.is_none()
            && self.adjust_duration_ms.is_none()
            && self.delete_first.is_none()
            && self.delete_last.is_none()
            && self.delete_contains.is_none()
            && self.renumber.is_none()
    }

    /// Validate the numeric options fail-fast.
    ///
    /// `settings_frame_rate` is `general.currentFrameRate` from `--settings`,
    /// used as the default source rate when `--target-fps` is given without
    /// `--fps`. The error is [`CliError::Usage`] so the CLI exits 2 before
    /// reading or writing any subtitle.
    pub fn validate(&self, settings_frame_rate: Option<f64>) -> Result<(), CliError> {
        if let Some(source) = self.source_fps {
            if !source.is_finite() || source <= 0.0 {
                return Err(CliError::Usage(format!(
                    "--fps must be a finite number greater than 0 (got {source})"
                )));
            }
            if self.target_fps.is_none() {
                return Err(CliError::Usage(
                    "--fps sets the source frame rate for --target-fps; pass --target-fps too"
                        .to_string(),
                ));
            }
        }
        if let Some(target) = self.target_fps {
            if !target.is_finite() || target <= 0.0 {
                return Err(CliError::Usage(format!(
                    "--target-fps must be a finite number greater than 0 (got {target})"
                )));
            }
            let source = self
                .source_fps
                .or(settings_frame_rate)
                .unwrap_or(DEFAULT_FRAME_RATE);
            if !source.is_finite() || source <= 0.0 {
                return Err(CliError::Usage(format!(
                    "the source frame rate must be a finite number greater than 0 (got {source})"
                )));
            }
            let ratio = source / target;
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(CliError::Usage(format!(
                    "frame rate conversion {source} -> {target} is out of range"
                )));
            }
        }
        if let Some(percent) = self.change_speed_percent
            && (!percent.is_finite() || percent <= 0.0)
        {
            return Err(CliError::Usage(format!(
                "--change-speed must be greater than 0 (got {percent})."
            )));
        }
        Ok(())
    }

    /// Apply the selected transforms to `subtitle` in C# `seconv` order.
    ///
    /// Call [`ConvertTransforms::validate`] first; individual engine functions
    /// ignore out-of-range values, so an unvalidated call cannot corrupt
    /// timings with non-finite numbers.
    pub fn apply(
        &self,
        subtitle: &mut Subtitle,
        limits: &DisplayTimeLimits,
        settings_frame_rate: Option<f64>,
    ) {
        // Offset first, before any time-based transform.
        if let Some(offset_ms) = self.offset_ms
            && offset_ms != 0.0
        {
            offset_subtitle(subtitle, offset_ms);
        }

        if let Some(target) = self.target_fps {
            let source = self
                .source_fps
                .or(settings_frame_rate)
                .unwrap_or(DEFAULT_FRAME_RATE);
            change_frame_rate_whole_milliseconds(subtitle, source, target);
        }

        if let Some(percent) = self.change_speed_percent {
            change_speed_percent(subtitle, percent);
        }

        if let Some(adjust_ms) = self.adjust_duration_ms {
            adjust_display_time_seconds(subtitle, adjust_ms as f64 / 1000.0, limits);
        }

        if let Some(count) = self.delete_first {
            delete_first(subtitle, count);
        }
        if let Some(count) = self.delete_last {
            delete_last(subtitle, count);
        }
        if let Some(needle) = &self.delete_contains {
            delete_contains(subtitle, needle);
        }

        // Last, after everything that removes a cue and renumbers from 1.
        if let Some(start) = self.renumber {
            renumber_from(subtitle, start);
        }
    }
}

/// Remove the first `count` cues and renumber from 1, matching
/// `LibSEIntegration.DeleteFirst`. A non-positive count is a no-op (it does
/// not renumber either).
fn delete_first(subtitle: &mut Subtitle, count: i64) {
    if count <= 0 {
        return;
    }
    let remove = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(subtitle.paragraphs.len());
    subtitle.paragraphs.drain(..remove);
    renumber_from(subtitle, 1);
}

/// Remove the last `count` cues and renumber from 1, matching
/// `LibSEIntegration.DeleteLast`. A non-positive count is a no-op.
fn delete_last(subtitle: &mut Subtitle, count: i64) {
    if count <= 0 {
        return;
    }
    let remove = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(subtitle.paragraphs.len());
    let keep = subtitle.paragraphs.len() - remove;
    subtitle.paragraphs.truncate(keep);
    renumber_from(subtitle, 1);
}

/// Remove every cue whose text contains `needle` (ordinal, case-sensitive)
/// and renumber from 1 when anything was removed, matching
/// `LibSEIntegration.DeleteContains`. An empty needle is a no-op.
fn delete_contains(subtitle: &mut Subtitle, needle: &str) {
    if needle.is_empty() {
        return;
    }
    let before = subtitle.paragraphs.len();
    subtitle
        .paragraphs
        .retain(|paragraph| !paragraph.text.contains(needle));
    if subtitle.paragraphs.len() != before {
        renumber_from(subtitle, 1);
    }
}

/// Number the paragraphs from `start`, matching C# `Subtitle.Renumber(int)`.
fn renumber_from(subtitle: &mut Subtitle, start: i32) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = start.wrapping_add(index as i32);
    }
}

/// A malformed `--offset` value, with the C# `OffsetParser` messages.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OffsetError {
    /// The value was empty or whitespace only.
    #[error("Offset is empty.")]
    Empty,
    /// The value did not consist of signed integer time tokens.
    #[error("The offset value '{value}' is invalid.")]
    Invalid {
        /// The original input.
        value: String,
    },
}

/// Parse a C# `seconv` legacy offset string into milliseconds.
///
/// Accepts a plain integer (milliseconds) or colon/comma/period separated
/// integer tokens: 4 tokens are `hh:mm:ss:ms`, 3 are `mm:ss:ms`, 2 are
/// `ss:ms` and 1 is milliseconds. Leading `+`/`-` characters are allowed and
/// each `-` toggles the sign. Empty tokens between separators are ignored,
/// exactly like C# `StringSplitOptions.RemoveEmptyEntries`.
pub fn parse_offset(input: &str) -> Result<f64, OffsetError> {
    if input.trim().is_empty() {
        return Err(OffsetError::Empty);
    }

    let mut rest = input.trim();
    let mut negate = false;
    while let Some(first) = rest.chars().next() {
        if first != '-' && first != '+' {
            break;
        }
        if first == '-' {
            negate = !negate;
        }
        rest = &rest[first.len_utf8()..];
    }
    if rest.is_empty() {
        return Err(OffsetError::Invalid {
            value: input.to_string(),
        });
    }

    if let Some(milliseconds) = try_parse_int(rest) {
        let result = milliseconds as f64;
        return Ok(if negate { -result } else { result });
    }

    let parts: Vec<&str> = rest
        .split([':', ',', '.'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 4 {
        return Err(OffsetError::Invalid {
            value: input.to_string(),
        });
    }

    let mut total_ms = 0.0_f64;
    let mut index = 0usize;
    let mut remaining = parts.len();
    if remaining == 4 {
        let hours = parse_token(parts[index], input)?;
        total_ms += hours as f64 * 3_600_000.0;
        index += 1;
        remaining -= 1;
    }
    if remaining == 3 {
        let minutes = parse_token(parts[index], input)?;
        total_ms += minutes as f64 * 60_000.0;
        index += 1;
        remaining -= 1;
    }
    if remaining == 2 {
        let seconds = parse_token(parts[index], input)?;
        total_ms += seconds as f64 * 1000.0;
        index += 1;
        remaining -= 1;
    }
    if remaining == 1 {
        let milliseconds = parse_token(parts[index], input)?;
        total_ms += milliseconds as f64;
    }

    Ok(if negate { -total_ms } else { total_ms })
}

/// Parse one offset token like C# `int.TryParse(..., NumberStyles.None)`:
/// ASCII digits only, no sign or whitespace, and within `i32` range.
fn try_parse_int(token: &str) -> Option<i32> {
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    token.parse::<i32>().ok()
}

/// Parse one offset token, reporting the original input on failure.
fn parse_token(token: &str, input: &str) -> Result<i32, OffsetError> {
    try_parse_int(token).ok_or_else(|| OffsetError::Invalid {
        value: input.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use subtitle_formats::{Paragraph, TimeCode};

    fn paragraph(number: i32, start_ms: f64, end_ms: f64, text: &str) -> Paragraph {
        Paragraph::new(number, text, TimeCode::new(start_ms), TimeCode::new(end_ms))
    }

    fn subtitle_of(paragraphs: Vec<Paragraph>) -> Subtitle {
        Subtitle::new(paragraphs)
    }

    fn times(subtitle: &Subtitle) -> Vec<(f64, f64)> {
        subtitle
            .paragraphs
            .iter()
            .map(|p| {
                (
                    p.start_time.total_milliseconds,
                    p.end_time.total_milliseconds,
                )
            })
            .collect()
    }

    #[test]
    fn offset_accepts_plain_integers_and_all_token_counts() {
        assert_eq!(parse_offset("500"), Ok(500.0));
        assert_eq!(parse_offset("  250  "), Ok(250.0));
        // 1 token = milliseconds, 2 = ss:ms, 3 = mm:ss:ms, 4 = hh:mm:ss:ms.
        assert_eq!(parse_offset("1:500"), Ok(1500.0));
        assert_eq!(parse_offset("2:03:004"), Ok(123_004.0));
        assert_eq!(parse_offset("1:02:03:004"), Ok(3_723_004.0));
    }

    #[test]
    fn offset_accepts_colon_comma_and_period_separators() {
        assert_eq!(parse_offset("1,250"), Ok(1250.0));
        assert_eq!(parse_offset("1.250"), Ok(1250.0));
        assert_eq!(parse_offset("01:02.500"), Ok(62_500.0));
        // Empty tokens between separators are removed like C# RemoveEmptyEntries.
        assert_eq!(parse_offset("1::500"), Ok(1500.0));
        assert_eq!(parse_offset("1::"), Ok(1.0));
    }

    #[test]
    fn offset_leading_signs_toggle_the_result() {
        assert_eq!(parse_offset("-500"), Ok(-500.0));
        assert_eq!(parse_offset("+500"), Ok(500.0));
        assert_eq!(parse_offset("--500"), Ok(500.0));
        assert_eq!(parse_offset("+-500"), Ok(-500.0));
        assert_eq!(parse_offset("-00:00:01:500"), Ok(-1500.0));
        assert_eq!(parse_offset("+1:250"), Ok(1250.0));
    }

    #[test]
    fn offset_rejects_empty_and_malformed_values_with_csharp_messages() {
        assert_eq!(parse_offset(""), Err(OffsetError::Empty));
        assert_eq!(parse_offset("   "), Err(OffsetError::Empty));
        assert_eq!(
            parse_offset("-"),
            Err(OffsetError::Invalid {
                value: "-".to_string()
            })
        );
        assert_eq!(
            parse_offset("abc"),
            Err(OffsetError::Invalid {
                value: "abc".to_string()
            })
        );
        assert_eq!(
            parse_offset("1:2:3:4:5"),
            Err(OffsetError::Invalid {
                value: "1:2:3:4:5".to_string()
            })
        );
        // Only-empty tokens collapse to no tokens, which is invalid.
        assert_eq!(
            parse_offset("::"),
            Err(OffsetError::Invalid {
                value: "::".to_string()
            })
        );
        assert_eq!(
            parse_offset("1: 2"),
            Err(OffsetError::Invalid {
                value: "1: 2".to_string()
            })
        );
        assert_eq!(
            parse_offset("99999999999"),
            Err(OffsetError::Invalid {
                value: "99999999999".to_string()
            })
        );
        assert_eq!(
            parse_offset("-abc").unwrap_err().to_string(),
            "The offset value '-abc' is invalid."
        );
        assert_eq!(OffsetError::Empty.to_string(), "Offset is empty.");
    }

    #[test]
    fn validation_requires_fps_to_be_paired_with_target_fps() {
        let transforms = ConvertTransforms {
            source_fps: Some(25.0),
            ..ConvertTransforms::default()
        };
        let error = transforms.validate(None).expect_err("fps alone is refused");
        assert!(error.to_string().contains("--target-fps"), "{error}");
    }

    #[test]
    fn validation_rejects_out_of_range_numeric_values() {
        for bad in [0.0, -25.0, f64::NAN, f64::INFINITY] {
            let transforms = ConvertTransforms {
                target_fps: Some(bad),
                ..ConvertTransforms::default()
            };
            assert!(transforms.validate(None).is_err(), "target {bad}");

            let transforms = ConvertTransforms {
                target_fps: Some(25.0),
                source_fps: Some(bad),
                ..ConvertTransforms::default()
            };
            assert!(transforms.validate(None).is_err(), "source {bad}");

            let transforms = ConvertTransforms {
                change_speed_percent: Some(bad),
                ..ConvertTransforms::default()
            };
            assert!(transforms.validate(None).is_err(), "speed {bad}");
        }

        let error = ConvertTransforms {
            change_speed_percent: Some(0.0),
            ..ConvertTransforms::default()
        }
        .validate(None)
        .expect_err("zero speed is refused");
        assert_eq!(
            error.to_string(),
            "--change-speed must be greater than 0 (got 0)."
        );

        let error = ConvertTransforms {
            target_fps: Some(1e300),
            source_fps: Some(1e-300),
            ..ConvertTransforms::default()
        }
        .validate(None)
        .expect_err("out-of-range ratio is refused");
        assert!(error.to_string().contains("out of range"), "{error}");
    }

    #[test]
    fn validation_accepts_valid_combinations() {
        let transforms = ConvertTransforms {
            target_fps: Some(25.0),
            change_speed_percent: Some(125.0),
            adjust_duration_ms: Some(250),
            delete_first: Some(1),
            delete_last: Some(2),
            delete_contains: Some("x".to_string()),
            renumber: Some(10),
            ..ConvertTransforms::default()
        };
        assert!(!transforms.is_empty());
        transforms.validate(None).expect("valid transforms");
        assert!(ConvertTransforms::default().is_empty());
    }

    #[test]
    fn apply_runs_offset_before_the_frame_rate_conversion() {
        let transforms = ConvertTransforms {
            offset_ms: Some(500.0),
            source_fps: Some(25.0),
            target_fps: Some(50.0),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![paragraph(1, 1000.0, 2000.0, "a")]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        // Offset first: [1500, 2500], then 25 -> 50 fps halves to [750, 1250].
        assert_eq!(times(&subtitle), vec![(750.0, 1250.0)]);
    }

    #[test]
    fn apply_uses_settings_frame_rate_then_default_when_fps_is_absent() {
        let transforms = ConvertTransforms {
            target_fps: Some(50.0),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![paragraph(1, 1000.0, 2000.0, "a")]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), Some(25.0));
        assert_eq!(times(&subtitle), vec![(500.0, 1000.0)]);

        // Target equal to the 23.976 default keeps whole-millisecond times.
        let transforms = ConvertTransforms {
            target_fps: Some(DEFAULT_FRAME_RATE),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![paragraph(1, 1000.0, 2000.0, "a")]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        assert_eq!(times(&subtitle), vec![(1000.0, 2000.0)]);
    }

    #[test]
    fn apply_runs_speed_before_duration_adjustment() {
        let transforms = ConvertTransforms {
            change_speed_percent: Some(200.0),
            adjust_duration_ms: Some(500),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![paragraph(1, 1000.0, 2000.0, "a")]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        // 200% -> [500, 1000]; +500 ms -> [500, 1500] (minimum duration bound).
        assert_eq!(times(&subtitle), vec![(500.0, 1500.0)]);
    }

    #[test]
    fn apply_deletes_then_renumbers_from_the_requested_start() {
        let transforms = ConvertTransforms {
            delete_first: Some(1),
            delete_last: Some(1),
            delete_contains: Some("drop".to_string()),
            renumber: Some(10),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![
            paragraph(1, 0.0, 1000.0, "first"),
            paragraph(2, 1000.0, 2000.0, "keep drop me"),
            paragraph(3, 2000.0, 3000.0, "keep one"),
            paragraph(4, 3000.0, 4000.0, "keep two"),
            paragraph(5, 4000.0, 5000.0, "last"),
        ]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(texts, ["keep one", "keep two"]);
        let numbers: Vec<i32> = subtitle.paragraphs.iter().map(|p| p.number).collect();
        assert_eq!(numbers, [10, 11]);
    }

    #[test]
    fn deletions_renumber_from_one_when_no_renumber_is_requested() {
        let transforms = ConvertTransforms {
            delete_last: Some(1),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![
            paragraph(7, 0.0, 1000.0, "a"),
            paragraph(9, 1000.0, 2000.0, "b"),
            paragraph(12, 2000.0, 3000.0, "c"),
        ]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        let numbers: Vec<i32> = subtitle.paragraphs.iter().map(|p| p.number).collect();
        assert_eq!(numbers, [1, 2]);
    }

    #[test]
    fn non_positive_deletions_and_empty_needles_are_no_ops_without_renumbering() {
        for transforms in [
            ConvertTransforms {
                delete_first: Some(0),
                ..ConvertTransforms::default()
            },
            ConvertTransforms {
                delete_first: Some(-2),
                ..ConvertTransforms::default()
            },
            ConvertTransforms {
                delete_last: Some(0),
                ..ConvertTransforms::default()
            },
            ConvertTransforms {
                delete_contains: Some(String::new()),
                ..ConvertTransforms::default()
            },
            ConvertTransforms {
                delete_contains: Some("missing".to_string()),
                ..ConvertTransforms::default()
            },
        ] {
            let mut subtitle = subtitle_of(vec![
                paragraph(5, 0.0, 1000.0, "a"),
                paragraph(6, 1000.0, 2000.0, "b"),
            ]);
            transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
            let numbers: Vec<i32> = subtitle.paragraphs.iter().map(|p| p.number).collect();
            assert_eq!(numbers, [5, 6], "{transforms:?}");
        }
    }

    #[test]
    fn deleting_more_cues_than_exist_empties_the_subtitle() {
        for transforms in [
            ConvertTransforms {
                delete_first: Some(10),
                ..ConvertTransforms::default()
            },
            ConvertTransforms {
                delete_last: Some(10),
                ..ConvertTransforms::default()
            },
        ] {
            let mut subtitle = subtitle_of(vec![
                paragraph(5, 0.0, 1000.0, "a"),
                paragraph(6, 1000.0, 2000.0, "b"),
            ]);
            transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
            assert!(subtitle.paragraphs.is_empty(), "{transforms:?}");
        }
    }

    #[test]
    fn delete_contains_is_case_sensitive_and_ordinal() {
        let transforms = ConvertTransforms {
            delete_contains: Some("Drop".to_string()),
            ..ConvertTransforms::default()
        };
        let mut subtitle = subtitle_of(vec![
            paragraph(1, 0.0, 1000.0, "Drop this"),
            paragraph(2, 1000.0, 2000.0, "drop this"),
            paragraph(3, 2000.0, 3000.0, "keep"),
        ]);
        transforms.apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(texts, ["drop this", "keep"]);
    }

    #[test]
    fn empty_transforms_leave_fractional_times_untouched() {
        let mut subtitle = subtitle_of(vec![paragraph(1, 1000.4, 2000.6, "a")]);
        ConvertTransforms::default().apply(&mut subtitle, &DisplayTimeLimits::default(), None);
        assert_eq!(times(&subtitle), vec![(1000.4, 2000.6)]);
    }
}
