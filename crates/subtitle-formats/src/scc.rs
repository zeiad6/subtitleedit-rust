//! Scenarist Closed Captions (`.scc`) reader/writer.
//!
//! SCC is a text file of timecodes and CEA-608 byte pairs: a header line, then
//! lines such as `00:00:01:00<TAB>9420 9420 94ae 94ae c8e5 ec6c ef6f 942f`.
//! The first byte pair of a line takes effect at the line's timecode, and each
//! later pair one frame after it. A pop-on caption is loaded into hidden
//! memory, shown by `942f` (End of Caption), and cleared by `942c` (Erase
//! Displayed Memory). The C# implementation is `ScenaristClosedCaptions`.
//!
//! The reader decodes the CEA-608 basic, special and extended character sets,
//! PAC row breaks, the C# style table's foreground colours and italics, and
//! the C# alignment inference (`{\an1}`-`{\an9}`), then runs the same
//! `FixInvalidItalicTags` cleanup. Rows with no PAC that decode past 32
//! columns are treated as raw CEA-608 data and rejected, with the C#
//! loader's non-caption command rules (`94ae`, duplicate control codes).
//!
//! The writer emits pop-on captions only: PAC row/column positioning from the
//! C# centering formula, mid-row codes for colours and italics, CEA-608
//! extended-character fallbacks, and the C# transliterations (`…`, `Æ`, `œ`,
//! `€`). It drops HTML/SSA tags the C# writer drops and writes the standard
//! 30 fps non-drop or 29.97 drop-frame clock.
//!
//! # Limits and deliberate divergences
//!
//! - Roll-up caption loading is supported for the CEA-608 roll-up commands
//!   (`9425`/`9426`/`94a7`, and the `9427` parity form) together with
//!   carriage return (`94ad`): each carriage return commits the current base
//!   row and emits the visible rolling window (2/3/4 rows). This is a
//!   pragmatic subset, not a full CEA-608 roll-up state machine; paint-on,
//!   base-row positioning nuances and mixed pop-on/roll-up edge cases may
//!   differ from a broadcast decoder and from C# (which does not assemble
//!   roll-up captions).
//! - The non-drop reader reads `:` and `,` labels at 30 frames per second and
//!   refuses `;`. [`ScenaristClosedCaptionsDropFrame`] claims `;` labels on
//!   the 29.97 clock: frames 00 and 01 are skipped at every minute but each
//!   tenth, one frame lasts 1001/30000 s, and labels naming a skipped frame
//!   are refused.
//! - The writer uses the fixed 30 fps and drop-frame clocks instead of C#'s
//!   configurable frame rate. The writer emits pop-on captions only.
//! - A caption is limited to four lines of 32 visible columns (tags ignored).
//!   Longer text is word wrapped. A single word wider than 32 columns, or
//!   text that still needs a fifth line, is refused with an error, where C#
//!   truncates to four 32-column rows. An unencodable character is likewise
//!   refused instead of becoming a space. This refusal is intentional: silent
//!   truncation or space substitution would corrupt caption content.
//! - Adjacent cues with touching boundaries get the C# default 24 ms
//!   `MinimumMillisecondsBetweenLines` gap (the setting is not configurable
//!   here).
//! - A file that never clears its last caption gets a two-second end for that
//!   caption, where the C# loader leaves a zero-length cue.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::NEWLINE;
use crate::{FormatError, SubtitleFormat};

/// The SCC/CEA-608 timecode clock.
const FRAMES_PER_SECOND: u64 = 30;
/// One frame in milliseconds.
const FRAME_MILLISECONDS: f64 = 1000.0 / FRAMES_PER_SECOND as f64;
/// The C# `GeneralSettings.MinimumMillisecondsBetweenLines` default.
const MINIMUM_GAP: f64 = 24.0;

/// Which clock a file's time codes are labels for.
///
/// Both clocks count 30 frames per second nominally; a drop-frame label skips
/// frame values 00 and 01 at every minute except each tenth, so the label
/// tracks wall-clock time at 30000/1001 frames per second.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clock {
    NonDrop,
    DropFrame,
}

impl Clock {
    fn frame_ms(self) -> f64 {
        match self {
            Self::NonDrop => FRAME_MILLISECONDS,
            Self::DropFrame => 1001.0 / FRAMES_PER_SECOND as f64,
        }
    }

    fn parse(self, text: &str) -> Option<f64> {
        let (hms, frames) = text.split_once(';')?;
        if frames.contains(':') || hms.contains(';') {
            return None;
        }
        let frames: u64 = frames.parse().ok()?;
        let mut parts = hms.split(':');
        let hours: u64 = parts.next()?.parse().ok()?;
        let minutes: u64 = parts.next()?.parse().ok()?;
        let seconds: u64 = parts.next()?.parse().ok()?;
        if parts.next().is_some()
            || frames >= FRAMES_PER_SECOND
            || minutes >= 60
            || seconds >= 60
            || hours > 99
        {
            return None;
        }
        // These two frame values do not exist on a drop-frame clock, except at
        // a tenth minute.
        if !minutes.is_multiple_of(10) && frames < 2 {
            return None;
        }
        let total_minutes = hours * 60 + minutes;
        let nominal = (hours * 3_600 + minutes * 60 + seconds) * FRAMES_PER_SECOND + frames;
        let dropped = 2 * (total_minutes - total_minutes / 10);
        let counted = nominal.checked_sub(dropped)?;
        Some(counted as f64 * self.frame_ms())
    }

    fn frame_of(self, milliseconds: f64) -> u64 {
        if !milliseconds.is_finite() || milliseconds <= 0.0 {
            return 0;
        }
        let last = (99 * 3_600 + 59 * 60 + 59) * FRAMES_PER_SECOND + (FRAMES_PER_SECOND - 1);
        let frame = (milliseconds / self.frame_ms()).round() as u64;
        frame.min(last)
    }

    fn timecode(self, frame: u64) -> String {
        match self {
            Self::NonDrop => ScenaristClosedCaptions::format_frame(frame),
            Self::DropFrame => {
                let frame = frame as i64;
                let tens = frame / 17_982;
                let rest = frame % 17_982;
                let counted = frame + 18 * tens + 2 * ((rest - 2) / 1_798);
                let frames = counted % 30;
                let seconds = (counted / 30) % 60;
                let minutes = (counted / 1_800) % 60;
                let hours = counted / 108_000;
                format!("{hours:02}:{minutes:02}:{seconds:02};{frames:02}")
            }
        }
    }
}
/// CEA-608's line limit.
const MAX_LINES: usize = 4;
/// CEA-608's column limit.
const MAX_COLUMNS: usize = 32;
/// The end given to a caption that the file never clears.
const DEFAULT_END_MILLISECONDS: f64 = 2_000.0;

/// The first byte of the PAC for CEA-608 rows 1-15, parity stripped.
const PAC_ROW_CODES: [u8; 15] = [
    0x11, 0x11, 0x12, 0x12, 0x15, 0x15, 0x16, 0x16, 0x17, 0x17, 0x10, 0x13, 0x13, 0x14, 0x14,
];

/// The second byte of the PAC for each four-column group (0, 4, ... 28) and
/// CEA-608 row 1-15, parity stripped. These are the C# `GetCenterCodes`
/// tables; the second byte carries the row's style bits as well as the
/// column, so it is not a simple base plus an offset.
const PAC_COLUMN_CODES: [[u8; 15]; 8] = [
    [
        0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x70, 0x50, 0x50, 0x70, 0x50, 0x70,
    ],
    [
        0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x72, 0x52, 0x52, 0x72, 0x52, 0x72,
    ],
    [
        0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x74, 0x54, 0x54, 0x74, 0x54, 0x74,
    ],
    [
        0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x76, 0x56, 0x56, 0x76, 0x56, 0x76,
    ],
    [
        0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x78, 0x58, 0x58, 0x78, 0x58, 0x78,
    ],
    [
        0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x7a, 0x5a, 0x5a, 0x7a, 0x5a, 0x7a,
    ],
    [
        0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x7c, 0x5c, 0x5c, 0x7c, 0x5c, 0x7c,
    ],
    [
        0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x7e, 0x5e, 0x5e, 0x7e, 0x5e, 0x7e,
    ],
];

/// CEA-608 Preamble Address and mid-row codes, keyed by the raw
/// four-hex-digit word the C# `SccPositionAndStyleTable` carries. The
/// table is the C# reader's `_styleLookup`: only the exact words it
/// lists are table hits; other positioning words fall through to the
/// unknown-PAC branch, as in C#.
const SCC_STYLE_TABLE: [(u16, u8, u8, i8, i8); 634] = [
    (0x1040, 0, 0, 11, 0),
    (0x1041, 0, 1, 11, 0),
    (0x1042, 1, 0, 11, 0),
    (0x1043, 1, 1, 11, 0),
    (0x1044, 2, 0, 11, 0),
    (0x1045, 2, 1, 11, 0),
    (0x1046, 3, 0, 11, 0),
    (0x1047, 3, 1, 11, 0),
    (0x1048, 4, 0, 11, 0),
    (0x1049, 4, 1, 11, 0),
    (0x104a, 5, 0, 11, 0),
    (0x104b, 5, 1, 11, 0),
    (0x104c, 6, 0, 11, 0),
    (0x104d, 6, 1, 11, 0),
    (0x104e, 0, 2, 11, 0),
    (0x104f, 0, 3, 11, 0),
    (0x1051, 0, 1, 11, 0),
    (0x1052, 7, 0, 11, 4),
    (0x1054, 7, 0, 11, 8),
    (0x1057, 7, 1, 11, 12),
    (0x1058, 7, 0, 11, 16),
    (0x105b, 7, 1, 11, 20),
    (0x105d, 7, 1, 11, 24),
    (0x105e, 7, 0, 11, 28),
    (0x10c2, 1, 0, 11, 0),
    (0x10c4, 2, 0, 11, 0),
    (0x10c7, 3, 1, 11, 0),
    (0x10c8, 4, 0, 11, 0),
    (0x10cb, 5, 1, 11, 0),
    (0x10cd, 6, 1, 11, 0),
    (0x10d0, 0, 0, 11, 0),
    (0x10d3, 7, 1, 11, 4),
    (0x10d5, 7, 1, 11, 8),
    (0x10d6, 7, 0, 11, 12),
    (0x10d9, 7, 1, 11, 16),
    (0x10da, 7, 0, 11, 20),
    (0x10dc, 7, 0, 11, 24),
    (0x10df, 7, 1, 11, 28),
    (0x1140, 0, 0, 1, 0),
    (0x1141, 0, 1, 1, 0),
    (0x1142, 1, 0, 1, 0),
    (0x1143, 1, 1, 1, 0),
    (0x1144, 2, 0, 1, 0),
    (0x1145, 2, 1, 1, 0),
    (0x1146, 3, 0, 1, 0),
    (0x1147, 3, 1, 1, 0),
    (0x1148, 4, 0, 1, 0),
    (0x1149, 4, 1, 1, 0),
    (0x114a, 5, 0, 1, 0),
    (0x114b, 5, 1, 1, 0),
    (0x114c, 6, 0, 1, 0),
    (0x114d, 6, 1, 1, 0),
    (0x114e, 0, 2, 1, 0),
    (0x114f, 0, 3, 1, 0),
    (0x1160, 0, 0, 2, 0),
    (0x1161, 0, 1, 2, 0),
    (0x1162, 1, 0, 2, 0),
    (0x1163, 1, 1, 2, 0),
    (0x1164, 2, 0, 2, 0),
    (0x1165, 2, 1, 2, 0),
    (0x1166, 3, 0, 2, 0),
    (0x1167, 3, 1, 2, 0),
    (0x1168, 4, 0, 2, 0),
    (0x1169, 4, 1, 2, 0),
    (0x116a, 5, 0, 2, 0),
    (0x116b, 5, 1, 2, 0),
    (0x116c, 6, 0, 2, 0),
    (0x116d, 6, 1, 2, 0),
    (0x116e, 0, 2, 2, 0),
    (0x116f, 0, 3, 2, 0),
    (0x1240, 0, 0, 3, 0),
    (0x1241, 0, 1, 3, 0),
    (0x1242, 1, 0, 3, 0),
    (0x1243, 1, 1, 3, 0),
    (0x1244, 2, 0, 3, 0),
    (0x1245, 2, 1, 3, 0),
    (0x1246, 3, 0, 3, 0),
    (0x1247, 3, 1, 3, 0),
    (0x1248, 4, 0, 3, 0),
    (0x1249, 4, 1, 3, 0),
    (0x124a, 5, 0, 3, 0),
    (0x124b, 5, 1, 3, 0),
    (0x124c, 6, 0, 3, 0),
    (0x124d, 6, 1, 3, 0),
    (0x124e, 0, 2, 3, 0),
    (0x124f, 0, 3, 3, 0),
    (0x1260, 0, 0, 4, 0),
    (0x1261, 0, 1, 4, 0),
    (0x1262, 1, 0, 4, 0),
    (0x1263, 1, 1, 4, 0),
    (0x1264, 2, 0, 4, 0),
    (0x1265, 2, 1, 4, 0),
    (0x1266, 3, 0, 4, 0),
    (0x1267, 3, 1, 4, 0),
    (0x1268, 4, 0, 4, 0),
    (0x1269, 4, 1, 4, 0),
    (0x126a, 5, 0, 4, 0),
    (0x126b, 5, 1, 4, 0),
    (0x126c, 6, 0, 4, 0),
    (0x126d, 6, 1, 4, 0),
    (0x126e, 0, 2, 4, 0),
    (0x126f, 0, 3, 4, 0),
    (0x1340, 0, 0, 12, 0),
    (0x1341, 0, 1, 12, 0),
    (0x1342, 1, 0, 12, 0),
    (0x1343, 1, 1, 12, 0),
    (0x1344, 2, 0, 12, 0),
    (0x1345, 2, 1, 12, 0),
    (0x1346, 3, 0, 12, 0),
    (0x1347, 3, 1, 12, 0),
    (0x1348, 4, 0, 12, 0),
    (0x1349, 4, 1, 12, 0),
    (0x134a, 5, 0, 12, 0),
    (0x134b, 5, 1, 12, 0),
    (0x134c, 6, 0, 12, 0),
    (0x134d, 6, 1, 12, 0),
    (0x134e, 0, 2, 12, 0),
    (0x134f, 0, 3, 12, 0),
    (0x1351, 0, 1, 12, 0),
    (0x1352, 7, 0, 12, 4),
    (0x1354, 7, 0, 12, 8),
    (0x1357, 7, 1, 12, 12),
    (0x1358, 7, 0, 12, 16),
    (0x135b, 7, 1, 12, 20),
    (0x135d, 7, 1, 12, 24),
    (0x135e, 7, 0, 12, 28),
    (0x1360, 0, 0, 13, 0),
    (0x1361, 0, 1, 13, 0),
    (0x1362, 1, 0, 13, 0),
    (0x1363, 1, 1, 13, 0),
    (0x1364, 2, 0, 13, 0),
    (0x1365, 2, 1, 13, 0),
    (0x1366, 3, 0, 13, 0),
    (0x1367, 3, 1, 13, 0),
    (0x1368, 4, 0, 13, 0),
    (0x1369, 4, 1, 13, 0),
    (0x136a, 5, 0, 13, 0),
    (0x136b, 5, 1, 13, 0),
    (0x136c, 6, 0, 13, 0),
    (0x136d, 6, 1, 13, 0),
    (0x136e, 0, 2, 13, 0),
    (0x136f, 0, 3, 13, 0),
    (0x1370, 0, 0, 13, 0),
    (0x1373, 7, 1, 13, 4),
    (0x1375, 7, 1, 13, 8),
    (0x1376, 7, 0, 13, 12),
    (0x1379, 7, 1, 13, 16),
    (0x137a, 7, 0, 13, 20),
    (0x137c, 7, 0, 13, 24),
    (0x137f, 7, 1, 13, 28),
    (0x13c2, 1, 0, 12, 0),
    (0x13c4, 2, 0, 12, 0),
    (0x13c7, 3, 1, 12, 0),
    (0x13c8, 4, 0, 12, 0),
    (0x13cb, 5, 1, 12, 0),
    (0x13cd, 6, 1, 12, 0),
    (0x13d0, 0, 0, 12, 0),
    (0x13d3, 7, 1, 12, 4),
    (0x13d5, 7, 1, 12, 8),
    (0x13d6, 7, 0, 12, 12),
    (0x13d9, 7, 1, 12, 16),
    (0x13da, 7, 0, 12, 20),
    (0x13dc, 7, 0, 12, 24),
    (0x13df, 7, 1, 12, 28),
    (0x13e3, 1, 1, 13, 0),
    (0x13e5, 2, 1, 13, 0),
    (0x13e6, 3, 0, 13, 0),
    (0x13e9, 4, 1, 13, 0),
    (0x13ea, 5, 0, 13, 0),
    (0x13ec, 6, 0, 13, 0),
    (0x13f1, 0, 1, 13, 0),
    (0x13f2, 7, 0, 13, 4),
    (0x13f4, 7, 0, 13, 8),
    (0x13f7, 7, 1, 13, 12),
    (0x13f8, 7, 0, 13, 16),
    (0x13fb, 7, 1, 13, 20),
    (0x13fd, 7, 1, 13, 24),
    (0x13fe, 7, 0, 13, 28),
    (0x1440, 0, 0, 14, 0),
    (0x1441, 0, 1, 14, 0),
    (0x1442, 1, 0, 14, 0),
    (0x1443, 1, 1, 14, 0),
    (0x1444, 2, 0, 14, 0),
    (0x1445, 2, 1, 14, 0),
    (0x1446, 3, 0, 14, 0),
    (0x1447, 3, 1, 14, 0),
    (0x1448, 4, 0, 14, 0),
    (0x1449, 4, 1, 14, 0),
    (0x144a, 5, 0, 14, 0),
    (0x144b, 5, 1, 14, 0),
    (0x144c, 6, 0, 14, 0),
    (0x144d, 6, 1, 14, 0),
    (0x144e, 0, 2, 14, 0),
    (0x144f, 0, 3, 14, 0),
    (0x1460, 0, 0, 15, 0),
    (0x1461, 0, 1, 15, 0),
    (0x1462, 1, 0, 15, 0),
    (0x1463, 1, 1, 15, 0),
    (0x1464, 2, 0, 15, 0),
    (0x1465, 2, 1, 15, 0),
    (0x1466, 3, 0, 15, 0),
    (0x1467, 3, 1, 15, 0),
    (0x1468, 4, 0, 15, 0),
    (0x1469, 4, 1, 15, 0),
    (0x146a, 5, 0, 15, 0),
    (0x146b, 5, 1, 15, 0),
    (0x146c, 6, 0, 15, 0),
    (0x146d, 6, 1, 15, 0),
    (0x146e, 0, 2, 15, 0),
    (0x146f, 0, 3, 15, 0),
    (0x1540, 0, 0, 5, 0),
    (0x1541, 0, 1, 5, 0),
    (0x1542, 1, 0, 5, 0),
    (0x1543, 1, 1, 5, 0),
    (0x1544, 2, 0, 5, 0),
    (0x1545, 2, 1, 5, 0),
    (0x1546, 3, 0, 5, 0),
    (0x1547, 3, 1, 5, 0),
    (0x1548, 4, 0, 5, 0),
    (0x1549, 4, 1, 5, 0),
    (0x154a, 5, 0, 5, 0),
    (0x154b, 5, 1, 5, 0),
    (0x154c, 6, 0, 5, 0),
    (0x154d, 6, 1, 5, 0),
    (0x154e, 0, 2, 5, 0),
    (0x154f, 0, 3, 5, 0),
    (0x1551, 0, 1, 5, 0),
    (0x1552, 7, 0, 5, 4),
    (0x1554, 7, 0, 5, 8),
    (0x1557, 7, 1, 5, 12),
    (0x1558, 7, 0, 5, 16),
    (0x155b, 7, 1, 5, 20),
    (0x155d, 7, 1, 5, 24),
    (0x155e, 7, 0, 5, 28),
    (0x1560, 0, 0, 6, 0),
    (0x1561, 0, 1, 6, 0),
    (0x1562, 1, 0, 6, 0),
    (0x1563, 1, 1, 6, 0),
    (0x1564, 2, 0, 6, 0),
    (0x1565, 2, 1, 6, 0),
    (0x1566, 3, 0, 6, 0),
    (0x1567, 3, 1, 6, 0),
    (0x1568, 4, 0, 6, 0),
    (0x1569, 4, 1, 6, 0),
    (0x156a, 5, 0, 6, 0),
    (0x156b, 5, 1, 6, 0),
    (0x156c, 6, 0, 6, 0),
    (0x156d, 6, 1, 6, 0),
    (0x156e, 0, 2, 6, 0),
    (0x156f, 0, 3, 6, 0),
    (0x1570, 0, 0, 6, 0),
    (0x1573, 7, 1, 6, 4),
    (0x1575, 7, 1, 6, 8),
    (0x1576, 7, 0, 6, 12),
    (0x1579, 7, 1, 6, 16),
    (0x157a, 7, 0, 6, 20),
    (0x157c, 7, 0, 6, 24),
    (0x157f, 7, 1, 6, 28),
    (0x15c2, 1, 0, 5, 0),
    (0x15c4, 2, 0, 5, 0),
    (0x15c7, 3, 1, 5, 0),
    (0x15c8, 4, 0, 5, 0),
    (0x15cb, 5, 1, 5, 0),
    (0x15cd, 6, 1, 5, 0),
    (0x15d0, 0, 0, 5, 0),
    (0x15d3, 7, 1, 5, 4),
    (0x15d5, 7, 1, 5, 8),
    (0x15d6, 7, 0, 5, 12),
    (0x15d9, 7, 1, 5, 16),
    (0x15da, 7, 0, 5, 20),
    (0x15dc, 7, 0, 5, 24),
    (0x15df, 7, 1, 5, 28),
    (0x15e5, 2, 1, 6, 0),
    (0x15e6, 3, 0, 6, 0),
    (0x15e9, 4, 1, 6, 0),
    (0x15ea, 5, 0, 6, 0),
    (0x15ec, 6, 0, 6, 0),
    (0x15f1, 0, 1, 6, 0),
    (0x15f2, 7, 0, 6, 4),
    (0x15f4, 7, 0, 6, 8),
    (0x15f7, 7, 1, 6, 12),
    (0x15f8, 7, 0, 6, 16),
    (0x15fb, 7, 1, 6, 20),
    (0x15fd, 7, 1, 6, 24),
    (0x15fe, 7, 0, 6, 28),
    (0x1640, 0, 0, 7, 0),
    (0x1641, 0, 1, 7, 0),
    (0x1642, 1, 0, 7, 0),
    (0x1643, 1, 1, 7, 0),
    (0x1644, 2, 0, 7, 0),
    (0x1645, 2, 1, 7, 0),
    (0x1646, 3, 0, 7, 0),
    (0x1647, 3, 1, 7, 0),
    (0x1648, 4, 0, 7, 0),
    (0x1649, 4, 1, 7, 0),
    (0x164a, 5, 0, 7, 0),
    (0x164b, 5, 1, 7, 0),
    (0x164c, 6, 0, 7, 0),
    (0x164d, 6, 1, 7, 0),
    (0x164e, 0, 2, 7, 0),
    (0x164f, 0, 3, 7, 0),
    (0x1651, 0, 1, 7, 0),
    (0x1652, 7, 0, 7, 4),
    (0x1654, 7, 0, 7, 8),
    (0x1657, 7, 1, 7, 12),
    (0x1658, 7, 0, 7, 16),
    (0x165b, 7, 1, 7, 20),
    (0x165d, 7, 1, 7, 24),
    (0x165e, 7, 0, 7, 28),
    (0x1660, 0, 0, 8, 0),
    (0x1661, 0, 1, 8, 0),
    (0x1662, 1, 0, 8, 0),
    (0x1663, 1, 1, 8, 0),
    (0x1664, 2, 0, 8, 0),
    (0x1665, 2, 1, 8, 0),
    (0x1666, 3, 0, 8, 0),
    (0x1667, 3, 1, 8, 0),
    (0x1668, 4, 0, 8, 0),
    (0x1669, 4, 1, 8, 0),
    (0x166a, 5, 0, 8, 0),
    (0x166b, 5, 1, 8, 0),
    (0x166c, 6, 0, 8, 0),
    (0x166d, 6, 1, 8, 0),
    (0x166e, 0, 2, 8, 0),
    (0x166f, 0, 3, 8, 0),
    (0x1670, 0, 0, 8, 0),
    (0x1673, 7, 1, 8, 4),
    (0x1675, 7, 1, 8, 8),
    (0x1676, 7, 0, 8, 12),
    (0x1679, 7, 1, 8, 16),
    (0x167a, 7, 0, 8, 20),
    (0x167c, 7, 0, 8, 24),
    (0x167f, 7, 1, 8, 28),
    (0x16c2, 1, 0, 7, 0),
    (0x16c4, 2, 0, 7, 0),
    (0x16c7, 3, 1, 7, 0),
    (0x16c8, 4, 0, 7, 0),
    (0x16cb, 5, 1, 7, 0),
    (0x16cd, 6, 1, 7, 0),
    (0x16d0, 0, 0, 7, 0),
    (0x16d3, 7, 1, 7, 4),
    (0x16d5, 7, 1, 7, 8),
    (0x16d6, 7, 0, 7, 12),
    (0x16d9, 7, 1, 7, 16),
    (0x16da, 7, 0, 7, 20),
    (0x16dc, 7, 0, 7, 24),
    (0x16df, 7, 1, 7, 28),
    (0x16e3, 1, 1, 8, 0),
    (0x16e5, 2, 1, 8, 0),
    (0x16e6, 3, 0, 8, 0),
    (0x16e9, 4, 1, 8, 0),
    (0x16ea, 5, 0, 8, 0),
    (0x16ec, 6, 0, 8, 0),
    (0x16f1, 0, 1, 8, 0),
    (0x16f2, 7, 0, 8, 4),
    (0x16f4, 7, 0, 8, 8),
    (0x16f7, 7, 1, 8, 12),
    (0x16f8, 7, 0, 8, 16),
    (0x16fb, 7, 1, 8, 20),
    (0x16fd, 7, 1, 8, 24),
    (0x16fe, 7, 0, 8, 28),
    (0x1740, 0, 0, 9, 0),
    (0x1741, 0, 1, 9, 0),
    (0x1742, 1, 0, 9, 0),
    (0x1743, 1, 1, 9, 0),
    (0x1744, 2, 0, 9, 0),
    (0x1745, 2, 1, 9, 0),
    (0x1746, 3, 0, 9, 0),
    (0x1747, 3, 1, 9, 0),
    (0x1748, 4, 0, 9, 0),
    (0x1749, 4, 1, 9, 0),
    (0x174a, 5, 0, 9, 0),
    (0x174b, 5, 1, 9, 0),
    (0x174c, 6, 0, 9, 0),
    (0x174d, 6, 1, 9, 0),
    (0x174e, 0, 2, 9, 0),
    (0x174f, 0, 3, 9, 0),
    (0x1760, 0, 0, 10, 0),
    (0x1761, 0, 1, 10, 0),
    (0x1762, 1, 0, 10, 0),
    (0x1763, 1, 1, 10, 0),
    (0x1764, 2, 0, 10, 0),
    (0x1765, 2, 1, 10, 0),
    (0x1766, 3, 0, 10, 0),
    (0x1767, 3, 1, 10, 0),
    (0x1768, 4, 0, 10, 0),
    (0x1769, 4, 1, 10, 0),
    (0x176a, 5, 0, 10, 0),
    (0x176b, 5, 1, 10, 0),
    (0x176c, 6, 0, 10, 0),
    (0x176d, 6, 1, 10, 0),
    (0x176e, 0, 2, 10, 0),
    (0x176f, 0, 3, 10, 0),
    (0x9120, 0, 0, -1, -1),
    (0x9123, 1, 1, -1, -1),
    (0x9125, 2, 1, -1, -1),
    (0x9126, 3, 0, -1, -1),
    (0x9129, 4, 1, -1, -1),
    (0x912a, 5, 0, -1, -1),
    (0x912c, 6, 0, -1, -1),
    (0x912f, 7, 3, -1, -1),
    (0x9143, 1, 1, 1, 0),
    (0x9145, 2, 1, 1, 0),
    (0x9146, 3, 0, 1, 0),
    (0x9149, 4, 1, 1, 0),
    (0x914a, 5, 0, 1, 0),
    (0x914c, 6, 0, 1, 0),
    (0x9151, 0, 1, 1, 0),
    (0x9152, 7, 0, 1, 4),
    (0x9154, 7, 0, 1, 8),
    (0x9157, 7, 1, 1, 12),
    (0x9158, 7, 0, 1, 16),
    (0x915b, 7, 1, 1, 20),
    (0x915d, 7, 1, 1, 24),
    (0x915e, 7, 0, 1, 28),
    (0x9162, 1, 0, 2, 0),
    (0x9164, 2, 0, 2, 0),
    (0x9167, 3, 1, 2, 0),
    (0x9168, 4, 0, 2, 0),
    (0x916b, 5, 1, 2, 0),
    (0x916d, 6, 1, 2, 0),
    (0x9170, 0, 0, 2, 0),
    (0x9173, 7, 1, 2, 4),
    (0x9175, 7, 1, 2, 8),
    (0x9176, 7, 0, 2, 12),
    (0x9179, 7, 1, 2, 16),
    (0x917a, 7, 0, 2, 20),
    (0x917c, 7, 0, 2, 24),
    (0x917f, 7, 1, 2, 28),
    (0x91a1, 0, 1, -1, -1),
    (0x91a2, 1, 0, -1, -1),
    (0x91a4, 2, 0, -1, -1),
    (0x91a7, 3, 1, -1, -1),
    (0x91a8, 4, 0, -1, -1),
    (0x91ab, 5, 1, -1, -1),
    (0x91ad, 6, 1, -1, -1),
    (0x91ae, 7, 2, -1, -1),
    (0x91c2, 1, 0, 1, 0),
    (0x91c4, 2, 0, 1, 0),
    (0x91c7, 3, 1, 1, 0),
    (0x91c8, 4, 0, 1, 0),
    (0x91cb, 5, 1, 1, 0),
    (0x91cd, 6, 1, 1, 0),
    (0x91d0, 0, 0, 1, 0),
    (0x91d3, 7, 1, 1, 4),
    (0x91d5, 7, 1, 1, 8),
    (0x91d6, 7, 0, 1, 12),
    (0x91d9, 7, 1, 1, 16),
    (0x91da, 7, 0, 1, 20),
    (0x91dc, 7, 0, 1, 24),
    (0x91df, 7, 1, 1, 28),
    (0x91e3, 1, 1, 2, 0),
    (0x91e5, 2, 1, 2, 0),
    (0x91e6, 3, 0, 2, 0),
    (0x91e9, 4, 1, 2, 0),
    (0x91ea, 5, 0, 2, 0),
    (0x91ec, 6, 0, 2, 0),
    (0x91f1, 0, 1, 2, 0),
    (0x91f2, 7, 0, 2, 4),
    (0x91f4, 7, 0, 2, 8),
    (0x91f7, 7, 1, 2, 12),
    (0x91f8, 7, 0, 2, 16),
    (0x91fb, 7, 1, 2, 20),
    (0x91fd, 7, 1, 2, 24),
    (0x91fe, 7, 0, 2, 28),
    (0x9243, 1, 1, 3, 0),
    (0x9245, 2, 1, 3, 0),
    (0x9246, 3, 0, 3, 0),
    (0x9249, 4, 1, 3, 0),
    (0x924a, 5, 0, 3, 0),
    (0x924c, 6, 0, 3, 0),
    (0x9251, 0, 1, 3, 0),
    (0x9252, 7, 0, 3, 4),
    (0x9254, 7, 0, 3, 8),
    (0x9257, 7, 1, 3, 12),
    (0x9258, 7, 0, 3, 16),
    (0x925b, 7, 1, 3, 20),
    (0x925d, 7, 1, 3, 24),
    (0x925e, 7, 0, 3, 28),
    (0x9262, 1, 0, 4, 0),
    (0x9264, 2, 0, 4, 0),
    (0x9267, 3, 1, 4, 0),
    (0x9268, 4, 0, 4, 0),
    (0x926b, 5, 1, 4, 0),
    (0x926d, 6, 1, 4, 0),
    (0x9270, 0, 0, 4, 0),
    (0x9273, 7, 1, 4, 4),
    (0x9275, 7, 1, 4, 8),
    (0x9276, 7, 0, 4, 12),
    (0x9279, 7, 1, 4, 16),
    (0x927a, 7, 0, 4, 20),
    (0x927c, 7, 0, 4, 24),
    (0x927f, 7, 1, 4, 28),
    (0x92c2, 1, 0, 3, 0),
    (0x92c4, 2, 0, 3, 0),
    (0x92c7, 3, 1, 3, 0),
    (0x92c8, 4, 0, 3, 0),
    (0x92cb, 5, 1, 3, 0),
    (0x92cd, 6, 1, 3, 0),
    (0x92d0, 0, 0, 3, 0),
    (0x92d3, 7, 1, 3, 4),
    (0x92d5, 7, 1, 3, 8),
    (0x92d6, 7, 0, 3, 12),
    (0x92d9, 7, 1, 3, 16),
    (0x92da, 7, 0, 3, 20),
    (0x92dc, 7, 0, 3, 24),
    (0x92df, 7, 1, 3, 28),
    (0x92e3, 1, 1, 4, 0),
    (0x92e5, 2, 1, 4, 0),
    (0x92e6, 3, 0, 4, 0),
    (0x92e9, 4, 1, 4, 0),
    (0x92ea, 5, 0, 4, 0),
    (0x92ec, 6, 0, 4, 0),
    (0x92f1, 0, 1, 4, 0),
    (0x92f2, 7, 0, 4, 4),
    (0x92f4, 7, 0, 4, 8),
    (0x92f7, 7, 1, 4, 12),
    (0x92f8, 7, 0, 4, 16),
    (0x92fb, 7, 1, 4, 20),
    (0x92fd, 7, 1, 4, 24),
    (0x92fe, 7, 0, 4, 28),
    (0x9443, 1, 1, 14, 0),
    (0x9445, 2, 1, 14, 0),
    (0x9446, 3, 0, 14, 0),
    (0x9449, 4, 1, 14, 0),
    (0x944a, 5, 0, 14, 0),
    (0x944c, 6, 0, 14, 0),
    (0x9451, 0, 1, 14, 0),
    (0x9452, 7, 0, 14, 4),
    (0x9454, 7, 0, 14, 8),
    (0x9457, 7, 1, 14, 12),
    (0x9458, 7, 0, 14, 16),
    (0x945b, 7, 1, 14, 20),
    (0x945d, 7, 1, 14, 24),
    (0x945e, 7, 0, 14, 28),
    (0x9462, 1, 0, 15, 0),
    (0x9464, 2, 0, 15, 0),
    (0x9467, 3, 1, 15, 0),
    (0x9468, 4, 0, 15, 0),
    (0x946b, 5, 1, 15, 0),
    (0x946d, 6, 1, 15, 0),
    (0x9470, 0, 0, 15, 0),
    (0x9473, 7, 1, 15, 4),
    (0x9475, 7, 1, 15, 8),
    (0x9476, 7, 0, 15, 12),
    (0x9479, 7, 1, 15, 16),
    (0x947a, 7, 0, 15, 20),
    (0x947c, 7, 0, 15, 24),
    (0x947f, 7, 1, 15, 28),
    (0x94a8, 7, 0, -1, -1),
    (0x94c2, 1, 0, 14, 0),
    (0x94c4, 2, 0, 14, 0),
    (0x94c7, 3, 1, 14, 0),
    (0x94c8, 4, 0, 14, 0),
    (0x94cb, 5, 1, 14, 0),
    (0x94cd, 6, 1, 14, 0),
    (0x94d0, 0, 0, 14, 0),
    (0x94d3, 7, 1, 14, 4),
    (0x94d5, 7, 1, 14, 8),
    (0x94d6, 7, 0, 14, 12),
    (0x94d9, 7, 1, 14, 16),
    (0x94da, 7, 0, 14, 20),
    (0x94dc, 7, 0, 14, 24),
    (0x94df, 7, 1, 14, 28),
    (0x94e3, 1, 1, 15, 0),
    (0x94e5, 2, 1, 15, 0),
    (0x94e6, 3, 0, 15, 0),
    (0x94e9, 4, 1, 15, 0),
    (0x94ea, 5, 0, 15, 0),
    (0x94ec, 6, 0, 15, 0),
    (0x94f1, 0, 1, 15, 0),
    (0x94f2, 7, 0, 15, 4),
    (0x94f4, 7, 0, 15, 8),
    (0x94f7, 7, 1, 15, 12),
    (0x94f8, 7, 0, 15, 16),
    (0x94fb, 7, 1, 15, 20),
    (0x94fd, 7, 1, 15, 24),
    (0x94fe, 7, 0, 15, 28),
    (0x9743, 1, 1, 9, 0),
    (0x9745, 2, 1, 9, 0),
    (0x9746, 3, 0, 9, 0),
    (0x9749, 4, 1, 9, 0),
    (0x974a, 5, 0, 9, 0),
    (0x974c, 6, 0, 9, 0),
    (0x9751, 0, 1, 9, 0),
    (0x9752, 7, 0, 9, 4),
    (0x9754, 7, 0, 9, 8),
    (0x9757, 7, 1, 9, 12),
    (0x9758, 7, 0, 9, 16),
    (0x975b, 7, 1, 9, 20),
    (0x975d, 7, 1, 9, 24),
    (0x975e, 7, 0, 9, 28),
    (0x9762, 1, 0, 10, 0),
    (0x9764, 2, 0, 10, 0),
    (0x9767, 3, 1, 10, 0),
    (0x9768, 4, 0, 10, 0),
    (0x976b, 5, 1, 10, 0),
    (0x976d, 6, 1, 10, 0),
    (0x9770, 0, 0, 10, 0),
    (0x9773, 7, 1, 10, 4),
    (0x9775, 7, 1, 10, 8),
    (0x9776, 7, 0, 10, 12),
    (0x9779, 7, 1, 10, 16),
    (0x977a, 7, 0, 10, 20),
    (0x977c, 7, 0, 10, 24),
    (0x977f, 7, 1, 10, 28),
    (0x97c2, 1, 0, 9, 0),
    (0x97c4, 2, 0, 9, 0),
    (0x97c7, 3, 1, 9, 0),
    (0x97c8, 4, 0, 9, 0),
    (0x97cb, 5, 1, 9, 0),
    (0x97cd, 6, 1, 9, 0),
    (0x97d0, 0, 0, 9, 0),
    (0x97d3, 7, 1, 9, 4),
    (0x97d5, 7, 1, 9, 8),
    (0x97d6, 7, 0, 9, 12),
    (0x97d9, 7, 1, 9, 16),
    (0x97da, 7, 0, 9, 20),
    (0x97dc, 7, 0, 9, 24),
    (0x97df, 7, 1, 9, 28),
    (0x97e3, 1, 1, 10, 0),
    (0x97e5, 2, 1, 10, 0),
    (0x97e6, 3, 0, 10, 0),
    (0x97e9, 4, 1, 10, 0),
    (0x97ea, 5, 0, 10, 0),
    (0x97ec, 6, 0, 10, 0),
    (0x97f1, 0, 1, 10, 0),
    (0x97f2, 7, 0, 10, 4),
    (0x97f4, 7, 0, 10, 8),
    (0x97f7, 7, 1, 10, 12),
    (0x97f8, 7, 0, 10, 16),
    (0x97fb, 7, 1, 10, 20),
    (0x97fd, 7, 1, 10, 24),
    (0x97fe, 7, 0, 10, 28),
];

/// One CEA-608 position/style table row: colour index, style bits
/// (underline 1, italic 2), row y and column x (-1 for mid-row codes).
pub(crate) fn style_position(code: &str) -> Option<(u8, u8, i8, i8)> {
    if code.len() != 4 || !code.is_ascii() {
        return None;
    }
    let value = u16::from_str_radix(code, 16).ok()?;
    SCC_STYLE_TABLE
        .binary_search_by_key(&value, |entry| entry.0)
        .ok()
        .map(|index| {
            let entry = SCC_STYLE_TABLE[index];
            (entry.1, entry.2, entry.3, entry.4)
        })
}

/// Scenarist Closed Captions.
#[derive(Debug)]
pub struct ScenaristClosedCaptions;

/// The caption memory and visible caption tracked while loading an SCC file.
struct SccLoadState<'a> {
    subtitle: &'a mut Subtitle,
    loaded_text: Option<String>,
    current: Option<usize>,
    roll_rows: Option<usize>,
    roll_buffer: Vec<String>,
}

impl<'a> SccLoadState<'a> {
    fn new(subtitle: &'a mut Subtitle) -> Self {
        Self {
            subtitle,
            loaded_text: None,
            current: None,
            roll_rows: None,
            roll_buffer: Vec::new(),
        }
    }

    /// Apply one timing control from the current SCC line.
    fn apply_control(&mut self, control: u8, time: f64, displayed: &mut bool) {
        match control {
            0x25 => {
                // Roll-Up 2 Rows.
                self.roll_rows = Some(2);
            }
            0x26 => {
                // Roll-Up 3 Rows.
                self.roll_rows = Some(3);
            }
            0x27 => {
                // Roll-Up 4 Rows (CEA-608 RU4).
                self.roll_rows = Some(4);
            }
            0x2d => {
                // Carriage Return: in roll-up mode this commits the base row and
                // scrolls the visible window up.
                if self.roll_rows.is_some() {
                    *displayed = true;
                    self.display_roll_up(time);
                }
            }
            0x2f => {
                // End of Caption: the hidden pop-on caption is shown.
                *displayed = true;
                self.display(time);
            }
            0x2c => {
                // Erase Displayed Memory: the visible caption ends.
                self.erase_displayed(time);
            }
            _ => {}
        }
    }

    /// Show a roll-up caption: the newly decoded text becomes the bottom row
    /// of the rolling window and the visible caption is replaced.
    fn display_roll_up(&mut self, time: f64) {
        let Some(rows) = self.roll_rows else {
            return;
        };
        let Some(text) = self.loaded_text.take() else {
            return;
        };
        let line = text.trim().to_string();
        if line.is_empty() {
            return;
        }
        self.finish_current(time);
        self.roll_buffer.push(line);
        while self.roll_buffer.len() > rows {
            self.roll_buffer.remove(0);
        }
        // Keep one alignment tag for the whole rolling caption instead of
        // repeating the same `{\anN}` prefix on every row.
        let alignment = self.roll_buffer.first().and_then(|line| {
            let rest = line.strip_prefix("{\\an")?;
            let (level, _) = rest.split_once('}')?;
            Some(format!("{{\\an{level}}}"))
        });
        let mut joined = String::new();
        for (index, line) in self.roll_buffer.iter().enumerate() {
            if index > 0 {
                joined.push_str(NEWLINE);
                match &alignment {
                    Some(tag) => joined.push_str(line.strip_prefix(tag).unwrap_or(line)),
                    None => joined.push_str(line),
                }
            } else {
                joined.push_str(line);
            }
        }
        let start = TimeCode::new(time);
        self.subtitle
            .paragraphs
            .push(Paragraph::new(0, joined, start, start));
        self.current = Some(self.subtitle.paragraphs.len() - 1);
    }

    /// Show the caption in non-displayed memory.
    fn display(&mut self, time: f64) {
        self.finish_current(time);
        if let Some(text) = self.loaded_text.take() {
            let start = TimeCode::new(time);
            self.subtitle
                .paragraphs
                .push(Paragraph::new(0, text, start, start));
            self.current = Some(self.subtitle.paragraphs.len() - 1);
        }
    }

    /// End the visible caption at `time`.
    fn finish_current(&mut self, time: f64) {
        if let Some(current) = self.current {
            let paragraph = &mut self.subtitle.paragraphs[current];
            if paragraph.end_time.total_milliseconds() <= paragraph.start_time.total_milliseconds()
            {
                paragraph.end_time = TimeCode::new(time);
            }
        }
    }

    /// Clear the visible caption at `time`.
    fn erase_displayed(&mut self, time: f64) {
        if let Some(current) = self.current.take() {
            self.subtitle.paragraphs[current].end_time = TimeCode::new(time);
        }
        if self.roll_rows.is_some() {
            self.roll_buffer.clear();
        }
    }
}

impl ScenaristClosedCaptions {
    /// Parse `hh:mm:ss:ff`; `,` is accepted before the frame field.
    fn parse_timecode(text: &str) -> Option<f64> {
        // The C# non-drop regex is `[:,]`: a semicolon is the drop-frame
        // separator and belongs to the drop-frame clock, not here.
        let mut fields = text.split([':', ',']);
        let hours: u64 = fields.next()?.parse().ok()?;
        let minutes: u64 = fields.next()?.parse().ok()?;
        let seconds: u64 = fields.next()?.parse().ok()?;
        let frames: u64 = fields.next()?.parse().ok()?;
        if fields.next().is_some()
            || hours > 99
            || minutes >= 60
            || seconds >= 60
            || frames >= FRAMES_PER_SECOND
        {
            return None;
        }
        let total_seconds = hours * 3_600 + minutes * 60 + seconds;
        Some(total_seconds as f64 * 1000.0 + frames as f64 * FRAME_MILLISECONDS)
    }

    /// Parse a timed line into its time and whitespace-separated byte pairs.
    ///
    /// The payload is lowercased like the C# `payload.ToLowerInvariant()` so
    /// dictionary and control-code lookups can compare directly.
    fn parse_line(line: &str, clock: Clock) -> Option<(f64, Vec<String>)> {
        let line = line.trim();
        let split = line.find(char::is_whitespace)?;
        let (time, payload) = line.split_at(split);
        let time = match clock {
            Clock::NonDrop => Self::parse_timecode(time.trim())?,
            Clock::DropFrame => Clock::DropFrame.parse(time.trim())?,
        };
        let payload = payload.trim().to_lowercase();
        let parts: Vec<String> = payload.split_whitespace().map(str::to_string).collect();
        if !parts.iter().any(|part| Self::word_bytes(part).is_some()) {
            return None;
        }
        Some((time, parts))
    }

    /// The two bytes of a four-hex-digit SCC word, parity bit included.
    fn word_bytes(word: &str) -> Option<[u8; 2]> {
        if word.len() != 4 || !word.is_ascii() {
            return None;
        }
        let first = u8::from_str_radix(word.get(0..2)?, 16).ok()?;
        let second = u8::from_str_radix(word.get(2..4)?, 16).ok()?;
        Some([first, second])
    }

    /// The control byte of a CEA-608 command pair, with parity stripped.
    ///
    /// PACs share the `0x14` first byte but use a position byte, so they are
    /// excluded by requiring the command range.
    fn control(word: &str) -> Option<u8> {
        let [first, second] = Self::word_bytes(word)?;
        let first = first & 0x7f;
        let second = second & 0x7f;
        (first == 0x14 && (0x20..=0x2f).contains(&second)).then_some(second)
    }

    /// True when a word repeats the one before it; the repeat is the 608
    /// redundancy copy and must not be applied twice.
    fn is_repeat(parts: &[String], index: usize) -> bool {
        index > 0 && parts[index - 1] == parts[index]
    }

    /// Decode one SCC line's text with the C# `GetSccText` style, alignment
    /// and character handling.
    fn decode_text(parts: &[String]) -> String {
        let mut y: i32 = 0;
        let mut x: i32 = -1;
        let mut sb = String::new();
        let mut italic_on = false;
        let mut font_on = false;
        let mut k = 0usize;
        let mut alignment = String::new();
        while k < parts.len() {
            let part = &parts[k];
            if part.len() == 4 && part.is_ascii() {
                k = Self::decode_word(
                    parts,
                    k,
                    &mut sb,
                    &mut y,
                    &mut x,
                    &mut italic_on,
                    &mut font_on,
                    &mut alignment,
                );
            } else {
                k += 1;
            }
        }
        Self::finish_decoded(sb, alignment, x, font_on)
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_word(
        parts: &[String],
        k: usize,
        sb: &mut String,
        y: &mut i32,
        x: &mut i32,
        italic_on: &mut bool,
        font_on: &mut bool,
        alignment: &mut String,
    ) -> usize {
        let mut k = k;
        let part = &parts[k];
        if matches!(
            part.as_str(),
            "94ae" | "9420" | "94ad" | "9426" | "9425" | "9427" | "94a7" | "9429"
        ) {
            return k + 1;
        }
        if part == "9229" && k + 1 < parts.len() && parts[k + 1] == "9229" && sb.ends_with('\'') {
            sb.pop();
            sb.push('’');
            return k + 2;
        }
        if k + 2 < parts.len() {
            let key = format!("{} {} {}", part, parts[k + 1], parts[k + 2]);
            if let Some(letter) = crate::scc_letters::get_letter_from_code(&key) {
                sb.push_str(letter);
                return k + 3;
            }
        }
        if k + 1 < parts.len() {
            let key = format!("{} {}", part, parts[k + 1]);
            if let Some(letter) = crate::scc_letters::get_letter_from_code(&key) {
                sb.push_str(letter);
                return k + 2;
            }
        }
        if (part.starts_with('9') || part.starts_with('8'))
            && k + 1 < parts.len()
            && parts[k + 1] == *part
        {
            k += 1;
        }
        if let Some((color, style, cp_y, cp_x)) = style_position(part) {
            Self::apply_style(
                sb, y, x, italic_on, font_on, alignment, color, style, cp_y, cp_x,
            );
            return k + 1;
        }
        Self::decode_unknown(parts, k, sb, x, italic_on)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_style(
        sb: &mut String,
        y: &mut i32,
        x: &mut i32,
        italic_on: &mut bool,
        font_on: &mut bool,
        alignment: &mut String,
        color: u8,
        style: u8,
        cp_y: i8,
        cp_x: i8,
    ) {
        if !sb.trim().is_empty()
            && cp_y > 0
            && *y >= 0
            && i32::from(cp_y) > *y
            && !sb.ends_with(NEWLINE)
        {
            sb.push_str(NEWLINE);
        }
        if cp_y > 0 {
            *y = i32::from(cp_y);
        }
        *x = i32::from(cp_x);
        if *y < 4 {
            *alignment = "{\\an8}".to_string();
        }
        if (7..=9).contains(y) {
            *alignment = "{\\an5}".to_string();
        }
        if let Some(name) = match color {
            1 => Some("Green"),
            2 => Some("Blue"),
            3 => Some("Cyan"),
            4 => Some("Red"),
            5 => Some("Yellow"),
            6 => Some("Magenta"),
            _ => None,
        } {
            if *font_on {
                sb.push_str("</font>");
            }
            sb.push_str("<font color=\"");
            sb.push_str(name);
            sb.push_str("\">");
            *font_on = true;
        } else if color == 0 && *font_on {
            sb.push_str("</font>");
            *font_on = false;
        }
        if (style & 2) == 2 && !*italic_on {
            sb.push_str("<i>");
            *italic_on = true;
        } else if style == 0 && *italic_on {
            sb.push_str("</i>");
            *italic_on = false;
        }
    }

    fn decode_unknown(
        parts: &[String],
        mut k: usize,
        sb: &mut String,
        x: &mut i32,
        italic_on: &mut bool,
    ) -> usize {
        let part = &parts[k];
        match part.as_str() {
            "97a1" => {
                *x += 1;
            }
            "97a2" => {
                *x += 2;
            }
            "9723" => {
                *x += 3;
            }
            "9440" | "94e0" => {
                if !sb.ends_with(NEWLINE) {
                    sb.push_str(NEWLINE);
                }
            }
            "2c75" | "2cf2" | "2c6f" | "2c6e" | "2c6d" | "2c6c" | "2c6b" | "2c6a" | "2c69"
            | "2c68" | "2c67" | "2c66" | "2c65" | "2c64" | "2c63" | "2c62" | "2c61" => {
                if let Some(letter) = crate::scc_letters::get_letter_from_code(&part[2..4]) {
                    sb.push_str(letter);
                }
            }
            "2c52" | "2c94" => {}
            "91ae" | "912f" => {
                if !*italic_on {
                    sb.push_str("<i>");
                    *italic_on = true;
                }
            }
            "9120" => {
                if *italic_on {
                    sb.push_str("</i>");
                    *italic_on = false;
                }
            }
            _ => return Self::decode_unknown_default(parts, k, sb, italic_on),
        }
        k += 1;
        k
    }

    fn decode_unknown_default(
        parts: &[String],
        k: usize,
        sb: &mut String,
        italic_on: &mut bool,
    ) -> usize {
        let part = &parts[k];
        if crate::scc_html::is_preamble_address_code(part) {
            if !sb.is_empty() && !sb.ends_with(NEWLINE) {
                sb.push_str(NEWLINE);
            }
            let italic = crate::scc_html::is_italic_preamble_address_code(part);
            if italic && !*italic_on {
                sb.push_str("<i>");
                *italic_on = true;
            } else if !italic && *italic_on {
                sb.push_str("</i>");
                *italic_on = false;
            }
            return k + 1;
        }
        if k + 1 < parts.len()
            && crate::scc_html::is_control_code_first_byte(&part[2..4])
            && parts[k + 1].ends_with("80")
            && let Some(head) = parts[k + 1].get(..2)
        {
            let joined_key = format!("{}{}", &part[2..4], head);
            if let Some(joined) = crate::scc_letters::get_letter_from_code(&joined_key) {
                if let Some(first_letter) = crate::scc_letters::get_letter_from_code(&part[..2]) {
                    sb.push_str(first_letter);
                }
                sb.push_str(joined);
                return k + 2;
            }
        }
        if let Some(result) = crate::scc_letters::get_letter_from_code(part) {
            sb.push_str(result);
            return k + 1;
        }
        if let Some(first_letter) = crate::scc_letters::get_letter_from_code(&part[..2]) {
            sb.push_str(first_letter);
        }
        let second_part = format!("{}80", &part[2..4]);
        if k + 2 < parts.len() {
            let key = format!("{} {} {}", second_part, parts[k + 1], parts[k + 2]);
            if let Some(letter) = crate::scc_letters::get_letter_from_code(&key) {
                sb.push_str(letter);
                return k + 3;
            }
        }
        if k + 1 < parts.len() {
            let key = format!("{} {}", second_part, parts[k + 1]);
            if let Some(letter) = crate::scc_letters::get_letter_from_code(&key) {
                sb.push_str(letter);
                return k + 2;
            }
        }
        if let Some(letter) = crate::scc_letters::get_letter_from_code(&part[2..4]) {
            sb.push_str(letter);
        }
        k + 1
    }

    fn finish_decoded(sb: String, mut alignment: String, x: i32, font_on: bool) -> String {
        let mut left_align = false;
        let mut right_align = false;
        if x >= 0 {
            let trimmed = sb.trim();
            let last_line = crate::text::split_lines(trimmed)
                .last()
                .cloned()
                .unwrap_or_default();
            let stripped = crate::scc_html::remove_html_tags(&last_line, false);
            if !stripped.is_empty() {
                let len = stripped.encode_utf16().count();
                if len < 25 {
                    if x < 2 {
                        left_align = true;
                    } else if x as usize + len > 30 {
                        right_align = true;
                    }
                }
            }
        }
        if alignment == "{\\an8}" && left_align {
            alignment = "{\\an7}".to_string();
        } else if alignment == "{\\an8}" && right_align {
            alignment = "{\\an9}".to_string();
        } else if alignment == "{\\an5}" && left_align {
            alignment = "{\\an4}".to_string();
        } else if alignment == "{\\an5}" && right_align {
            alignment = "{\\an6}".to_string();
        } else if alignment.is_empty() && left_align {
            alignment = "{\\an1}".to_string();
        } else if alignment.is_empty() && right_align {
            alignment = "{\\an3}".to_string();
        }
        let mut res = sb.replace("<i></i>", "").replace("</i><i>", "");
        if font_on {
            res.push_str("</font>");
        }
        res = res.replace("\n</font>", "</font>\n");
        res = res
            .replace("  ", " ")
            .replace("  ", " ")
            .replace("\n ", "\n");
        res = res.trim().to_string();
        if res.contains("<i>") && !res.contains("</i>") {
            res.push_str("</i>");
        }
        format!(
            "{alignment}{}",
            crate::scc_html::fix_invalid_italic_tags(&res)
        )
    }

    /// Apply the odd parity CEA-608 uses to a seven-bit byte.
    fn with_parity(byte: u8) -> u8 {
        let byte = byte & 0x7f;
        if byte.count_ones().is_multiple_of(2) {
            byte | 0x80
        } else {
            byte
        }
    }

    /// The PAC that puts `text` on `line_number` of `total_lines`, centred
    /// on the four-column grid the C# `GetCenterCodes` uses.
    ///
    /// Returns the codes with the trailing space C# includes; the style
    /// marker cells in `text` count towards its width, as they do in C#.
    fn center_codes(
        text: &str,
        line_number: usize,
        total_lines: usize,
        top_align: bool,
        left_align: bool,
        right_align: bool,
        vertical_center: bool,
    ) -> String {
        let mut row = 14i32 - (total_lines as i32 - line_number as i32);
        if top_align {
            row = line_number as i32;
        } else if vertical_center {
            row = 6 - total_lines as i32 / 2 + line_number as i32;
        }
        let row = row.clamp(0, 14) as usize;
        let text_length = text.encode_utf16().count() as i32;
        let mut left = (MAX_COLUMNS as i32 - text_length) / 2;
        if left_align {
            left = 0;
        } else if right_align {
            left = MAX_COLUMNS as i32 - text_length;
        }
        if left < 0 {
            left = 0;
        }
        let column_rest = (left % 4) as usize;
        let column = (left - left % 4) as usize;
        let group = (column / 4).min(PAC_COLUMN_CODES.len() - 1);
        let code = format!(
            "{:02x}{:02x}",
            Self::with_parity(PAC_ROW_CODES[row]),
            Self::with_parity(PAC_COLUMN_CODES[group][row])
        );

        match column_rest {
            1 => format!("{code} {code} 97a1 97a1 "),
            2 => format!("{code} {code} 97a2 97a2 "),
            3 => format!("{code} {code} 9723 9723 "),
            _ => format!("{code} {code} "),
        }
    }

    /// CEA-608 has no code for a few characters that common text uses. The C#
    /// writer replaces them with their ASCII spelling before measuring lines;
    /// do the same rather than refusing a caption over an ellipsis.
    fn transliterate(text: &str) -> String {
        text.replace('…', "...")
            .replace('Æ', "AE")
            .replace('æ', "ae")
            .replace('Œ', "OE")
            .replace('œ', "oe")
            .replace('€', "EUR")
    }

    /// Visible width of a line as C# measures it: tags and `{\...}` blocks
    /// removed, counted in UTF-16 code units.
    fn visible_width(line: &str) -> usize {
        crate::scc_html::remove_html_tags(line, true)
            .encode_utf16()
            .count()
    }

    /// Split and, when needed, word wrap a cue into CEA-608 lines.
    fn wrap_lines(text: &str, cue: usize) -> Result<Vec<String>, FormatError> {
        let transliterated = Self::transliterate(text);
        let normalized = crate::text::remove_ssa_tags(&transliterated, false, false)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let explicit: Vec<String> = normalized
            .lines()
            .map(|line| line.trim_end().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        if explicit.is_empty() {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} has no text for an SCC caption",
                cue + 1
            )));
        }
        if explicit.len() <= MAX_LINES
            && explicit
                .iter()
                .all(|line| Self::visible_width(line) <= MAX_COLUMNS)
        {
            return Ok(explicit);
        }

        let mut lines = Vec::new();
        let mut current = String::new();
        for word in normalized.split_whitespace() {
            let width = Self::visible_width(word);
            if width > MAX_COLUMNS {
                return Err(FormatError::SerializeFailed(format!(
                    "cue {} has a word {width} columns wide; CEA-608 allows {MAX_COLUMNS}",
                    cue + 1
                )));
            }
            if current.is_empty() {
                current.push_str(word);
            } else if Self::visible_width(&format!("{current} {word}")) <= MAX_COLUMNS {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        if lines.len() > MAX_LINES {
            return Err(FormatError::SerializeFailed(format!(
                "cue {} needs {} lines; CEA-608 allows {MAX_LINES}",
                cue + 1,
                lines.len()
            )));
        }
        Ok(lines)
    }

    fn flush_scc_code(sb: &mut String, code: &str) {
        sb.push_str(code);
        sb.push(' ');
        if code.starts_with('9') || code.starts_with('8') {
            sb.push_str(code);
            sb.push(' ');
        }
    }

    fn encode_prepared_line(
        prepared: &str,
        style_codes: &[String],
        sb: &mut String,
        cue: usize,
    ) -> Result<(), FormatError> {
        let text = crate::scc_letters::insert_extended_char_fallbacks(prepared);
        let chars: Vec<char> = text.chars().collect();
        let (mut i, mut style_idx) = (0usize, 0usize);
        let mut code = String::new();
        while i < chars.len() {
            let mut new_code;
            if chars[i] == crate::scc_style::STYLE_MARKER {
                new_code = style_codes
                    .get(style_idx)
                    .cloned()
                    .unwrap_or_else(|| "9120".to_string());
                style_idx += 1;
            } else if chars[i] == '’' {
                if code.len() == 4 {
                    Self::flush_scc_code(sb, &code);
                    code.clear();
                }
                if code.is_empty() {
                    code.push_str("80");
                }
                if code.len() == 2 {
                    code.push_str("a7");
                    sb.push_str(&code);
                    sb.push(' ');
                }
                code = "9229".to_string();
                new_code = String::new();
            } else {
                let Some(found) = crate::scc_letters::get_code_from_char(chars[i]) else {
                    return Err(FormatError::SerializeFailed(format!(
                        "cue {} contains {:?}, which CEA-608 cannot carry",
                        cue + 1,
                        chars[i]
                    )));
                };
                new_code = found.to_string();
            }
            if code.len() == 2 && new_code.len() == 4 {
                code.push_str("80");
            }
            if code.len() == 4 {
                Self::flush_scc_code(sb, &code);
                code.clear();
            }
            if code.len() == 2 && new_code.len() == 2 {
                code.push_str(&new_code);
                new_code.clear();
            }
            if (new_code.len() == 4 || new_code.len() == 2) && code.is_empty() {
                code = new_code;
            } else if new_code.len() > 4 {
                if code.len() == 2 {
                    code.push_str("80");
                }
                if code.len() == 4 {
                    Self::flush_scc_code(sb, &code);
                    code.clear();
                }
                sb.push_str(new_code.trim_end());
                sb.push(' ');
            }
            i += 1;
        }
        if code.len() == 2 {
            code.push_str("80");
        }
        if code.len() == 4 {
            sb.push_str(&code);
            if code.starts_with('9') || code.starts_with('8') {
                sb.push(' ');
                sb.push_str(&code);
            }
        }
        Ok(())
    }

    /// Encode a cue's text as PACs, mid-row style codes and CEA-608 words.
    fn encode_caption(text: &str, cue: usize) -> Result<String, FormatError> {
        let lines = Self::wrap_lines(text, cue)?;
        let total = lines.len();
        let top = text.starts_with("{\\an7}")
            || text.starts_with("{\\an8}")
            || text.starts_with("{\\an9}");
        let left = text.starts_with("{\\an7}")
            || text.starts_with("{\\an4}")
            || text.starts_with("{\\an1}");
        let right = text.starts_with("{\\an9}")
            || text.starts_with("{\\an6}")
            || text.starts_with("{\\an3}");
        let vcenter = text.starts_with("{\\an4}")
            || text.starts_with("{\\an5}")
            || text.starts_with("{\\an6}");
        let mut style = crate::scc_style::SccStyle::new();
        let mut style_codes: Vec<String> = Vec::new();
        let mut codes = String::new();
        for (index, line) in lines.iter().enumerate() {
            style_codes.clear();
            let prepared = crate::scc_style::replace_style_tags_with_mid_row_codes(
                line.trim(),
                &mut style,
                &mut style_codes,
            );
            if !codes.is_empty() {
                codes.push(' ');
            }
            codes.push_str(&Self::center_codes(
                &prepared,
                index + 1,
                total,
                top,
                left,
                right,
                vcenter,
            ));
            Self::encode_prepared_line(&prepared, &style_codes, &mut codes, cue)?;
        }
        Ok(codes.trim().to_string())
    }

    /// Format a frame as `hh:mm:ss:ff`.
    fn format_frame(frame: u64) -> String {
        let seconds = frame / FRAMES_PER_SECOND;
        let frames = frame % FRAMES_PER_SECOND;
        format!(
            "{:02}:{:02}:{:02}:{:02}",
            seconds / 3_600,
            seconds / 60 % 60,
            seconds % 60,
            frames
        )
    }

    /// Append one timed code line and the blank line after it.
    fn append_line(output: &mut String, clock: Clock, frame: u64, codes: &str) {
        output.push_str(&clock.timecode(frame));
        output.push('\t');
        output.push_str(codes);
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);
    }

    /// Keep a loaded time inside the displayable range.
    fn clamp_time(milliseconds: f64) -> f64 {
        if !milliseconds.is_finite() {
            return 0.0;
        }
        milliseconds.clamp(0.0, TimeCode::MAX_TIME_CODE_TOTAL_MILLIS)
    }

    /// Give every paragraph a positive end. Adjacent paragraphs lose the
    /// C# loader's default 24 ms gap (`MinimumMillisecondsBetweenLines`)
    /// when that still leaves the previous caption positive.
    fn finish_timing(paragraphs: &mut [Paragraph]) {
        for index in 0..paragraphs.len() {
            let start = paragraphs[index].start_time.total_milliseconds();
            let end = paragraphs[index].end_time.total_milliseconds();
            if end <= start {
                let next = paragraphs
                    .get(index + 1)
                    .map(|paragraph| paragraph.start_time.total_milliseconds())
                    .filter(|next| *next > start)
                    .unwrap_or(start + DEFAULT_END_MILLISECONDS);
                paragraphs[index].end_time = TimeCode::new(Self::clamp_time(next));
            }
        }
        for index in 0..paragraphs.len().saturating_sub(1) {
            let end = paragraphs[index].end_time.total_milliseconds();
            let start = paragraphs[index].start_time.total_milliseconds();
            let next_start = paragraphs[index + 1].start_time.total_milliseconds();
            if (end - next_start).abs() < 0.01 && end - MINIMUM_GAP > start {
                paragraphs[index].end_time = TimeCode::new(end - MINIMUM_GAP);
            }
        }
    }
    /// Decode an SCC document on the given clock.
    pub(crate) fn load_with(
        subtitle: &mut Subtitle,
        lines: &[String],
        clock: Clock,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let mut state = SccLoadState::new(subtitle);
        let mut timed_lines = 0usize;
        let mut had_header = false;

        for line in lines {
            let trimmed = line.trim();
            if trimmed.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || trimmed.to_ascii_lowercase().starts_with("scenarist_scc")
            {
                had_header = true;
                continue;
            }
            let Some((line_time, parts)) = Self::parse_line(line, clock) else {
                continue;
            };
            timed_lines += 1;

            let mut text = Self::decode_text(&parts);
            if !text.trim().is_empty()
                && !crate::scc_html::has_preamble_address_code(&parts)
                && crate::scc_html::any_line_too_long(&text)
            {
                text.clear();
            }
            if !text.trim().is_empty() {
                state.loaded_text = Some(text.clone());
            }

            let mut displayed = false;
            for (index, part) in parts.iter().enumerate() {
                if Self::is_repeat(&parts, index) {
                    continue;
                }
                let Some(control) = Self::control(part) else {
                    continue;
                };
                let time = Self::clamp_time(line_time + index as f64 * clock.frame_ms());
                state.apply_control(control, time, &mut displayed);
            }
            if !displayed && text.trim().is_empty() && parts.iter().any(|part| part == "94ae") {
                state.loaded_text = None;
            }
        }

        Self::finish_timing(&mut state.subtitle.paragraphs);
        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }

        if subtitle.paragraphs.is_empty() && !had_header {
            return Err(FormatError::LoadFailed(if timed_lines == 0 {
                "no SCC header or timed caption line".to_string()
            } else {
                "no pop-on caption was displayed".to_string()
            }));
        }
        Ok(())
    }

    /// Encode an SCC document on the given clock.
    pub(crate) fn write_with(subtitle: &Subtitle, clock: Clock) -> Result<String, FormatError> {
        let mut output = String::from("Scenarist_SCC V1.0");
        output.push_str(NEWLINE);
        output.push_str(NEWLINE);

        // One byte pair is sent per frame, so everything is scheduled on a
        // frame grid. A caption is loaded into non-displayed memory while the
        // previous one is still on screen, flipped by 942f, then cleared by
        // 942c; the C# writer keeps a cursor of the first unused frame and the
        // frame of the clear still owed to the previous caption.
        let mut cursor = 0u64;
        let mut pending_clear: Option<u64> = None;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let caption = Self::encode_caption(&paragraph.text, index)?;
            let load = format!("94ae 94ae 9420 9420 {caption}");
            let load_length = load.split_whitespace().count() as u64;
            let start = clock.frame_of(paragraph.start_time.total_milliseconds());
            let end = clock.frame_of(paragraph.end_time.total_milliseconds());
            let start_frame = start.max(cursor);

            // No room for the pending clear before this caption is flipped on
            // screen: the flip replaces the displayed caption anyway.
            if pending_clear.is_some_and(|clear| clear + 2 > start_frame) {
                pending_clear = None;
            }

            let load_start = start_frame.saturating_sub(load_length + 2).max(cursor);
            let load_end = if pending_clear.is_none_or(|clear| load_start >= clear + 2) {
                if let Some(clear) = pending_clear.take() {
                    Self::append_line(&mut output, clock, clear, "942c 942c");
                }
                Self::append_line(&mut output, clock, load_start, &load);
                load_start + load_length
            } else {
                // The previous caption is cleared while this one loads: send
                // the load first, before the clear. A load is never split.
                let clear = pending_clear.expect("checked above");
                let early_start = clear.saturating_sub(load_length).max(cursor);
                Self::append_line(&mut output, clock, early_start, &load);
                let mut load_end = early_start + load_length;
                let clear_frame = clear.max(load_end);
                if clear_frame + 2 <= start_frame {
                    Self::append_line(&mut output, clock, clear_frame, "942c 942c");
                    load_end = clear_frame + 2;
                }
                load_end
            };

            let display = start_frame.max(load_end);
            Self::append_line(&mut output, clock, display, "942f 942f");
            cursor = display + 2;
            pending_clear = Some(end.max(cursor));
        }

        if let Some(clear) = pending_clear {
            Self::append_line(&mut output, clock, clear, "942c 942c");
        }
        Ok(output)
    }
}

impl SubtitleFormat for ScenaristClosedCaptions {
    fn extension(&self) -> &str {
        "scc"
    }

    fn name(&self) -> &str {
        "Scenarist Closed Captions"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        // A `;` time code is the drop-frame variant's file. This reader stays
        // first so it remains the `.scc` writer, so it must hand those files
        // over explicitly.
        let has_drop_line = lines.iter().any(|line| {
            line.contains(';')
                && ScenaristClosedCaptions::parse_line(line, Clock::DropFrame).is_some()
        });
        if has_drop_line {
            return false;
        }
        let has_header = lines.iter().any(|line| {
            let line = line.trim();
            line.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || line.to_ascii_lowercase().starts_with("scenarist_scc")
        });
        if has_header {
            return true;
        }
        file_name.to_ascii_lowercase().ends_with(".scc")
            && lines
                .iter()
                .filter(|line| Self::parse_line(line, Clock::NonDrop).is_some())
                .count()
                > 0
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        Self::load_with(subtitle, lines, Clock::NonDrop)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Self::write_with(subtitle, Clock::NonDrop)
    }
}

/// Scenarist SCC written on the 29.97 drop-frame clock.
///
/// The C# subclass only flips a flag; the separator before the frame field is
/// the on-disk difference: `;` means the labels skip 00 and 01 at every minute
/// but the tenth. It registers before the non-drop reader, which accepts `;`
/// as a separator and would otherwise claim these files.
#[derive(Debug)]
pub struct ScenaristClosedCaptionsDropFrame;

impl ScenaristClosedCaptionsDropFrame {
    /// A drop-frame file carries at least one decodable `;` time code.
    pub fn detects(lines: &[String], file_name: &str) -> bool {
        let has_drop_line = lines.iter().any(|line| {
            line.contains(';')
                && ScenaristClosedCaptions::parse_line(line, Clock::DropFrame).is_some()
        });
        if !has_drop_line {
            return false;
        }
        let has_header = lines.iter().any(|line| {
            let line = line.trim();
            line.eq_ignore_ascii_case("Scenarist_SCC V1.0")
                || line.to_ascii_lowercase().starts_with("scenarist_scc")
        });
        has_header || file_name.to_ascii_lowercase().ends_with(".scc")
    }
}

impl SubtitleFormat for ScenaristClosedCaptionsDropFrame {
    fn extension(&self) -> &str {
        "scc"
    }

    fn name(&self) -> &str {
        "Scenarist Closed Captions Drop Frame"
    }

    fn is_mine(&self, lines: &[String], file_name: &str) -> bool {
        Self::detects(lines, file_name)
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        ScenaristClosedCaptions::load_with(subtitle, lines, Clock::DropFrame)
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        ScenaristClosedCaptions::write_with(subtitle, Clock::DropFrame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample() -> Subtitle {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Hello, world!",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        subtitle
    }

    #[test]
    fn a_pop_on_caption_is_decoded_with_its_display_time() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c8e5 ec6c ef80 942f 942f\n\n\
            00:00:03:00\t942c 942c\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "sample.scc")
            .expect("the caption loads");

        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "{\\an1}Hello");
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1000.0 + 9.0 * FRAME_MILLISECONDS
        );
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn a_second_caption_ends_at_its_clear_and_a_missing_clear_gets_an_end() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c1c2 942f 942f\n\n\
            00:00:02:00\t942c 942c\n\n\
            00:00:03:00\t9420 9420 94ae 94ae 9470 9470 43c4 942f 942f\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "sample.scc")
            .expect("both captions load");

        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "{\\an1}AB");
        assert_eq!(subtitle.paragraphs[1].text, "{\\an1}CD");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
        assert!(
            subtitle.paragraphs[1].end_time.total_milliseconds()
                > subtitle.paragraphs[1].start_time.total_milliseconds(),
            "a caption the file never clears still gets a positive end"
        );
    }

    #[test]
    fn preamble_rows_become_line_breaks() {
        let source = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9420 9420 94ae 94ae 94d0 94d0 c1c2 9470 9470 43c4 942f 942f\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(source), "rows.scc")
            .expect("the two-row caption loads");
        assert_eq!(subtitle.paragraphs[0].text, "{\\an1}AB\nCD");
    }

    #[test]
    fn special_and_extended_characters_decode_and_round_trip() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Café à la carte ¡Sí!",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the accented line writes");
        assert!(written.contains("Scenarist_SCC V1.0"));

        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "round.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Café à la carte ¡Sí!");
        assert_eq!(reread.paragraphs[0].start_time.total_milliseconds(), 1000.0);
        assert_eq!(reread.paragraphs[0].end_time.total_milliseconds(), 3000.0);
    }

    #[test]
    fn ascii_characters_cea_608_reassigns_use_their_extended_codes() {
        let text = r#"* \ ^ _ { | } ~"#;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            text,
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the ASCII line writes");
        // `{` is 0x7b in ASCII, but 0x7b decodes as `ç` in CEA-608, so the
        // writer must not send the raw byte for any reassigned character.
        assert!(!written.contains("7b80"), "no raw `{{` byte: {written}");

        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "ascii.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, text);
    }

    #[test]
    fn the_csharp_centering_pacs_are_reproduced() {
        assert_eq!(
            ScenaristClosedCaptions::center_codes("AB", 1, 2, false, false, false, false),
            "94d6 94d6 9723 9723 "
        );
        assert_eq!(
            ScenaristClosedCaptions::center_codes("AB", 2, 2, false, false, false, false),
            "9476 9476 9723 9723 "
        );
    }

    #[test]
    fn the_writer_transliterates_characters_cea_608_cannot_carry() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Wait… Æsir œuvre €5",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the transliterated line writes");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "translit.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, "Wait... AEsir oeuvre EUR5");
    }

    #[test]
    fn a_multiline_caption_round_trips_through_its_pacs() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "First line\nSecond line",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));

        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the two-line caption writes");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "lines.scc")
            .expect("the written file loads");
        assert_eq!(reread.paragraphs[0].text, "First line\nSecond line");
    }

    #[test]
    fn detection_requires_the_header_or_the_extension() {
        let header = lines("Scenarist_SCC V1.0\n");
        assert!(ScenaristClosedCaptions.is_mine(&header, "empty.scc"));
        assert!(ScenaristClosedCaptions.is_mine(&header, "empty.txt"));

        let body = lines("00:00:01:00\t9420 9420 94ae 94ae 9470 9470 c1c2 942f 942f\n");
        assert!(ScenaristClosedCaptions.is_mine(&body, "headerless.scc"));
        assert!(!ScenaristClosedCaptions.is_mine(&body, "headerless.srt"));

        let srt = lines("1\n00:00:01,000 --> 00:00:02,000\nHello\n");
        assert!(!ScenaristClosedCaptions.is_mine(&srt, "sample.srt"));
        assert!(!ScenaristClosedCaptions.is_mine(&srt, "sample.scc"));
    }

    #[test]
    fn a_broken_timecode_is_not_a_timed_line() {
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:99:00\t942f 942f", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:30\t942f 942f", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:00\thello", Clock::NonDrop).is_none()
        );
        assert!(
            ScenaristClosedCaptions::parse_line("00:00:01:00\t942f 942f", Clock::NonDrop).is_some()
        );
    }

    #[test]
    fn the_non_drop_clock_refuses_the_drop_frame_separator() {
        // The C# base regex is `[:,]`. Accepting `;` here made this reader
        // claim drop-frame files and become their writer.
        assert_eq!(ScenaristClosedCaptions::parse_timecode("00:00:01;15"), None);
        assert_eq!(
            ScenaristClosedCaptions::parse_timecode("00:00:01,15"),
            Some(1500.0)
        );
    }

    #[test]
    fn an_unsupported_character_is_refused_instead_of_dropped() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "مرحبا",
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        let error = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect_err("Arabic has no CEA-608 encoding");
        assert!(
            error.to_string().contains("CEA-608"),
            "the error names the character set: {error}"
        );
    }

    #[test]
    fn an_overlong_word_is_refused_and_long_text_is_wrapped() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "x".repeat(MAX_COLUMNS + 1),
            TimeCode::new(1000.0),
            TimeCode::new(3000.0),
        ));
        assert!(
            ScenaristClosedCaptions
                .to_text(&subtitle, String::new())
                .is_err(),
            "a word wider than the row is refused"
        );

        subtitle.paragraphs[0].text = "word ".repeat(20).trim_end().to_string();
        let written = ScenaristClosedCaptions
            .to_text(&subtitle, String::new())
            .expect("the long text wraps");
        let mut reread = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut reread, &lines(&written), "wrapped.scc")
            .expect("the wrapped file loads");
        let lines = reread.paragraphs[0].text.lines().count();
        assert!(lines <= MAX_LINES, "the writer respects the line limit");
        assert!(
            reread.paragraphs[0]
                .text
                .lines()
                .all(|line| line.chars().count() <= MAX_COLUMNS)
        );
    }

    #[test]
    fn the_written_header_and_pacs_match_the_format_shape() {
        let written = ScenaristClosedCaptions
            .to_text(&sample(), String::new())
            .expect("the sample writes");
        assert!(written.starts_with("Scenarist_SCC V1.0\n\n"));
        let timed = written
            .lines()
            .find(|line| line.starts_with("00:"))
            .expect("a timed line is written");
        assert!(timed.contains("94ae 94ae 9420 9420"));
        assert!(!timed.contains("942f 942f"), "the display is its own line");
        assert!(written.contains("\t942f 942f\n"));
        assert!(written.contains("\t942c 942c\n"));
    }
    #[test]
    fn drop_frame_labels_that_do_not_exist_are_refused() {
        // A minute that is not a tenth skips frame values 00 and 01.
        assert!(Clock::DropFrame.parse("00:01:00;00").is_none());
        assert!(Clock::DropFrame.parse("00:01:00;01").is_none());
        assert!(Clock::DropFrame.parse("00:01:00;02").is_some());
        // Every tenth minute keeps them.
        assert!(Clock::DropFrame.parse("00:10:00;00").is_some());
        // The label must carry the separator this clock is defined by.
        assert!(Clock::DropFrame.parse("00:00:01:00").is_none());
    }

    #[test]
    fn every_valid_drop_frame_label_round_trips_through_milliseconds() {
        let labels = [
            "00:00:00;00",
            "00:00:59;29",
            "00:01:00;02",
            "00:09:59;29",
            "00:10:00;00",
            "00:59:59;29",
            "01:00:00;00",
            "09:59:59;29",
            "10:00:00;00",
        ];
        for label in labels {
            let millis = Clock::DropFrame.parse(label).expect(label);
            let frame = Clock::DropFrame.frame_of(millis);
            assert_eq!(Clock::DropFrame.timecode(frame), label, "{label}");
        }
    }

    #[test]
    fn one_hour_of_drop_frame_labels_is_one_hour_of_wall_clock() {
        // 01:00:00;00 counts 107_892 frames, which at 30000/1001 is within a
        // few milliseconds of one hour: the 108 labels the drop skips are
        // exactly the frames that the slower clock does not use. Reading the
        // label as a non-drop count at 30 fps leaves a difference of about
        // 3.6 ms, not 3.6 s.
        let drop = Clock::DropFrame.parse("01:00:00;00").unwrap();
        assert!((drop - 3_600_000.0).abs() < 5.0, "{drop}");
        let non_drop = ScenaristClosedCaptions::parse_timecode("01:00:00:00").unwrap();
        let difference = non_drop - drop;
        assert!((0.0..10.0).contains(&difference), "{difference}");
    }

    #[test]
    fn the_drop_frame_detector_needs_the_semicolon() {
        let drop = vec![
            "Scenarist_SCC V1.0".to_string(),
            "00:00:01;02\t942f 942f".to_string(),
        ];
        assert!(ScenaristClosedCaptionsDropFrame::detects(&drop, "a.scc"));
        // The non-drop clock refuses the separator, and its detector hands
        // the file over, so registration order cannot decide ownership.
        assert!(ScenaristClosedCaptions::parse_line(&drop[1], Clock::NonDrop).is_none());
        assert!(!ScenaristClosedCaptions.is_mine(&drop, "a.scc"));

        let non_drop = vec![
            "Scenarist_SCC V1.0".to_string(),
            "00:00:01:02\t942f 942f".to_string(),
        ];
        assert!(!ScenaristClosedCaptionsDropFrame::detects(
            &non_drop, "a.scc"
        ));
    }

    #[test]
    fn the_drop_frame_writer_emits_semicolons_and_reloads() {
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            1,
            "Drop frame",
            TimeCode::new(3_600_000.0),
            TimeCode::new(3_602_000.0),
        ));
        let text = ScenaristClosedCaptionsDropFrame
            .to_text(&subtitle, "test".to_string())
            .unwrap();
        assert!(text.contains(';'), "{text}");
        assert!(text.contains("01:00:00;00"), "{text}");
        assert!(!text.contains("01:00:00:00"), "{text}");

        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let mut reloaded = Subtitle::empty();
        ScenaristClosedCaptionsDropFrame
            .load_subtitle(&mut reloaded, &lines, "a.scc")
            .unwrap();
        assert_eq!(reloaded.len(), 1);
        let start = reloaded.paragraphs[0].start_time.total_milliseconds();
        assert!((start - 3_600_000.0).abs() < 34.0, "{start}");
    }

    #[test]
    fn roll_up_captions_are_loaded_as_scrolling_rows() {
        let text = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t94ae 94ae 9426 9426 94ad 94ad 94d0 94d0 c8e5 ec6c ef20 942c 942c\n\n\
            00:00:02:00\t94ae 94ae 9426 9426 94ad 94ad 94d0 94d0 57ef f26c 6480 942c 942c\n\n\
            00:00:03:00\t94ae 94ae 94ad 94ad 94d0 94d0 54e5 73f4 80a1 942c 942c\n\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(text), "roll.scc")
            .unwrap();
        assert!(
            !subtitle.paragraphs.is_empty(),
            "roll-up captions should not be dropped"
        );
        let joined = subtitle
            .paragraphs
            .iter()
            .map(|p| p.text.clone())
            .collect::<Vec<_>>()
            .join("\n---\n");
        assert!(joined.contains("Hello"), "{joined}");
        assert!(joined.contains("World"), "{joined}");
        assert!(joined.contains("Test"), "{joined}");
        // Roll-up 3 rows means the window keeps at most 3 lines.
        let last = subtitle.paragraphs.last().unwrap().text.clone();
        let line_count = last.lines().count();
        assert!(line_count <= 3, "{last}");
    }

    #[test]
    fn roll_up_carriage_return_scrolls_the_window() {
        let text = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9425 9425 94ad 94ad 94d0 94d0 c8e5 ec6c ef20\n\n\
            00:00:02:00\t94ad 94ad 94d0 94d0 57ef f26c 6480\n\n\
            00:00:03:00\t94ad 94ad 94d0 94d0 54e5 73f4 80a1\n\n\
            00:00:05:00\t942c 942c\n\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(text), "roll.scc")
            .unwrap();
        assert_eq!(subtitle.len(), 3, "each carriage return commits a cue");
        assert_eq!(subtitle.paragraphs[0].text, "{\\an1}Hello");
        assert_eq!(subtitle.paragraphs[1].text, "{\\an1}Hello\nWorld");
        // RU2 keeps only the last 2 rows.
        assert_eq!(subtitle.paragraphs[2].text, "{\\an1}World\nTest!");
        assert_eq!(subtitle.paragraphs[2].end_time.total_milliseconds(), 5000.0);
    }

    #[test]
    fn malformed_roll_up_input_does_not_panic() {
        let text = "Scenarist_SCC V1.0\n\n\
            00:00:01:00\t9425 94ad\n\n\
            00:00:02:00\t9426 94ad ZZzz\n\n\
            00:00:03:00\t94a7 94ad 9470\n\n\
            00:00:04:00\t942c 942c\n\n";
        let mut subtitle = Subtitle::empty();
        ScenaristClosedCaptions
            .load_subtitle(&mut subtitle, &lines(text), "bad.scc")
            .expect("malformed roll-up input stays a non-panicking load");
        assert!(subtitle.paragraphs.is_empty());
    }
}
