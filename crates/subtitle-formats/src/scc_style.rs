//! CEA-608 mid-row style codes and the tags that select them.
//!
//! This is the port of the C# writer's style block in
//! `ScenaristClosedCaptions` (`StyleMarker`, `SccStyle`, `GetMidRowCode`,
//! `GetNearestSccColor`, `ReplaceStyleTagsWithMidRowCodes`, `IsTag`,
//! `ApplyTag`, `GetFontTagColor`, `GetWebVttClassColor`) and of
//! `HtmlUtil.GetColorFromString`.
//!
//! A style change is written as a CEA-608 mid-row code, which takes one screen
//! cell. The prepared line therefore carries one [`STYLE_MARKER`] character per
//! code - so line width and centering stay correct - and the codes themselves
//! travel in a parallel list, in the order their markers appear.
//!
//! # Tag rules
//!
//! Only `<i>`, `<u>`, `<font color=...>`, `<c>` / `<c.class>` and their closing
//! forms map to CEA-608. Every other tag (bold, ruby, voice spans...) has no
//! CEA-608 equivalent and is dropped while its text is kept. A `<` that does
//! not start a tag is literal text, as in "a < b".
//!
//! CEA-608 has no black foreground code, so black quantizes to white, and
//! italics live in the same code slot as the colours: italic always wins and is
//! always white.

// The writer in `scc.rs` adopts these helpers when it learns to emit styles;
// until then the tests are their only callers.
#![cfg_attr(not(test), allow(dead_code))]

/// The character that stands in for a mid-row code in a prepared line.
///
/// It comes from the Unicode private use area, so it cannot collide with
/// subtitle text, and it occupies exactly one screen cell - which is what a
/// mid-row code does when displayed (it shows as a space).
pub(crate) const STYLE_MARKER: char = '\u{e000}';

/// The mid-row code for white without underline; the state every row starts in.
const MID_ROW_WHITE: &str = "9120";
/// The mid-row code for italics (always white per CEA-608).
const MID_ROW_ITALIC: &str = "91ae";
/// The mid-row code for italics with underline.
const MID_ROW_ITALIC_UNDERLINE: &str = "912f";

/// An RGBA colour, the port's stand-in for SkiaSharp's `SKColor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Color {
    pub(crate) r: u8,
    pub(crate) g: u8,
    pub(crate) b: u8,
    pub(crate) a: u8,
}

impl Color {
    /// The colour CEA-608 calls white, and what an absent colour means.
    pub(crate) const WHITE: Self = Self::from_rgb(0x00ff_ffff);

    const fn from_rgb(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
            a: 0xff,
        }
    }
}

/// The style tags open at the current position while a line is written.
///
/// The counters nest, so `<i><i>x</i>y</i>` needs both closing tags before the
/// text is upright again; the colour stack does the same for font tags.
#[derive(Clone, Debug, Default)]
pub(crate) struct SccStyle {
    /// Nesting depth of `<i>`.
    pub(crate) italic: u32,
    /// Nesting depth of `<u>`.
    pub(crate) underline: u32,
    /// Stack of open colours, innermost last.
    pub(crate) colors: Vec<Color>,
}

impl SccStyle {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The innermost open colour, or white when none is open.
    pub(crate) fn color(&self) -> Color {
        self.colors.last().copied().unwrap_or(Color::WHITE)
    }
}

/// The mid-row code to write for the current style.
fn get_mid_row_code(style: &SccStyle) -> &'static str {
    if style.italic > 0 {
        // CEA-608 encodes italics in the same slot as the colours, so italics
        // is always white - coloured italics do not exist in the format.
        if style.underline > 0 {
            MID_ROW_ITALIC_UNDERLINE
        } else {
            MID_ROW_ITALIC
        }
    } else {
        mid_row_color_code(nearest_scc_color(style.color()), style.underline > 0)
    }
}

/// Map an arbitrary colour to one of the seven CEA-608 foreground colours.
///
/// Each channel is quantized against a threshold that follows the strongest
/// channel, so a dark green still becomes green. Black (no channel at all) stays
/// white: there is no black foreground code.
fn nearest_scc_color(color: Color) -> Color {
    let threshold = 64u8.max(color.r.max(color.g).max(color.b) / 2);
    let red = color.r >= threshold;
    let green = color.g >= threshold;
    let blue = color.b >= threshold;
    match (red, green, blue) {
        (true, true, true) | (false, false, false) => Color::WHITE,
        (true, true, false) => Color::from_rgb(0x00ff_ff00),
        (true, false, true) => Color::from_rgb(0x00ff_00ff),
        (false, true, true) => Color::from_rgb(0x0000_ffff),
        (true, false, false) => Color::from_rgb(0x00ff_0000),
        (false, true, false) => Color::from_rgb(0x0000_ff00),
        (false, false, true) => Color::from_rgb(0x0000_00ff),
    }
}

/// The mid-row code for one of the seven quantized colours.
fn mid_row_color_code(color: Color, underline: bool) -> &'static str {
    let (red, green, blue) = (color.r > 0x7f, color.g > 0x7f, color.b > 0x7f);
    let (regular, underlined) = match (red, green, blue) {
        (true, true, true) | (false, false, false) => ("9120", "91a1"),
        (true, true, false) => ("912a", "91ab"),
        (true, false, true) => ("912c", "91ad"),
        (false, true, true) => ("9126", "91a7"),
        (true, false, false) => ("91a8", "9129"),
        (false, true, false) => ("91a2", "9123"),
        (false, false, true) => ("91a4", "9125"),
    };
    if underline { underlined } else { regular }
}

/// Replace the style tags of one line with [`STYLE_MARKER`] plus the mid-row
/// code to write for each change, and return the prepared line.
///
/// `codes` receives the codes in marker order. `style` carries across lines on
/// purpose: a row starts white, upright and un-underlined, so a style still open
/// from the previous row is written again at the first character of this one.
pub(crate) fn replace_style_tags_with_mid_row_codes(
    line: &str,
    style: &mut SccStyle,
    codes: &mut Vec<String>,
) -> String {
    let characters: Vec<char> = line.chars().collect();
    let mut output = String::with_capacity(line.len());
    let mut current_code = MID_ROW_WHITE;
    let mut style_changed = true;
    let mut index = 0;
    while index < characters.len() {
        if characters[index] == STYLE_MARKER {
            // Never in real subtitle text, and it must not be taken for a code
            // marker the caller already owns.
            index += 1;
            continue;
        }

        if characters[index] == '<'
            && let Some(end) = closing_angle(&characters, index)
            && is_tag(&characters, index, end)
        {
            let tag: String = characters[index + 1..end].iter().collect();
            apply_tag(&tag, style);
            style_changed = true;
            index = end + 1;
            continue;
        }

        if style_changed {
            // Written only now that a character follows, so a style closed at
            // the end of a line costs no cell for a reset nothing is visible
            // after.
            let new_code = get_mid_row_code(style);
            if new_code != current_code {
                output.push(STYLE_MARKER);
                codes.push(new_code.to_string());
                current_code = new_code;
            }
            style_changed = false;
        }

        output.push(characters[index]);
        index += 1;
    }
    output
}

/// The index of the `>` that closes the tag starting at `start`.
fn closing_angle(characters: &[char], start: usize) -> Option<usize> {
    characters
        .iter()
        .skip(start + 1)
        .position(|character| *character == '>')
        .map(|offset| start + 1 + offset)
}

/// Whether `<...start...end>` is a tag rather than literal text.
///
/// A stray `<` is text (`a < b`), and a `<` that opens before the `>` closes is
/// text too, so `a <b <c>` does not swallow the rest of the line.
fn is_tag(characters: &[char], start: usize, end: usize) -> bool {
    if end <= start {
        return false;
    }
    let mut index = start + 1;
    if characters.get(index) == Some(&'/') {
        index += 1;
    }
    if index >= end
        || !characters
            .get(index)
            .is_some_and(|character| character.is_alphabetic())
    {
        return false;
    }
    match characters
        .iter()
        .skip(start + 1)
        .position(|character| *character == '<')
    {
        Some(offset) => start + 1 + offset > end,
        None => true,
    }
}

/// Apply one tag to the open style; unknown tags are dropped.
fn apply_tag(tag: &str, style: &mut SccStyle) {
    let lower = tag.to_ascii_lowercase();
    match lower.as_str() {
        "i" => style.italic += 1,
        "/i" => style.italic = style.italic.saturating_sub(1),
        "u" => style.underline += 1,
        "/u" => style.underline = style.underline.saturating_sub(1),
        "/font" | "/c" => {
            style.colors.pop();
        }
        _ => {
            if lower.starts_with("font") {
                style.colors.push(font_tag_color(&lower));
            } else if lower == "c" || lower.starts_with("c.") {
                style.colors.push(webvtt_class_color(&lower));
            }
            // Any other tag (bold, ruby, voice spans...) has no CEA-608
            // equivalent and is dropped.
        }
    }
}

/// Read the colour of a `font` tag; the value may be quoted or bare.
///
/// A colour-less or unknown `font` tag means white.
fn font_tag_color(tag: &str) -> Color {
    let Some(color_start) = tag.find("color") else {
        return Color::WHITE;
    };
    let Some(equals_offset) = tag[color_start..].find('=') else {
        return Color::WHITE;
    };
    let value = tag[color_start + equals_offset + 1..].trim_start();
    let value = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let rest = &value[quote.len_utf8()..];
            match rest.find(quote) {
                Some(end) => &rest[..end],
                None => rest,
            }
        }
        _ => match value.find(' ') {
            Some(space) if space > 0 => &value[..space],
            _ => value,
        },
    };
    let value = value.trim();
    if value.is_empty() {
        Color::WHITE
    } else {
        get_color_from_string(value)
    }
}

/// Read the colour of a WebVTT class tag, e.g. `c.yellow` or `c.colorFFFF00`.
///
/// Classes that are not colours (languages, `bg_black`...) give white.
fn webvtt_class_color(tag: &str) -> Color {
    for class in tag.split('.') {
        if class.is_empty() || class.eq_ignore_ascii_case("c") {
            continue;
        }
        let name = if class.len() == "color".len() + 6
            && class
                .get(.."color".len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("color"))
        {
            format!("#{}", &class["color".len()..])
        } else {
            class.to_string()
        };
        let color = get_color_from_string(&name);
        if color != Color::WHITE {
            return color;
        }
    }
    Color::WHITE
}

/// Read a colour the way `HtmlUtil.GetColorFromString` does.
///
/// Accepts `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`, `rgba(r,g,b,a)` and the
/// HTML colour names. Anything unreadable is white, never an error.
pub(crate) fn get_color_from_string(text: &str) -> Color {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("rgb(") {
        return function_color(&lower, 4, false);
    }
    if lower.starts_with("rgba(") {
        return function_color(&lower, 5, true);
    }
    if text.len() == 9 && lower.starts_with('#') {
        let alpha = lower
            .get(7..9)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .unwrap_or(0xff);
        return match lower.get(1..7).and_then(parse_hex_rgb) {
            Some(color) => Color { a: alpha, ..color },
            None => Color::WHITE,
        };
    }
    match lower.strip_prefix('#') {
        Some(hex) if hex.len() == 6 => parse_hex_rgb(hex).unwrap_or(Color::WHITE),
        Some(hex) if hex.len() == 3 => parse_short_hex(hex).unwrap_or(Color::WHITE),
        Some(_) => Color::WHITE,
        None => named_color(&lower).unwrap_or(Color::WHITE),
    }
}

/// Read `rgb(r,g,b)` or `rgba(r,g,b,a)`; `prefix_len` skips the function name.
fn function_color(lower: &str, prefix_len: usize, with_alpha: bool) -> Color {
    let compact: String = lower
        .chars()
        .filter(|character| *character != ' ')
        .collect();
    let Some(body) = compact.get(prefix_len..) else {
        return Color::WHITE;
    };
    let parts: Vec<&str> = body
        .trim_end_matches(')')
        .split(',')
        .filter(|part| !part.is_empty())
        .collect();
    let (Some(r), Some(g), Some(b)) = (part_u8(&parts, 0), part_u8(&parts, 1), part_u8(&parts, 2))
    else {
        return Color::WHITE;
    };
    let mut alpha = 0xff;
    if with_alpha
        && parts.len() == 4
        && let Ok(value) = parts[3].parse::<f32>()
        && (0.0..1.0).contains(&value)
    {
        alpha = (value * 255.0) as u8;
    }
    Color { r, g, b, a: alpha }
}

fn part_u8(parts: &[&str], index: usize) -> Option<u8> {
    parts.get(index)?.parse().ok()
}

/// Read a six-digit hex colour, without the `#`.
fn parse_hex_rgb(hex: &str) -> Option<Color> {
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color { r, g, b, a: 0xff })
}

/// Read a three-digit hex colour, without the `#`; each digit is doubled.
fn parse_short_hex(hex: &str) -> Option<Color> {
    if hex.len() != 3 {
        return None;
    }
    let mut channels = [0u8; 3];
    for (index, byte) in hex.bytes().enumerate() {
        let digit = (byte as char).to_digit(16)?;
        channels[index] = (digit * 17) as u8;
    }
    Some(Color {
        r: channels[0],
        g: channels[1],
        b: channels[2],
        a: 0xff,
    })
}

/// Look up one of the HTML colour names; the lookup is case-insensitive.
fn named_color(name: &str) -> Option<Color> {
    if name == "transparent" {
        return Some(Color {
            r: 0xff,
            g: 0xff,
            b: 0xff,
            a: 0,
        });
    }
    named_colors()
        .iter()
        .find(|(known, _)| name.eq_ignore_ascii_case(known))
        .map(|(_, rgb)| Color::from_rgb(*rgb))
}

/// The HTML/CSS colour names `ColorTranslator.FromHtml` understands.
fn named_colors() -> &'static [(&'static str, u32)] {
    &[
        ("aliceblue", 0x00f0_f8ff),
        ("antiquewhite", 0x00fa_ebd7),
        ("aqua", 0x0000_ffff),
        ("aquamarine", 0x007f_ffd4),
        ("azure", 0x00f0_ffff),
        ("beige", 0x00f5_f5dc),
        ("bisque", 0x00ff_e4c4),
        ("black", 0x0000_0000),
        ("blanchedalmond", 0x00ff_ebcd),
        ("blue", 0x0000_00ff),
        ("blueviolet", 0x008a_2be2),
        ("brown", 0x00a5_2a2a),
        ("burlywood", 0x00de_b887),
        ("cadetblue", 0x005f_9ea0),
        ("chartreuse", 0x007f_ff00),
        ("chocolate", 0x00d2_691e),
        ("coral", 0x00ff_7f50),
        ("cornflowerblue", 0x0064_95ed),
        ("cornsilk", 0x00ff_f8dc),
        ("crimson", 0x00dc_143c),
        ("cyan", 0x0000_ffff),
        ("darkblue", 0x0000_008b),
        ("darkcyan", 0x0000_8b8b),
        ("darkgoldenrod", 0x00b8_860b),
        ("darkgray", 0x00a9_a9a9),
        ("darkgreen", 0x0000_6400),
        ("darkgrey", 0x00a9_a9a9),
        ("darkkhaki", 0x00bd_b76b),
        ("darkmagenta", 0x008b_008b),
        ("darkolivegreen", 0x0055_6b2f),
        ("darkorange", 0x00ff_8c00),
        ("darkorchid", 0x0099_32cc),
        ("darkred", 0x008b_0000),
        ("darksalmon", 0x00e9_967a),
        ("darkseagreen", 0x008f_bc8f),
        ("darkslateblue", 0x0048_3d8b),
        ("darkslategray", 0x002f_4f4f),
        ("darkslategrey", 0x002f_4f4f),
        ("darkturquoise", 0x0000_ced1),
        ("darkviolet", 0x0094_00d3),
        ("deeppink", 0x00ff_1493),
        ("deepskyblue", 0x0000_bfff),
        ("dimgray", 0x0069_6969),
        ("dimgrey", 0x0069_6969),
        ("dodgerblue", 0x001e_90ff),
        ("firebrick", 0x00b2_2222),
        ("floralwhite", 0x00ff_faf0),
        ("forestgreen", 0x0022_8b22),
        ("fuchsia", 0x00ff_00ff),
        ("gainsboro", 0x00dc_dcdc),
        ("ghostwhite", 0x00f8_f8ff),
        ("gold", 0x00ff_d700),
        ("goldenrod", 0x00da_a520),
        ("gray", 0x0080_8080),
        ("green", 0x0000_8000),
        ("greenyellow", 0x00ad_ff2f),
        ("grey", 0x0080_8080),
        ("honeydew", 0x00f0_fff0),
        ("hotpink", 0x00ff_69b4),
        ("indianred", 0x00cd_5c5c),
        ("indigo", 0x004b_0082),
        ("ivory", 0x00ff_fff0),
        ("khaki", 0x00f0_e68c),
        ("lavender", 0x00e6_e6fa),
        ("lavenderblush", 0x00ff_f0f5),
        ("lawngreen", 0x007c_fc00),
        ("lemonchiffon", 0x00ff_facd),
        ("lightblue", 0x00ad_d8e6),
        ("lightcoral", 0x00f0_8080),
        ("lightcyan", 0x00e0_ffff),
        ("lightgoldenrodyellow", 0x00fa_fad2),
        ("lightgray", 0x00d3_d3d3),
        ("lightgreen", 0x0090_ee90),
        ("lightgrey", 0x00d3_d3d3),
        ("lightpink", 0x00ff_b6c1),
        ("lightsalmon", 0x00ff_a07a),
        ("lightseagreen", 0x0020_b2aa),
        ("lightskyblue", 0x0087_cefa),
        ("lightslategray", 0x0077_8899),
        ("lightslategrey", 0x0077_8899),
        ("lightsteelblue", 0x00b0_c4de),
        ("lightyellow", 0x00ff_ffe0),
        ("lime", 0x0000_ff00),
        ("limegreen", 0x0032_cd32),
        ("linen", 0x00fa_f0e6),
        ("magenta", 0x00ff_00ff),
        ("maroon", 0x0080_0000),
        ("mediumaquamarine", 0x0066_cdaa),
        ("mediumblue", 0x0000_00cd),
        ("mediumorchid", 0x00ba_55d3),
        ("mediumpurple", 0x0093_70db),
        ("mediumseagreen", 0x003c_b371),
        ("mediumslateblue", 0x007b_68ee),
        ("mediumspringgreen", 0x0000_fa9a),
        ("mediumturquoise", 0x0048_d1cc),
        ("mediumvioletred", 0x00c7_1585),
        ("midnightblue", 0x0019_1970),
        ("mintcream", 0x00f5_fffa),
        ("mistyrose", 0x00ff_e4e1),
        ("moccasin", 0x00ff_e4b5),
        ("navajowhite", 0x00ff_dead),
        ("navy", 0x0000_0080),
        ("oldlace", 0x00fd_f5e6),
        ("olive", 0x0080_8000),
        ("olivedrab", 0x006b_8e23),
        ("orange", 0x00ff_a500),
        ("orangered", 0x00ff_4500),
        ("orchid", 0x00da_70d6),
        ("palegoldenrod", 0x00ee_e8aa),
        ("palegreen", 0x0098_fb98),
        ("paleturquoise", 0x00af_eeee),
        ("palevioletred", 0x00db_7093),
        ("papayawhip", 0x00ff_efd5),
        ("peachpuff", 0x00ff_dab9),
        ("peru", 0x00cd_853f),
        ("pink", 0x00ff_c0cb),
        ("plum", 0x00dd_a0dd),
        ("powderblue", 0x00b0_e0e6),
        ("purple", 0x0080_0080),
        ("red", 0x00ff_0000),
        ("rosybrown", 0x00bc_8f8f),
        ("royalblue", 0x0041_69e1),
        ("saddlebrown", 0x008b_4513),
        ("salmon", 0x00fa_8072),
        ("sandybrown", 0x00f4_a460),
        ("seagreen", 0x002e_8b57),
        ("seashell", 0x00ff_f5ee),
        ("sienna", 0x00a0_522d),
        ("silver", 0x00c0_c0c0),
        ("skyblue", 0x0087_ceeb),
        ("slateblue", 0x006a_5acd),
        ("slategray", 0x0070_8090),
        ("slategrey", 0x0070_8090),
        ("snow", 0x00ff_fafa),
        ("springgreen", 0x0000_ff7f),
        ("steelblue", 0x0046_82b4),
        ("tan", 0x00d2_b48c),
        ("teal", 0x0000_8080),
        ("thistle", 0x00d8_bfd8),
        ("tomato", 0x00ff_6347),
        ("turquoise", 0x0040_e0d0),
        ("violet", 0x00ee_82ee),
        ("wheat", 0x00f5_deb3),
        ("white", 0x00ff_ffff),
        ("whitesmoke", 0x00f5_f5f5),
        ("yellow", 0x00ff_ff00),
        ("yellowgreen", 0x009a_cd32),
    ]
}

/// Replace characters CEA-608 has no code for with their ASCII spelling.
///
/// This runs before line measurement so the expanded text is what gets wrapped;
/// the writer would otherwise refuse a caption over an ellipsis.
pub(crate) fn transliterate(text: &str) -> String {
    text.replace('…', "...")
        .replace('Æ', "AE")
        .replace('æ', "ae")
        .replace('Œ', "OE")
        .replace('œ', "oe")
        .replace('€', "EUR")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run one line through the port, keeping the style for the next line.
    fn prepare(style: &mut SccStyle, line: &str) -> (String, Vec<String>) {
        let mut codes = Vec::new();
        let text = replace_style_tags_with_mid_row_codes(line, style, &mut codes);
        (text, codes)
    }

    #[test]
    fn html_color_names_are_read_like_the_csharp_helper() {
        assert_eq!(
            get_color_from_string("yellow"),
            Color::from_rgb(0x00ff_ff00)
        );
        assert_eq!(get_color_from_string("White"), Color::WHITE);
        assert_eq!(get_color_from_string("green"), Color::from_rgb(0x0000_8000));
        assert_eq!(get_color_from_string("blue"), Color::from_rgb(0x0000_00ff));
        assert_eq!(get_color_from_string("cyan"), Color::from_rgb(0x0000_ffff));
        assert_eq!(get_color_from_string("red"), Color::from_rgb(0x00ff_0000));
        assert_eq!(
            get_color_from_string("magenta"),
            Color::from_rgb(0x00ff_00ff)
        );
        assert_eq!(get_color_from_string("black"), Color::from_rgb(0x0000_0000));
        assert_eq!(get_color_from_string("gray"), Color::from_rgb(0x0080_8080));
        assert_eq!(
            get_color_from_string("lightsteelblue"),
            Color::from_rgb(0x00b0_c4de)
        );
        assert_eq!(get_color_from_string("TRANSPARENT").a, 0);
    }

    #[test]
    fn hex_colors_are_read_in_all_three_lengths() {
        assert_eq!(
            get_color_from_string("#ff0000"),
            Color::from_rgb(0x00ff_0000)
        );
        assert_eq!(
            get_color_from_string("#00FF00"),
            Color::from_rgb(0x0000_ff00)
        );
        assert_eq!(get_color_from_string("#0f0"), Color::from_rgb(0x0000_ff00));
        assert_eq!(
            get_color_from_string("#11223380"),
            Color {
                r: 0x11,
                g: 0x22,
                b: 0x33,
                a: 0x80
            }
        );
        assert_eq!(
            get_color_from_string("#112233zz"),
            Color {
                r: 0x11,
                g: 0x22,
                b: 0x33,
                a: 0xff
            },
            "an unreadable alpha falls back to opaque, like the C# helper"
        );
        assert_eq!(get_color_from_string("#12345"), Color::WHITE);
        assert_eq!(get_color_from_string("#"), Color::WHITE);
    }

    #[test]
    fn rgb_and_rgba_functions_are_read() {
        assert_eq!(
            get_color_from_string("rgb(255,0,0)"),
            Color::from_rgb(0x00ff_0000)
        );
        assert_eq!(
            get_color_from_string("RGB( 0 , 128 , 255 )"),
            Color::from_rgb(0x0000_80ff)
        );
        assert_eq!(
            get_color_from_string("rgba(0,0,255,0.5)"),
            Color {
                r: 0,
                g: 0,
                b: 0xff,
                a: 127
            }
        );
        assert_eq!(
            get_color_from_string("rgba(0,0,255,1)"),
            Color::from_rgb(0x0000_00ff),
            "an alpha of 1 is opaque, not 255/255"
        );
        assert_eq!(get_color_from_string("rgb(300,0,0)"), Color::WHITE);
        assert_eq!(get_color_from_string("rgb()"), Color::WHITE);
        assert_eq!(get_color_from_string("rgb(1,2)"), Color::WHITE);
    }

    #[test]
    fn unreadable_colors_are_white_not_errors() {
        assert_eq!(get_color_from_string("notacolor"), Color::WHITE);
        assert_eq!(get_color_from_string(""), Color::WHITE);
        assert_eq!(get_color_from_string(" #ff0000"), Color::WHITE);
    }

    #[test]
    fn a_font_tag_becomes_its_mid_row_code() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<font color=\"yellow\">Hi</font>");
        assert_eq!(text, format!("{STYLE_MARKER}Hi"));
        assert_eq!(codes, ["912a"]);
        assert_eq!(style.colors, Vec::new(), "the closing tag pops the colour");
    }

    #[test]
    fn tag_values_may_be_single_quoted_or_bare() {
        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<font color='#00ff00'>x");
        assert_eq!(codes, ["91a2"]);

        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<font color=magenta size=3>x");
        assert_eq!(codes, ["912c"]);
    }

    #[test]
    fn a_color_less_font_tag_means_white() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<font size=3>x");
        assert_eq!(text, "x");
        assert!(codes.is_empty());
    }

    #[test]
    fn unknown_tags_are_dropped_and_literal_angles_kept() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<b>Bold</b> and a < b");
        assert_eq!(text, "Bold and a < b");
        assert!(codes.is_empty());

        let mut style = SccStyle::new();
        let (text, _) = prepare(&mut style, "</> <3 <a<b>c");
        assert_eq!(text, "</> <3 <ac");
    }

    #[test]
    fn italic_wins_over_colour_and_is_always_white() {
        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<i><font color=\"red\">x</font></i>");
        assert_eq!(codes, ["91ae"]);

        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<u><i><font color=\"blue\">x");
        assert_eq!(codes, ["912f"]);
    }

    #[test]
    fn underline_selects_the_underlined_code_column() {
        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<u>x");
        assert_eq!(codes, ["91a1"]);

        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<u><font color=\"blue\">x");
        assert_eq!(codes, ["9125"]);
    }

    #[test]
    fn nested_tags_need_every_closing_tag() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<i>a</i>b");
        assert_eq!(text, format!("{STYLE_MARKER}a{STYLE_MARKER}b"));
        assert_eq!(codes, ["91ae", "9120"]);
        assert_eq!(style.italic, 0);
    }

    #[test]
    fn a_style_closed_at_the_end_of_a_line_costs_no_cell() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<font color=\"red\">a</font>");
        assert_eq!(text, format!("{STYLE_MARKER}a"));
        assert_eq!(codes, ["91a8"]);
    }

    #[test]
    fn the_style_is_reopened_at_the_start_of_the_next_line() {
        let mut style = SccStyle::new();
        let (first, first_codes) = prepare(&mut style, "<font color=\"red\">one");
        assert_eq!(first_codes, ["91a8"]);

        // A row starts white, so the still-open red is written again.
        let (second, second_codes) = prepare(&mut style, "two");
        assert_eq!(second, format!("{STYLE_MARKER}two"));
        assert_eq!(second_codes, ["91a8"]);

        let (third, third_codes) = prepare(&mut style, "</font>three");
        assert_eq!(third, "three");
        assert!(
            third_codes.is_empty(),
            "the row is white again, which is where every row starts"
        );
        assert_eq!(first, format!("{STYLE_MARKER}one"));
    }

    #[test]
    fn the_first_line_starts_white_without_a_code() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "plain");
        assert_eq!(text, "plain");
        assert!(codes.is_empty());
    }

    #[test]
    fn an_existing_marker_in_the_text_is_skipped() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, &format!("a{STYLE_MARKER}b"));
        assert_eq!(text, "ab");
        assert!(codes.is_empty());
    }

    #[test]
    fn a_marker_takes_exactly_one_screen_cell() {
        let mut style = SccStyle::new();
        let (text, _) = prepare(&mut style, "<i>abc</i>");
        assert_eq!(text.chars().count(), 4, "one marker plus three letters");
    }

    #[test]
    fn each_style_change_in_a_line_gets_its_own_code() {
        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<font color=\"red\">a<font color=\"blue\">b");
        assert_eq!(text, format!("{STYLE_MARKER}a{STYLE_MARKER}b"));
        assert_eq!(codes, ["91a8", "91a4"]);
    }

    #[test]
    fn colors_quantize_to_the_seven_cea_608_foregrounds() {
        let cases: [(&str, &[&str], &str); 8] = [
            ("#ffff00", &["912a"], "yellow"),
            ("#ff0000", &["91a8"], "red"),
            ("#00ff00", &["91a2"], "green"),
            ("#0000ff", &["91a4"], "blue"),
            ("#00ffff", &["9126"], "cyan"),
            ("#ff00ff", &["912c"], "magenta"),
            ("#005000", &["91a2"], "a dark green still becomes green"),
            ("#c83c3c", &["91a8"], "a muted red becomes red"),
        ];
        for (color, expected, why) in cases {
            let mut style = SccStyle::new();
            let (_, codes) = prepare(&mut style, &format!("<font color=\"{color}\">x"));
            assert_eq!(codes, expected, "{color}: {why}");
        }

        // Black and any colour whose channels all fall below the threshold are
        // white, and a row already starts white, so neither writes a code.
        for color in ["#000000", "#3c3c3c", "#ffffff"] {
            let mut style = SccStyle::new();
            let (text, codes) = prepare(&mut style, &format!("<font color=\"{color}\">x"));
            assert_eq!(text, "x", "{color}");
            assert!(
                codes.is_empty(),
                "{color} is white, the row's starting colour"
            );
        }
    }

    #[test]
    fn a_white_font_closes_a_color_that_is_still_open() {
        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<font color=\"red\">a<font color=\"#ffffff\">b");
        assert_eq!(codes, ["91a8", "9120"]);
    }

    #[test]
    fn webvtt_class_tags_are_colors_too() {
        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<c.yellow>x");
        assert_eq!(codes, ["912a"]);

        let mut style = SccStyle::new();
        let (_, codes) = prepare(&mut style, "<c.colorFFFF00>x");
        assert_eq!(codes, ["912a"]);

        let mut style = SccStyle::new();
        let (text, codes) = prepare(&mut style, "<c.bg_black>x");
        assert_eq!(text, "x");
        assert!(codes.is_empty(), "a class that is not a colour is white");
    }

    #[test]
    fn transliterate_spells_out_what_cea_608_cannot_carry() {
        assert_eq!(transliterate("a…b Æ æ Œ œ €"), "a...b AE ae OE oe EUR");
    }
}
