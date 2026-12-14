//! Small, allocation-free helpers for the XML- and HTML-like formats.
//!
//! The crate deliberately does not depend on an XML parser. The formats built on
//! this module read a bounded, already-decoded `String` and only need three
//! things from the markup: where a tag ends, what an attribute holds, and where
//! a case-insensitive tag name starts. None of them resolves entities, expands
//! DTDs or touches the filesystem, so the XML external-entity class of attacks
//! has no surface here.

/// Find the `>` that closes the tag starting at `start`.
///
/// A `>` inside a quoted attribute value does not close the tag. An unterminated
/// tag returns `None`; callers treat the rest of the input as text.
pub(crate) fn find_tag_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'<') {
        return None;
    }
    let mut quote = None;
    for (index, byte) in bytes.iter().enumerate().skip(start + 1) {
        match byte {
            b'"' | b'\'' if quote.is_none() => quote = Some(*byte),
            b'"' | b'\'' if quote == Some(*byte) => quote = None,
            b'>' if quote.is_none() => return Some(index),
            _ => {}
        }
    }
    None
}

/// Read one attribute value from a complete tag slice (`<...>`).
///
/// Attribute names are matched ASCII case-insensitively; values may be double
/// quoted, single quoted or unquoted. Boolean attributes and a self-closing
/// slash are skipped. The returned slice borrows from `tag`.
pub(crate) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut index = skip_element_name(bytes, 1);
    while index < bytes.len() {
        index = skip_whitespace(bytes, index);
        if index >= bytes.len() || bytes[index] == b'>' || bytes[index] == b'/' {
            return None;
        }
        let name_start = index;
        index = skip_attribute_name(bytes, index);
        let attribute_name = &tag[name_start..index];
        index = skip_whitespace(bytes, index);
        if index >= bytes.len() || bytes[index] != b'=' {
            if attribute_name.is_empty() {
                index += 1;
            }
            continue;
        }
        index = skip_whitespace(bytes, index + 1);
        let (value, next) = parse_attribute_value(tag, bytes, index)?;
        index = next;
        if attribute_name.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
    None
}

/// Skip the element name at the start of a tag.
fn skip_element_name(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'>'
        && bytes[index] != b'/'
    {
        index += 1;
    }
    index
}

/// Skip ASCII whitespace between tag fields.
fn skip_whitespace(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// Skip one attribute name.
fn skip_attribute_name(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'='
        && bytes[index] != b'>'
    {
        index += 1;
    }
    index
}

/// Parse an attribute value and return the index after it.
fn parse_attribute_value<'a>(tag: &'a str, bytes: &[u8], index: usize) -> Option<(&'a str, usize)> {
    match bytes.get(index) {
        Some(b'"') | Some(b'\'') => Some(parse_quoted_value(tag, bytes, index)),
        Some(_) => Some(parse_unquoted_value(tag, bytes, index)),
        None => None,
    }
}

/// Parse a quoted attribute value and return the index after it.
fn parse_quoted_value<'a>(tag: &'a str, bytes: &[u8], mut index: usize) -> (&'a str, usize) {
    let quote = bytes[index];
    index += 1;
    let value_start = index;
    while index < bytes.len() && bytes[index] != quote {
        index += 1;
    }
    let value = &tag[value_start..index];
    index += usize::from(index < bytes.len());
    (value, index)
}

/// Parse an unquoted attribute value and return the index after it.
fn parse_unquoted_value<'a>(tag: &'a str, bytes: &[u8], mut index: usize) -> (&'a str, usize) {
    let value_start = index;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
        index += 1;
    }
    (&tag[value_start..index], index)
}

/// Find `needle` in `haystack` from `from`, ignoring ASCII case.
///
/// `lowercased` must be `haystack` passed through `to_ascii_lowercase`, which
/// keeps byte offsets identical; callers use the offset in both strings.
pub(crate) fn find_ascii_case_insensitive(
    haystack_lowercased: &str,
    needle_lowercased: &str,
    from: usize,
) -> Option<usize> {
    haystack_lowercased
        .get(from..)?
        .find(needle_lowercased)
        .map(|offset| from + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_greater_than_does_not_close_the_tag() {
        let tag = r#"<p begin="1 > 0" end="2">"#;
        let end = find_tag_end(tag, 0).unwrap();
        assert_eq!(&tag[..=end], tag);
        assert_eq!(attribute(&tag[..=end], "begin"), Some("1 > 0"));
        assert_eq!(attribute(&tag[..=end], "end"), Some("2"));
    }

    #[test]
    fn attributes_accept_all_three_quote_styles_and_ignore_case() {
        let tag = "<SYNC Start='1500' Class=ENCC encrypted = \"true\">";
        assert_eq!(attribute(tag, "start"), Some("1500"));
        assert_eq!(attribute(tag, "CLASS"), Some("ENCC"));
        assert_eq!(attribute(tag, "encrypted"), Some("true"));
        assert_eq!(attribute(tag, "missing"), None);
    }

    #[test]
    fn an_unterminated_tag_returns_none_and_a_slash_stops_the_scan() {
        assert_eq!(find_tag_end("<p begin=\"1", 0), None);
        let tag = "<br/>";
        assert_eq!(find_tag_end(tag, 0), Some(4));
        assert_eq!(attribute(tag, "x"), None);
    }

    #[test]
    fn ascii_case_insensitive_search_keeps_byte_offsets() {
        let text = "Hello <SYNC Start=1> world";
        let lower = text.to_ascii_lowercase();
        let position = find_ascii_case_insensitive(&lower, "<sync", 0).unwrap();
        assert_eq!(&text[position..position + 5], "<SYNC");
        assert_eq!(
            find_ascii_case_insensitive(&lower, "<sync", position + 5),
            None
        );
    }
}
