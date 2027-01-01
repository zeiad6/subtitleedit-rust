//! The Final Cut Pro XML family of subtitle formats.
//!
//! This module ports the C# `FinalCutProXml*` identifiers that read and write
//! Final Cut Pro XML (`.fcpxml`) documents. The identifiers share one parser,
//! one rational-time reader and one writer engine; a private Spec descriptor selects
//! the document shape and writer for each public variant.
//!
//! | Rust variant | C# class | C# name |
//! |---|---|---|
//! | [`FcpXmlVariant::Xml13`] | `FinalCutProXml13` | Final Cut Pro Xml 1.3 |
//! | [`FcpXmlVariant::Xml14`] | `FinalCutProXml14` | Final Cut Pro Xml 1.4 |
//! | [`FcpXmlVariant::Xml14Text`] | `FinalCutProXml14Text` | Final Cut Pro Xml 1.4 Text |
//! | [`FcpXmlVariant::XmlXXml`] | `FinalCutProXXml` | Final Cut Pro X Xml |
//! | [`FcpXmlVariant::XmlName`] | `FinalCutProXmlName` | Final Cut Pro Xml Name |
//! | [`FcpXmlVariant::XmlGap`] | `FinalCutProXmlGap` | Final Cut Xml Gap |
//! | [`FcpXmlVariant::XmlCaptions`] | `FinalCutProXmlCaptions` | Final Cut Pro Xml Captions |
//! | [`FcpXmlVariant::ChapterMarker`] | `FinalCutProXCM` | Final Cut Pro X Chapter Marker |
//! | [`FcpXmlVariant::Xml15`] | `FinalCutProXml15` | Final Cut Pro Xml 1.5 |
//! | [`FcpXmlVariant::Xml16`] | `FinalCutProXml16` | Final Cut Pro Xml 1.6 |
//! | [`FcpXmlVariant::Xml17`] | `FinalCutProXml17` | Final Cut Pro Xml 1.7 |
//! | [`FcpXmlVariant::Xml18`] | `FinalCutProXml18` | Final Cut Pro Xml 1.8 |
//! | [`FcpXmlVariant::Xml19`] | `FinalCutProXml19` | Final Cut Pro Xml 1.9 |
//! | [`FcpXmlVariant::Xml110`] | `FinalCutProXml110` | Final Cut Pro Xml 1.10 |
//! | [`FcpXmlVariant::Xml111`] | `FinalCutProXml111` | Final Cut Pro Xml 1.11 |
//! | [`FcpXmlVariant::Xml112`] | `FinalCutProXml112` | Final Cut Pro Xml 1.12 |
//! | [`FcpXmlVariant::Xml113`] | `FinalCutProXml113` | Final Cut Pro Xml 1.13 |
//! | [`FcpXmlVariant::Xml114`] | `FinalCutProXml114` | Final Cut Pro Xml 1.14 |
//!
//! ## Detection markers
//!
//! Every reader first requires an `<fcpxml>` root. The versioned readers then
//! require the root version selected by the C# class: 1.2/1.3 for Xml13,
//! 1.4/1.5 for Xml14, 1.4 for Xml14Text, and the exact 1.5 through 1.13
//! versions for the versioned family. Xml114 also accepts a future 1.x or 2.x
//! version, as its C# `VersionRegex` does. The shape-specific readers require
//! the element they walk: a Text parameter for Xml13/Xml14, a title for
//! Xml14Text/XmlXXml/XmlName, a gap title for XmlGap, a caption for
//! XmlCaptions, or a chapter marker for ChapterMarker.
//!
//! ## What is covered
//!
//! - rational media times (`24024/24000s`), whole seconds and milliseconds;
//! - the clip/Text-parameter, title, title-name, gap-title, caption and
//!   chapter-marker cue walks;
//! - partial bold and italic styling in title and caption runs;
//! - frame-aligned caption times and the 1.14 future-version rule.
//!
//! ## Documented differences from C#
//!
//! - The C# writers read a process-wide current frame rate (23.976 by
//!   default). The crate has no global project settings, so the default clock
//!   is 23.976 fps and the writers that read the rate (1.4 Text, 1.5-1.14 and
//!   Captions) take it per instance through [`FcpXml::new_with_frame_rate`] /
//!   [`FcpXml::with_frame_rate`]. The frame duration (`GetFrameDuration`),
//!   media-time scale (`GetFrameTime`), `tcFormat` (`GetNdfDf`) and caption
//!   format name follow the C# tables. This leaves the project-setting part of
//!   defect D-051 open. The reader does not apply a global rate: FCPXML
//!   rational values are media seconds, so they are read directly and the
//!   document's own `frameDuration` and `tcFormat` are left authoritative.
//! - The C# 1.5 writer quantizes a `SkiaSharp` colour into four floating-point
//!   channels. The port has no colour dependency and represents a colour as a
//!   `#rrggbb` string, writing that string directly. Legacy four-float
//!   `fontColor` values are read but not converted.
//! - Only the C# style subset with a FCP equivalent is preserved: bold,
//!   italic and a hexadecimal font colour. Underline and every other HTML tag
//!   are dropped, as in the C# 1.5 writer.
//! - Caption language detection is not reproduced. The writer uses the first
//!   valid paragraph language, then `en`, instead of calling C#'s Google
//!   language detector.
//! - The C# `FinalCutProXml14Text` reader contains a `ms` branch that scales
//!   milliseconds as seconds. The port reads `ms` as milliseconds, as its
//!   suffix states.
//! - The C# `FinalCutProXmlName` writer contains a misspelled duration
//!   replacement token and leaves a literal placeholder in the sequence and
//!   gap durations. The port writes the computed duration.
//! - The C# XML parser is not reproduced. The port scans bounded tag ranges
//!   with the crate's markup helpers, resolves no entities beyond the five XML
//!   entities and numeric character references, and expands no DTD. External
//!   entities therefore have no surface.
//! - The C# chapter-marker writer is implemented, so this port writes
//!   chapter markers rather than rejecting the format as read-only.
//!
//! No XML parser, colour library or other new dependency is used.

use std::collections::{HashMap, HashSet};

use core::{Paragraph, Subtitle, TimeCode};

use crate::markup::{attribute, find_tag_end};
use crate::text::{decode_html_entities, remove_ssa_tags, strip_html_tags};
use crate::{FormatError, SubtitleFormat};

/// The C# default project frame rate.
const DEFAULT_FRAME_RATE: f64 = 23.976;
/// The scale used by the C# 1.5 writer for rational media times at 23.976 fps.
const DEFAULT_TIME_SCALE: i64 = 2_400_000;
/// The scale used by the older clip writers for title times.
const LEGACY_TIME_SCALE: i64 = 60_000;
/// The largest number of XML elements one document may contribute.
const MAX_ELEMENTS: usize = 100_000;
/// The deepest XML nesting one document may contribute.
const MAX_DEPTH: usize = 256;
/// The largest number of cues one document may contribute.
const MAX_CUES: usize = 100_000;

/// One member of the Final Cut Pro XML family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FcpXmlVariant {
    /// The C# `FinalCutProXml13` identifier.
    Xml13,
    /// The C# `FinalCutProXml14` identifier.
    Xml14,
    /// The C# `FinalCutProXml14Text` identifier.
    Xml14Text,
    /// The C# `FinalCutProXXml` identifier.
    XmlXXml,
    /// The C# `FinalCutProXmlName` identifier.
    XmlName,
    /// The C# `FinalCutProXmlGap` identifier.
    XmlGap,
    /// The C# `FinalCutProXmlCaptions` identifier.
    XmlCaptions,
    /// The C# `FinalCutProXCM` identifier.
    ChapterMarker,
    /// The C# `FinalCutProXml15` identifier.
    Xml15,
    /// The C# `FinalCutProXml16` identifier.
    Xml16,
    /// The C# `FinalCutProXml17` identifier.
    Xml17,
    /// The C# `FinalCutProXml18` identifier.
    Xml18,
    /// The C# `FinalCutProXml19` identifier.
    Xml19,
    /// The C# `FinalCutProXml110` identifier.
    Xml110,
    /// The C# `FinalCutProXml111` identifier.
    Xml111,
    /// The C# `FinalCutProXml112` identifier.
    Xml112,
    /// The C# `FinalCutProXml113` identifier.
    Xml113,
    /// The C# `FinalCutProXml114` identifier.
    Xml114,
}

impl FcpXmlVariant {
    /// Every identifier in the family.
    pub const ALL: [Self; 18] = [
        Self::Xml13,
        Self::Xml14,
        Self::Xml14Text,
        Self::XmlXXml,
        Self::XmlName,
        Self::XmlGap,
        Self::XmlCaptions,
        Self::ChapterMarker,
        Self::Xml15,
        Self::Xml16,
        Self::Xml17,
        Self::Xml18,
        Self::Xml19,
        Self::Xml110,
        Self::Xml111,
        Self::Xml112,
        Self::Xml113,
        Self::Xml114,
    ];

    /// The C# `SubtitleFormat.Name` value for this identifier.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Xml13 => "Final Cut Pro Xml 1.3",
            Self::Xml14 => "Final Cut Pro Xml 1.4",
            Self::Xml14Text => "Final Cut Pro Xml 1.4 Text",
            Self::XmlXXml => "Final Cut Pro X Xml",
            Self::XmlName => "Final Cut Pro Xml Name",
            Self::XmlGap => "Final Cut Xml Gap",
            Self::XmlCaptions => "Final Cut Pro Xml Captions",
            Self::ChapterMarker => "Final Cut Pro X Chapter Marker",
            Self::Xml15 => "Final Cut Pro Xml 1.5",
            Self::Xml16 => "Final Cut Pro Xml 1.6",
            Self::Xml17 => "Final Cut Pro Xml 1.7",
            Self::Xml18 => "Final Cut Pro Xml 1.8",
            Self::Xml19 => "Final Cut Pro Xml 1.9",
            Self::Xml110 => "Final Cut Pro Xml 1.10",
            Self::Xml111 => "Final Cut Pro Xml 1.11",
            Self::Xml112 => "Final Cut Pro Xml 1.12",
            Self::Xml113 => "Final Cut Pro Xml 1.13",
            Self::Xml114 => "Final Cut Pro Xml 1.14",
        }
    }
}

/// A Final Cut Pro XML format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FcpXml {
    variant: FcpXmlVariant,
    frame_rate: f64,
}

impl FcpXml {
    /// Construct one of the Final Cut Pro XML identifiers at the C# default
    /// 23.976 fps.
    pub const fn new(variant: FcpXmlVariant) -> Self {
        Self {
            variant,
            frame_rate: DEFAULT_FRAME_RATE,
        }
    }

    /// Construct with a custom writer frame rate (e.g. 25.0, 29.97). A
    /// non-finite or non-positive rate falls back to the C# default 23.976.
    pub fn new_with_frame_rate(variant: FcpXmlVariant, frame_rate: f64) -> Self {
        Self {
            variant,
            frame_rate: normalize_frame_rate(frame_rate),
        }
    }

    /// Builder-style frame-rate override for the writer.
    pub fn with_frame_rate(mut self, frame_rate: f64) -> Self {
        self.frame_rate = normalize_frame_rate(frame_rate);
        self
    }

    /// The writer frame rate in frames per second.
    pub fn frame_rate(&self) -> f64 {
        self.frame_rate
    }

    /// The identifier this instance represents.
    pub const fn variant(&self) -> FcpXmlVariant {
        self.variant
    }
}

/// Which cue walk a reader performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReaderKind {
    /// `clip/video/param[@name='Text']`, with `clip/title/text` as fallback.
    ClipParameter,
    /// A title below the sequence spine or a gap.
    SpineTitle,
    /// A subtitle-role title below a clip.
    ClipTitle,
    /// A title whose text is in its `name` attribute.
    TitleName,
    /// A title below a gap.
    GapTitle,
    /// Native caption lanes.
    Captions,
    /// Chapter markers below a spine clip.
    ChapterMarker,
    /// The styled title engine shared by FCPXML 1.5 and newer.
    VersionedTitle,
}

/// Which document shape a writer emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriterKind {
    /// The FCPXML 1.3 clip and Text parameter shape.
    ClipParameter,
    /// The FCPXML 1.4 clip and video generator shape.
    ClipVideo,
    /// The FCPXML 1.4 title/text shape.
    TitleText,
    /// The Final Cut Pro X clip/title shape.
    ClipTitle,
    /// The title-name shape.
    TitleName,
    /// The gap/title shape.
    Gap,
    /// Native caption lanes.
    Captions,
    /// Chapter markers.
    ChapterMarker,
    /// The styled title shape shared by FCPXML 1.5 and newer.
    VersionedTitle,
}

/// The private descriptor that parameterizes the family.
#[derive(Clone, Copy, Debug)]
struct Spec {
    variant: FcpXmlVariant,
    name: &'static str,
    version: Option<&'static str>,
    accepted_versions: &'static [&'static str],
    reader: ReaderKind,
    writer: WriterKind,
}

impl Spec {
    /// The descriptor for one public variant.
    fn for_variant(variant: FcpXmlVariant) -> Self {
        match variant {
            FcpXmlVariant::Xml13 => Self {
                variant,
                name: variant.name(),
                version: Some("1.3"),
                accepted_versions: &["1.2", "1.3"],
                reader: ReaderKind::ClipParameter,
                writer: WriterKind::ClipParameter,
            },
            FcpXmlVariant::Xml14 => Self {
                variant,
                name: variant.name(),
                version: Some("1.4"),
                accepted_versions: &["1.4", "1.5"],
                reader: ReaderKind::ClipParameter,
                writer: WriterKind::ClipVideo,
            },
            FcpXmlVariant::Xml14Text => Self {
                variant,
                name: variant.name(),
                version: Some("1.4"),
                accepted_versions: &["1.4"],
                reader: ReaderKind::SpineTitle,
                writer: WriterKind::TitleText,
            },
            FcpXmlVariant::XmlXXml => Self {
                variant,
                name: variant.name(),
                version: Some("1.1"),
                accepted_versions: &[],
                reader: ReaderKind::ClipTitle,
                writer: WriterKind::ClipTitle,
            },
            FcpXmlVariant::XmlName => Self {
                variant,
                name: variant.name(),
                version: Some("1.8"),
                accepted_versions: &[],
                reader: ReaderKind::TitleName,
                writer: WriterKind::TitleName,
            },
            FcpXmlVariant::XmlGap => Self {
                variant,
                name: variant.name(),
                version: Some("1.2"),
                accepted_versions: &[],
                reader: ReaderKind::GapTitle,
                writer: WriterKind::Gap,
            },
            FcpXmlVariant::XmlCaptions => Self {
                variant,
                name: variant.name(),
                version: Some("1.8"),
                accepted_versions: &[],
                reader: ReaderKind::Captions,
                writer: WriterKind::Captions,
            },
            FcpXmlVariant::ChapterMarker => Self {
                variant,
                name: variant.name(),
                version: Some("1.2"),
                accepted_versions: &[],
                reader: ReaderKind::ChapterMarker,
                writer: WriterKind::ChapterMarker,
            },
            FcpXmlVariant::Xml15 => Self::versioned(variant, "1.5", &["1.5"]),
            FcpXmlVariant::Xml16 => Self::versioned(variant, "1.6", &["1.6"]),
            FcpXmlVariant::Xml17 => Self::versioned(variant, "1.7", &["1.7"]),
            FcpXmlVariant::Xml18 => Self::versioned(variant, "1.8", &["1.8"]),
            FcpXmlVariant::Xml19 => Self::versioned(variant, "1.9", &["1.9"]),
            FcpXmlVariant::Xml110 => Self::versioned(variant, "1.10", &["1.10"]),
            FcpXmlVariant::Xml111 => Self::versioned(variant, "1.11", &["1.11"]),
            FcpXmlVariant::Xml112 => Self::versioned(variant, "1.12", &["1.12"]),
            FcpXmlVariant::Xml113 => Self::versioned(variant, "1.13", &["1.13"]),
            FcpXmlVariant::Xml114 => Self::versioned(variant, "1.14", &["1.14"]),
        }
    }

    /// The descriptor shared by FCPXML 1.5 through 1.14.
    ///
    /// The accepted versions arrive as a literal array because a borrow of a
    /// parameter does not promote to `'static`; the call sites spell them.
    fn versioned(
        variant: FcpXmlVariant,
        version: &'static str,
        accepted_versions: &'static [&'static str],
    ) -> Self {
        Self {
            variant,
            name: variant.name(),
            version: Some(version),
            accepted_versions,
            reader: ReaderKind::VersionedTitle,
            writer: WriterKind::VersionedTitle,
        }
    }

    /// Whether the root version is accepted by this descriptor.
    ///
    /// An empty `accepted_versions` means the reader does not gate on the
    /// root version at all — that is the C# behaviour of the shape readers
    /// (`<clip`/`<gap`/`<title`/`<chapter-marker`/caption), whose `IsMine`
    /// checks the shape and loads; only the 1.2–1.14 family gates on the
    /// version, and `Xml114` additionally takes a future one.
    fn accepts_version(&self, version: Option<&str>) -> bool {
        if self.variant == FcpXmlVariant::Xml114
            && let Some(version) = version
            && is_future_version(version)
        {
            return true;
        }
        match version {
            Some(version) => {
                self.accepted_versions.is_empty() || self.accepted_versions.contains(&version)
            }
            None => self.accepted_versions.is_empty(),
        }
    }
}

/// Whether a version is newer than FCPXML 1.14.
fn is_future_version(version: &str) -> bool {
    let Some((major, minor)) = version.split_once('.') else {
        return false;
    };
    if major.is_empty()
        || minor.is_empty()
        || !major.bytes().all(|byte| byte.is_ascii_digit())
        || !minor.bytes().all(|byte| byte.is_ascii_digit())
    {
        return false;
    }
    let Ok(major) = major.parse::<u32>() else {
        return false;
    };
    let Ok(minor) = minor.parse::<u32>() else {
        return false;
    };
    major > 1 || (major == 1 && minor > 14)
}

/// One XML element in the bounded document tree.
#[derive(Clone, Debug)]
struct Element {
    name: String,
    tag_start: usize,
    tag_end: usize,
    content_start: usize,
    content_end: usize,
    node_end: usize,
    parent: Option<usize>,
    children: Vec<usize>,
}

/// The bounded, entity-free XML tree used by this module.
#[derive(Debug)]
struct Document {
    all: String,
    elements: Vec<Element>,
    root: Option<usize>,
}

impl Document {
    /// Parse the already-decoded document without resolving a DTD.
    fn parse(all: &str) -> Self {
        let mut document = Self {
            all: all.to_string(),
            elements: Vec::new(),
            root: None,
        };
        let mut stack: Vec<usize> = Vec::new();
        let mut position = 0usize;

        while position < document.all.len() && document.elements.len() < MAX_ELEMENTS {
            let Some(relative) = document.all[position..].find('<') else {
                break;
            };
            let tag_start = position + relative;
            let bytes = document.all.as_bytes();
            if bytes.get(tag_start + 1) == Some(&b'!') {
                position = skip_non_element(&document.all, tag_start);
                continue;
            }
            if bytes.get(tag_start + 1) == Some(&b'?') {
                position = skip_processing_instruction(&document.all, tag_start);
                continue;
            }
            if bytes.get(tag_start + 1) == Some(&b'/') {
                let Some(tag_end) = find_tag_end(&document.all, tag_start) else {
                    break;
                };
                let name = element_name(&document.all[tag_start + 1..tag_end]);
                if let Some(depth) = stack
                    .iter()
                    .rposition(|index| document.elements[*index].name == name)
                {
                    for index in stack.split_off(depth) {
                        document.elements[index].content_end = tag_start;
                        document.elements[index].node_end = tag_end + 1;
                    }
                }
                position = tag_end + 1;
                continue;
            }

            let Some(tag_end) = find_tag_end(&document.all, tag_start) else {
                break;
            };
            let name = element_name(&document.all[tag_start + 1..tag_end]);
            if name.is_empty() {
                position = tag_end + 1;
                continue;
            }
            let self_closing = document.all[tag_start..=tag_end]
                .trim_end_matches('>')
                .trim_end()
                .ends_with('/');
            let depth = stack.len();
            let parent = stack.last().copied();
            let index = document.elements.len();
            document.elements.push(Element {
                name,
                tag_start,
                tag_end,
                content_start: tag_end + 1,
                content_end: tag_end + 1,
                node_end: tag_end + 1,
                parent,
                children: Vec::new(),
            });
            if let Some(parent) = parent {
                document.elements[parent].children.push(index);
            } else if document.root.is_none() {
                document.root = Some(index);
            }
            if !self_closing && depth < MAX_DEPTH {
                stack.push(index);
            }
            position = tag_end + 1;
        }

        for index in stack {
            document.elements[index].content_end = document.all.len();
            document.elements[index].node_end = document.all.len();
        }
        document
    }

    /// The root element's local name.
    fn root_name(&self) -> Option<&str> {
        self.root.map(|index| self.elements[index].name.as_str())
    }

    /// The root `<fcpxml>` element.
    fn fcpxml_root(&self) -> Option<usize> {
        self.root
            .filter(|index| self.elements[*index].name == "fcpxml")
    }

    /// The version on the `<fcpxml>` root.
    fn root_version(&self) -> Option<&str> {
        let root = self.fcpxml_root()?;
        self.attribute(root, "version")
    }

    /// One attribute of an element.
    fn attribute(&self, index: usize, name: &str) -> Option<&str> {
        let element = self.elements.get(index)?;
        let tag = self.all.get(element.tag_start..=element.tag_end)?;
        attribute(tag, name)
    }

    /// Direct children with a local name.
    fn children(&self, index: usize, name: &str) -> Vec<usize> {
        self.elements
            .get(index)
            .map(|element| {
                element
                    .children
                    .iter()
                    .copied()
                    .filter(|child| self.elements[*child].name == name)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every descendant with a local name.
    fn descendants(&self, index: usize, name: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let mut pending = self
            .elements
            .get(index)
            .map(|element| element.children.clone())
            .unwrap_or_default();
        while let Some(current) = pending.pop() {
            if self.elements[current].name == name {
                found.push(current);
            }
            // The stack pops last-in-first-out, so the children are pushed in
            // reverse to come out in document order — the order the C#
            // `SelectNodes` walk visits, and the order cues must be read in.
            pending.extend(self.elements[current].children.iter().rev().copied());
        }
        found
    }

    /// Elements reached by a direct-child path below any descendant.
    fn any_path(&self, path: &[&str]) -> Vec<usize> {
        let Some((first, rest)) = path.split_first() else {
            return Vec::new();
        };
        let mut current = self.descendants(self.root.unwrap_or(0), first);
        for name in rest {
            let mut next = Vec::new();
            for parent in current {
                next.extend(self.children(parent, name));
            }
            current = next;
        }
        current
    }

    /// The text content of an element, excluding a `note` subtree.
    fn inner_text(&self, index: usize) -> String {
        let Some(element) = self.elements.get(index) else {
            return String::new();
        };
        let mut output = String::new();
        let mut cursor = element.content_start;
        for child in &element.children {
            let child_element = &self.elements[*child];
            if cursor < child_element.tag_start {
                output.push_str(&decode_text_segment(
                    &self.all[cursor..child_element.tag_start],
                ));
            }
            if child_element.name != "note" {
                output.push_str(&self.inner_text(*child));
            }
            cursor = child_element.node_end.min(element.content_end);
        }
        if cursor < element.content_end {
            output.push_str(&decode_text_segment(&self.all[cursor..element.content_end]));
        }
        output
    }

    /// Whether an element's parent subtree contains a literal attribute marker.
    fn parent_contains(&self, index: usize, marker: &str) -> bool {
        let Some(parent) = self.elements.get(index).and_then(|element| element.parent) else {
            return false;
        };
        let parent_element = &self.elements[parent];
        self.all
            .get(parent_element.content_start..parent_element.content_end)
            .is_some_and(|content| content.contains(marker))
    }
}

/// Skip a comment, doctype or CDATA marker without interpreting its content.
fn skip_non_element(all: &str, start: usize) -> usize {
    if all[start..].starts_with("<!--") {
        return all[start + 4..]
            .find("-->")
            .map(|offset| start + 4 + offset + 3)
            .unwrap_or(all.len());
    }
    if all[start..].starts_with("<![CDATA[") {
        return all[start + 9..]
            .find("]]>")
            .map(|offset| start + 9 + offset + 3)
            .unwrap_or(all.len());
    }
    find_tag_end(all, start).map_or(all.len(), |end| end + 1)
}

/// Skip a processing instruction.
fn skip_processing_instruction(all: &str, start: usize) -> usize {
    all[start + 2..]
        .find("?>")
        .map(|offset| start + 2 + offset + 2)
        .unwrap_or(all.len())
}

/// The milliseconds between a cue's end and start, when the span is finite
/// and not negative. A cue whose arithmetic overflows or whose end precedes
/// its start has no writable duration, and every writer refuses it rather
/// than emitting a negative or infinite one.
fn cue_duration_ms(paragraph: &Paragraph) -> Option<f64> {
    let duration =
        paragraph.end_time.total_milliseconds() - paragraph.start_time.total_milliseconds();
    (duration.is_finite() && duration >= 0.0).then_some(duration)
}

/// The lowercase local name inside a tag.
fn element_name(inside: &str) -> String {
    let inside = inside.trim_start().trim_start_matches('/');
    let name = inside
        .split(|character: char| character.is_ascii_whitespace() || character == '/')
        .next()
        .unwrap_or("");
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

/// Decode a text segment and remove a CDATA wrapper.
fn decode_text_segment(text: &str) -> String {
    let text = text
        .strip_prefix("<![CDATA[")
        .and_then(|value| value.strip_suffix("]]>"))
        .unwrap_or(text);
    decode_html_entities(text)
}

/// Decode an FCPXML rational or decimal time into milliseconds.
fn decode_time(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (body, multiplier) = if let Some(body) = text.strip_suffix("ms") {
        (body, 1.0)
    } else if let Some(body) = text.strip_suffix('s') {
        (body, 1_000.0)
    } else {
        (text, 1_000.0)
    };
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let value = if let Some((numerator, denominator)) = body.split_once('/') {
        let numerator = parse_decimal(numerator)?;
        let denominator = parse_decimal(denominator)?;
        if denominator == 0.0 || !denominator.is_finite() {
            return None;
        }
        numerator / denominator
    } else {
        parse_decimal(body)?
    };
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let milliseconds = value * multiplier;
    // A rational such as 24024/24000s is 1.001 s, which f64 carries as
    // 1000.9999999999999 ms; microsecond rounding keeps the documented value
    // without pretending to more precision than the format carries.
    let milliseconds = (milliseconds * 1000.0).round() / 1000.0;
    if milliseconds.is_finite()
        && (0.0..=TimeCode::MAX_SUPPORTED_TOTAL_MILLIS).contains(&milliseconds)
    {
        Some(milliseconds)
    } else {
        None
    }
}

/// Parse a finite, non-negative decimal number.
fn parse_decimal(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let value = text.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

/// Decode an element's time attribute.
fn element_time(document: &Document, index: usize, name: &str) -> Option<f64> {
    decode_time(document.attribute(index, name)?)
}

/// Add one cue, rejecting invalid times and hostile values.
fn add_cue(
    subtitle: &mut Subtitle,
    text: String,
    start: Option<f64>,
    duration: Option<f64>,
    deduplicate: bool,
) -> bool {
    let (Some(start), Some(duration)) = (start, duration) else {
        return false;
    };
    if !start.is_finite()
        || !duration.is_finite()
        || start < 0.0
        || duration < 0.0
        || start > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS
    {
        return false;
    }
    let end = start + duration;
    if !end.is_finite() || end > TimeCode::MAX_SUPPORTED_TOTAL_MILLIS || end < 0.0 {
        return false;
    }
    if deduplicate
        && let Some(previous) = subtitle.paragraphs.last()
        && previous.text == text
        && (previous.start_time.total_milliseconds() - start).abs() < 0.01
    {
        return false;
    }
    if subtitle.paragraphs.len() >= MAX_CUES {
        return false;
    }
    subtitle.paragraphs.push(Paragraph::new(
        0,
        text,
        TimeCode::new(start),
        TimeCode::new(end),
    ));
    true
}

/// Number the parsed cues.
fn renumber(subtitle: &mut Subtitle) {
    for (index, paragraph) in subtitle.paragraphs.iter_mut().enumerate() {
        paragraph.number = index as i32 + 1;
    }
}

/// The styled text of a title or caption element.
fn styled_text(document: &Document, index: usize) -> String {
    let mut italic_defs = HashSet::new();
    let mut bold_defs = HashSet::new();
    for definition in document.children(index, "text-style-def") {
        let Some(id) = document.attribute(definition, "id") else {
            continue;
        };
        let Some(style) = document.children(definition, "text-style").first().copied() else {
            continue;
        };
        if document.attribute(style, "italic") == Some("1") {
            italic_defs.insert(id.to_string());
        }
        if document.attribute(style, "bold") == Some("1") {
            bold_defs.insert(id.to_string());
        }
    }

    let mut output = String::new();
    let mut placement_top = false;
    let mut first_text = true;
    for text_element in document.children(index, "text") {
        if !first_text {
            output.push('\n');
        }
        first_text = false;
        if document.attribute(text_element, "placement") == Some("top") {
            placement_top = true;
        }
        let text_element_data = &document.elements[text_element];
        let mut cursor = text_element_data.content_start;
        for child in &text_element_data.children {
            let child_data = &document.elements[*child];
            if cursor < child_data.tag_start {
                output.push_str(&decode_text_segment(
                    &document.all[cursor..child_data.tag_start],
                ));
            }
            if child_data.name == "text-style" {
                let mut run = document.inner_text(*child);
                if let Some(reference) = document.attribute(*child, "ref") {
                    if italic_defs.contains(reference) && !run.trim().is_empty() {
                        run = format!("<i>{run}</i>");
                    }
                    if bold_defs.contains(reference) && !run.trim().is_empty() {
                        run = format!("<b>{run}</b>");
                    }
                }
                output.push_str(&run);
            } else if child_data.name != "note" {
                output.push_str(&document.inner_text(*child));
            }
            cursor = child_data.node_end.min(text_element_data.content_end);
        }
        if cursor < text_element_data.content_end {
            output.push_str(&decode_text_segment(
                &document.all[cursor..text_element_data.content_end],
            ));
        }
    }

    let text = output
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string();
    if placement_top && !text.is_empty() {
        format!("{{\\an8}}{text}")
    } else {
        text
    }
}

/// The plain text of a title, with C#'s whole-title bold/italic fallback.
fn title_text(document: &Document, index: usize) -> String {
    let has_styled_run = document
        .children(index, "text")
        .iter()
        .any(|text| !document.children(*text, "text-style").is_empty());
    if has_styled_run {
        return styled_text(document, index);
    }
    let mut text = document.inner_text(index).trim().to_string();
    if document.parent_contains(index, "bold=\"1\"") {
        text = format!("<b>{text}</b>");
    }
    if document.parent_contains(index, "italic=\"1\"") {
        text = format!("<i>{text}</i>");
    }
    text
}

/// Load the clip Text-parameter shape used by FCPXML 1.3 and 1.4.
fn load_clip_parameters(subtitle: &mut Subtitle, document: &Document, deduplicate: bool) -> usize {
    let mut errors = 0usize;
    let clips = document.any_path(&["project", "sequence", "spine", "clip"]);
    for &clip in &clips {
        for video in document.children(clip, "video") {
            for parameter in document.children(video, "param") {
                if document.attribute(parameter, "name") != Some("Text") {
                    continue;
                }
                let text = document
                    .attribute(parameter, "value")
                    .map(decode_html_entities)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if !add_cue(
                    subtitle,
                    text,
                    element_time(document, video, "offset"),
                    element_time(document, video, "duration"),
                    deduplicate,
                ) {
                    errors += 1;
                }
            }
        }
    }
    if subtitle.paragraphs.is_empty() {
        for clip in clips {
            for title in document.children(clip, "title") {
                for text_element in document.children(title, "text") {
                    let text = document.inner_text(text_element).trim().to_string();
                    if !add_cue(
                        subtitle,
                        text,
                        element_time(document, title, "offset"),
                        element_time(document, title, "duration"),
                        deduplicate,
                    ) {
                        errors += 1;
                    }
                }
            }
        }
    }
    errors
}

/// Load a title directly below the spine or a gap.
fn load_spine_titles(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    let mut titles = document.any_path(&["project", "sequence", "spine", "title"]);
    if titles.is_empty() {
        titles = document.any_path(&["project", "sequence", "spine", "gap", "title"]);
    }
    for title in titles {
        for text_element in document.children(title, "text") {
            let text = document.inner_text(text_element).trim().to_string();
            if !add_cue(
                subtitle,
                text,
                element_time(document, title, "offset"),
                element_time(document, title, "duration"),
                true,
            ) {
                errors += 1;
            }
        }
    }
    errors
}

/// Load a subtitle-role title below a clip.
fn load_clip_titles(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    for clip in document.any_path(&["project", "sequence", "spine", "clip"]) {
        for title in document.children(clip, "title") {
            if document.attribute(title, "role") != Some("Subtitles") {
                continue;
            }
            for text_element in document.children(title, "text") {
                let text = document.inner_text(text_element).trim().to_string();
                if text.is_empty() {
                    continue;
                }
                if !add_cue(
                    subtitle,
                    text,
                    element_time(document, title, "offset"),
                    element_time(document, title, "duration"),
                    false,
                ) {
                    errors += 1;
                }
            }
        }
    }
    errors
}

/// Load titles whose visible text is their `name` attribute.
fn load_title_names(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    if !document
        .descendants(document.root.unwrap_or(0), "title")
        .is_empty()
        && document
            .descendants(document.root.unwrap_or(0), "text")
            .iter()
            .any(|text| {
                document
                    .elements
                    .get(*text)
                    .and_then(|element| element.parent)
                    .is_some_and(|parent| document.elements[parent].name == "title")
            })
    {
        return errors;
    }
    for title in document.descendants(document.root.unwrap_or(0), "title") {
        let Some(name) = document.attribute(title, "name") else {
            continue;
        };
        let mut text = decode_html_entities(name)
            .replace("\r\r", "\r")
            .trim()
            .to_string();
        if document.parent_contains(title, "bold=\"1\"") {
            text = format!("<b>{text}</b>");
        }
        if document.parent_contains(title, "italic=\"1\"") {
            text = format!("<i>{text}</i>");
        }
        if !add_cue(
            subtitle,
            text,
            element_time(document, title, "offset"),
            element_time(document, title, "duration"),
            true,
        ) {
            errors += 1;
        }
    }
    errors
}

/// Load titles below a gap.
fn load_gap_titles(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    for gap in document.any_path(&["project", "sequence", "spine", "gap"]) {
        for title in document.children(gap, "title") {
            let texts = document.children(title, "text");
            if texts.is_empty() {
                continue;
            }
            let mut text = String::new();
            for text_element in texts {
                text.push_str(&document.inner_text(text_element));
                text.push('\n');
            }
            if !add_cue(
                subtitle,
                text.trim().to_string(),
                element_time(document, title, "offset"),
                element_time(document, title, "duration"),
                false,
            ) {
                errors += 1;
            }
        }
    }
    errors
}

/// Load native caption lanes.
fn load_captions(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    let timecode_start = document
        .descendants(document.root.unwrap_or(0), "sequence")
        .first()
        .and_then(|sequence| element_time(document, *sequence, "tcStart"))
        .unwrap_or(0.0);
    for caption in document.descendants(document.root.unwrap_or(0), "caption") {
        let text = styled_text(document, caption);
        if text.trim().is_empty() {
            continue;
        }
        let Some(offset) = element_time(document, caption, "offset") else {
            errors += 1;
            continue;
        };
        let Some(duration) = element_time(document, caption, "duration") else {
            errors += 1;
            continue;
        };
        let mut start = offset;
        if let Some(parent) = document.elements[caption].parent
            && let Some(parent_offset) = element_time(document, parent, "offset")
        {
            let parent_start = element_time(document, parent, "start").unwrap_or(0.0);
            start = parent_offset + (start - parent_start);
        }
        start -= timecode_start;
        if start < 0.0 && start > -0.5 {
            start = 0.0;
        }
        if !add_cue(subtitle, text, Some(start), Some(duration), false) {
            errors += 1;
        }
    }
    subtitle.paragraphs.sort_by(|left, right| {
        left.start_time
            .total_milliseconds()
            .total_cmp(&right.start_time.total_milliseconds())
    });
    errors
}

/// Load chapter markers using the C# marker walk.
fn load_chapter_markers(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    for marker in document.any_path(&["project", "sequence", "spine", "clip", "chapter-marker"]) {
        let Some(value) = document.attribute(marker, "value") else {
            errors += 1;
            continue;
        };
        let text = decode_html_entities(value).replace('\u{2028}', "\n");
        if !add_cue(
            subtitle,
            text,
            element_time(document, marker, "start"),
            element_time(document, marker, "duration"),
            false,
        ) {
            errors += 1;
        }
    }
    errors
}

/// Load the styled title shape shared by FCPXML 1.5 and newer.
fn load_versioned_titles(subtitle: &mut Subtitle, document: &Document) -> usize {
    let mut errors = 0usize;
    let mut text_elements = document.any_path(&["project", "sequence", "spine", "title", "text"]);
    if text_elements.is_empty() {
        text_elements =
            document.any_path(&["project", "sequence", "spine", "gap", "title", "text"]);
    }
    if text_elements.is_empty() {
        text_elements = document.any_path(&["title", "text"]);
    }
    for text_element in text_elements {
        let Some(title) = document.elements[text_element].parent else {
            errors += 1;
            continue;
        };
        let text = title_text(document, title);
        if !add_cue(
            subtitle,
            text,
            element_time(document, title, "offset"),
            element_time(document, title, "duration"),
            true,
        ) {
            errors += 1;
        }
    }
    if subtitle.paragraphs.is_empty() {
        errors += load_captions(subtitle, document);
    }
    errors
}

/// Load the cues selected by a descriptor.
fn load_document(
    subtitle: &mut Subtitle,
    document: &Document,
    spec: Spec,
) -> Result<usize, FormatError> {
    let errors = match spec.reader {
        ReaderKind::ClipParameter => load_clip_parameters(subtitle, document, true),
        ReaderKind::SpineTitle => load_spine_titles(subtitle, document),
        ReaderKind::ClipTitle => load_clip_titles(subtitle, document),
        ReaderKind::TitleName => load_title_names(subtitle, document),
        ReaderKind::GapTitle => load_gap_titles(subtitle, document),
        ReaderKind::Captions => load_captions(subtitle, document),
        ReaderKind::ChapterMarker => load_chapter_markers(subtitle, document),
        ReaderKind::VersionedTitle => load_versioned_titles(subtitle, document),
    };
    renumber(subtitle);
    if subtitle.paragraphs.is_empty() {
        return Err(FormatError::LoadFailed(format!(
            "no {} cue carried usable text and time ({errors} skipped)",
            spec.name
        )));
    }
    Ok(errors)
}

/// Whether the document has the shape a descriptor reads.
fn has_reader_shape(document: &Document, spec: Spec) -> bool {
    let root = document.fcpxml_root().unwrap_or(0);
    match spec.reader {
        ReaderKind::ClipParameter => {
            !document
                .any_path(&["project", "sequence", "spine", "clip", "video", "param"])
                .is_empty()
                || !document
                    .any_path(&["project", "sequence", "spine", "clip", "title", "text"])
                    .is_empty()
        }
        ReaderKind::SpineTitle => {
            !document
                .any_path(&["project", "sequence", "spine", "title", "text"])
                .is_empty()
                || !document
                    .any_path(&["project", "sequence", "spine", "gap", "title", "text"])
                    .is_empty()
        }
        ReaderKind::ClipTitle => document
            .any_path(&["project", "sequence", "spine", "clip", "title"])
            .iter()
            .any(|title| document.attribute(*title, "role") == Some("Subtitles")),
        ReaderKind::TitleName => {
            let titles = document.descendants(root, "title");
            let has_title_text = document.descendants(root, "text").iter().any(|text| {
                document
                    .elements
                    .get(*text)
                    .and_then(|element| element.parent)
                    .is_some_and(|parent| document.elements[parent].name == "title")
            });
            !has_title_text
                && titles.iter().any(|title| {
                    document.attribute(*title, "name").is_some()
                        && document.attribute(*title, "offset").is_some()
                        && document.attribute(*title, "duration").is_some()
                })
        }
        ReaderKind::GapTitle => !document
            .any_path(&["project", "sequence", "spine", "gap", "title", "text"])
            .is_empty(),
        ReaderKind::Captions => !document.descendants(root, "caption").is_empty(),
        ReaderKind::ChapterMarker => !document
            .any_path(&["project", "sequence", "spine", "clip", "chapter-marker"])
            .is_empty(),
        ReaderKind::VersionedTitle => {
            !document.any_path(&["title", "text"]).is_empty()
                || !document.descendants(root, "caption").is_empty()
        }
    }
}

/// Escape text for an XML text node.
fn escape_xml_text(text: &str) -> String {
    let amp = format!("{}amp;", '&');
    let less = format!("{}lt;", '<');
    let greater = format!("{}gt;", '>');
    text.replace('&', &amp)
        .replace('<', &less)
        .replace('>', &greater)
}

/// Escape text for an XML attribute.
fn escape_xml_attribute(text: &str) -> String {
    let quote = format!("{}quot;", '"');
    let apostrophe = format!("{}apos;", '\'');
    let carriage_return = format!("{}#13;", '&');
    let newline = format!("{}#10;", '&');
    escape_xml_text(text)
        .replace('"', &quote)
        .replace('\'', &apostrophe)
        .replace('\r', &carriage_return)
        .replace('\n', &newline)
}

/// Remove HTML-style markup from cue text.
fn plain_text(text: &str) -> String {
    strip_html_tags(text)
}

/// The title identifier C# derives from cue text.
fn title_identifier(text: &str) -> String {
    plain_text(text)
        .chars()
        .filter(|character| character.is_ascii_alphabetic() || character.is_numeric())
        .collect()
}

/// The default FCPXML title style.
fn default_style() -> FcpXmlStyle {
    FcpXmlStyle {
        font_name: "Lucida Sans".to_string(),
        font_size: 36,
        font_face: "Regular".to_string(),
        font_color: "#f5f5f5".to_string(),
        alignment: "center".to_string(),
        baseline: 29,
        italic: false,
        bold: false,
    }
}

/// One text style in the versioned FCPXML writer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FcpXmlStyle {
    font_name: String,
    font_size: i32,
    font_face: String,
    font_color: String,
    alignment: String,
    baseline: i32,
    italic: bool,
    bold: bool,
}

/// One styled run of editor text.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StyledRun {
    text: String,
    italic: bool,
    bold: bool,
    color: Option<String>,
}

/// Split editor markup into the style subset FCPXML understands.
fn split_styled_runs(text: &str) -> Vec<StyledRun> {
    let mut runs = Vec::new();
    let mut buffer = String::new();
    let mut italic_stack = Vec::new();
    let mut bold_stack = Vec::new();
    let mut color_stack = Vec::new();
    let mut position = 0usize;

    let flush = |buffer: &mut String,
                 runs: &mut Vec<StyledRun>,
                 italic: bool,
                 bold: bool,
                 color: Option<String>| {
        if !buffer.is_empty() {
            runs.push(StyledRun {
                text: std::mem::take(buffer),
                italic,
                bold,
                color,
            });
        }
    };

    while position < text.len() {
        let Some(relative) = text[position..].find('<') else {
            buffer.push_str(&text[position..]);
            break;
        };
        let start = position + relative;
        buffer.push_str(&text[position..start]);
        let Some(end) = find_tag_end(text, start) else {
            buffer.push_str(&text[start..]);
            break;
        };
        let tag = &text[start..=end];
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("<i>") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            italic_stack.push(!italic_stack.is_empty());
        } else if lower.starts_with("</i>") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            italic_stack.pop();
        } else if lower.starts_with("<b>") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            bold_stack.push(!bold_stack.is_empty());
        } else if lower.starts_with("</b>") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            bold_stack.pop();
        } else if lower.starts_with("<font") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            let color = attribute(tag, "color")
                .map(str::trim)
                .filter(|color| valid_hex_color(color))
                .map(str::to_string);
            color_stack.push(color);
        } else if lower.starts_with("</font>") {
            flush(
                &mut buffer,
                &mut runs,
                !italic_stack.is_empty(),
                !bold_stack.is_empty(),
                color_stack.last().cloned().flatten(),
            );
            color_stack.pop();
        }
        position = end + 1;
    }
    flush(
        &mut buffer,
        &mut runs,
        !italic_stack.is_empty(),
        !bold_stack.is_empty(),
        color_stack.last().cloned().flatten(),
    );
    if runs.is_empty() {
        runs.push(StyledRun {
            text: String::new(),
            italic: false,
            bold: false,
            color: None,
        });
    }
    runs
}

/// Whether a colour is a safe hexadecimal FCPXML colour.
fn valid_hex_color(color: &str) -> bool {
    matches!(color.len(), 7 | 9)
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Round a C# `Convert.ToInt64` double to the nearest integer, ties to even.
fn convert_to_i64(value: f64) -> Option<i64> {
    if !value.is_finite() {
        return None;
    }
    let rounded = value.round_ties_even();
    if rounded < i64::MIN as f64 || rounded > i64::MAX as f64 {
        return None;
    }
    Some(rounded as i64)
}

/// Reject a rate the writers cannot use, falling back to the C# default.
fn normalize_frame_rate(frame_rate: f64) -> f64 {
    if frame_rate.is_finite() && frame_rate > 0.0 {
        frame_rate
    } else {
        DEFAULT_FRAME_RATE
    }
}

/// The C# `FinalCutProXml15.GetFrameDuration` table.
fn frame_duration_for(frame_rate: f64) -> &'static str {
    if (frame_rate - 23.976).abs() < 0.01 {
        "1001/24000s"
    } else if (frame_rate - 24.0).abs() < 0.01 {
        "1/24s"
    } else if (frame_rate - 25.0).abs() < 0.01 {
        "1/25s"
    } else if (frame_rate - 29.97).abs() < 0.01 {
        "1001/30000s"
    } else if (frame_rate - 30.0).abs() < 0.01 {
        "1/30s"
    } else if (frame_rate - 50.0).abs() < 0.01 {
        "1/50s"
    } else if (frame_rate - 59.94).abs() < 0.01 {
        "1001/60000s"
    } else if (frame_rate - 60.0).abs() < 0.01 {
        "1/60s"
    } else {
        "1/25s"
    }
}

/// The rational-media-time scale `FinalCutProXml15.GetFrameTime` uses.
fn frame_time_scale(frame_rate: f64) -> i64 {
    if (frame_rate - 23.976).abs() < 0.01 || (frame_rate - 24.0).abs() < 0.01 {
        2_400_000
    } else if (frame_rate - 25.0).abs() < 0.01 {
        2_500_000
    } else if (frame_rate - 29.97).abs() < 0.01 || (frame_rate - 30.0).abs() < 0.01 {
        3_000_000
    } else if (frame_rate - 50.0).abs() < 0.01 {
        5_000_000
    } else if (frame_rate - 59.94).abs() < 0.01 || (frame_rate - 60.0).abs() < 0.01 {
        6_000_000
    } else {
        2_500_000
    }
}

/// The C# `FinalCutProXml15.GetFrameTime`.
fn frame_time(milliseconds: f64, frame_rate: f64) -> Result<String, FormatError> {
    rational_time(milliseconds, frame_time_scale(frame_rate))
}

/// The C# `FinalCutProXml15.GetNdfDf`.
fn ndf_df_for(frame_rate: f64) -> &'static str {
    if (frame_rate % 1.0).abs() < 0.01 {
        "NDF"
    } else {
        "DF"
    }
}

/// The C# `FinalCutProXmlCaptions.GetFcpFormatName`.
fn fcp_format_name(frame_rate: f64) -> Option<&'static str> {
    if (frame_rate - 23.976).abs() < 0.01 {
        Some("FFVideoFormat1080p2398")
    } else if (frame_rate - 24.0).abs() < 0.01 {
        Some("FFVideoFormat1080p24")
    } else if (frame_rate - 25.0).abs() < 0.01 {
        Some("FFVideoFormat1080p25")
    } else if (frame_rate - 29.97).abs() < 0.01 {
        Some("FFVideoFormat1080p2997")
    } else if (frame_rate - 30.0).abs() < 0.01 {
        Some("FFVideoFormat1080p30")
    } else if (frame_rate - 50.0).abs() < 0.01 {
        Some("FFVideoFormat1080p50")
    } else if (frame_rate - 59.94).abs() < 0.01 {
        Some("FFVideoFormat1080p5994")
    } else if (frame_rate - 60.0).abs() < 0.01 {
        Some("FFVideoFormat1080p60")
    } else {
        None
    }
}

/// Write milliseconds as a rational media time.
fn rational_time(milliseconds: f64, scale: i64) -> Result<String, FormatError> {
    if !milliseconds.is_finite() || milliseconds < 0.0 {
        return Err(FormatError::SerializeFailed(
            "a cue time is not a finite, non-negative number".to_string(),
        ));
    }
    let numerator = convert_to_i64(milliseconds / 1_000.0 * scale as f64).ok_or_else(|| {
        FormatError::SerializeFailed("a cue time is outside the supported range".to_string())
    })?;
    Ok(format!("{numerator}/{scale}s"))
}

/// Write milliseconds as a whole number of seconds when it is effectively exact.
fn near_whole_seconds(milliseconds: f64) -> Option<i64> {
    let seconds = milliseconds / 1_000.0;
    if !seconds.is_finite() {
        return None;
    }
    let rounded = seconds.round_ties_even();
    if (seconds - rounded).abs() < 0.001 {
        convert_to_i64(rounded)
    } else {
        None
    }
}

/// The frame-aligned caption time used by the C# writer.
fn caption_frame_time(milliseconds: f64, frame_rate: f64) -> Result<String, FormatError> {
    if !milliseconds.is_finite() || milliseconds < 0.0 {
        return Err(FormatError::SerializeFailed(
            "a caption time is not a finite, non-negative number".to_string(),
        ));
    }
    let duration = frame_duration_for(frame_rate);
    let trimmed = duration.trim_end_matches('s');
    let (frame_numerator, frame_denominator) = match trimmed.split_once('/') {
        Some((numerator, denominator)) => (
            numerator.parse::<i64>().unwrap_or(1),
            denominator.parse::<i64>().unwrap_or(1),
        ),
        None => (trimmed.parse::<i64>().unwrap_or(1), 1),
    };
    let frames = convert_to_i64(
        milliseconds * frame_denominator as f64 / (1_000.0 * frame_numerator as f64),
    )
    .ok_or_else(|| {
        FormatError::SerializeFailed("a caption time is outside the supported range".to_string())
    })?;
    if frames <= 0 {
        return Ok("0s".to_string());
    }
    let numerator = frames.checked_mul(frame_numerator).ok_or_else(|| {
        FormatError::SerializeFailed("a caption time is outside the supported range".to_string())
    })?;
    Ok(format!("{numerator}/{frame_denominator}s"))
}

/// The sequence duration used by the title writers.
fn sequence_duration(subtitle: &Subtitle) -> Result<i64, FormatError> {
    let Some(last) = subtitle.paragraphs.last() else {
        return Ok(10);
    };
    let seconds = last.end_time.total_milliseconds() / 1_000.0;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(FormatError::SerializeFailed(
            "a cue time is not a finite, non-negative number".to_string(),
        ));
    }
    convert_to_i64(seconds.round_ties_even()).ok_or_else(|| {
        FormatError::SerializeFailed("a cue time is outside the supported range".to_string())
    })
}

/// Write the FCPXML 1.3 clip and Text-parameter shape.
fn write_clip_parameter(subtitle: &Subtitle, title: &str) -> Result<String, FormatError> {
    let mut output = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.3\">\n\
           <project name=\"Subtitle Edit subtitle\" uid=\"C1E80D31-57D4-4E6C-84F6-86A75DCB7A54\" eventID=\"B5C98F73-1D7E-4205-AEF3-1485842EB191\" location=\"file://localhost/Volumes/Macintosh%20HD/Final%20Cut%20Projects/Yma%20Sumac/Yma%20LIVE%20in%20Moscow/\">\n\
             <resources>\n\
               <format id=\"r1\" name=\"FFVideoFormatDV720x480i5994\" frameDuration=\"2002/60000s\" fieldOrder=\"lower first\" width=\"720\" height=\"480\" paspH=\"10\" paspV=\"11\"/>\n\
               <format id=\"r4\" name=\"FFVideoFormatRateUndefined\" width=\"640\" height=\"480\"/>\n\
               <effect id=\"r6\" name=\"Custom\" uid=\".../Titles.localized/Build In:Out.localized/Custom.localized/Custom.moti\"/>\n\
             </resources>\n\
             <sequence duration=\"10282752480/2400000s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
               <spine>\n",
    );
    for paragraph in &subtitle.paragraphs {
        let text = plain_text(&paragraph.text);
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "        <clip name=\"{}\" duration=\"{}\" start=\"{}\" audioStart=\"0s\" audioDuration=\"{}\" tcFormat=\"NDF\">\n\
               <video lane=\"6\" offset=\"{}\" ref=\"r4\" name=\"{}\" duration=\"{}\" start=\"{}\">\n\
                 <param name=\"Text\" key=\"9999/999166889/999166904/2/369\" value=\"{}\"/>\n\
               </video>\n\
             </clip>\n",
            escape_xml_attribute(title),
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), DEFAULT_TIME_SCALE)?,
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_attribute(&text),
            rational_time(duration, LEGACY_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_attribute(&text),
        ));
    }
    output.push_str(
        "      </spine>\n\
           </sequence>\n\
         </project>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the FCPXML 1.4 clip and video-generator shape.
fn write_clip_video(subtitle: &Subtitle, _title: &str) -> Result<String, FormatError> {
    let mut output = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.4\">\n\
           <resources>\n\
             <format id=\"r1\" name=\"FFVideoFormatDV720x480p2398_16x9\" frameDuration=\"1001/24000s\" width=\"720\" height=\"480\" paspH=\"40\" paspV=\"33\"/>\n\
             <effect id=\"r4\" name=\"Basic Subtitles\" uid=\"~/Generators.localized/My FCPeffects - BG/BG Basic Subtitles/Basic Subtitles.motn\"/>\n\
           </resources>\n\
           <library location=\"file:///Volumes/Caleb%20Works/Libraries/Subtitles.fcpbundle/\">\n\
             <event name=\"We Bought A Zoo\" uid=\"15A02C43-1B7A-4CF8-8007-5C266E77A91E\">\n\
               <project name=\"We Bought A Zoo\" uid=\"E04A4539-1369-47C8-AC44-F459A96AC90F\">\n\
                 <sequence duration=\"181421240/24000s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
                   <spine>\n\
                     <clip offset=\"0s\" name=\"Subtitles\" duration=\"181421240/24000s\">\n",
    );
    for paragraph in &subtitle.paragraphs {
        let text = plain_text(&paragraph.text);
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "                       <video name=\"Basic Subtitles\" lane=\"1\" offset=\"{}\" ref=\"r4\" duration=\"{}\" start=\"{}\">\n\
                         <param name=\"Text\" key=\"9999/999166889/999166904/2/369\" value=\"{}\"/>\n\
                       </video>\n",
            rational_time(paragraph.start_time.total_milliseconds(), DEFAULT_TIME_SCALE)?,
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), DEFAULT_TIME_SCALE)?,
            escape_xml_attribute(&text),
        ));
    }
    output.push_str(
        "                   </clip>\n\
                   </spine>\n\
                 </sequence>\n\
               </project>\n\
             </event>\n\
           </library>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the FCPXML 1.4 title/text shape.
fn write_title_text(
    subtitle: &Subtitle,
    _title: &str,
    frame_rate: f64,
) -> Result<String, FormatError> {
    let frame_duration = frame_duration_for(frame_rate);
    let tc_format = ndf_df_for(frame_rate);
    let mut output = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.4\">\n\
           <resources>\n\
             <format height=\"1080\" width=\"1440\" frameDuration=\"{frame_duration}\" id=\"r1\"/>\n\
             <effect id=\"r2\" uid=\".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti\" name=\"Basic Title\"/>\n\
           </resources>\n\
           <library location=\"\">\n\
             <event name=\"Title\" uid=\"15A02C43-1B7A-4CF8-8007-5C266E77A91E\">\n\
               <project name=\"SUBTITLES\" uid=\"E04A4539-1369-47C8-AC44-F459A96AC90F\">\n\
                 <sequence duration=\"929s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"{tc_format}\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
                   <spine>\n\
                     <gap name=\"Gap\" offset=\"0s\" duration=\"929s\" start=\"3600s\">\n"
    );
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let text = plain_text(&paragraph.text);
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        let start = paragraph.start_time.total_milliseconds();
        let offset = near_whole_seconds(start)
            .map(|seconds| format!("{seconds}s"))
            .unwrap_or(frame_time(start, frame_rate)?);
        let duration_text = near_whole_seconds(duration)
            .map(|seconds| format!("{seconds}s"))
            .unwrap_or(frame_time(duration, frame_rate)?);
        // The C# writer appends one `<text-style>` per styled run, back to back and
        // with no whitespace between them, each with its own `<text-style-def>`;
        // the reader's styled walk reads them as separate runs, so the cue's
        // partial italic and bold survive the round trip.
        let style_id = index + 1;
        let runs = split_styled_runs(&text);
        output.push_str(&format!(
            "                       <title name=\"Basic Title: {}\" lane=\"1\" offset=\"{}\" ref=\"r2\" duration=\"{}\" start=\"{}\">\n\
                         <param name=\"Position\" key=\"9999/999166631/999166633/1/100/101\" value=\"-1.67499 -470.934\"/>\n\
                         <text>",
            escape_xml_attribute(&title_identifier(&text)),
            offset,
            duration_text,
            offset,
        ));
        for (run_index, run) in runs.iter().enumerate() {
            let run_id = format!("ts{style_id}-{}", run_index + 1);
            output.push_str(&format!(
                "<text-style ref=\"{run_id}\">{}</text-style>",
                escape_xml_text(&run.text)
            ));
        }
        output.push_str("</text>\n");
        // The definitions are the C# `titleNode.AppendChild(styleNode)`: they
        // sit beside `<text>` inside `<title>`, never inside it.
        for (run_index, run) in runs.iter().enumerate() {
            let run_id = format!("ts{style_id}-{}", run_index + 1);
            let italic = if run.italic { " italic=\"1\"" } else { "" };
            let bold = if run.bold { " bold=\"1\"" } else { "" };
            let color = run.color.as_deref().unwrap_or("#f5f5f5");
            output.push_str(&format!(
                "<text-style-def id=\"{run_id}\"><text-style font=\"Lucida Grande\" fontSize=\"36\" fontFace=\"Regular\" fontColor=\"{color}\" baseline=\"29\" shadowColor=\"0 0 0 1\" shadowOffset=\"5 315\" alignment=\"center\"{italic}{bold}/></text-style-def>",
            ));
        }
        output.push_str("                       </title>\n");
    }
    output.push_str(
        "                     </gap>\n\
                   </spine>\n\
                 </sequence>\n\
               </project>\n\
             </event>\n\
           </library>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the Final Cut Pro X clip/title shape.
fn write_clip_title(subtitle: &Subtitle, title: &str) -> Result<String, FormatError> {
    let mut output = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.1\">\n\
           <project name=\"Subtitle Edit subtitle\" uid=\"C1E80D31-57D4-4E6C-84F6-86A75DCB7A54\" eventID=\"B5C98F73-1D7E-4205-AEF3-1485842EB191\" location=\"file://localhost/Volumes/Macintosh%20HD/Final%20Cut%20Projects/Yma%20Sumac/Yma%20LIVE%20in%20Moscow/\">\n\
             <resources>\n\
               <format id=\"r1\" name=\"FFVideoFormatDV720x480i5994\" frameDuration=\"2002/60000s\" fieldOrder=\"lower first\" width=\"720\" height=\"480\" paspH=\"10\" paspV=\"11\"/>\n\
               <effect id=\"r6\" name=\"Custom\" uid=\".../Titles.localized/Build In:Out.localized/Custom.localized/Custom.moti\"/>\n\
             </resources>\n\
             <sequence duration=\"10282752480/2400000s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
               <spine>\n",
    );
    for paragraph in &subtitle.paragraphs {
        let text = plain_text(&paragraph.text);
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "        <clip name=\"{}\" duration=\"{}\" start=\"{}\" audioStart=\"0s\" audioDuration=\"{}\" tcFormat=\"NDF\">\n\
           <title lane=\"6\" offset=\"{}\" ref=\"r6\" name=\"{}\" duration=\"{}\" start=\"{}\" role=\"Subtitles\">\n\
             <adjust-transform position=\"0.267518 -32.3158\"/>\n\
             <text>{}</text>\n\
           </title>\n\
         </clip>\n",
            escape_xml_attribute(title),
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), DEFAULT_TIME_SCALE)?,
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_attribute(&text),
            rational_time(duration, LEGACY_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_text(&text),
        ));
    }
    output.push_str(
        "      </spine>\n\
           </sequence>\n\
         </project>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the title-name shape.
fn write_title_name(
    subtitle: &Subtitle,
    _title: &str,
    frame_rate: f64,
) -> Result<String, FormatError> {
    let duration = sequence_duration(subtitle)?;
    let frame_duration = frame_duration_for(frame_rate);
    let tc_format = ndf_df_for(frame_rate);
    let mut output = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n\
         <fcpxml version=\"1.8\">\n\
           <resources>\n\
             <format height=\"1024\" width=\"1980\" frameDuration=\"{frame_duration}\" id=\"r1\"/>\n\
             <effect id=\"r2\" uid=\".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti\" name=\"Basic Title\"/>\n\
           </resources>\n\
           <library location=\"\">\n\
             <event name=\"Title\">\n\
               <project name=\"SUBTITLES\">\n\
                 <sequence duration=\"{duration}s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"{tc_format}\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
                   <spine>\n\
                     <gap name=\"Gap\" offset=\"0s\" duration=\"{duration}s\" start=\"0s\">\n"
    );
    for paragraph in &subtitle.paragraphs {
        let text = plain_text(&paragraph.text);
        let cue_duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "                       <title name=\"{}\" lane=\"1\" offset=\"{}\" ref=\"r2\" duration=\"{}\" start=\"{}\"/>\n",
            escape_xml_attribute(&text),
            frame_time(paragraph.start_time.total_milliseconds(), frame_rate)?,
            frame_time(cue_duration, frame_rate)?,
            frame_time(paragraph.start_time.total_milliseconds(), frame_rate)?,
        ));
    }
    output.push_str(
        "                     </gap>\n\
                   </spine>\n\
                 </sequence>\n\
               </project>\n\
             </event>\n\
           </library>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the gap/title shape.
fn write_gap(subtitle: &Subtitle, _title: &str) -> Result<String, FormatError> {
    let mut output = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.2\">\n\
           <project name=\"Subtitle Edit subtitle\" uid=\"C1E80D31-57D4-4E6C-84F6-86A75DCB7A54\" eventID=\"B5C98F73-1D7E-4205-AEF3-1485842EB191\" location=\"file://localhost/Volumes/Macintosh%20HD/Final%20Cut%20Projects/Yma%20Sumac/Yma%20LIVE%20in%20Moscow/\">\n\
             <resources>\n\
               <format id=\"r1\" name=\"FFVideoFormatDV720x480i5994\" frameDuration=\"2002/60000s\" fieldOrder=\"lower first\" width=\"720\" height=\"480\" paspH=\"10\" paspV=\"11\"/>\n\
               <effect id=\"r6\" name=\"Custom\" uid=\".../Titles.localized/Build In:Out.localized/Custom.localized/Custom.moti\"/>\n\
             </resources>\n\
             <sequence duration=\"10282752480/2400000s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
               <spine>\n\
                 <gap offset=\"0s\" name=\"Espace\" duration=\"645900/2500s\" start=\"0s\">\n",
    );
    for paragraph in &subtitle.paragraphs {
        let text = plain_text(&paragraph.text);
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "                   <title lane=\"6\" offset=\"{}\" ref=\"r1\" name=\"{}\" duration=\"{}\" start=\"{}\" role=\"Subtitles\">\n\
                     <adjust-transform position=\"0.267518 -32.3158\"/>\n\
                     <text>{}</text>\n\
                   </title>\n",
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_attribute(&text),
            rational_time(duration, LEGACY_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), LEGACY_TIME_SCALE)?,
            escape_xml_text(&text),
        ));
    }
    output.push_str(
        "                 </gap>\n\
               </spine>\n\
             </sequence>\n\
           </project>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the native caption shape.
fn write_captions(
    subtitle: &Subtitle,
    title: &str,
    frame_rate: f64,
) -> Result<String, FormatError> {
    let frame_duration = frame_duration_for(frame_rate);
    let format_name = fcp_format_name(frame_rate)
        .map(|name| format!(" name=\"{name}\""))
        .unwrap_or_default();
    let language = subtitle
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.language.trim())
        .find(|language| {
            !language.is_empty()
                && language.len() <= 35
                && language
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        .unwrap_or("en");
    let total = subtitle
        .paragraphs
        .last()
        .map(|paragraph| paragraph.end_time.total_milliseconds())
        .unwrap_or(0.0)
        .max(1_000.0);
    let sequence_duration = caption_frame_time(total, frame_rate)?;
    let project_name = if title.trim().is_empty() {
        "Subtitle Edit subtitle"
    } else {
        title.trim()
    };
    let mut output = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE fcpxml>\n\
         <fcpxml version=\"1.8\">\n\
           <resources>\n\
             <format id=\"r1\"{format_name} frameDuration=\"{frame_duration}\" width=\"1920\" height=\"1080\"/>\n\
           </resources>\n\
           <library>\n\
             <event name=\"Subtitle Edit\">\n\
               <project name=\"{}\">\n\
                 <sequence format=\"r1\" duration=\"{}\" tcStart=\"0s\" tcFormat=\"NDF\">\n\
                   <spine>\n\
                     <gap name=\"Gap\" offset=\"0s\" start=\"0s\" duration=\"{}\"/>\n",
        escape_xml_attribute(project_name),
        sequence_duration,
        sequence_duration,
    );
    let mut style_count = 0usize;
    for paragraph in &subtitle.paragraphs {
        let original = paragraph.text.as_str();
        let placement_top = ["{\\an7}", "{\\an8}", "{\\an9}"]
            .iter()
            .any(|prefix| original.starts_with(prefix));
        let text = remove_ssa_tags(original, false, false);
        let runs = split_styled_runs(&text);
        let name = plain_text(original).replace(['\r', '\n'], " ");
        let mut style_ids: HashMap<(bool, bool), String> = HashMap::new();
        let mut definitions = String::new();
        let mut run_nodes = String::new();
        for run in runs {
            let key = (run.italic, run.bold);
            let style_id = if let Some(id) = style_ids.get(&key) {
                id.clone()
            } else {
                style_count += 1;
                let id = format!("ts{style_count}");
                style_ids.insert(key, id.clone());
                definitions.push_str(&format!(
                    "                         <text-style-def id=\"{id}\">\n\
                           <text-style font=\".AppleSystemUIFont\" fontSize=\"13\" fontFace=\"Regular\" fontColor=\"#ffffff\" backgroundColor=\"#000000\"{} {}/>\n\
                         </text-style-def>\n",
                    if run.italic { " italic=\"1\"" } else { "" },
                    if run.bold { " bold=\"1\"" } else { "" },
                ));
                id
            };
            run_nodes.push_str(&format!(
                "                           <text-style ref=\"{style_id}\">{}</text-style>\n",
                escape_xml_text(&run.text),
            ));
        }
        output.push_str(&format!(
            "                       <caption lane=\"1\" offset=\"{}\" name=\"{}\" duration=\"{}\" role=\"iTT?captionFormat=ITT.{}\">\n\
                         <text placement=\"{}\">\n\
 {run_nodes}\
                         </text>\n\
 {definitions}\
                       </caption>\n",
            caption_frame_time(paragraph.start_time.total_milliseconds(), frame_rate)?,
            escape_xml_attribute(&name),
            caption_frame_time(
                cue_duration_ms(paragraph)
                    .ok_or_else(|| {
                        FormatError::SerializeFailed(
                            "a cue duration is outside the supported range".to_string(),
                        )
                    })?,
                frame_rate,
            )?,
            escape_xml_attribute(language),
            if placement_top { "top" } else { "bottom" },
        ));
    }
    output.push_str(
        "                   </gap>\n\
                 </spine>\n\
               </sequence>\n\
             </project>\n\
           </event>\n\
         </library>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the chapter-marker shape.
fn write_chapter_markers(subtitle: &Subtitle, _title: &str) -> Result<String, FormatError> {
    let mut output = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"no\"?>\n\
         <!DOCTYPE fcpxml>\n\
         \n\
         <fcpxml version=\"1.2\">\n\
           <project name=\"Subtitle Edit subtitle\" uid=\"C1E80D31-57D4-4E6C-84F6-86A75DCB7A54\" eventID=\"B5C98F73-1D7E-4205-AEF3-1485842EB191\" location=\"file://localhost/Volumes/Macintosh%20HD/Final%20Cut%20Projects/Yma%20Sumac/Yma%20LIVE%20in%20Moscow/\">\n\
             <resources>\n\
               <format id=\"r1\" name=\"FFVideoFormatDV720x480i5994\" frameDuration=\"2002/60000s\" fieldOrder=\"lower first\" width=\"720\" height=\"480\" paspH=\"10\" paspV=\"11\"/>\n\
               <effect id=\"r6\" name=\"Custom\" uid=\".../Titles.localized/Build In:Out.localized/Custom.localized/Custom.moti\"/>\n\
             </resources>\n\
             <sequence duration=\"10282752480/2400000s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
               <spine>\n\
                 <clip offset=\"0s\" name=\"Untitled\" duration=\"147005859/24000s\" tcFormat=\"NDF\">\n\
                   <video offset=\"0s\" ref=\"r6\" duration=\"147005859/24000s\">\n\
                     <audio lane=\"-1\" offset=\"0s\" ref=\"r6\" duration=\"147005000/24000s\" role=\"dialog\"/>\n\
                   </video>\n",
    );
    for paragraph in &subtitle.paragraphs {
        let duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        let value = paragraph
            .text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "\u{2028}");
        output.push_str(&format!(
            "                   <chapter-marker duration=\"{}\" start=\"{}\" value=\"{}\" posterOffset=\"11/24s\"/>\n",
            rational_time(duration, DEFAULT_TIME_SCALE)?,
            rational_time(paragraph.start_time.total_milliseconds(), DEFAULT_TIME_SCALE)?,
            escape_xml_attribute(&value),
        ));
    }
    output.push_str(
        "                 </clip>\n\
               </spine>\n\
             </sequence>\n\
           </project>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write the styled title shape shared by FCPXML 1.5 and newer.
fn write_versioned_titles(
    subtitle: &Subtitle,
    version: &str,
    _title: &str,
    frame_rate: f64,
) -> Result<String, FormatError> {
    let duration = sequence_duration(subtitle)?;
    let frame_duration = frame_duration_for(frame_rate);
    let tc_format = ndf_df_for(frame_rate);
    let mut output = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n\
         <fcpxml version=\"{version}\">\n\
           <resources>\n\
             <format height=\"1024\" width=\"1980\" frameDuration=\"{frame_duration}\" id=\"r1\"/>\n\
             <effect id=\"r2\" uid=\".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti\" name=\"Basic Title\"/>\n\
           </resources>\n\
           <library location=\"\">\n\
             <event name=\"Title\">\n\
               <project name=\"SUBTITLES\">\n\
                 <sequence duration=\"{duration}s\" format=\"r1\" tcStart=\"0s\" tcFormat=\"{tc_format}\" audioLayout=\"stereo\" audioRate=\"48k\">\n\
                   <spine>\n"
    );
    for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
        let runs = split_styled_runs(paragraph.text.trim());
        let title = title_identifier(&paragraph.text);
        let cue_duration = cue_duration_ms(paragraph).ok_or_else(|| {
            FormatError::SerializeFailed(
                "a cue duration is outside the supported range".to_string(),
            )
        })?;
        output.push_str(&format!(
            "                     <title name=\"Basic Title: {}\" lane=\"1\" offset=\"{}\" ref=\"r2\" duration=\"{}\" start=\"{}\">\n\
                       <param name=\"Position\" key=\"9999/999166631/999166633/1/100/101\" value=\"-1.67499 -470.934\"/>\n\
                       <text>\n",
            escape_xml_attribute(&title),
            frame_time(paragraph.start_time.total_milliseconds(), frame_rate)?,
            frame_time(cue_duration, frame_rate)?,
            frame_time(paragraph.start_time.total_milliseconds(), frame_rate)?,
        ));
        // The C# appends each run to `<text>` with no whitespace between them, and
        // each definition to `<title>`; a reader that walks the runs as text
        // otherwise carries the layout indentation into the cue text.
        for (run_index, run) in runs.iter().enumerate() {
            let style_id = format!("ts{}-{}", index + 1, run_index + 1);
            let mut style = default_style();
            style.italic = run.italic;
            style.bold = run.bold;
            if let Some(color) = &run.color {
                style.font_color.clone_from(color);
            }
            output.push_str(&format!(
                "<text-style ref=\"{style_id}\">{}</text-style>",
                escape_xml_text(&run.text),
            ));
        }
        output.push_str("</text>\n");
        for (run_index, run) in runs.iter().enumerate() {
            let style_id = format!("ts{}-{}", index + 1, run_index + 1);
            let mut style = default_style();
            style.italic = run.italic;
            style.bold = run.bold;
            if let Some(color) = &run.color {
                style.font_color.clone_from(color);
            }
            output.push_str(&format!(
                "<text-style-def id=\"{style_id}\"><text-style font=\"{}\" fontSize=\"{}\" fontFace=\"{}\" fontColor=\"{}\" baseline=\"{}\" shadowColor=\"0 0 0 1\" shadowOffset=\"5 315\" alignment=\"{}\"{}{}/></text-style-def>",
                escape_xml_attribute(&style.font_name),
                style.font_size,
                escape_xml_attribute(&style.font_face),
                escape_xml_attribute(&style.font_color),
                style.baseline,
                escape_xml_attribute(&style.alignment),
                if style.italic {
                    " italic=\"1\""
                } else {
                    ""
                },
                if style.bold {
                    " bold=\"1\""
                } else {
                    ""
                },
            ));
        }
        output.push_str("                     </title>\n");
    }
    output.push_str(
        "                   </spine>\n\
                 </sequence>\n\
               </project>\n\
             </event>\n\
           </library>\n\
         </fcpxml>",
    );
    Ok(output)
}

/// Write one variant's document.
fn write_document(
    subtitle: &Subtitle,
    title: &str,
    spec: Spec,
    frame_rate: f64,
) -> Result<String, FormatError> {
    match spec.writer {
        WriterKind::ClipParameter => write_clip_parameter(subtitle, title),
        WriterKind::ClipVideo => write_clip_video(subtitle, title),
        WriterKind::TitleText => write_title_text(subtitle, title, frame_rate),
        WriterKind::ClipTitle => write_clip_title(subtitle, title),
        WriterKind::TitleName => write_title_name(subtitle, title, frame_rate),
        WriterKind::Gap => write_gap(subtitle, title),
        WriterKind::Captions => write_captions(subtitle, title, frame_rate),
        WriterKind::ChapterMarker => write_chapter_markers(subtitle, title),
        WriterKind::VersionedTitle => {
            write_versioned_titles(subtitle, spec.version.unwrap_or("1.5"), title, frame_rate)
        }
    }
}

impl SubtitleFormat for FcpXml {
    fn extension(&self) -> &str {
        "fcpxml"
    }

    fn name(&self) -> &str {
        Spec::for_variant(self.variant).name
    }

    fn is_mine(&self, lines: &[String], _file_name: &str) -> bool {
        let spec = Spec::for_variant(self.variant);
        let all = lines.join("\n");
        let document = Document::parse(&all);
        if document.root_name() != Some("fcpxml") || !spec.accepts_version(document.root_version())
        {
            return false;
        }
        if !has_reader_shape(&document, spec) {
            return false;
        }
        // The C# base `SubtitleFormat.IsMine` loads the document and answers
        // with whether any paragraph came out, so a document whose cue times
        // cannot be read is not claimed even when its shape matches.
        let mut subtitle = Subtitle::empty();
        self.load_subtitle(&mut subtitle, lines, _file_name).is_ok()
            && !subtitle.paragraphs.is_empty()
    }

    fn load_subtitle(
        &self,
        subtitle: &mut Subtitle,
        lines: &[String],
        _file_name: &str,
    ) -> Result<(), FormatError> {
        let spec = Spec::for_variant(self.variant);
        let all = lines.join("\n");
        let document = Document::parse(&all);
        if document.root_name() != Some("fcpxml") {
            return Err(FormatError::LoadFailed(
                "the document is not an FCPXML document".to_string(),
            ));
        }
        if !spec.accepts_version(document.root_version()) {
            return Err(FormatError::LoadFailed(format!(
                "the FCPXML version does not match {}",
                spec.name
            )));
        }
        subtitle.paragraphs.clear();
        subtitle.header.clear();
        subtitle.footer.clear();
        load_document(subtitle, &document, spec)?;
        Ok(())
    }

    fn to_text(&self, subtitle: &Subtitle, title: String) -> Result<String, FormatError> {
        let spec = Spec::for_variant(self.variant);
        write_document(subtitle, &title, spec, self.frame_rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        crate::text::split_lines(text)
    }

    fn load(format: &FcpXml, text: &str) -> Result<Subtitle, FormatError> {
        let mut subtitle = Subtitle::empty();
        format.load_subtitle(&mut subtitle, &lines(text), "clip.fcpxml")?;
        Ok(subtitle)
    }

    fn sample_subtitle() -> Subtitle {
        Subtitle::new(vec![
            Paragraph::new(
                1,
                "Très bien\n第二行",
                TimeCode::new(1_000.0),
                TimeCode::new(3_000.0),
            ),
            Paragraph::new(
                2,
                "مرحبا & goodbye",
                TimeCode::new(4_000.0),
                TimeCode::new(6_500.0),
            ),
        ])
    }

    const CLIP_PARAMETER_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.3">
  <project><sequence><spine><clip>
    <video offset="1000/1000s" duration="2000/1000s">
      <param name="Text" value="Hello & goodbye"/>
    </video>
  </clip></spine></sequence></project>
</fcpxml>"#;

    const CLIP_TITLE_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.1">
  <project><sequence><spine><clip>
    <title role="Subtitles" offset="1000/1000s" duration="2000/1000s"><text>Hello</text></title>
  </clip></spine></sequence></project>
</fcpxml>"#;

    const TITLE_NAME_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.8">
  <library><event><project><sequence><spine><gap>
    <title name="Chapter one" offset="1000/1000s" duration="2000/1000s"/>
  </gap></spine></sequence></project></event></library>
</fcpxml>"#;

    const GAP_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.2">
  <project><sequence><spine><gap>
    <title offset="1000/1000s" duration="2000/1000s"><text>Hello</text></title>
  </gap></spine></sequence></project>
</fcpxml>"#;

    const CAPTION_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.13">
  <library><event><project><sequence tcStart="3600s"><spine>
    <asset-clip offset="3600s" start="7200s" duration="150000/2500s">
      <caption lane="1" offset="7201s" duration="2s" role="iTT?captionFormat=ITT.en">
        <text placement="top"><text-style ref="ts1">Line one
line two</text-style></text>
        <text-style-def id="ts1"><text-style font=".AppleSystemUIFont" fontSize="13" fontColor="1 1 1 1" italic="1"/></text-style-def>
      </caption>
    </asset-clip>
  </spine></sequence></project></event></library>
</fcpxml>"#;

    const CHAPTER_FIXTURE: &str = r#"<?xml version="1.0"?>
<fcpxml version="1.2">
  <project><sequence><spine><clip>
    <chapter-marker start="1000/1000s" duration="2000/1000s" value="Chapter&#8232;Two"/>
  </clip></spine></sequence></project>
</fcpxml>"#;

    fn versioned_fixture(version: &str) -> String {
        format!(
            r##"<?xml version="1.0"?>
<fcpxml version="{version}">
  <project><sequence><spine>
    <title offset="1000/1000s" duration="2000/1000s">
      <text><text-style ref="ts1">Hello</text-style></text>
      <text-style-def id="ts1"><text-style font="Lucida Sans" fontSize="36" fontColor="#f5f5f5"/></text-style-def>
    </title>
  </spine></sequence></project>
</fcpxml>"##
        )
    }

    fn assert_common_negative_behavior(format: &FcpXml, fixture: &str) {
        assert!(!format.is_mine(&lines("<not-fcpxml/>"), "clip.fcpxml"));
        assert!(!format.is_mine(&lines("garbage"), "clip.fcpxml"));

        let malformed = "<fcpxml><project><sequence><spine>";
        assert!(!format.is_mine(&lines(malformed), "clip.fcpxml"));
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(malformed), "clip.fcpxml")
                .is_err()
        );

        let hostile = fixture
            .replace("1000/1000s", "NaNs")
            .replace("7201s", "NaNs");
        assert!(!format.is_mine(&lines(&hostile), "clip.fcpxml"));
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(&hostile), "clip.fcpxml")
                .is_err()
        );

        let missing = "<fcpxml><project><sequence><spine/></sequence></project></fcpxml>";
        let mut subtitle = Subtitle::empty();
        assert!(
            format
                .load_subtitle(&mut subtitle, &lines(missing), "clip.fcpxml")
                .is_err()
        );

        let invalid = Subtitle::new(vec![Paragraph::new(
            1,
            "x",
            TimeCode::new(f64::NAN),
            TimeCode::new(1_000.0),
        )]);
        assert!(format.to_text(&invalid, "title".to_string()).is_err());
    }

    macro_rules! format_test_suite {
        ($module:ident, $variant:ident, $fixture:expr, $expected:expr) => {
            mod $module {
                use super::*;

                #[test]
                fn detection_accepts_the_c_sharp_shape() {
                    let format = FcpXml::new(FcpXmlVariant::$variant);
                    let fixture = $fixture;
                    assert!(format.is_mine(&lines(fixture.as_ref()), "clip.fcpxml"));
                }

                #[test]
                fn parser_reads_text_and_media_time() {
                    let format = FcpXml::new(FcpXmlVariant::$variant);
                    let fixture = $fixture;
                    let subtitle = load(&format, fixture.as_ref()).expect("the fixture loads");
                    assert_eq!(subtitle.paragraphs.len(), 1);
                    assert_eq!(subtitle.paragraphs[0].text, $expected);
                    assert_eq!(
                        subtitle.paragraphs[0].start_time.total_milliseconds(),
                        1_000.0
                    );
                    assert_eq!(
                        subtitle.paragraphs[0].end_time.total_milliseconds(),
                        3_000.0
                    );
                }

                #[test]
                fn writer_round_trips_unicode_and_timing() {
                    let format = FcpXml::new(FcpXmlVariant::$variant);
                    let original = sample_subtitle();
                    let written = format
                        .to_text(&original, "project".to_string())
                        .expect("the writer emits a document");
                    assert!(written.contains("fcpxml version="), "{written}");
                    let reloaded = load(&format, &written).expect("the writer's output loads");
                    assert_eq!(reloaded.paragraphs.len(), 2, "{written}");
                    assert_eq!(reloaded.paragraphs[0].text, "Très bien\n第二行");
                    assert_eq!(reloaded.paragraphs[1].text, "مرحبا & goodbye");
                    assert!(
                        (reloaded.paragraphs[0].start_time.total_milliseconds() - 1_000.0).abs()
                            < 2.0
                    );
                }

                #[test]
                fn malformed_hostile_missing_and_nan_input_never_panics() {
                    let format = FcpXml::new(FcpXmlVariant::$variant);
                    let fixture = $fixture;
                    assert_common_negative_behavior(&format, fixture.as_ref());
                }
            }
        };
    }

    format_test_suite!(xml13, Xml13, CLIP_PARAMETER_FIXTURE, "Hello & goodbye");
    format_test_suite!(
        xml14,
        Xml14,
        CLIP_PARAMETER_FIXTURE.replace("1.3", "1.4"),
        "Hello & goodbye"
    );
    format_test_suite!(xml14_text, Xml14Text, versioned_fixture("1.4"), "Hello");
    format_test_suite!(xml_x, XmlXXml, CLIP_TITLE_FIXTURE, "Hello");
    format_test_suite!(xml_name, XmlName, TITLE_NAME_FIXTURE, "Chapter one");
    format_test_suite!(xml_gap, XmlGap, GAP_FIXTURE, "Hello");
    format_test_suite!(
        xml_captions,
        XmlCaptions,
        CAPTION_FIXTURE,
        "{\\an8}<i>Line one\nline two</i>"
    );
    format_test_suite!(
        chapter_marker,
        ChapterMarker,
        CHAPTER_FIXTURE,
        "Chapter\nTwo"
    );
    format_test_suite!(xml15, Xml15, versioned_fixture("1.5"), "Hello");
    format_test_suite!(xml16, Xml16, versioned_fixture("1.6"), "Hello");
    format_test_suite!(xml17, Xml17, versioned_fixture("1.7"), "Hello");
    format_test_suite!(xml18, Xml18, versioned_fixture("1.8"), "Hello");
    format_test_suite!(xml19, Xml19, versioned_fixture("1.9"), "Hello");
    format_test_suite!(xml110, Xml110, versioned_fixture("1.10"), "Hello");
    format_test_suite!(xml111, Xml111, versioned_fixture("1.11"), "Hello");
    format_test_suite!(xml112, Xml112, versioned_fixture("1.12"), "Hello");
    format_test_suite!(xml113, Xml113, versioned_fixture("1.13"), "Hello");
    format_test_suite!(xml114, Xml114, versioned_fixture("1.14"), "Hello");

    #[test]
    fn the_1_14_variant_accepts_future_fcpxml_versions() {
        let format = FcpXml::new(FcpXmlVariant::Xml114);
        let future = versioned_fixture("1.15");
        assert!(format.is_mine(&lines(&future), "clip.fcpxml"));
        let subtitle = load(&format, &future).expect("the future document loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert!(!FcpXml::new(FcpXmlVariant::Xml113).is_mine(&lines(&future), "clip.fcpxml"));
    }

    #[test]
    fn rational_and_millisecond_times_reject_hostile_values() {
        assert_eq!(decode_time("24024/24000s"), Some(1_001.0));
        assert_eq!(decode_time("250ms"), Some(250.0));
        assert_eq!(decode_time("1/0s"), None);
        assert_eq!(decode_time("NaNs"), None);
        assert_eq!(decode_time("inf"), None);
        assert_eq!(decode_time("-1s"), None);
        assert_eq!(decode_time("999999999999999999999s"), None);
    }

    #[test]
    fn styled_title_runs_keep_partial_italic_and_bold() {
        let format = FcpXml::new(FcpXmlVariant::Xml19);
        let original = Subtitle::new(vec![Paragraph::new(
            1,
            "<i>Italic</i> and <b>bold</b> text.",
            TimeCode::new(1_000.0),
            TimeCode::new(3_000.0),
        )]);
        let written = format
            .to_text(&original, "title".to_string())
            .expect("the title writes");
        let reloaded = load(&format, &written).expect("the title reloads");
        assert_eq!(
            reloaded.paragraphs[0].text,
            "<i>Italic</i> and <b>bold</b> text."
        );
    }

    #[test]
    fn hexadecimal_font_colours_are_written_directly() {
        let format = FcpXml::new(FcpXmlVariant::Xml15);
        let original = Subtitle::new(vec![Paragraph::new(
            1,
            "<font color=\"#ff0000\">red</font>",
            TimeCode::new(1_000.0),
            TimeCode::new(2_000.0),
        )]);
        let written = format
            .to_text(&original, "title".to_string())
            .expect("the title writes");
        assert!(written.contains("fontColor=\"#ff0000\""), "{written}");
    }

    #[test]
    fn a_caption_parent_offset_and_sequence_timecode_start_are_honoured() {
        let format = FcpXml::new(FcpXmlVariant::XmlCaptions);
        let subtitle = load(&format, CAPTION_FIXTURE).expect("the caption loads");
        assert_eq!(subtitle.paragraphs.len(), 1);
        assert_eq!(
            subtitle.paragraphs[0].start_time.total_milliseconds(),
            1_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].end_time.total_milliseconds(),
            3_000.0
        );
        assert_eq!(
            subtitle.paragraphs[0].text,
            "{\\an8}<i>Line one\nline two</i>"
        );
    }

    #[test]
    fn the_chapter_marker_walk_keeps_the_line_separator() {
        let format = FcpXml::new(FcpXmlVariant::ChapterMarker);
        let subtitle = load(&format, CHAPTER_FIXTURE).expect("the marker loads");
        assert_eq!(subtitle.paragraphs[0].text, "Chapter\nTwo");
    }

    #[test]
    fn a_deep_or_long_document_is_bounded_without_a_panic() {
        let mut document = String::from("<fcpxml version=\"1.5\"><project>");
        for _ in 0..1_000 {
            document.push_str("<sequence>");
        }
        document.push_str("</project></fcpxml>");
        let format = FcpXml::new(FcpXmlVariant::Xml15);
        let mut subtitle = Subtitle::empty();
        let _ = format.load_subtitle(&mut subtitle, &lines(&document), "clip.fcpxml");
    }

    #[test]
    fn writer_frame_rate_drives_frame_duration_time_scale_and_ndf_df() {
        let subtitle = sample_subtitle();
        let at_25 = FcpXml::new_with_frame_rate(FcpXmlVariant::Xml15, 25.0);
        let text = at_25
            .to_text(&subtitle, "clip".to_string())
            .expect("25 fps writes");
        assert!(text.contains("frameDuration=\"1/25s\""), "{text}");
        assert!(text.contains("tcFormat=\"NDF\""), "{text}");
        assert!(text.contains("offset=\"2500000/2500000s\""), "{text}");
        assert!(text.contains("duration=\"5000000/2500000s\""), "{text}");
        let at_2997 = FcpXml::new_with_frame_rate(FcpXmlVariant::Xml15, 29.97);
        let text = at_2997
            .to_text(&subtitle, "clip".to_string())
            .expect("29.97 fps writes");
        assert!(text.contains("frameDuration=\"1001/30000s\""), "{text}");
        assert!(text.contains("tcFormat=\"DF\""), "{text}");
        assert!(text.contains("offset=\"3000000/3000000s\""), "{text}");
        assert!(text.contains("duration=\"6000000/3000000s\""), "{text}");
    }

    #[test]
    fn default_and_builder_frame_rates_match_the_csharp_mapping() {
        assert_eq!(FcpXml::new(FcpXmlVariant::Xml15).frame_rate(), 23.976);
        assert_eq!(
            FcpXml::new(FcpXmlVariant::Xml15)
                .with_frame_rate(30.0)
                .frame_rate(),
            30.0
        );
        assert_eq!(
            FcpXml::new_with_frame_rate(FcpXmlVariant::Xml15, 0.0).frame_rate(),
            23.976
        );
        assert_eq!(
            FcpXml::new_with_frame_rate(FcpXmlVariant::Xml15, f64::NAN).frame_rate(),
            23.976
        );
        assert_eq!(frame_duration_for(24.0), "1/24s");
        assert_eq!(frame_duration_for(50.0), "1/50s");
        assert_eq!(frame_duration_for(59.94), "1001/60000s");
        assert_eq!(frame_duration_for(60.0), "1/60s");
        assert_eq!(frame_duration_for(12.0), "1/25s");
        assert_eq!(ndf_df_for(24.0), "NDF");
        assert_eq!(ndf_df_for(29.97), "DF");
        assert_eq!(fcp_format_name(25.0), Some("FFVideoFormat1080p25"));
        assert_eq!(fcp_format_name(12.0), None);
    }

    #[test]
    fn title_text_writer_follows_the_selected_frame_rate() {
        let subtitle = Subtitle::new(vec![Paragraph::new(
            1,
            "Hello",
            TimeCode::new(1_234.0),
            TimeCode::new(2_734.0),
        )]);
        let at_25 = FcpXml::new_with_frame_rate(FcpXmlVariant::Xml14Text, 25.0);
        let text = at_25
            .to_text(&subtitle, "clip".to_string())
            .expect("25 fps title text writes");
        assert!(text.contains("frameDuration=\"1/25s\""), "{text}");
        assert!(text.contains("tcFormat=\"NDF\""), "{text}");
        assert!(text.contains("offset=\"3085000/2500000s\""), "{text}");
        assert!(text.contains("duration=\"3750000/2500000s\""), "{text}");
        let whole = FcpXml::new_with_frame_rate(FcpXmlVariant::Xml14Text, 25.0)
            .to_text(&sample_subtitle(), "clip".to_string())
            .expect("whole-second title text writes");
        assert!(whole.contains("offset=\"1s\""), "{whole}");
        assert!(whole.contains("duration=\"2s\""), "{whole}");
    }

    #[test]
    fn caption_writer_follows_the_selected_frame_rate() {
        let subtitle = sample_subtitle();
        let at_25 = FcpXml::new_with_frame_rate(FcpXmlVariant::XmlCaptions, 25.0);
        let text = at_25
            .to_text(&subtitle, "clip".to_string())
            .expect("25 fps captions write");
        assert!(text.contains("frameDuration=\"1/25s\""), "{text}");
        assert!(text.contains("name=\"FFVideoFormat1080p25\""), "{text}");
        assert!(text.contains("offset=\"25/25s\""), "{text}");
        let at_2997 = FcpXml::new_with_frame_rate(FcpXmlVariant::XmlCaptions, 29.97);
        let text = at_2997
            .to_text(&subtitle, "clip".to_string())
            .expect("29.97 fps captions write");
        assert!(text.contains("frameDuration=\"1001/30000s\""), "{text}");
        assert!(text.contains("name=\"FFVideoFormat1080p2997\""), "{text}");
        assert!(text.contains("offset=\"30030/30000s\""), "{text}");
    }
}
