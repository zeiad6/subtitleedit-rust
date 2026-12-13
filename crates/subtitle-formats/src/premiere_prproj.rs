//! Adobe Premiere project XML (`.xml`) reader.
//!
//! The C# reference is `AdobePremierePrProj.cs`. It reads the XML inside a
//! `.prproj` file: Adobe Premiere's project is a gzipped ZML document whose
//! `<VideoFilterComponent>` elements with a `DisplayName` of `Text` are the
//! Essential Graphics text clips. The text lives in `Component/InstanceName`,
//! and its timing comes from two joins:
//!
//! 1. every `Component` inside a `VideoComponentChain/ComponentChain/Components`
//!    carries an `ObjectRef`, recorded against its `VideoComponentChain`'s
//!    `ObjectID`;
//! 2. a `VideoClipTrackItem` names one of those chains through the `ObjectRef`
//!    of a `Component` in `ClipTrackItem/ComponentOwner/Components`, and its
//!    `ClipTrackItem/TrackItem/Start` and `End` fill in the times.
//!
//! Premiere stores 254,016,000,000 ticks per second, so a time code in ticks is
//! divided by 254,016,000 to reach milliseconds.
//!
//! Registered as `FormatId::new("Adobe Premiere PrProj Xml", "xml")`.
//!
//! # Documented differences
//!
//! - The C# `ToText` throws `NotImplementedException`; the port reports
//!   `FormatError::SerializeFailed` instead of a panic. This is a read-only
//!   format, as it is in C#.
//! - The C# reader also has a static `LoadFromZipFile` that gunzips a `.prproj`
//!   before the XML reaches the parser. The crate has no compression
//!   dependency, so that step stays with the caller: the reader takes the
//!   project XML (gzipped or not, it only reads the inner document) as lines.
//! - The C# `XPath` steps name direct children. The port walks direct children
//!   for each step, which is the same relationship.

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_ascii_case_insensitive, find_tag_end};
use crate::{FormatError, SubtitleFormat};

/// Premiere's ticks per second, divided by 1000: ticks per millisecond.
const TICKS_PER_MILLISECOND: f64 = 254_016_000.0;
/// The element a Premiere project document starts with.
const PREMIERE_DATA: &str = "<premieredata ";
/// The element that carries a text clip.
const VIDEO_FILTER_COMPONENT: &str = "videofiltercomponent";
/// The `DisplayName` value that marks a text filter.
const TEXT_FILTER: &str = "Text";

/// Adobe Premiere project XML (`.xml`).
#[derive(Debug)]
pub struct AdobePremierePrProj;

/// One parsed time lookup: the chain a component belongs to, and the clip times
/// found for it.
#[derive(Clone, Debug, Default)]
struct TimeLookup {
    object_id: String,
    object_ref_id: String,
    start: String,
    end: String,
}

/// The byte range of an element's content, and the tag that opened it.
#[derive(Clone, Copy, Debug)]
struct Element {
    /// The start tag, `<Name ...>` or `<Name .../>`.
    tag_start: usize,
    /// The `>` that closes the start tag.
    tag_end: usize,
    /// Where the content starts (after the start tag).
    content_start: usize,
    /// Where the content ends (the `<` of the closing tag).
    content_end: usize,
}

impl AdobePremierePrProj {
    /// The value of an attribute of an element's start tag.
    fn attribute_of(all: &str, element: &Element, name: &str) -> Option<String> {
        let tag = all.get(element.tag_start..=element.tag_end)?;
        attribute(tag, name).map(str::to_string)
    }

    /// The text inside an element, with any child tags removed.
    fn text_of(all: &str, element: &Element) -> String {
        let raw = all
            .get(element.content_start..element.content_end)
            .unwrap_or_default();
        let mut text = String::with_capacity(raw.len());
        let mut index = 0;
        while let Some(relative) = raw[index..].find('<') {
            let tag_start = index + relative;
            text.push_str(&raw[index..tag_start]);
            match find_tag_end(raw, tag_start) {
                Some(tag_end) => index = tag_end + 1,
                None => {
                    text.push_str(&raw[tag_start..]);
                    index = raw.len();
                    break;
                }
            }
        }
        if index < raw.len() {
            text.push_str(&raw[index..]);
        }
        text.trim().to_string()
    }

    /// Every element with this name anywhere in the document.
    fn find_elements(all: &str, lowercased: &str, name: &str) -> Vec<Element> {
        let mut elements = Vec::new();
        let mut search = 0;
        while let Some(position) = find_ascii_case_insensitive(lowercased, "<", search) {
            let after_name = position + 1 + name.len();
            if !lowercased
                .get(position + 1..after_name)
                .is_some_and(|found| found == name)
            {
                search = position + 1;
                continue;
            }
            match all.as_bytes().get(after_name) {
                Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/') => {}
                _ => {
                    search = after_name;
                    continue;
                }
            }
            let Some(tag_end) = find_tag_end(all, position) else {
                break;
            };
            let self_closing = all
                .get(position..=tag_end)
                .is_some_and(|tag| tag.trim_end_matches('>').trim_end().ends_with('/'));
            elements.push(Element {
                tag_start: position,
                tag_end,
                content_start: tag_end + 1,
                content_end: if self_closing {
                    tag_end + 1
                } else {
                    Self::closing_tag_start(all, lowercased, tag_end + 1).unwrap_or(all.len())
                },
            });
            search = elements[elements.len() - 1].content_end;
        }
        elements
    }

    /// The `<` of the tag that closes the element whose content starts at
    /// `content_start`.
    fn closing_tag_start(all: &str, lowercased: &str, content_start: usize) -> Option<usize> {
        let mut position = content_start;
        let mut depth = 0usize;
        while let Some(candidate) = find_ascii_case_insensitive(lowercased, "<", position) {
            let closing = lowercased
                .get(candidate + 1..candidate + 2)
                .is_some_and(|next| next == "/");
            if !closing {
                if let Some(tag_end) = find_tag_end(all, candidate) {
                    let self_closing = all
                        .get(candidate..=tag_end)
                        .is_some_and(|tag| tag.trim_end_matches('>').trim_end().ends_with('/'));
                    if !self_closing {
                        depth += 1;
                    }
                    position = tag_end + 1;
                    continue;
                }
                return None;
            }
            if depth == 0 {
                return Some(candidate);
            }
            depth -= 1;
            let tag_end = find_tag_end(all, candidate).unwrap_or(all.len());
            position = tag_end + 1;
        }
        None
    }

    /// The direct children of an element that have this name.
    ///
    /// The name is compared ignoring ASCII case: the paths below are written
    /// the way the C# XPath spells them, which is mixed case.
    fn find_children(all: &str, lowercased: &str, element: &Element, name: &str) -> Vec<Element> {
        let mut children = Vec::new();
        let mut position = element.content_start;
        let mut depth = 0usize;
        while position < element.content_end {
            let Some(candidate) = find_ascii_case_insensitive(lowercased, "<", position) else {
                break;
            };
            if candidate >= element.content_end {
                break;
            }
            let Some(tag_end) = find_tag_end(all, candidate) else {
                break;
            };
            let tag = all.get(candidate..=tag_end).unwrap_or_default();
            let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');
            if tag.starts_with("</") {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else {
                let found = Self::element_name(tag);
                if depth == 0
                    && found.eq_ignore_ascii_case(name)
                    && let Some(child) =
                        Self::element_at(all, lowercased, candidate, tag_end, self_closing)
                {
                    children.push(child);
                }
                if !self_closing {
                    depth += 1;
                }
            }
            position = tag_end + 1;
        }
        children
    }

    /// Build an element record from its start tag.
    fn element_at(
        all: &str,
        lowercased: &str,
        tag_start: usize,
        tag_end: usize,
        self_closing: bool,
    ) -> Option<Element> {
        Some(Element {
            tag_start,
            tag_end,
            content_start: tag_end + 1,
            content_end: if self_closing {
                tag_end + 1
            } else {
                Self::closing_tag_start(all, lowercased, tag_end + 1)?
            },
        })
    }

    /// The element name of a start or end tag, lowercased.
    fn element_name(tag: &str) -> String {
        let inside = tag
            .trim_start_matches('<')
            .trim_start_matches('/')
            .trim_end_matches('>');
        inside
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    }

    /// Walk a path of child names, taking the first match at each step.
    fn find_path(all: &str, lowercased: &str, element: &Element, path: &[&str]) -> Option<Element> {
        let mut current = *element;
        for name in path {
            let children = Self::find_children(all, lowercased, &current, name);
            current = *children.first()?;
        }
        Some(current)
    }

    /// Walk a path of child names, keeping every match at each step - the C#
    /// `SelectNodes` relationship, where a parent may hold several children that
    /// each continue the path.
    fn find_paths(all: &str, lowercased: &str, element: &Element, path: &[&str]) -> Vec<Element> {
        let mut level = vec![*element];
        for name in path {
            let mut next = Vec::new();
            for parent in &level {
                next.extend(Self::find_children(all, lowercased, parent, name));
            }
            if next.is_empty() {
                return Vec::new();
            }
            level = next;
        }
        level
    }

    /// The C# time-code lookup, built from the two joins.
    fn build_time_lookup(all: &str, lowercased: &str) -> Vec<TimeLookup> {
        let mut lookup: Vec<TimeLookup> = Vec::new();
        for chain in Self::find_elements(all, lowercased, "videocomponentchain") {
            let Some(object_id) = Self::attribute_of(all, &chain, "ObjectID") else {
                continue;
            };
            for holder in
                Self::find_paths(all, lowercased, &chain, &["ComponentChain", "Components"])
            {
                for component in Self::find_children(all, lowercased, &holder, "Component") {
                    if let Some(object_ref) = Self::attribute_of(all, &component, "ObjectRef") {
                        lookup.push(TimeLookup {
                            object_id: object_id.clone(),
                            object_ref_id: object_ref,
                            start: String::new(),
                            end: String::new(),
                        });
                    }
                }
            }
        }

        for item in Self::find_elements(all, lowercased, "videocliptrackitem") {
            let Some(track_item) =
                Self::find_path(all, lowercased, &item, &["ClipTrackItem", "TrackItem"])
            else {
                continue;
            };
            let start = Self::find_children(all, lowercased, &track_item, "Start")
                .first()
                .map(|element| Self::text_of(all, element))
                .unwrap_or_default();
            let end = Self::find_children(all, lowercased, &track_item, "End")
                .first()
                .map(|element| Self::text_of(all, element))
                .unwrap_or_default();
            for owner in Self::find_paths(
                all,
                lowercased,
                &item,
                &["ClipTrackItem", "ComponentOwner", "Components"],
            ) {
                for component in Self::find_children(all, lowercased, &owner, "Component") {
                    let Some(object_ref) = Self::attribute_of(all, &component, "ObjectRef") else {
                        continue;
                    };
                    for entry in lookup
                        .iter_mut()
                        .filter(|entry| entry.object_id == object_ref)
                    {
                        entry.start = start.clone();
                        entry.end = end.clone();
                    }
                }
            }
        }
        lookup
    }

    /// Ticks to milliseconds, the way the C# reader divides them.
    fn ticks_to_milliseconds(ticks: i64) -> f64 {
        ticks as f64 / TICKS_PER_MILLISECOND
    }
}

impl SubtitleFormat for AdobePremierePrProj {
    fn extension(&self) -> &str {
        "xml"
    }

    fn name(&self) -> &str {
        "Adobe Premiere PrProj Xml"
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        lowercased.contains(PREMIERE_DATA)
            && lowercased.contains(&format!("<{VIDEO_FILTER_COMPONENT}"))
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();

        let all = lines.join("\n");
        let lowercased = all.to_ascii_lowercase();
        if !lowercased.contains(PREMIERE_DATA) {
            return Err(FormatError::LoadFailed(
                "the document is not a Premiere project".to_string(),
            ));
        }

        let lookup = Self::build_time_lookup(&all, &lowercased);
        let mut errors = 0usize;
        for element in Self::find_elements(&all, &lowercased, VIDEO_FILTER_COMPONENT) {
            let Some(component) = Self::find_children(&all, &lowercased, &element, "Component")
                .into_iter()
                .next()
            else {
                continue;
            };
            let display_name = Self::find_children(&all, &lowercased, &component, "DisplayName")
                .first()
                .map(|child| Self::text_of(&all, child))
                .unwrap_or_default();
            if display_name != TEXT_FILTER {
                continue;
            }
            let instances = Self::find_children(&all, &lowercased, &component, "InstanceName");
            let Some(instance) = instances.first() else {
                continue;
            };
            let text = Self::text_of(&all, instance);
            if text.is_empty() {
                continue;
            }
            let Some(object_id) = Self::attribute_of(&all, &element, "ObjectID") else {
                errors += 1;
                continue;
            };
            let (mut start, mut end) = (0.0, 0.0);
            if let Some(entry) = lookup.iter().find(|entry| entry.object_ref_id == object_id)
                && let Ok(start_ticks) = entry.start.trim().parse::<i64>()
                && let Ok(end_ticks) = entry.end.trim().parse::<i64>()
            {
                start = Self::ticks_to_milliseconds(start_ticks);
                end = Self::ticks_to_milliseconds(end_ticks);
            }
            let start = start.clamp(0.0, TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
            let end = end.max(start).min(TimeCode::MAX_SUPPORTED_TOTAL_MILLIS);
            subtitle.paragraphs.push(Paragraph::new(
                0,
                text,
                TimeCode::new(start),
                TimeCode::new(end),
            ));
        }

        for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
            paragraph.number = index as i32 + 1;
        }
        if subtitle.paragraphs.is_empty() {
            return Err(FormatError::LoadFailed(format!(
                "no Premiere text clip carried an instance name ({errors} skipped)"
            )));
        }
        Ok(())
    }

    fn to_text(&self, _subtitle: &Subtitle, _title: String) -> Result<String, FormatError> {
        // The C# writer throws NotImplementedException.
        Err(FormatError::SerializeFailed(
            "Adobe Premiere project XML is read-only".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal but structurally faithful excerpt of a `.prproj` XML body.
    const PROJECT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PremiereData Version="3">
  <VideoComponentChain ObjectID="1" ClassID="..." Name="Chain">
    <ComponentChain>
      <Components>
        <Component ObjectRef="2" ClassID="..."/>
        <Component ObjectRef="3" ClassID="..."/>
      </Components>
    </ComponentChain>
  </VideoComponentChain>
  <VideoClipTrackItem ObjectID="4" ClassID="...">
    <ClipTrackItem>
      <TrackItem>
        <Start>1016064000000</Start>
        <End>1071648000000</End>
      </TrackItem>
    </ClipTrackItem>
    <ClipTrackItem>
      <ComponentOwner>
        <Components>
          <Component ObjectRef="1"/>
        </Components>
      </ComponentOwner>
    </ClipTrackItem>
  </VideoClipTrackItem>
  <VideoFilterComponent ObjectID="2" ClassID="...">
    <Component>
      <DisplayName>Text</DisplayName>
      <InstanceName>Chapter one</InstanceName>
    </Component>
  </VideoFilterComponent>
  <VideoFilterComponent ObjectID="3" ClassID="...">
    <Component>
      <DisplayName>Text</DisplayName>
      <InstanceName>Très bien ¥ 第二行</InstanceName>
    </Component>
  </VideoFilterComponent>
  <VideoFilterComponent ObjectID="9" ClassID="...">
    <Component>
      <DisplayName>Gaussian Blur</DisplayName>
      <InstanceName>ignored</InstanceName>
    </Component>
  </VideoFilterComponent>
</PremiereData>"#;

    fn load(text: &str) -> Subtitle {
        let lines = crate::text::split_lines(text);
        let mut subtitle = Subtitle::empty();
        AdobePremierePrProj
            .load_subtitle(&mut subtitle, &lines, "project.xml")
            .expect("the fixture loads");
        subtitle
    }

    #[test]
    fn the_project_detects_itself() {
        let lines = crate::text::split_lines(PROJECT);
        assert!(AdobePremierePrProj.is_mine(&lines, "project.xml"));
    }

    #[test]
    fn a_text_clip_reads_its_text_and_its_ticks() {
        let reloaded = load(PROJECT);
        assert_eq!(reloaded.paragraphs.len(), 2);
        assert_eq!(reloaded.paragraphs[0].text, "Chapter one");
        assert_eq!(
            reloaded.paragraphs[0].start_time.total_milliseconds(),
            1016064000000.0 / 254_016_000.0
        );
        assert_eq!(
            reloaded.paragraphs[0].end_time.total_milliseconds(),
            1071648000000.0 / 254_016_000.0
        );
        assert_eq!(reloaded.paragraphs[1].text, "Très bien ¥ 第二行");
        assert!(
            reloaded.paragraphs[1].end_time.total_milliseconds()
                > reloaded.paragraphs[1].start_time.total_milliseconds()
        );
    }

    #[test]
    fn a_project_without_text_clips_loads_nothing() {
        let source = "<PremiereData Version=\"3\">\n<VideoClipTrackItem ObjectID=\"4\"><ClipTrackItem/></VideoClipTrackItem>\n</PremiereData>";
        let mut subtitle = Subtitle::empty();
        assert!(
            AdobePremierePrProj
                .load_subtitle(
                    &mut subtitle,
                    &crate::text::split_lines(source),
                    "project.xml"
                )
                .is_err()
        );
    }

    #[test]
    fn a_reparse_of_the_same_document_reads_the_same_cues() {
        let first = load(PROJECT);
        // Read-only: the writer refuses, as the C# one does.
        assert!(
            AdobePremierePrProj
                .to_text(&first, "project".to_string())
                .is_err()
        );
        let second = load(PROJECT);
        assert_eq!(first.paragraphs.len(), second.paragraphs.len());
        for (index, paragraph) in first.paragraphs.iter().enumerate() {
            assert_eq!(paragraph.text, second.paragraphs[index].text);
            assert_eq!(
                paragraph.start_time.total_milliseconds(),
                second.paragraphs[index].start_time.total_milliseconds()
            );
        }
    }

    #[test]
    fn an_unrelated_document_is_not_claimed() {
        let xml = "<?xml version=\"1.0\"?>\n<root><child>hello</child></root>";
        let lines = crate::text::split_lines(xml);
        assert!(!AdobePremierePrProj.is_mine(&lines, "a.xml"));
        let srt = vec![
            "1".to_string(),
            "00:00:01,000 --> 00:00:04,000".to_string(),
            "Hello".to_string(),
        ];
        assert!(!AdobePremierePrProj.is_mine(&srt, "a.srt"));
        let mut subtitle = Subtitle::empty();
        assert!(
            AdobePremierePrProj
                .load_subtitle(&mut subtitle, &srt, "a.srt")
                .is_err()
        );
    }

    #[test]
    fn a_project_with_a_broken_element_walk_still_reads_the_other_clips() {
        let source = "<PremiereData Version=\"3\">\n\
                      <VideoFilterComponent ObjectID=\"2\"><Component><DisplayName>Text</DisplayName></Component></VideoFilterComponent>\n\
                      <VideoFilterComponent ObjectID=\"3\"><Component><DisplayName>Text</DisplayName><InstanceName>kept</InstanceName></Component></VideoFilterComponent>\n\
                      </PremiereData>";
        let reloaded = load(source);
        assert_eq!(reloaded.paragraphs.len(), 1);
        assert_eq!(reloaded.paragraphs[0].text, "kept");
    }
}
