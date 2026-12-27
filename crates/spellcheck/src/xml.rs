//! A small XML reader/writer for the word-list and name-list files.
//!
//! The upstream lists are tiny, hand-edited XML documents (`<words>`,
//! `<names>`, `<Abbreviations>`). This module parses the subset they use —
//! elements, attributes, comments, CDATA and text with entities — and keeps
//! unknown nodes so rewriting a file does not drop data it does not own.

use subtitle_formats::text::decode_html_entities;
use thiserror::Error;

/// A parse or serialization failure.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// The document ended before an open element was closed.
    #[error("unexpected end of XML input")]
    UnexpectedEnd,
    /// A closing tag did not match the open element.
    #[error("mismatched closing tag: expected </{expected}>, found </{found}>")]
    MismatchedTag {
        /// The open element's name.
        expected: String,
        /// The closing tag that was found.
        found: String,
    },
    /// The input contained no root element.
    #[error("XML document has no root element")]
    NoRoot,
    /// Text appeared outside the root element.
    #[error("text outside the root element")]
    TrailingText,
    /// A tag was malformed.
    #[error("malformed XML tag: {0}")]
    Malformed(String),
    /// Elements were nested deeper than the parser accepts.
    #[error("XML nesting deeper than {depth} elements")]
    TooDeep {
        /// The deepest nesting the parser accepts.
        depth: usize,
    },
}

/// The deepest element nesting accepted, bounding recursion on the tree.
const MAX_DEPTH: usize = 64;

/// One node in an XML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// An element with its attributes and children.
    Element(Element),
    /// A comment, stored without the `<!--` and `-->` delimiters.
    Comment(String),
    /// Character data, entity-decoded.
    Text(String),
}

/// An XML element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// The element name, case-sensitive.
    pub name: String,
    /// Attributes in document order.
    pub attributes: Vec<(String, String)>,
    /// Children in document order.
    pub children: Vec<Node>,
}

impl Element {
    /// A new element with no attributes or children.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attributes: Vec::new(),
            children: Vec::new(),
        }
    }

    /// The concatenated text of every descendant text node, like `XmlNode.InnerText`.
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        collect_text(self, &mut out);
        out
    }

    /// Direct child elements with the given name.
    pub fn children_named(&self, name: &str) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(move |node| match node {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    /// Direct child elements with the given name, mutably.
    pub fn children_named_mut(&mut self, name: &str) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(move |node| match node {
            Node::Element(element) if element.name == name => Some(element),
            _ => None,
        })
    }

    /// The first direct child element with the given name.
    pub fn first_child_named(&self, name: &str) -> Option<&Element> {
        self.children_named(name).next()
    }

    /// The index of the first direct child element with the given name.
    pub fn child_index(&self, name: &str) -> Option<usize> {
        self.children
            .iter()
            .position(|node| matches!(node, Node::Element(element) if element.name == name))
    }

    /// Append a text-valued child element.
    pub fn push_text_child(&mut self, name: &str, text: &str) {
        let mut child = Element::new(name);
        child.children.push(Node::Text(text.to_string()));
        self.children.push(Node::Element(child));
    }
}

fn collect_text(element: &Element, out: &mut String) {
    for child in &element.children {
        match child {
            Node::Text(text) => out.push_str(text),
            Node::Element(inner) => collect_text(inner, out),
            Node::Comment(_) => {}
        }
    }
}

/// A parsed XML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// The document's root element.
    pub root: Element,
}

/// Parse an XML document from text. A leading byte-order mark is ignored.
pub fn parse(input: &str) -> Result<Document, XmlError> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut pos = 0;
    while pos < text.len() {
        let next_tag = text[pos..].find('<').map(|relative| pos + relative);
        let Some(tag_start) = next_tag else {
            let tail = &text[pos..];
            if let Some(parent) = stack.last_mut() {
                parent.children.push(Node::Text(decode_html_entities(tail)));
            } else if !tail.trim().is_empty() {
                return Err(XmlError::TrailingText);
            }
            break;
        };
        if tag_start > pos {
            let chunk = &text[pos..tag_start];
            if let Some(parent) = stack.last_mut() {
                parent
                    .children
                    .push(Node::Text(decode_html_entities(chunk)));
            } else if !chunk.trim().is_empty() {
                return Err(XmlError::TrailingText);
            }
        }
        let rest = &text[tag_start..];
        if rest.starts_with("<!--") {
            let Some(close) = rest.find("-->") else {
                return Err(XmlError::UnexpectedEnd);
            };
            if let Some(parent) = stack.last_mut() {
                parent
                    .children
                    .push(Node::Comment(rest[4..close].to_string()));
            }
            pos = tag_start + close + 3;
        } else if rest.starts_with("<?") {
            let Some(close) = rest.find("?>") else {
                return Err(XmlError::UnexpectedEnd);
            };
            pos = tag_start + close + 2;
        } else if rest.starts_with("<![CDATA[") {
            let Some(close) = rest.find("]]>") else {
                return Err(XmlError::UnexpectedEnd);
            };
            if let Some(parent) = stack.last_mut() {
                parent.children.push(Node::Text(rest[9..close].to_string()));
            }
            pos = tag_start + close + 3;
        } else if rest.starts_with("<!") {
            let Some(close) = rest.find('>') else {
                return Err(XmlError::UnexpectedEnd);
            };
            pos = tag_start + close + 1;
        } else if rest.starts_with("</") {
            let Some(close) = rest.find('>') else {
                return Err(XmlError::UnexpectedEnd);
            };
            let name = rest[2..close].trim();
            let Some(element) = stack.pop() else {
                return Err(XmlError::Malformed(format!(
                    "closing </{name}> without open"
                )));
            };
            if element.name != name {
                return Err(XmlError::MismatchedTag {
                    expected: element.name,
                    found: name.to_string(),
                });
            }
            attach_element(element, &mut stack, &mut root)?;
            pos = tag_start + close + 1;
        } else {
            let close = find_tag_end(rest)?;
            let inner = rest[1..close].trim();
            let self_closing = inner.ends_with('/');
            let body = if self_closing {
                inner[..inner.len() - 1].trim_end()
            } else {
                inner
            };
            let (name, attributes) = parse_open_tag(body)?;
            let element = Element {
                name,
                attributes,
                children: Vec::new(),
            };
            if self_closing {
                attach_element(element, &mut stack, &mut root)?;
            } else {
                if stack.len() >= MAX_DEPTH {
                    return Err(XmlError::TooDeep { depth: MAX_DEPTH });
                }
                stack.push(element);
            }
            pos = tag_start + close + 1;
        }
    }
    if !stack.is_empty() {
        return Err(XmlError::UnexpectedEnd);
    }
    root.map(|root| Document { root }).ok_or(XmlError::NoRoot)
}

fn attach_element(
    element: Element,
    stack: &mut [Element],
    root: &mut Option<Element>,
) -> Result<(), XmlError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Node::Element(element));
    } else if root.is_none() {
        *root = Some(element);
    } else {
        return Err(XmlError::Malformed(format!(
            "second root element <{}>",
            element.name
        )));
    }
    Ok(())
}

fn find_tag_end(rest: &str) -> Result<usize, XmlError> {
    let bytes = rest.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    return Ok(i);
                }
            }
        }
        i += 1;
    }
    Err(XmlError::UnexpectedEnd)
}

fn parse_open_tag(body: &str) -> Result<(String, Vec<(String, String)>), XmlError> {
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i == 0 {
        return Err(XmlError::Malformed("empty tag".to_string()));
    }
    let name = body[..i].to_string();
    let mut attributes = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = body[key_start..i].to_string();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            return Err(XmlError::Malformed(format!("attribute {key} has no value")));
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return Err(XmlError::Malformed(format!("attribute {key} is truncated")));
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            return Err(XmlError::Malformed(format!(
                "attribute {key} is not quoted"
            )));
        }
        i += 1;
        let value_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        if i >= bytes.len() {
            return Err(XmlError::Malformed(format!(
                "attribute {key} is unterminated"
            )));
        }
        let value = decode_html_entities(&body[value_start..i]);
        attributes.push((key, value));
        i += 1;
    }
    Ok((name, attributes))
}

/// Render a document with an XML declaration.
pub fn render(document: &Document) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    render_element(&document.root, &mut out);
    out.push('\n');
    out
}

fn render_element(element: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&element.name);
    for (key, value) in &element.attributes {
        out.push(' ');
        out.push_str(key);
        out.push_str("=\"");
        escape_attribute(value, out);
        out.push('"');
    }
    if element.children.is_empty() {
        out.push_str(" />");
        return;
    }
    out.push('>');
    for child in &element.children {
        match child {
            Node::Text(text) => escape_text(text, out),
            Node::Comment(comment) => {
                out.push_str("<!--");
                out.push_str(comment);
                out.push_str("-->");
            }
            Node::Element(inner) => render_element(inner, out),
        }
    }
    out.push_str("</");
    out.push_str(&element.name);
    out.push('>');
}

fn escape_text(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn escape_attribute(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_self_closing_and_text_children() {
        let doc = parse("<words>\n  <word>Hello</word>\n  <!-- c -->\n  <removed />\n</words>")
            .expect("parses");
        assert_eq!(doc.root.name, "words");
        assert_eq!(doc.root.children_named("word").count(), 1);
        assert!(doc.root.first_child_named("removed").is_some());
        assert_eq!(
            doc.root
                .first_child_named("word")
                .expect("word")
                .text_content(),
            "Hello"
        );
        assert!(doc.root.text_content().contains("Hello"));
    }

    #[test]
    fn decodes_entities_in_text_and_attributes() {
        let doc = parse("<words a=\"x &amp; y\"><word>a &lt;b&gt;</word></words>").expect("parses");
        assert_eq!(doc.root.attributes[0].1, "x & y");
        assert_eq!(doc.root.text_content(), "a <b>");
    }

    #[test]
    fn render_round_trips_through_parse() {
        let doc = parse("<words><word>x &amp; y</word><removed><word>z</word></removed></words>")
            .expect("parses");
        let text = render(&doc);
        let again = parse(&text).expect("parses rendered");
        assert_eq!(doc, again);
    }

    #[test]
    fn rejects_unclosed_documents() {
        assert_eq!(parse("<words><word>x"), Err(XmlError::UnexpectedEnd));
    }

    #[test]
    fn refuses_documents_nested_deeper_than_the_limit() {
        let deepest_ok = format!("{}{}", "<a>".repeat(MAX_DEPTH), "</a>".repeat(MAX_DEPTH));
        assert!(parse(&deepest_ok).is_ok());
        let too_deep = format!(
            "{}{}",
            "<a>".repeat(MAX_DEPTH + 1),
            "</a>".repeat(MAX_DEPTH + 1)
        );
        assert_eq!(
            parse(&too_deep),
            Err(XmlError::TooDeep { depth: MAX_DEPTH })
        );
    }
}
