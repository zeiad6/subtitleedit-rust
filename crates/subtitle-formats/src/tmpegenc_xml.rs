//! TMPGEnc VME subtitle format (.xsubtitle)
//!
//! Port of C# `TmpegEncXml` (class `TmpegEncXml : SubtitleFormat`).
//! Name: "TMPGEnc VME", extension: `.xsubtitle`.
//!
//! Detection follows C#: a trimmed/joined text that contains
//! `<TMPGEncVMESubtitleTextFormat>` or (`<SubtitleItem ` and `<Subtitle>`).
//! Loading parses `<Layout>` position/italic metadata and `<SubtitleItem>`
//! entries (layoutindex, starttime, endtime, CDATA/inline text).
//! Writing emits the standard 10-layout XML template with CDATA-wrapped text.
//!
//! Deliberate deviations from C#:
//! - Typed `FormatError` instead of silent mutable error counters / exceptions.
//! - `\n` line endings (platform-independent).
//! - No process-wide static settings; format defaults are constants.
//! - Bounded hand-rolled XML scanning with no DTD or external-entity resolution.
//! - Styling support is limited to ASS alignment tags mapped from layout Position
//!   and italic wrapping mapped from layout FontItalic, matching C# behavior.

use core::{Paragraph, Subtitle, TimeCode};

use crate::text::strip_html_tags;
use crate::{FormatError, SubtitleFormat};

const FONT_NAME: &str = "Tahoma";
const FONT_BOLD: &str = "0";
const FONT_HEIGHT: &str = "0.067";
const OFFSET_X: &str = "0.001";
const OFFSET_Y: &str = "0.001";
const MAX_SCAN_ITEMS: usize = 100_000;

/// The TMPGEnc VME subtitle format (C# name "TMPGEnc VME", extension `.xsubtitle`).
#[derive(Debug, Default)]
pub struct TmpegEncXml;

impl SubtitleFormat for TmpegEncXml {
    fn extension(&self) -> &str {
        "xsubtitle"
    }

    fn name(&self) -> &str {
        "TMPGEnc VME"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let xml_as_string = lines.join("\n");
        (xml_as_string.contains("<TMPGEncVMESubtitleTextFormat>")
            || (xml_as_string.contains("<SubtitleItem ") && xml_as_string.contains("<Subtitle>")))
            && !xml_as_string.trim().is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        let xml = lines.join("\n");
        if xml.trim().is_empty() {
            return Ok(());
        }

        let layout = parse_layout(&xml);

        let Some(subtitle_start) = xml.find("<Subtitle>") else {
            return Ok(());
        };
        let section = &xml[subtitle_start..];
        let mut pos = 0usize;
        let mut start_seconds_fallback = 0.0f64;
        let mut count = 0usize;

        while count < MAX_SCAN_ITEMS {
            let Some(rel) = section[pos..].find("<SubtitleItem") else {
                break;
            };
            let item_start = pos + rel;
            let Some(close_rel) = section[item_start..].find("</SubtitleItem>") else {
                break;
            };
            let item_end = item_start + close_rel + "</SubtitleItem>".len();
            let item = &section[item_start..item_end];
            pos = item_end;
            count += 1;

            let Some(text_node) = extract_tag_inner(item, "Text") else {
                continue;
            };
            let mut text = decode_text_node(text_node);

            let start_attr = extract_attr(item, "starttime");
            let end_attr = extract_attr(item, "endtime");

            let start_ms = start_attr
                .as_deref()
                .and_then(parse_time_ms)
                .unwrap_or(start_seconds_fallback * 1000.0);
            let end_ms = end_attr
                .as_deref()
                .and_then(parse_time_ms)
                .unwrap_or(start_ms + 3000.0);
            start_seconds_fallback = end_ms / 1000.0;

            let layout_index =
                extract_attr(item, "layoutindex").and_then(|v| v.parse::<usize>().ok());

            if let Some(idx) = layout_index
                && let Some(info) = layout.get(idx)
            {
                if info.italic && !is_italic_wrapped(&text) {
                    text = format!("<i>{}</i>", text);
                }
                let align = ass_alignment_from_position(info.position);
                if !align.is_empty() && !text.starts_with(align) {
                    text = format!("{align}{text}");
                }
            }

            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start_ms),
                TimeCode::new(end_ms),
            ));
        }

        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        let mut items = String::new();
        for p in &subtitle.paragraphs {
            let plain = strip_html_tags(&p.text);
            // Match C#: replace line breaks with literal "\n" in CDATA content.
            let normalized = plain
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\\n");

            let layout_index = layout_index_from_text(&p.text);
            let start = format_time_code(p.start_time.total_milliseconds());
            let end = format_time_code(p.end_time.total_milliseconds());

            if normalized.contains("]]>") {
                let escaped = xml_escape(&normalized);
                items.push_str(&format!(
                    "        <SubtitleItem layoutindex=\"{layout_index}\" enable=\"1\" starttime=\"{start}\" endtime=\"{end}\">\n            <Text>{escaped}</Text>\n        </SubtitleItem>\n"
                ));
            } else {
                items.push_str(&format!(
                    "        <SubtitleItem layoutindex=\"{layout_index}\" enable=\"1\" starttime=\"{start}\" endtime=\"{end}\">\n            <Text><![CDATA[{normalized}]]></Text>\n        </SubtitleItem>\n"
                ));
            }
        }

        let layout = layout_template();
        Ok(layout
            .replace("[FontName]", FONT_NAME)
            .replace("[FontBold]", FONT_BOLD)
            .replace("[FontHeight]", FONT_HEIGHT)
            .replace("[OffsetX]", OFFSET_X)
            .replace("[OffsetY]", OFFSET_Y)
            .replace("@", &items))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct LayoutInfo {
    italic: bool,
    position: i32,
}

fn parse_layout(xml: &str) -> Vec<LayoutInfo> {
    let mut out = Vec::new();
    let Some(layout_start) = xml.find("<Layout>") else {
        return out;
    };
    let layout_section = &xml[layout_start..];
    let mut pos = 0usize;
    while out.len() < 64 {
        let Some(rel) = layout_section[pos..].find("<LayoutItem") else {
            break;
        };
        let item_start = pos + rel;
        let Some(close_rel) = layout_section[item_start..].find("</LayoutItem>") else {
            break;
        };
        let item_end = item_start + close_rel + "</LayoutItem>".len();
        let item = &layout_section[item_start..item_end];
        pos = item_end;

        let italic = extract_tag_inner(item, "FontItalic")
            .map(|v| decode_text_node(v).trim() == "1")
            .unwrap_or(false);
        let position = extract_tag_inner(item, "Position")
            .and_then(|v| decode_text_node(v).trim().parse::<i32>().ok())
            .unwrap_or(7);
        out.push(LayoutInfo { italic, position });
    }
    out
}

fn extract_attr(tag_text: &str, name: &str) -> Option<String> {
    // Search for name="..." or name='...'
    let needle_double = format!("{name}=\"");
    if let Some(i) = tag_text.find(&needle_double) {
        let rest = &tag_text[i + needle_double.len()..];
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    let needle_single = format!("{name}='");
    if let Some(i) = tag_text.find(&needle_single) {
        let rest = &tag_text[i + needle_single.len()..];
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn extract_tag_inner<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let start = text.find(&open)?;
    let after_open = &text[start..];
    let gt = after_open.find('>')?;
    let content_start = start + gt + 1;
    let close = format!("</{tag}>");
    let end_rel = text[content_start..].find(&close)?;
    Some(&text[content_start..content_start + end_rel])
}

fn decode_text_node(inner: &str) -> String {
    // Prefer CDATA content when present (may contain <br> markers in some variants;
    // C# reads child nodes so <br> becomes a line break).
    if let Some(cdata_start) = inner.find("<![CDATA[") {
        let content_start = cdata_start + "<![CDATA[".len();
        if let Some(cdata_end_rel) = inner[content_start..].find("]]>") {
            let cdata = &inner[content_start..content_start + cdata_end_rel];
            return cdata.replace("\\n", "\n");
        }
    }

    // No CDATA: walk a small subset of markup, honoring <br> as line break.
    let mut out = String::new();
    let mut i = 0usize;
    let bytes = inner.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // find end of tag
            if let Some(gt_rel) = inner[i..].find('>') {
                let tag = &inner[i + 1..i + gt_rel];
                let tag_name = tag
                    .trim()
                    .trim_end_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if tag_name.eq_ignore_ascii_case("br") {
                    out.push('\n');
                }
                i += gt_rel + 1;
                continue;
            }
            // malformed tag: drop '<'
            i += 1;
            continue;
        }
        let ch = inner[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    let out = xml_unescape(&out);
    // C# trims each node's InnerText and then trims end; keep that spirit.
    out.trim().replace("\\n", "\n")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn parse_time_ms(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(num) = s.strip_suffix('s') {
        let secs = num.trim().parse::<f64>().ok()?;
        if !secs.is_finite() || secs < 0.0 {
            return None;
        }
        return Some(secs * 1000.0);
    }

    let parts: Vec<&str> = s.split([':', '.', ',']).filter(|p| !p.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    let h = parts[0].parse::<f64>().ok()?;
    let m = parts[1].parse::<f64>().ok()?;
    let sec = parts[2].parse::<f64>().ok()?;
    let ms = parts[3].parse::<f64>().ok()?;
    if !h.is_finite() || !m.is_finite() || !sec.is_finite() || !ms.is_finite() {
        return None;
    }
    if h < 0.0 || m < 0.0 || sec < 0.0 || ms < 0.0 {
        return None;
    }
    Some(h * 3_600_000.0 + m * 60_000.0 + sec * 1000.0 + ms)
}

fn format_time_code(total_ms: f64) -> String {
    if !total_ms.is_finite() || total_ms <= 0.0 {
        return "00:00:00,000".to_string();
    }
    let total = total_ms.round() as i64;
    let ms = total % 1000;
    let total_seconds = total / 1000;
    let sec = total_seconds % 60;
    let min = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    format!("{hours:02}:{min:02}:{sec:02},{ms:03}")
}

fn is_italic_wrapped(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let s = lower.find("<i>");
    let e = lower.rfind("</i>");
    matches!((s, e), (Some(start), Some(end)) if start < 20 && end > start)
}

fn ass_alignment_from_position(position_code: i32) -> &'static str {
    match position_code {
        0 => "{\\an7}", // Top-left
        1 => "{\\an8}", // Top-center
        2 => "{\\an9}", // Top-right
        3 => "{\\an4}", // Middle-left
        4 => "{\\an5}", // Middle-center
        5 => "{\\an6}", // Middle-right
        6 => "{\\an1}", // Bottom-left
        7 => "",        // Bottom-center (default)
        8 => "{\\an3}", // Bottom-right
        _ => "",
    }
}

fn layout_index_from_text(text: &str) -> usize {
    if text.contains("{\\an7}") {
        return 0;
    }
    if text.contains("{\\an8}") {
        return 1;
    }
    if text.contains("{\\an9}") {
        return 2;
    }
    if text.contains("{\\an4}") {
        return 3;
    }
    if text.contains("{\\an5}") {
        return 4;
    }
    if text.contains("{\\an6}") {
        return 5;
    }
    if text.contains("{\\an1}") {
        return 6;
    }
    if text.contains("{\\an2}") {
        return 7;
    }
    if text.contains("{\\an3}") {
        return 8;
    }
    // Default: bottom-center; italic bottom-center uses layout 9 in C#.
    if is_italic_wrapped(text) { 9 } else { 7 }
}

fn layout_template() -> String {
    // Matches C# GetLayout() structure (10 layout items, indices 0-9).
    // Uses double quotes like C# output after Replace('\'','"').
    let template = r#"<?xml version="1.0" encoding="UTF-8"?>
<TMPGEncVMESubtitleTextFormat>
    <Layout>
        <LayoutItem index="0">
            <Name>
                <![CDATA[Picture Top Left layout]]>
            </Name>
            <Position>0</Position>
            <HorizonAlign>0</HorizonAlign>
            <VerticalAlign>0</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>0</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="1">
            <Name>
                <![CDATA[Picture Top Center layout]]>
            </Name>
            <Position>1</Position>
            <HorizonAlign>1</HorizonAlign>
            <VerticalAlign>0</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>1</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="2">
            <Name>
                <![CDATA[Picture Top Right layout]]>
            </Name>
            <Position>2</Position>
            <HorizonAlign>2</HorizonAlign>
            <VerticalAlign>0</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>2</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="3">
            <Name>
                <![CDATA[Picture Middle Left layout]]>
            </Name>
            <Position>3</Position>
            <HorizonAlign>0</HorizonAlign>
            <VerticalAlign>1</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>0</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="4">
            <Name>
                <![CDATA[Picture Middle Center layout]]>
            </Name>
            <Position>4</Position>
            <HorizonAlign>1</HorizonAlign>
            <VerticalAlign>1</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>1</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="5">
            <Name>
                <![CDATA[Picture Middle Right layout]]>
            </Name>
            <Position>5</Position>
            <HorizonAlign>2</HorizonAlign>
            <VerticalAlign>1</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>2</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="6">
            <Name>
                <![CDATA[Picture Bottom Left layout]]>
            </Name>
            <Position>6</Position>
            <HorizonAlign>0</HorizonAlign>
            <VerticalAlign>2</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>0</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="7">
            <Name>
                <![CDATA[Picture Bottom Center layout]]>
            </Name>
            <Position>7</Position>
            <HorizonAlign>1</HorizonAlign>
            <VerticalAlign>2</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>1</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="8">
            <Name>
                <![CDATA[Picture Bottom Right layout]]>
            </Name>
            <Position>8</Position>
            <HorizonAlign>2</HorizonAlign>
            <VerticalAlign>2</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>0</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>2</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
        <LayoutItem index="9">
            <Name>
                <![CDATA[Picture Bottom Center Italic layout]]>
            </Name>
            <Position>7</Position>
            <HorizonAlign>1</HorizonAlign>
            <VerticalAlign>2</VerticalAlign>
            <OffsetX>[OffsetX]</OffsetX>
            <OffsetY>[OffsetY]</OffsetY>
            <FontName>
                <![CDATA[[FontName]]]>
            </FontName>
            <FontHeight>[FontHeight]</FontHeight>
            <FontColor>17588159451135</FontColor>
            <FontBold>[FontBold]</FontBold>
            <FontItalic>1</FontItalic>
            <FontUnderline>0</FontUnderline>
            <FontStrikeOut>0</FontStrikeOut>
            <DirectionVertical>0</DirectionVertical>
            <BorderActive>1</BorderActive>
            <BorderSize>0.005</BorderSize>
            <BorderColor>0</BorderColor>
            <BorderOpacity>1</BorderOpacity>
            <BackgroundActive>0</BackgroundActive>
            <BackgroundSize>0.005</BackgroundSize>
            <BackgroundColor>0</BackgroundColor>
            <BackgroundOpacity>1</BackgroundOpacity>
            <FadeInActive>0</FadeInActive>
            <FadeInTime>1000</FadeInTime>
            <FadeOutActive>0</FadeOutActive>
            <FadeOutTime>1000</FadeOutTime>
            <ScrollDirectionIndex>0</ScrollDirectionIndex>
            <TextAlign>1</TextAlign>
            <DirectionRightToLeft>0</DirectionRightToLeft>
        </LayoutItem>
    </Layout>
    <Subtitle>
@    </Subtitle>
</TMPGEncVMESubtitleTextFormat>"#;
    template.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const SAMPLE: &str = r#"<TMPGEncVMESubtitleTextFormat>
    <Layout>
        <LayoutItem index="0">
            <Name><![CDATA[Picture Top Left layout]]></Name>
            <Position>0</Position>
            <FontItalic>0</FontItalic>
        </LayoutItem>
        <LayoutItem index="1">
            <Name><![CDATA[Picture Top Center layout]]></Name>
            <Position>1</Position>
            <FontItalic>0</FontItalic>
        </LayoutItem>
        <LayoutItem index="7">
            <Name><![CDATA[Picture Bottom Center layout]]></Name>
            <Position>7</Position>
            <FontItalic>0</FontItalic>
        </LayoutItem>
        <LayoutItem index="9">
            <Name><![CDATA[Picture Bottom Center Italic layout]]></Name>
            <Position>7</Position>
            <FontItalic>1</FontItalic>
        </LayoutItem>
    </Layout>
    <Subtitle>
        <SubtitleItem layoutindex="0" enable="1" starttime="00:01:57,269" endtime="00:01:59,169">
            <Text><![CDATA[These hills here are full of Apaches.]]></Text>
        </SubtitleItem>
    </Subtitle>
</TMPGEncVMESubtitleTextFormat>"#;

    #[test]
    fn detection_positive_claims_tmpegenc_xml() {
        let format = TmpegEncXml;
        assert!(format.is_mine(&lines(SAMPLE), "test.xsubtitle"));
    }

    #[test]
    fn detection_positive_with_subtitle_item_marker() {
        let format = TmpegEncXml;
        let source = "<Subtitle><SubtitleItem layoutindex=\"0\" starttime=\"00:00:01,000\" endtime=\"00:00:02,000\"><Text>x</Text></SubtitleItem></Subtitle>";
        assert!(format.is_mine(&lines(source), "a.xsubtitle"));
    }

    #[test]
    fn detection_negative_webvtt_not_claimed() {
        let format = TmpegEncXml;
        assert!(!format.is_mine(
            &lines("WEBVTT\n00:00:01.000 --> 00:00:02.000\nhi"),
            "test.vtt"
        ));
    }

    #[test]
    fn detection_negative_plain_text_not_claimed() {
        let format = TmpegEncXml;
        assert!(!format.is_mine(&lines("hello world"), "test.txt"));
    }

    #[test]
    fn load_valid_fixture_paragraphs() {
        let format = TmpegEncXml;
        let mut subtitle = Subtitle::empty();
        format
            .load_subtitle(&mut subtitle, &lines(SAMPLE), "test.xsubtitle")
            .unwrap();
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(
            subtitle.paragraphs[0]
                .text
                .contains("These hills here are full of Apaches.")
        );
        // Position 0 (top-left) maps to {\an7}, matching C# GetAssAlignmentFromPositionCode.
        assert!(subtitle.paragraphs[0].text.starts_with("{\\an7}"));
        assert!((subtitle.paragraphs[0].start_time.total_milliseconds() - 117_269.0).abs() < 1.0);
        assert!((subtitle.paragraphs[0].end_time.total_milliseconds() - 119_169.0).abs() < 1.0);
    }

    #[test]
    fn write_round_trip_preserves_text_and_time() {
        let format = TmpegEncXml;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "Hello world.".to_string(),
            TimeCode::new(60_000.0),
            TimeCode::new(61_000.0),
        ));

        let written = format.to_text(&subtitle, "title".to_string()).unwrap();
        assert!(written.contains("<TMPGEncVMESubtitleTextFormat>"));
        assert!(written.contains("<![CDATA[Hello world.]]>"));

        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "test.xsubtitle")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 1);
        assert_eq!(reread.paragraphs[0].text, "Hello world.");
        assert!((reread.paragraphs[0].start_time.total_milliseconds() - 60_000.0).abs() < 1.0);
        assert!((reread.paragraphs[0].end_time.total_milliseconds() - 61_000.0).abs() < 1.0);
    }

    #[test]
    fn alignment_and_italic_round_trip() {
        let format = TmpegEncXml;
        let mut subtitle = Subtitle::empty();
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "{\\an7}Top left".to_string(),
            TimeCode::new(1000.0),
            TimeCode::new(2000.0),
        ));
        subtitle.paragraphs.push(Paragraph::new(
            0,
            "<i>Italic bottom</i>".to_string(),
            TimeCode::new(3000.0),
            TimeCode::new(4000.0),
        ));

        let written = format.to_text(&subtitle, "t".to_string()).unwrap();
        assert!(written.contains("layoutindex=\"0\""));
        assert!(written.contains("layoutindex=\"9\""));

        let mut reread = Subtitle::empty();
        format
            .load_subtitle(&mut reread, &lines(&written), "test.xsubtitle")
            .unwrap();
        assert_eq!(reread.paragraphs.len(), 2);
        assert!(reread.paragraphs[0].text.contains("{\\an7}"));
        assert!(reread.paragraphs[0].text.contains("Top left"));
        assert!(
            reread.paragraphs[1]
                .text
                .to_ascii_lowercase()
                .contains("<i>")
        );
        assert!(reread.paragraphs[1].text.contains("Italic bottom"));
    }

    #[test]
    fn hostile_input_never_panics() {
        let format = TmpegEncXml;
        let hostile_inputs = [
            "",
            "<TMPGEncVMESubtitleTextFormat></TMPGEncVMESubtitleTextFormat>",
            "<TMPGEncVMESubtitleTextFormat><Layout></Layout><Subtitle></Subtitle></TMPGEncVMESubtitleTextFormat>",
            "<TMPGEncVMESubtitleTextFormat><Subtitle><SubtitleItem layoutindex=\"x\" starttime=\"bad\" endtime=\"also-bad\"><Text><![CDATA[ok]]></Text></SubtitleItem></Subtitle></TMPGEncVMESubtitleTextFormat>",
            "<SubtitleItem layoutindex='0' enable='1' starttime='00:00:01,000' endtime='00:00:02,000'><Text>unterminated",
            "]]]]><![CDATA[<SubtitleItem",
        ];
        for input in hostile_inputs {
            let mut subtitle = Subtitle::empty();
            let result = format.load_subtitle(&mut subtitle, &lines(input), "hostile.xsubtitle");
            drop(result);
        }
    }
}
