//! # Video engine
//!
//! Video processing utilities related to subtitle rendering and timing.
//!
//! ## Interface contract
//! - Video frame metadata extraction
//! - Subtitle overlay positioning
//! - Frame-rate conversion utilities matching the C# engine

use core::Paragraph;
use std::fmt;

/// Video resolution descriptor.
///
/// Matches the width/height metadata that subtitle formats may reference
/// for positioning (e.g. ASS `Resolution` field, TTML `region` geometry).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Resolution {
    /// Create a new resolution.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{width}x{height}",
            width = self.width,
            height = self.height
        )
    }
}

/// Parse a video dimension string (e.g. "1920x1080") into a `Resolution`.
pub fn parse_resolution(s: &str) -> Option<Resolution> {
    let parts: Vec<&str> = s.split('x').collect();
    if parts.len() == 2 {
        let w = parts[0].parse::<u32>().ok()?;
        let h = parts[1].parse::<u32>().ok()?;
        Some(Resolution {
            width: w,
            height: h,
        })
    } else {
        None
    }
}

/// Share of the frame height the default subtitle band sits at.
const DEFAULT_BOTTOM_RATIO: f64 = 0.9;

/// Position a subtitle paragraph relative to the video frame.
///
/// Horizontally the paragraph is centred. Vertically the paragraph's vertical
/// margin is used when it names a pixel offset (as ASS does), otherwise it sits
/// in the bottom band.
///
/// The positions come from the paragraph's own margins, so the function needs no
/// frame: a later wave burns the rendered paragraph in at these coordinates.
pub fn position_paragraph(paragraph: &Paragraph, resolution: &Resolution) -> (i32, i32) {
    let x = resolution.width as i32 / 2;
    let default_y = (resolution.height as f64 * DEFAULT_BOTTOM_RATIO) as i32;
    let y = parse_margin(&paragraph.margin_v)
        .unwrap_or(default_y)
        .clamp(0, resolution.height as i32);

    (x, y)
}

/// Parse a margin such as "10", "10px" or "10pt" into pixels.
fn parse_margin(margin: &str) -> Option<i32> {
    let digits: String = margin
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i32>().ok()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resolution_parses_and_displays() {
        let resolution = parse_resolution("1920x1080").expect("the dimensions parse");
        assert_eq!(resolution, Resolution::new(1920, 1080));
        assert_eq!(resolution.to_string(), "1920x1080");
        assert!(parse_resolution("1920 by 1080").is_none());
    }

    #[test]
    fn a_paragraph_is_centred_at_the_bottom_by_default() {
        let paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        let resolution = Resolution::new(1920, 1080);

        let (x, y) = position_paragraph(&paragraph, &resolution);
        assert_eq!(x, 960);
        assert_eq!(y, 972);
    }

    #[test]
    fn a_stated_margin_moves_the_paragraph() {
        let mut paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        paragraph.margin_v = "40".to_string();
        let resolution = Resolution::new(1920, 1080);

        assert_eq!(position_paragraph(&paragraph, &resolution), (960, 40));
    }

    #[test]
    fn a_margin_past_the_frame_is_clamped() {
        let mut paragraph = core::Paragraph::new(
            1,
            "text",
            core::TimeCode::new(0.0),
            core::TimeCode::new(0.0),
        );
        paragraph.margin_v = "9999".to_string();
        let resolution = Resolution::new(1920, 1080);

        assert_eq!(position_paragraph(&paragraph, &resolution), (960, 1080));
    }
}
