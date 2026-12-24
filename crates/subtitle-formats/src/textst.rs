//! Blu-ray TextST (`.m2ts` transport stream / `.textst` private-stream-2
//! packet stream), ported from C# `TextST.cs`.
//!
//! C# references:
//! - `SubtitleFormats/TextST.cs` — palette, region/user styles, dialog style
//!   segment (`0x81`), dialog presentation segment (`0x82`), the MPEG-2
//!   private-stream-2 loader and the M2TS loader.
//! - `BluRaySup/BluRaySupPalette.cs` lines 52-115 — `YCbCr2Rgb` with
//!   `useBt601 = false` (BT.709), copied exactly into
//!   [`Palette::ycbcr_to_rgb`].
//! - `ContainerFormats/TransportStream/Packet.cs` — TS packet header and
//!   payload extraction (adaptation-field control, payload start offset).
//! - `ContainerFormats/TransportStream/TransportStreamParser.cs`
//!   `IsM2TransportStream` and `TextST.DetectFormat` (identical rules).
//! - `Common/FileUtil.cs` `IsM2TransportStream` / `IsMpeg2PrivateStream2`,
//!   and `VobSub/VobSubParser.cs` `IsPrivateStream2` (magic `00 00 01 BF`).
//!
//! TextST extends the C# text `SubtitleFormat` (not `BinarySubtitleFormat`),
//! so this port implements the crate text [`SubtitleFormat`] trait: the load
//! is path-based (the C# loader ignores the decoded `lines` and opens
//! `fileName` itself), and the writer is read-only exactly like C#, whose
//! `ToText` throws `NotImplementedException`.
//!
//! # Documented divergences from C#
//!
//! - Timing is PTS at 90 kHz only (`(pts / 90.0).round()` milliseconds), so
//!   there is no frame clock: the crate's fixed 23.976 default frame rate is
//!   irrelevant here and never consulted.
//! - A line-break content item (`0x0A`) emits `"\n"` instead of C#
//!   `Environment.NewLine` (crate `\n` newline convention).
//! - Missing/unreadable files and files that yield zero cues return
//!   `FormatError::LoadFailed`; the C# loader silently returns a subtitle
//!   with whatever (possibly zero) paragraphs it collected.
//! - Reads are capped at 50 MiB via a capped reader
//!   (`load_subtitle` fails when the cap is exceeded) and every slice access
//!   is bounds-checked. C# has no cap, reuses a single 512-byte buffer in the
//!   MPEG-2 path (so a PES packet longer than 512 bytes is parsed from a
//!   truncated/stale-tailed buffer), and indexes buffers directly, throwing
//!   on truncated data. Malformed segments are skipped here, never panicked
//!   on.
//! - No TS payload reassembly: a TextST segment split across TS packets is
//!   not merged, exactly like the C# `//TODO: merge ts packets`.
//! - Text content is decoded with `String::from_utf8_lossy` (invalid bytes
//!   become U+FFFD), matching the replacement behaviour of C#
//!   `Encoding.UTF8.GetString`; the exact grouping of replacement characters
//!   for some invalid sequences may differ between the two decoders.
//! - The C# dialog-presentation palette-update branch reads its entry count
//!   from bytes 40-41 (`buffer[idx + 20]` after `idx` was already advanced by
//!   20) and its entries from byte 20, double-counting the offset. The port
//!   reads the palette-update flag at byte 19, a 16-bit entry count at bytes
//!   20-21 and the entries from byte 22 — the count semantics both C# writer
//!   (`WriteWord(PaletteUpdates.Count)`) and parser intended.
//! - Palette entries are read in parser order `id, Y, Cr, Cb, T` (the spec
//!   order the C# parser uses). The C# writer emits `Y, Cb, Cr, T`, swapping
//!   chroma on a writer->reader round trip; the reader order is kept here.
//! - Region-style records are 29 bytes, as in the C# parser/writer
//!   (`idx += 29` / the 29 bytes `AddRegionStyle` writes).
//! - `is_mine` returns true only when a parse attempt yields at least one
//!   cue, on top of the C# extension + container checks.

use std::fs::File;
use std::io::Read;

use core::{Paragraph, Subtitle, TimeCode};

use crate::{FormatError, SubtitleFormat};

/// The C# `TextST` format name.
const FORMAT_NAME: &str = "Blu-ray TextST";
/// The C# `TextST` registry extension (single extension, no leading dot in Rust).
const FORMAT_EXTENSION: &str = "m2ts";
/// PID carrying TextST PES packets in a transport stream (C# `TextSubtitleStreamPid`).
const TEXT_SUBTITLE_STREAM_PID: u16 = 0x1800;
/// C# `SegmentTypeDialogStyle`.
const SEGMENT_DIALOG_STYLE: u8 = 0x81;
/// C# `SegmentTypeDialogPresentation`.
const SEGMENT_DIALOG_PRESENTATION: u8 = 0x82;
/// MPEG transport-stream synchronization byte (`Packet.SynchronizationByte`).
const SYNC_BYTE: u8 = 0x47;
/// Fixed TS packet length.
const TS_PACKET_LENGTH: usize = 188;
/// M2TS record length: 4-byte arrival-timestamp header + 188-byte TS packet.
const M2TS_RECORD_LENGTH: usize = 192;
/// Topfield `.rec` files carry their TS packets only after this many bytes.
const TOPFIELD_HEADER_LENGTH: usize = 3760;
/// The most bytes a TextST load reads from an untrusted file (C# has no cap).
const MAX_READ_BYTES: u64 = 50 * 1024 * 1024;

/// Blu-ray TextST format (`.m2ts`, name `"Blu-ray TextST"`).
///
/// The C# class is spelled `TextST`; [`TextST`] is kept as an alias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSt;

/// Alias matching the C# class name `TextST`.
#[allow(clippy::upper_case_acronyms)]
pub type TextST = TextSt;

/// A TextST palette entry: `palette_entry_id, Y, Cr, Cb, T` on the wire
/// (parser order), converted to RGB with BT.709 studio range, as the C#
/// `Palette.Color` does via `BluRaySupPalette.YCbCr2Rgb(Y, Cb, Cr, false, ...)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    /// Palette entry identifier.
    pub palette_entry_id: u8,
    /// Luminance, studio range (16-235 typical).
    pub y: u8,
    /// Red chrominance.
    pub cr: u8,
    /// Blue chrominance.
    pub cb: u8,
    /// Transparency/alpha byte, kept verbatim as the C# `T` field.
    pub t: u8,
}

impl Palette {
    /// Exact port of `BluRaySupPalette.YCbCr2Rgb(y, cb, cr, false, ...)`:
    /// studio-range offset removal, `219/255` Y scaling, BT.709 inverse,
    /// `+0.35` bias above 254, round half away from zero, clamp to 0-255.
    pub fn ycbcr_to_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
        let y = f64::from(y) - 16.0;
        let cb = f64::from(cb) - 128.0;
        let cr = f64::from(cr) - 128.0;
        let y1 = y * 1.164383562;
        let mut r = y1 + 1.792741071 * cr;
        let mut g = y1 - 0.5329093286 * cr - 0.2132486143 * cb;
        let mut b = y1 + 2.112401786 * cb;
        if r > 254.0 {
            r += 0.35;
        }
        if g > 254.0 {
            g += 0.35;
        }
        if b > 254.0 {
            b += 0.35;
        }
        (clamp01(r.round()), clamp01(g.round()), clamp01(b.round()))
    }

    /// This entry as RGB, mirroring the C# `Palette.Color` red/green/blue.
    pub fn rgb(&self) -> (u8, u8, u8) {
        Self::ycbcr_to_rgb(self.y, self.cb, self.cr)
    }

    /// Alias for [`Palette::rgb`], mirroring the C# `Palette.Color` name.
    pub fn color(&self) -> (u8, u8, u8) {
        self.rgb()
    }
}

fn clamp01(value: f64) -> u8 {
    if value < 0.0 {
        0
    } else if value > 255.0 {
        255
    } else {
        value as u8
    }
}

/// One 29-byte region style record from a dialog style segment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegionStyle {
    /// Region style identifier.
    pub region_style_id: u8,
    /// Region horizontal position (16-bit word).
    pub region_horizontal_position: u16,
    /// Region vertical position (16-bit word).
    pub region_vertical_position: u16,
    /// Region width (16-bit word).
    pub region_width: u16,
    /// Region height (16-bit word).
    pub region_height: u16,
    /// Region background palette entry reference.
    pub region_bg_palette_entry_id_ref: u8,
    /// Text-box horizontal position (16-bit word).
    pub text_box_horizontal_position: u16,
    /// Text-box vertical position (16-bit word).
    pub text_box_vertical_position: u16,
    /// Text-box width (16-bit word).
    pub text_box_width: u16,
    /// Text-box height (16-bit word).
    pub text_box_height: u16,
    /// Text flow.
    pub text_flow: u8,
    /// Text horizontal alignment.
    pub text_horizontal_alignment: u8,
    /// Text vertical alignment.
    pub text_vertical_alignment: u8,
    /// Line space.
    pub line_space: u8,
    /// Referenced font identifier.
    pub font_id_ref: u8,
    /// Font style.
    pub font_style: u8,
    /// Font size.
    pub font_size: u8,
    /// Font palette entry reference.
    pub font_palette_entry_id_ref: u8,
    /// Font outline palette entry reference.
    pub font_outline_palette_entry_id_ref: u8,
    /// Font outline thickness.
    pub font_outline_thickness: u8,
}

/// One 15-byte user style record from a dialog style segment. Direction
/// fields are the single high bit of each word/byte; deltas are the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserStyle {
    /// User style identifier.
    pub user_style_id: u8,
    /// Region horizontal position direction (1 bit).
    pub region_horizontal_position_direction: u8,
    /// Region horizontal position delta (15 bits).
    pub region_horizontal_position_delta: u16,
    /// Region vertical position direction (1 bit).
    pub region_vertical_position_direction: u8,
    /// Region vertical position delta (15 bits).
    pub region_vertical_position_delta: u16,
    /// Font size increment/decrement (1 bit).
    pub font_size_inc_dec: u8,
    /// Font size delta (7 bits).
    pub font_size_delta: u8,
    /// Text-box horizontal position direction (1 bit).
    pub text_box_horizontal_position_direction: u8,
    /// Text-box horizontal position delta (15 bits).
    pub text_box_horizontal_position_delta: u16,
    /// Text-box vertical position direction (1 bit).
    pub text_box_vertical_position_direction: u8,
    /// Text-box vertical position delta (15 bits).
    pub text_box_vertical_position_delta: u16,
    /// Text-box width increment/decrement (1 bit).
    pub text_box_width_inc_dec: u8,
    /// Text-box width delta (15 bits).
    pub text_box_width_delta: u16,
    /// Text-box height increment/decrement (1 bit).
    pub text_box_height_inc_dec: u8,
    /// Text-box height delta (15 bits).
    pub text_box_height_delta: u16,
    /// Line-space increment/decrement (1 bit).
    pub line_space_inc_dec: u8,
    /// Line-space delta (7 bits).
    pub line_space_delta: u8,
}

/// A dialog style segment (`0x81`): player style flag, region styles, user
/// styles, palettes and the number of dialog presentation segments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogStyleSegment {
    /// Player style flag (top bit of byte 9).
    pub player_style_flag: bool,
    /// Number of region style records declared in the header.
    pub number_of_region_styles: u8,
    /// Number of user style records declared in the header.
    pub number_of_user_styles: u8,
    /// Parsed region styles (29 bytes each on the wire).
    pub region_styles: Vec<RegionStyle>,
    /// Parsed user styles (15 bytes each on the wire).
    pub user_styles: Vec<UserStyle>,
    /// Parsed palettes (5 bytes each on the wire).
    pub palettes: Vec<Palette>,
    /// Number of dialog presentation segments (trailing 16-bit word).
    pub number_of_dialog_presentation_segments: u16,
}

/// One inline content item inside a subtitle region: a 3-byte header
/// (escape code, data type, data length) plus its payload. Mirrors the C#
/// `SubtitleRegionContent*` classes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtitleRegionContent {
    /// Data type `0x01`: UTF-8 text.
    Text {
        /// Escape code byte from the item header.
        escape_code: u8,
        /// Decoded UTF-8 text (lossy: invalid bytes become U+FFFD).
        text: String,
    },
    /// Data type `0x02`: change font set.
    ChangeFontSet {
        /// Escape code byte from the item header.
        escape_code: u8,
        /// Font identifier byte.
        font_id: u8,
    },
    /// Data type `0x03`: change font style.
    ChangeFontStyle {
        /// Escape code byte from the item header.
        escape_code: u8,
        /// Font style byte (1/5 bold, 2/6 italic, 3/7 bold+italic).
        font_style: u8,
        /// Font outline palette identifier byte.
        font_outline_palette_id: u8,
        /// Font outline thickness byte.
        font_outline_thickness: u8,
    },
    /// Data type `0x04`: change font size.
    ChangeFontSize {
        /// Escape code byte from the item header.
        escape_code: u8,
        /// Font size byte.
        font_size: u8,
    },
    /// Data type `0x05`: change font color.
    ChangeFontColor {
        /// Escape code byte from the item header.
        escape_code: u8,
        /// Font palette identifier byte.
        font_palette_id: u8,
    },
    /// Data type `0x0A`: line break.
    LineBreak {
        /// Escape code byte from the item header.
        escape_code: u8,
    },
    /// Data type `0x0B`: end of inline style.
    EndOfInlineStyle {
        /// Escape code byte from the item header.
        escape_code: u8,
    },
}

impl SubtitleRegionContent {
    /// The wire data-type byte of this content item.
    pub fn data_type(&self) -> u8 {
        match self {
            Self::Text { .. } => 0x01,
            Self::ChangeFontSet { .. } => 0x02,
            Self::ChangeFontStyle { .. } => 0x03,
            Self::ChangeFontSize { .. } => 0x04,
            Self::ChangeFontColor { .. } => 0x05,
            Self::LineBreak { .. } => 0x0A,
            Self::EndOfInlineStyle { .. } => 0x0B,
        }
    }
}

/// One region inside a dialog presentation segment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubtitleRegion {
    /// Continuous presentation flag (`0x80` of the flags byte).
    pub continuous_presentation: bool,
    /// Forced flag (`0x40` of the flags byte).
    pub forced: bool,
    /// Region style identifier referenced by this region.
    pub region_style_id: u8,
    /// Text fragments in order: text runs, `<b>`/`<i>`/`<b><i>` style opens,
    /// `"\n"` line breaks and the matching style closes.
    pub texts: Vec<String>,
    /// Structured content items in order.
    pub content: Vec<SubtitleRegionContent>,
}

impl SubtitleRegion {
    /// Concatenated region text (the C# region `Texts` joined).
    pub fn text(&self) -> String {
        let mut text = String::new();
        for fragment in &self.texts {
            text.push_str(fragment);
        }
        text
    }
}

/// A dialog presentation segment (`0x82`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogPresentationSegment {
    /// Start presentation timestamp, 33-bit value from bytes 9-13 (90 kHz).
    pub start_pts: u64,
    /// End presentation timestamp, 33-bit value from bytes 14-18 (90 kHz).
    pub end_pts: u64,
    /// Palette update flag (top bit of byte 19).
    pub palette_update: bool,
    /// Palette entries carried by an update, when the flag is set.
    pub palette_updates: Vec<Palette>,
    /// Regions of this presentation segment.
    pub regions: Vec<SubtitleRegion>,
}

impl DialogPresentationSegment {
    /// `StartPtsMilliseconds`: `(StartPts / 90.0).round()` as in C#.
    pub fn start_pts_milliseconds(&self) -> u64 {
        (self.start_pts as f64 / 90.0).round() as u64
    }

    /// `EndPtsMilliseconds`: `(EndPts / 90.0).round()` as in C#.
    pub fn end_pts_milliseconds(&self) -> u64 {
        (self.end_pts as f64 / 90.0).round() as u64
    }

    /// Segment text: every region's fragments concatenated, as C# `Text`.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for region in &self.regions {
            text.push_str(&region.text());
        }
        text
    }
}

/// The big-endian 16-bit word at `offset`, when it lies inside `bytes`.
fn word_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

/// A 33-bit PTS at `offset` (5 bytes): only bit 0 of the first byte carries
/// timestamp bits in the C# reader (`& 0b00000001` shifted by 32), the other
/// four bytes are the low 32 bits big-endian.
fn pts_at(bytes: &[u8], offset: usize) -> Option<u64> {
    let slice = bytes.get(offset..offset.checked_add(5)?)?;
    Some(
        (u64::from(slice[0] & 0x01) << 32)
            | (u64::from(slice[1]) << 24)
            | (u64::from(slice[2]) << 16)
            | (u64::from(slice[3]) << 8)
            | u64::from(slice[4]),
    )
}

/// `VobSubParser.IsPrivateStream2`: magic `00 00 01 BF` at `offset`.
fn is_private_stream2(bytes: &[u8], offset: usize) -> bool {
    matches!(
        bytes.get(offset..offset.saturating_add(4)),
        Some([0, 0, 1, 0xbf])
    )
}

/// One 5-byte palette entry (`id, Y, Cr, Cb, T` parser order) at `offset`.
fn palette_at(bytes: &[u8], offset: usize) -> Option<Palette> {
    let slice = bytes.get(offset..offset.checked_add(5)?)?;
    Some(Palette {
        palette_entry_id: slice[0],
        y: slice[1],
        cr: slice[2],
        cb: slice[3],
        t: slice[4],
    })
}

fn region_style_at(bytes: &[u8], offset: usize) -> Option<RegionStyle> {
    let slice = bytes.get(offset..offset.checked_add(29)?)?;
    let word = |index: usize| u16::from_be_bytes([slice[index], slice[index + 1]]);
    Some(RegionStyle {
        region_style_id: slice[0],
        region_horizontal_position: word(1),
        region_vertical_position: word(3),
        region_width: word(5),
        region_height: word(7),
        region_bg_palette_entry_id_ref: slice[9],
        // slice[10] is a reserved byte the C# reader skips.
        text_box_horizontal_position: word(11),
        text_box_vertical_position: word(13),
        text_box_width: word(15),
        text_box_height: word(17),
        text_flow: slice[19],
        text_horizontal_alignment: slice[20],
        text_vertical_alignment: slice[21],
        line_space: slice[22],
        font_id_ref: slice[23],
        font_style: slice[24],
        font_size: slice[25],
        font_palette_entry_id_ref: slice[26],
        font_outline_palette_entry_id_ref: slice[27],
        font_outline_thickness: slice[28],
    })
}

fn user_style_at(bytes: &[u8], offset: usize) -> Option<UserStyle> {
    let slice = bytes.get(offset..offset.checked_add(15)?)?;
    let word15 = |index: usize| {
        (
            slice[index] >> 7,
            u16::from_be_bytes([slice[index] & 0x7f, slice[index + 1]]),
        )
    };
    let (region_h_dir, region_h_delta) = word15(1);
    let (region_v_dir, region_v_delta) = word15(3);
    let (text_box_h_dir, text_box_h_delta) = word15(6);
    let (text_box_v_dir, text_box_v_delta) = word15(8);
    let (text_box_w_dir, text_box_w_delta) = word15(10);
    let (text_box_hgt_dir, text_box_hgt_delta) = word15(12);
    Some(UserStyle {
        user_style_id: slice[0],
        region_horizontal_position_direction: region_h_dir,
        region_horizontal_position_delta: region_h_delta,
        region_vertical_position_direction: region_v_dir,
        region_vertical_position_delta: region_v_delta,
        font_size_inc_dec: slice[5] >> 7,
        font_size_delta: slice[5] & 0x7f,
        text_box_horizontal_position_direction: text_box_h_dir,
        text_box_horizontal_position_delta: text_box_h_delta,
        text_box_vertical_position_direction: text_box_v_dir,
        text_box_vertical_position_delta: text_box_v_delta,
        text_box_width_inc_dec: text_box_w_dir,
        text_box_width_delta: text_box_w_delta,
        text_box_height_inc_dec: text_box_hgt_dir,
        text_box_height_delta: text_box_hgt_delta,
        line_space_inc_dec: slice[14] >> 7,
        line_space_delta: slice[14] & 0x7f,
    })
}

impl DialogStyleSegment {
    /// Bounds-checked port of the C# `DialogStyleSegment(byte[] buffer)`
    /// parser. `buffer` starts at the PES header (`00 00 01 BF ...`), so the
    /// fields live at bytes 9-12 and the records follow from byte 13.
    /// Truncated data returns `None`.
    pub fn parse(buffer: &[u8]) -> Option<Self> {
        let mut segment = Self {
            player_style_flag: (*buffer.get(9)? & 0x80) != 0,
            number_of_region_styles: *buffer.get(11)?,
            number_of_user_styles: *buffer.get(12)?,
            ..Self::default()
        };
        let mut idx: usize = 13;
        for _ in 0..segment.number_of_region_styles {
            segment.region_styles.push(region_style_at(buffer, idx)?);
            idx = idx.checked_add(29)?;
        }
        for _ in 0..segment.number_of_user_styles {
            segment.user_styles.push(user_style_at(buffer, idx)?);
            idx = idx.checked_add(15)?;
        }
        let palette_byte_length = usize::from(word_at(buffer, idx)?);
        idx = idx.checked_add(2)?;
        let palette_count = palette_byte_length / 5;
        for _ in 0..palette_count {
            segment.palettes.push(palette_at(buffer, idx)?);
            idx = idx.checked_add(5)?;
        }
        segment.number_of_dialog_presentation_segments = word_at(buffer, idx)?;
        Some(segment)
    }
}

fn payload_byte(payload: &[u8], index: usize) -> u8 {
    payload.get(index).copied().unwrap_or(0)
}

/// Reads one region starting at `*idx` (flags byte first) and advances `*idx`
/// past it. Bounds-checked throughout; any truncation returns `None`.
fn region_at(buffer: &[u8], idx: &mut usize) -> Option<SubtitleRegion> {
    let flags = *buffer.get(*idx)?;
    *idx += 1;
    let mut region = SubtitleRegion {
        continuous_presentation: (flags & 0x80) != 0,
        forced: (flags & 0x40) != 0,
        region_style_id: *buffer.get(*idx)?,
        ..SubtitleRegion::default()
    };
    *idx += 1;
    let region_length = usize::from(word_at(buffer, *idx)?);
    *idx += 2;

    let mut processed: usize = 0;
    let mut end_style = "";
    while processed < region_length {
        let escape_code = *buffer.get(*idx)?;
        let data_type = *buffer.get(*idx + 1)?;
        let data_length = usize::from(*buffer.get(*idx + 2)?);
        *idx += 3;
        processed += 3;
        let payload_end = (*idx).checked_add(data_length)?;
        let payload = buffer.get(*idx..payload_end)?;
        match data_type {
            0x01 => {
                let text = String::from_utf8_lossy(payload).into_owned();
                region.texts.push(text.clone());
                region
                    .content
                    .push(SubtitleRegionContent::Text { escape_code, text });
            }
            0x02 => region.content.push(SubtitleRegionContent::ChangeFontSet {
                escape_code,
                font_id: payload_byte(payload, 0),
            }),
            0x03 => {
                let font_style = payload_byte(payload, 0);
                let (open, close): (&str, &str) = match font_style {
                    1 | 5 => ("<b>", "</b>"),
                    2 | 6 => ("<i>", "</i>"),
                    3 | 7 => ("<b><i>", "</i></b>"),
                    _ => ("", ""),
                };
                if !open.is_empty() {
                    region.texts.push(open.to_string());
                    end_style = close;
                }
                region.content.push(SubtitleRegionContent::ChangeFontStyle {
                    escape_code,
                    font_style,
                    font_outline_palette_id: payload_byte(payload, 1),
                    font_outline_thickness: payload_byte(payload, 2),
                });
            }
            0x04 => region.content.push(SubtitleRegionContent::ChangeFontSize {
                escape_code,
                font_size: payload_byte(payload, 0),
            }),
            0x05 => region.content.push(SubtitleRegionContent::ChangeFontColor {
                escape_code,
                font_palette_id: payload_byte(payload, 0),
            }),
            0x0A => {
                region.texts.push("\n".to_string());
                region
                    .content
                    .push(SubtitleRegionContent::LineBreak { escape_code });
            }
            0x0B => {
                if !end_style.is_empty() {
                    region.texts.push(end_style.to_string());
                    end_style = "";
                }
                region
                    .content
                    .push(SubtitleRegionContent::EndOfInlineStyle { escape_code });
            }
            // Unknown data types: the C# reader adds no content but still
            // advances past the payload below.
            _ => {}
        }
        processed += data_length;
        *idx = payload_end;
    }
    if !end_style.is_empty() {
        region.texts.push(end_style.to_string());
    }
    Some(region)
}

impl DialogPresentationSegment {
    /// Bounds-checked port of the C# `DialogPresentationSegment(byte[], int)`
    /// parser at index 0. `buffer` starts at the PES header
    /// (`00 00 01 BF ...`); timestamps are at bytes 9-13 / 14-18 and the
    /// palette flag at byte 19. Truncated data returns `None`.
    pub fn parse(buffer: &[u8]) -> Option<Self> {
        let mut segment = Self {
            start_pts: pts_at(buffer, 9)?,
            end_pts: pts_at(buffer, 14)?,
            palette_update: (*buffer.get(19)? & 0x80) != 0,
            ..Self::default()
        };
        let mut idx: usize = 20;
        if segment.palette_update {
            let entry_count = usize::from(word_at(buffer, idx)?);
            idx = idx.checked_add(2)?;
            for _ in 0..entry_count {
                segment.palette_updates.push(palette_at(buffer, idx)?);
                idx = idx.checked_add(5)?;
            }
        }
        let region_count = *buffer.get(idx)?;
        idx += 1;
        for _ in 0..region_count {
            segment.regions.push(region_at(buffer, &mut idx)?);
        }
        Some(segment)
    }
}

/// Reads a file through a size-capped reader (never `read_to_end` on an
/// unbounded stream): at most `MAX_READ_BYTES + 1` bytes are pulled, and a
/// file past the cap is a `LoadFailed`, as documented.
fn read_capped(file_name: &str) -> Result<Vec<u8>, FormatError> {
    let file = File::open(file_name)
        .map_err(|error| FormatError::LoadFailed(format!("cannot read {file_name}: {error}")))?;
    let mut reader = file.take(MAX_READ_BYTES + 1);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk).map_err(|error| {
            FormatError::LoadFailed(format!("cannot read {file_name}: {error}"))
        })?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    if bytes.len() as u64 > MAX_READ_BYTES {
        return Err(FormatError::LoadFailed(format!(
            "{file_name} exceeds the {MAX_READ_BYTES} byte TextST read limit"
        )));
    }
    Ok(bytes)
}

/// `TextST.DetectFormat` / `TransportStreamParser.IsM2TransportStream`:
/// the file must be longer than 389 bytes, must not be a standard 188-byte
/// TS (sync at 0 and 188), and must show sync bytes at 4, 196 and 388.
fn detect_m2ts_format(bytes: &[u8]) -> bool {
    if bytes.len() <= 192 + 192 + 5 {
        return false;
    }
    if bytes.first() == Some(&SYNC_BYTE) && bytes.get(188) == Some(&SYNC_BYTE) {
        return false;
    }
    bytes.get(4) == Some(&SYNC_BYTE)
        && bytes.get(192 + 4) == Some(&SYNC_BYTE)
        && bytes.get(192 + 192 + 4) == Some(&SYNC_BYTE)
}

fn paragraph_from(segment: &DialogPresentationSegment) -> Paragraph {
    Paragraph::new(
        0,
        segment.text().trim().to_string(),
        TimeCode::new(segment.start_pts_milliseconds() as f64),
        TimeCode::new(segment.end_pts_milliseconds() as f64),
    )
}

/// C# `LoadSubtitleFromMpeg2PesPackets`: walk PES packets by their declared
/// size `(buffer[4] << 8) + buffer[5] + 6`, collecting dialog presentation
/// segments. Malformed/truncated segments are skipped, never panicked on.
fn paragraphs_from_mpeg2(bytes: &[u8]) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    let mut position: usize = 0;
    while position < bytes.len() && bytes.len() - position >= 20 {
        let Some(size_word) = word_at(bytes, position + 4) else {
            break;
        };
        let size = usize::from(size_word) + 6;
        if size == 0 {
            break; // unreachable (size >= 6); guards the C# advance against a hang
        }
        let packet_end = position.saturating_add(size).min(bytes.len());
        let packet = &bytes[position..packet_end];
        if packet.len() > 10 && is_private_stream2(packet, 0) {
            match packet[6] {
                SEGMENT_DIALOG_PRESENTATION => {
                    if let Some(segment) = DialogPresentationSegment::parse(packet) {
                        paragraphs.push(paragraph_from(&segment));
                    }
                }
                SEGMENT_DIALOG_STYLE => {
                    // Stored by C# in a field; it does not affect cue
                    // text or times collected here.
                    let _ = DialogStyleSegment::parse(packet);
                }
                _ => {}
            }
        }
        position = position.saturating_add(size);
    }
    paragraphs
}

/// C# `Packet` payload extraction over one 188-byte TS packet: the packet
/// identifier and, when adaptation field control says a payload exists
/// (`01` payload only, `11` adaptation field + payload), the payload slice.
/// Malformed adaptation lengths yield no payload instead of reading out of
/// bounds.
fn ts_packet_payload(packet: &[u8]) -> Option<&[u8]> {
    let adaptation_field_control = (packet.get(3).copied()? & 0x30) >> 4;
    let payload_start = match adaptation_field_control {
        0b01 => 4,
        0b11 => 5usize.checked_add(usize::from(*packet.get(4)?))?,
        _ => return None,
    };
    packet.get(payload_start..)
}

fn ts_packet_id(packet: &[u8]) -> u16 {
    let first = packet.get(1).copied().unwrap_or(0);
    let second = packet.get(2).copied().unwrap_or(0);
    (u16::from(first & 0x1f) << 8) | u16::from(second)
}

/// C# `LoadSubtitleFromM2Ts` over the whole capped file: skip M2TS timestamp
/// headers when [`detect_m2ts_format`] holds, rescan forward one byte on a
/// sync miss, keep PID `0x1800` payloads and parse their private-stream-2
/// segments. Segments split across TS packets are not reassembled (C# TODO).
fn paragraphs_from_m2ts(bytes: &[u8]) -> Vec<Paragraph> {
    let is_m2ts = detect_m2ts_format(bytes);
    let mut payloads: Vec<&[u8]> = Vec::new();
    let mut position: usize = 0;
    if bytes.starts_with(b"TFR") {
        position = TOPFIELD_HEADER_LENGTH;
    }
    while position < bytes.len() {
        let packet_start = if is_m2ts {
            position.saturating_add(M2TS_RECORD_LENGTH - TS_PACKET_LENGTH)
        } else {
            position
        };
        let Some(packet) = bytes.get(packet_start..packet_start.saturating_add(TS_PACKET_LENGTH))
        else {
            break;
        };
        if packet.len() < TS_PACKET_LENGTH {
            break;
        }
        if packet[0] == SYNC_BYTE {
            if ts_packet_id(packet) == TEXT_SUBTITLE_STREAM_PID
                && let Some(payload) = ts_packet_payload(packet)
            {
                payloads.push(payload);
            }
            position = packet_start.saturating_add(TS_PACKET_LENGTH);
            if is_m2ts {
                position -= M2TS_RECORD_LENGTH - TS_PACKET_LENGTH;
            }
        } else if is_m2ts {
            // Rescan from one byte past this record start, so the next
            // attempted packet start moves forward by exactly one byte.
            position = packet_start - (M2TS_RECORD_LENGTH - TS_PACKET_LENGTH) + 1;
        } else {
            position = packet_start + 1;
        }
    }

    let mut paragraphs = Vec::new();
    for payload in payloads {
        if payload.len() > 10 && is_private_stream2(payload, 0) {
            match payload[6] {
                SEGMENT_DIALOG_PRESENTATION => {
                    if let Some(segment) = DialogPresentationSegment::parse(payload) {
                        paragraphs.push(paragraph_from(&segment));
                    }
                }
                SEGMENT_DIALOG_STYLE => {
                    let _ = DialogStyleSegment::parse(payload);
                }
                _ => {}
            }
        }
    }
    paragraphs
}

/// Parses a capped TextST file image into cue paragraphs.
fn parse_textst_bytes(bytes: &[u8]) -> Vec<Paragraph> {
    if is_private_stream2(bytes, 0) {
        paragraphs_from_mpeg2(bytes)
    } else {
        paragraphs_from_m2ts(bytes)
    }
}

fn has_extension_ignore_case(file_name: &str, extension: &str) -> bool {
    let suffix = extension.as_bytes();
    let name = file_name.as_bytes();
    name.len() >= suffix.len() && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

impl SubtitleFormat for TextSt {
    fn extension(&self) -> &str {
        FORMAT_EXTENSION
    }

    fn name(&self) -> &str {
        FORMAT_NAME
    }

    fn is_mine(&self, _lines: &[String], file_name: &str) -> bool {
        if file_name.is_empty() {
            return false;
        }
        let is_m2ts = has_extension_ignore_case(file_name, ".m2ts");
        let is_textst = has_extension_ignore_case(file_name, ".textst");
        if !is_m2ts && !is_textst {
            return false;
        }
        let Ok(bytes) = read_capped(file_name) else {
            return false;
        };
        if is_m2ts {
            if !detect_m2ts_format(&bytes) {
                return false;
            }
        } else if !is_private_stream2(&bytes, 0) {
            return false;
        }
        !parse_textst_bytes(&bytes).is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        _lines: &[String],
        file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        if file_name.is_empty() {
            return Err(FormatError::LoadFailed(
                "Blu-ray TextST load requires a file name".to_string(),
            ));
        }
        let bytes = read_capped(file_name)?;
        let mut paragraphs = parse_textst_bytes(&bytes);
        if paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(
                "no Blu-ray TextST cues found".to_string(),
            ));
        }
        for (index, paragraph) in paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        subtitle.paragraphs = paragraphs;
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        Err(FormatError::SerializeFailed(
            "Blu-ray TextST is read-only: the C# ToText throws NotImplementedException".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    // -- synthetic segment builders following the C# WriteToStream layout --

    fn word(value: u16) -> [u8; 2] {
        value.to_be_bytes()
    }

    fn write_pts(out: &mut Vec<u8>, pts: u64) {
        // StreamExtensions.WritePts: little-endian bytes 4..0 (big-endian low 40 bits).
        out.push(((pts >> 32) & 0xff) as u8);
        out.push(((pts >> 24) & 0xff) as u8);
        out.push(((pts >> 16) & 0xff) as u8);
        out.push(((pts >> 8) & 0xff) as u8);
        out.push((pts & 0xff) as u8);
    }

    fn pes_packet(segment_type: u8, segment_length: u16, body: &[u8]) -> Vec<u8> {
        let mut out = vec![0, 0, 1, 0xbf];
        // PES size covers everything after the size word itself.
        let pes_size = 1 + 2 + body.len() as u16;
        out.extend_from_slice(&word(pes_size));
        out.push(segment_type);
        out.extend_from_slice(&word(segment_length));
        out.extend_from_slice(body);
        out
    }

    fn content_item(data_type: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![27, data_type, payload.len() as u8];
        out.extend_from_slice(payload);
        out
    }

    fn text_item(text: &str) -> Vec<u8> {
        content_item(0x01, text.as_bytes())
    }

    fn font_style_item(style: u8) -> Vec<u8> {
        content_item(0x03, &[style, 6, 2])
    }

    fn region(flags: u8, style_id: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![flags, style_id];
        out.extend_from_slice(&word(content.len() as u16));
        out.extend_from_slice(content);
        out
    }

    fn presentation_pes_with_regions(
        start_pts: u64,
        end_pts: u64,
        regions: &[Vec<u8>],
        palette_entries: &[(u8, u8, u8, u8, u8)],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        write_pts(&mut body, start_pts);
        write_pts(&mut body, end_pts);
        if palette_entries.is_empty() {
            body.push(0);
        } else {
            body.push(0x80);
            body.extend_from_slice(&word(palette_entries.len() as u16));
            for &(id, y, cr, cb, t) in palette_entries {
                body.extend_from_slice(&[id, y, cr, cb, t]);
            }
        }
        body.push(regions.len() as u8);
        for region in regions {
            body.extend_from_slice(region);
        }
        let segment_length = body.len() as u16;
        pes_packet(SEGMENT_DIALOG_PRESENTATION, segment_length, &body)
    }

    fn presentation_pes(start_pts: u64, end_pts: u64, region_content: &[u8]) -> Vec<u8> {
        presentation_pes_with_regions(start_pts, end_pts, &[region(0, 1, region_content)], &[])
    }

    fn region_style_bytes() -> Vec<u8> {
        let mut out = vec![7u8];
        for value in [258u16, 772, 1920, 1080] {
            out.extend_from_slice(&word(value));
        }
        out.push(3); // region bg palette entry ref
        out.push(0); // reserved
        for value in [10u16, 20, 300, 40] {
            out.extend_from_slice(&word(value));
        }
        out.extend_from_slice(&[1, 2, 1, 5, 9, 3, 42, 4, 6, 2]);
        assert_eq!(out.len(), 29);
        out
    }

    fn user_style_bytes() -> Vec<u8> {
        // id 8; directions packed as the high bit of each word/byte (C# WriteWord/WriteByte overloads).
        let mut out = vec![8u8];
        out.extend_from_slice(&[0x81, 0x23]); // horiz dir 1, delta 0x123
        out.extend_from_slice(&[0x04, 0x56]); // vert dir 0, delta 0x456
        out.push(0x91); // font size inc/dec 1, delta 17
        out.extend_from_slice(&[0x00, 0x78]); // text box horiz dir 0, delta 120
        out.extend_from_slice(&[0x81, 0x1f]); // text box vert dir 1, delta 0x11f
        out.extend_from_slice(&[0x00, 0xc8]); // text box width dir 0, delta 200
        out.extend_from_slice(&[0x80, 0x05]); // text box height dir 1, delta 5
        out.push(0x89); // line space inc/dec 1, delta 9
        assert_eq!(out.len(), 15);
        out
    }

    fn style_pes(
        region_styles: &[Vec<u8>],
        user_styles: &[Vec<u8>],
        palettes: &[(u8, u8, u8, u8, u8)],
        number_of_presentations: u16,
    ) -> Vec<u8> {
        let mut region_style = vec![0x80, 0];
        region_style.push(region_styles.len() as u8);
        region_style.push(user_styles.len() as u8);
        for entry in region_styles {
            region_style.extend_from_slice(entry);
        }
        for entry in user_styles {
            region_style.extend_from_slice(entry);
        }
        region_style.extend_from_slice(&word((palettes.len() * 5) as u16));
        for &(id, y, cr, cb, t) in palettes {
            region_style.extend_from_slice(&[id, y, cr, cb, t]);
        }
        let segment_length = region_style.len() as u16;
        let mut body = region_style;
        body.extend_from_slice(&word(number_of_presentations));
        pes_packet(SEGMENT_DIALOG_STYLE, segment_length, &body)
    }

    fn concat(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            out.extend_from_slice(part);
        }
        out
    }

    fn ts_packet(pid: u16, payload: &[u8], adaptation_length: Option<u8>) -> Vec<u8> {
        let mut packet = vec![0u8; TS_PACKET_LENGTH];
        packet[0] = SYNC_BYTE;
        packet[1] = 0x40 | (((pid >> 8) & 0x1f) as u8);
        packet[2] = (pid & 0xff) as u8;
        let payload_start = match adaptation_length {
            Some(length) => {
                packet[3] = 0x30;
                packet[4] = length;
                5usize + usize::from(length)
            }
            None => {
                packet[3] = 0x10;
                4usize
            }
        };
        let available = TS_PACKET_LENGTH - payload_start;
        let copied = payload.len().min(available);
        packet[payload_start..payload_start + copied].copy_from_slice(&payload[..copied]);
        packet
    }

    fn null_ts_packet() -> Vec<u8> {
        ts_packet(0x1fff, &[], None)
    }

    fn m2ts_file(first_packet: Vec<u8>) -> Vec<u8> {
        // Three 192-byte records so DetectFormat sees sync at 4, 196, 388.
        let mut out = Vec::new();
        for packet in [first_packet, null_ts_packet(), null_ts_packet()] {
            out.extend_from_slice(&[0, 0, 0, 0]);
            out.extend_from_slice(&packet);
        }
        out
    }

    fn standard_ts_file(first_packet: Vec<u8>) -> Vec<u8> {
        let mut out = Vec::new();
        for packet in [first_packet, null_ts_packet(), null_ts_packet()] {
            out.extend_from_slice(&packet);
        }
        out
    }

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(suffix: &str, bytes: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "w17-textst-{}-{unique}-{suffix}",
                std::process::id()
            ));
            let mut file = std::fs::File::create(&path).expect("the fixture file creates");
            file.write_all(bytes).expect("the fixture writes");
            Self { path }
        }

        fn name(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn load(fmt: &TextSt, file_name: &str) -> Result<Subtitle, FormatError> {
        let mut subtitle = Subtitle::empty();
        fmt.load_subtitle(&mut subtitle, &[], file_name)?;
        Ok(subtitle)
    }

    #[test]
    fn name_and_extension_match_csharp() {
        assert_eq!(TextSt.name(), "Blu-ray TextST");
        assert_eq!(TextSt.extension(), "m2ts");
    }

    #[test]
    fn palette_maps_red_not_blue() {
        // C# ColorUtilsTest.TextStPalette_YCbCr_MapsToRgbNotBgr: Y=81, Cb=90, Cr=240, T=255.
        let palette = Palette {
            palette_entry_id: 1,
            y: 81,
            cr: 240,
            cb: 90,
            t: 255,
        };
        let (r, _g, b) = palette.rgb();
        assert!(r > 200, "expected red-dominant, got r={r}");
        assert!(b < 60, "expected little blue, got b={b}");
        assert_eq!(palette.color(), palette.rgb());
        assert_eq!(Palette::ycbcr_to_rgb(81, 90, 240), palette.rgb());
    }

    #[test]
    fn palette_black_and_white_endpoints_clamp() {
        assert_eq!(Palette::ycbcr_to_rgb(16, 128, 128), (0, 0, 0));
        assert_eq!(Palette::ycbcr_to_rgb(235, 128, 128), (255, 255, 255));
        assert_eq!(Palette::ycbcr_to_rgb(0, 128, 128), (0, 0, 0));
    }

    #[test]
    fn style_segment_parses_region_and_user_styles() {
        let pes = style_pes(
            &[region_style_bytes()],
            &[user_style_bytes()],
            &[(1, 81, 240, 90, 255)],
            7,
        );
        let style = DialogStyleSegment::parse(&pes).expect("valid style segment");
        assert!(style.player_style_flag);
        assert_eq!(style.number_of_region_styles, 1);
        assert_eq!(style.number_of_user_styles, 1);
        let region = &style.region_styles[0];
        assert_eq!(region.region_style_id, 7);
        assert_eq!(region.region_horizontal_position, 258);
        assert_eq!(region.region_vertical_position, 772);
        assert_eq!(region.region_width, 1920);
        assert_eq!(region.region_height, 1080);
        assert_eq!(region.region_bg_palette_entry_id_ref, 3);
        assert_eq!(region.text_box_horizontal_position, 10);
        assert_eq!(region.text_box_vertical_position, 20);
        assert_eq!(region.text_box_width, 300);
        assert_eq!(region.text_box_height, 40);
        assert_eq!(region.text_flow, 1);
        assert_eq!(region.text_horizontal_alignment, 2);
        assert_eq!(region.text_vertical_alignment, 1);
        assert_eq!(region.line_space, 5);
        assert_eq!(region.font_id_ref, 9);
        assert_eq!(region.font_style, 3);
        assert_eq!(region.font_size, 42);
        assert_eq!(region.font_palette_entry_id_ref, 4);
        assert_eq!(region.font_outline_palette_entry_id_ref, 6);
        assert_eq!(region.font_outline_thickness, 2);

        let user = &style.user_styles[0];
        assert_eq!(user.user_style_id, 8);
        assert_eq!(user.region_horizontal_position_direction, 1);
        assert_eq!(user.region_horizontal_position_delta, 0x123);
        assert_eq!(user.region_vertical_position_direction, 0);
        assert_eq!(user.region_vertical_position_delta, 0x456);
        assert_eq!(user.font_size_inc_dec, 1);
        assert_eq!(user.font_size_delta, 17);
        assert_eq!(user.text_box_horizontal_position_direction, 0);
        assert_eq!(user.text_box_horizontal_position_delta, 120);
        assert_eq!(user.text_box_vertical_position_direction, 1);
        assert_eq!(user.text_box_vertical_position_delta, 0x11f);
        assert_eq!(user.text_box_width_inc_dec, 0);
        assert_eq!(user.text_box_width_delta, 200);
        assert_eq!(user.text_box_height_inc_dec, 1);
        assert_eq!(user.text_box_height_delta, 5);
        assert_eq!(user.line_space_inc_dec, 1);
        assert_eq!(user.line_space_delta, 9);
        assert_eq!(style.number_of_dialog_presentation_segments, 7);
    }

    #[test]
    fn style_segment_parses_palette_values() {
        let pes = style_pes(&[], &[], &[(2, 81, 240, 90, 255), (3, 16, 128, 224, 0)], 0);
        let style = DialogStyleSegment::parse(&pes).expect("valid style segment");
        assert_eq!(style.palettes.len(), 2);
        assert_eq!(
            style.palettes[0],
            Palette {
                palette_entry_id: 2,
                y: 81,
                cr: 240,
                cb: 90,
                t: 255,
            }
        );
        assert_eq!(style.palettes[1].y, 16);
        assert_eq!(style.palettes[1].cr, 128);
        assert_eq!(style.palettes[1].cb, 224);
        assert_eq!(style.palettes[1].t, 0);
    }

    #[test]
    fn single_cue_mpeg2_text_and_times() {
        // 90_000 ticks = 1000 ms; 180_000 ticks = 2000 ms.
        let pes = presentation_pes(90_000, 180_000, &text_item("Hello"));
        let file = TempFile::new("cue.textst", &pes);
        assert!(TextSt.is_mine(&[], &file.name()));
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs.len(), 1);
        let paragraph = &subtitle.paragraphs[0];
        assert_eq!(paragraph.number, 1);
        assert_eq!(paragraph.text, "Hello");
        assert_eq!(paragraph.start_time.total_milliseconds(), 1000.0);
        assert_eq!(paragraph.end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn pts_90khz_rounding_to_milliseconds() {
        // 90_045 / 90 = 1000.5 -> 1001 (round half away from zero); 180_044 / 90 = 2000.488.. -> 2000.
        let segment = DialogPresentationSegment::parse(&presentation_pes(
            90_045,
            180_044,
            &text_item("Tick"),
        ))
        .expect("valid presentation segment");
        assert_eq!(segment.start_pts, 90_045);
        assert_eq!(segment.end_pts, 180_044);
        assert_eq!(segment.start_pts_milliseconds(), 1001);
        assert_eq!(segment.end_pts_milliseconds(), 2000);
    }

    #[test]
    fn multiple_regions_concatenate_and_forced_flag_parses() {
        let pes = presentation_pes_with_regions(
            0,
            90_000,
            &[
                region(0x00, 1, &text_item("One")),
                region(0xc0, 2, &text_item("Two")),
            ],
            &[],
        );
        let segment = DialogPresentationSegment::parse(&pes).expect("valid segment");
        assert_eq!(segment.regions.len(), 2);
        assert!(!segment.regions[0].continuous_presentation);
        assert!(!segment.regions[0].forced);
        assert!(segment.regions[1].continuous_presentation);
        assert!(segment.regions[1].forced);
        assert_eq!(segment.regions[1].region_style_id, 2);
        assert_eq!(segment.text(), "OneTwo");

        let file = TempFile::new("regions.textst", &pes);
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs[0].text, "OneTwo");
    }

    #[test]
    fn line_break_emits_newline() {
        let mut content = text_item("First");
        content.extend_from_slice(&content_item(0x0a, &[]));
        content.extend_from_slice(&text_item("Second"));
        let file = TempFile::new("linebreak.textst", &presentation_pes(0, 90_000, &content));
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs[0].text, "First\nSecond");
    }

    #[test]
    fn bold_and_italic_styles_map_to_html_tags() {
        for &(style, expected) in &[
            (1u8, "<b>Word</b>"),
            (5, "<b>Word</b>"),
            (2, "<i>Word</i>"),
            (6, "<i>Word</i>"),
            (3, "<b><i>Word</i></b>"),
            (7, "<b><i>Word</i></b>"),
        ] {
            let mut content = font_style_item(style);
            content.extend_from_slice(&text_item("Word"));
            content.extend_from_slice(&content_item(0x0b, &[]));
            let segment = DialogPresentationSegment::parse(&presentation_pes(0, 90_000, &content))
                .expect("valid segment");
            assert_eq!(segment.text(), expected, "font style {style}");
        }
    }

    #[test]
    fn pending_end_style_is_appended_at_region_end() {
        let mut content = font_style_item(1);
        content.extend_from_slice(&text_item("Open"));
        let segment = DialogPresentationSegment::parse(&presentation_pes(0, 90_000, &content))
            .expect("valid segment");
        assert_eq!(segment.text(), "<b>Open</b>");
    }

    #[test]
    fn font_set_size_color_content_parsed_without_text() {
        let mut content = content_item(0x02, &[9]);
        content.extend_from_slice(&text_item("Styled"));
        content.extend_from_slice(&content_item(0x04, &[42]));
        content.extend_from_slice(&content_item(0x05, &[4]));
        let segment = DialogPresentationSegment::parse(&presentation_pes(0, 90_000, &content))
            .expect("valid segment");
        assert_eq!(segment.text(), "Styled");
        let items = &segment.regions[0].content;
        assert_eq!(items.len(), 4);
        assert_eq!(
            items[0],
            SubtitleRegionContent::ChangeFontSet {
                escape_code: 27,
                font_id: 9,
            }
        );
        assert_eq!(items[2].data_type(), 0x04);
        assert_eq!(items[3].data_type(), 0x05);
    }

    #[test]
    fn palette_update_entries_parse_in_presentation_segment() {
        let pes = presentation_pes_with_regions(
            0,
            90_000,
            &[region(0, 1, &text_item("Pal"))],
            &[(5, 81, 240, 90, 255)],
        );
        let segment = DialogPresentationSegment::parse(&pes).expect("valid segment");
        assert!(segment.palette_update);
        assert_eq!(
            segment.palette_updates,
            vec![Palette {
                palette_entry_id: 5,
                y: 81,
                cr: 240,
                cb: 90,
                t: 255,
            }]
        );
        assert_eq!(segment.text(), "Pal");
    }

    #[test]
    fn style_segment_before_cue_loads_and_is_skipped() {
        let file_bytes = concat(&[
            style_pes(&[region_style_bytes()], &[], &[(1, 81, 240, 90, 255)], 1),
            presentation_pes(90_000, 180_000, &text_item("After style")),
            presentation_pes(270_000, 360_000, &text_item("Second")),
        ]);
        let file = TempFile::new("styled.textst", &file_bytes);
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].text, "After style");
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[1].text, "Second");
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            3000.0
        );
    }

    #[test]
    fn style_segment_only_file_fails_load() {
        let file = TempFile::new(
            "styleonly.textst",
            &style_pes(&[region_style_bytes()], &[], &[], 1),
        );
        assert!(!TextSt.is_mine(&[], &file.name()));
        let result = load(&TextSt, &file.name());
        assert!(matches!(result, Err(FormatError::LoadFailed(_))));
    }

    #[test]
    fn truncated_bytes_never_panic() {
        let valid = presentation_pes(90_000, 180_000, &text_item("Complete"));
        for len in 0..valid.len() {
            let truncated = &valid[..len];
            let _ = DialogPresentationSegment::parse(truncated);
        }
        let style = style_pes(
            &[region_style_bytes()],
            &[user_style_bytes()],
            &[(1, 1, 2, 3, 4)],
            3,
        );
        for len in 0..style.len() {
            let truncated = &style[..len];
            let _ = DialogStyleSegment::parse(truncated);
        }
        // A truncated file still parses safely (and fails cleanly) through the trait.
        let file = TempFile::new("cut.textst", &valid[..valid.len() - 3]);
        assert!(matches!(
            load(&TextSt, &file.name()),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(!TextSt.is_mine(&[], &file.name()));
    }

    #[test]
    fn malformed_lengths_never_panic() {
        // Region length claims far more than the buffer holds.
        let mut evil_region = vec![0u8, 1];
        evil_region.extend_from_slice(&word(60_000));
        evil_region.extend_from_slice(&text_item("Boom"));
        let pes = presentation_pes_with_regions(0, 90_000, &[evil_region], &[]);
        assert!(DialogPresentationSegment::parse(&pes).is_none());

        // A content item whose data length overruns the buffer.
        let mut content = vec![27, 0x01, 250];
        content.extend_from_slice(b"short");
        let pes = presentation_pes(0, 90_000, &content);
        assert!(DialogPresentationSegment::parse(&pes).is_none());

        // Random-ish garbage behind a private-stream-2 header.
        let garbage: Vec<u8> = (0..512u32).map(|i| (i * 37 + 11) as u8).collect();
        let mut file_bytes = vec![0, 0, 1, 0xbf];
        file_bytes.extend_from_slice(&garbage);
        let file = TempFile::new("garbage.textst", &file_bytes);
        let _ = load(&TextSt, &file.name());
        assert!(!TextSt.is_mine(&[], &file.name()));
    }

    #[test]
    fn zero_pes_size_does_not_hang() {
        let mut file_bytes = Vec::new();
        for _ in 0..64 {
            file_bytes.extend_from_slice(&[0, 0, 1, 0xbf, 0, 0, 0x82, 0, 0]);
        }
        // The loop only terminates if the zero size still advances by 6.
        let file = TempFile::new("zerosize.textst", &file_bytes);
        assert!(matches!(
            load(&TextSt, &file.name()),
            Err(FormatError::LoadFailed(_))
        ));
    }

    #[test]
    fn missing_file_and_empty_name_fail() {
        let missing = std::env::temp_dir()
            .join(format!("w17-textst-missing-{}.textst", std::process::id()))
            .to_string_lossy()
            .into_owned();
        let _ = std::fs::remove_file(&missing);
        assert!(matches!(
            load(&TextSt, &missing),
            Err(FormatError::LoadFailed(_))
        ));
        assert!(!TextSt.is_mine(&[], &missing));

        assert!(matches!(load(&TextSt, ""), Err(FormatError::LoadFailed(_))));
        assert!(!TextSt.is_mine(&[], ""));
    }

    #[test]
    fn m2ts_loads_cue_from_transport_packet() {
        let pes = presentation_pes(90_000, 180_000, &text_item("In TS"));
        let bytes = m2ts_file(ts_packet(TEXT_SUBTITLE_STREAM_PID, &pes, None));
        assert!(detect_m2ts_format(&bytes));
        let file = TempFile::new("movie.m2ts", &bytes);
        assert!(TextSt.is_mine(&[], &file.name()));
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(subtitle.paragraphs[0].text, "In TS");
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 2000.0);
    }

    #[test]
    fn m2ts_loads_cue_with_adaptation_field() {
        let pes = presentation_pes(90_000, 180_000, &text_item("Adapted"));
        let bytes = m2ts_file(ts_packet(TEXT_SUBTITLE_STREAM_PID, &pes, Some(7)));
        let file = TempFile::new("adapted.m2ts", &bytes);
        let subtitle = load(&TextSt, &file.name()).expect("load succeeds");
        assert_eq!(subtitle.paragraphs[0].text, "Adapted");
    }

    #[test]
    fn m2ts_wrong_pid_is_ignored() {
        let pes = presentation_pes(90_000, 180_000, &text_item("Wrong PID"));
        let bytes = m2ts_file(ts_packet(0x1000, &pes, None));
        let file = TempFile::new("wrongpid.m2ts", &bytes);
        assert!(!TextSt.is_mine(&[], &file.name()));
        assert!(matches!(
            load(&TextSt, &file.name()),
            Err(FormatError::LoadFailed(_))
        ));
    }

    #[test]
    fn standard_188_ts_rejected_by_is_mine() {
        let pes = presentation_pes(90_000, 180_000, &text_item("Standard"));
        let bytes = standard_ts_file(ts_packet(TEXT_SUBTITLE_STREAM_PID, &pes, None));
        assert!(!detect_m2ts_format(&bytes));
        let file = TempFile::new("standard.m2ts", &bytes);
        assert!(!TextSt.is_mine(&[], &file.name()));
    }

    #[test]
    fn wrong_extension_rejected_and_textst_accepted() {
        let pes = presentation_pes(90_000, 180_000, &text_item("Ext"));
        let wrong = TempFile::new("cue.srt", &pes);
        assert!(!TextSt.is_mine(&[], &wrong.name()));

        let right = TempFile::new("cue.TEXTST", &pes);
        assert!(TextSt.is_mine(&[], &right.name()));

        // A .m2ts name needs the M2TS container shape, not raw PES bytes.
        let fake_m2ts = TempFile::new("cue.m2ts", &pes);
        assert!(!TextSt.is_mine(&[], &fake_m2ts.name()));
    }

    #[test]
    fn unknown_content_type_is_skipped() {
        let mut content = text_item("A");
        content.extend_from_slice(&content_item(0x77, &[9, 9, 9]));
        content.extend_from_slice(&text_item("B"));
        let segment = DialogPresentationSegment::parse(&presentation_pes(0, 90_000, &content))
            .expect("valid segment");
        assert_eq!(segment.text(), "AB");
        assert_eq!(segment.regions[0].content.len(), 2);
    }

    #[test]
    fn invalid_utf8_text_becomes_replacement_char() {
        let content = content_item(0x01, &[0xff, b'A']);
        let segment = DialogPresentationSegment::parse(&presentation_pes(0, 90_000, &content))
            .expect("valid segment");
        assert_eq!(segment.text(), "\u{fffd}A");
    }

    #[test]
    fn to_text_is_serialize_failed() {
        let subtitle = Subtitle::empty();
        let result = TextSt.to_text(&subtitle, "title".to_string());
        assert!(matches!(result, Err(FormatError::SerializeFailed(_))));
    }
}
