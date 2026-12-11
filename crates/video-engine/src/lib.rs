//! # Video engine
//!
//! Video processing utilities related to subtitle rendering and timing.
//!
//! ## Interface contract
//!
//! - Video frame metadata extraction
//! - Subtitle overlay positioning
//! - Frame-rate conversion utilities matching the C# engine

use crate::core::{Subtitle, Paragraph, TimeCode, error};
use std::fmt;

//! Video resolution descriptor.
//!
//! Matches the width/height metadata that subtitle formats may reference
//! for positioning (e.g. ASS `Resolution` field, TTML `region` geometry).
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
        write!(f, "{width}x{height}", width = self.width, height = self.height)
    }
}

/// Parse a video dimension string (e.g. "1920x1080") into a `Resolution`.
pub fn parse_resolution(s: &str) -> Option<Resolution> {
    let parts: Vec<&str> = s.split('x').collect();
    if parts.len() == 2 {
        let w = parts[0].parse::<u32>().ok()?;
        let h = parts[1].parse::<u32>().ok()?;
        Some(Resolution { width: w, height: h })
    } else {
        None
    }
}

/// Position a subtitle paragraph relative to the video frame.
///
/// This is a skeleton; the C# implementation uses `SubtitlePositionToAssa` and
/// ASSA alignment logic to convert region/margin settings into on-screen positions.
pub fn position_paragraph(_paragraph: &crate::core::Paragraph, _resolution: &Resolution) -> (i32, i32) {
    todo!("Paragraph position calculation not yet implemented")
    (0, 0)
}