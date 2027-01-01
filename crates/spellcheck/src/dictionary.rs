//! Word lists, names, abbreviations and user-dictionary files.
//!
//! Ports the data side of the upstream spell checker: `<lang>_user.xml` and
//! `<lang>_se.xml` word files (`<word>` and `<removed><word>`), the name lists
//! (`<names><name>` plus `<blacklist><name>`), and the abbreviation list.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

use crate::SpellCheckError;
use crate::xml::{Document, Element, Node, parse, render};

/// Largest list file read, in bytes. A hand-edited word list is kilobytes; anything
/// larger is not a list this reader accepts.
pub const MAX_LIST_BYTES: u64 = 8 * 1024 * 1024;

/// The upstream `removed` element name.
pub const REMOVED_ELEMENT_NAME: &str = "removed";

/// Split characters from `SpellCheckWordLists.SplitChars`.
pub const SPLIT_CHARS: &[char] = &[
    ' ', '-', '.', ',', '?', '!', ':', ';', '\\', '"', '“', '”', '(', ')', '[', ']', '{', '}', '|',
    '<', '>', '/', '+', '\r', '\n', '¿', '¡', '…', '—', '–', '♪', '♫', '„', '«', '»', '‹', '›',
    '؛', '،', '؟', '\u{00A0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}',
    '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200A}', '\u{200B}',
    '\u{200E}', '\u{200F}', '\u{2028}', '\u{2029}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}',
    '\u{202E}', '\u{202F}', '\u{3000}', '\u{FEFF}',
];

/// One word token and its position, counted in characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellCheckWord {
    /// The token text.
    pub text: String,
    /// Character index of the token's first character in the source text.
    pub index: usize,
    /// Token length in characters.
    pub length: usize,
}

impl SpellCheckWord {
    /// A token at `index` with its length measured in characters.
    pub fn new(text: impl Into<String>, index: usize) -> Self {
        let text = text.into();
        let length = text.chars().count();
        Self {
            text,
            index,
            length,
        }
    }
}

/// True when the character is a word separator for spell checking.
pub fn is_split_char(c: char) -> bool {
    c.is_control() || SPLIT_CHARS.contains(&c)
}

/// Split text into spell-checkable words, skipping apostrophe-only tokens.
pub fn split_words(text: &str) -> Vec<SpellCheckWord> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut pos = 0;
    while pos < chars.len() {
        let end = chars[pos..]
            .iter()
            .position(|c| is_split_char(*c))
            .map(|relative| pos + relative)
            .unwrap_or(chars.len());
        if end > pos {
            let token: String = chars[pos..end].iter().collect();
            if !token.chars().all(|c| matches!(c, '\'' | '‘' | '’')) {
                words.push(SpellCheckWord {
                    length: end - pos,
                    text: token,
                    index: pos,
                });
            }
        }
        pos = end + 1;
    }
    words
}

/// Trim leading/trailing whitespace, control and format characters.
fn is_trimmed_user_dictionary_char(c: char) -> bool {
    c.is_whitespace() || c.is_control() || is_format_char(c)
}

fn is_format_char(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// `Utilities.NormalizeUserDictionaryWord`: trim, NFC, lowercase.
pub fn normalize_user_dictionary_word(word: &str) -> String {
    if word.chars().all(char::is_whitespace) {
        return String::new();
    }
    let trimmed = word.trim_matches(is_trimmed_user_dictionary_char);
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed.nfc().collect::<String>().to_lowercase()
}

/// True when the string holds at least one Unicode letter.
pub fn contains_letter(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

/// `StringExtensions.RemoveControlCharacters`.
pub fn remove_control_characters(text: &str) -> String {
    if !text.chars().any(char::is_control) {
        return text.to_string();
    }
    text.chars().filter(|c| !c.is_control()).collect()
}

/// Read a small UTF-8 text file with the list size cap.
fn read_list_text(path: &Path) -> Result<String, SpellCheckError> {
    let file = File::open(path).map_err(|source| SpellCheckError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut text = String::new();
    file.take(MAX_LIST_BYTES)
        .read_to_string(&mut text)
        .map_err(|source| SpellCheckError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

pub(crate) fn read_document(path: &Path) -> Result<Document, SpellCheckError> {
    let text = read_list_text(path)?;
    parse(&text).map_err(|error| SpellCheckError::Xml {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

fn write_document(path: &Path, document: &Document) -> Result<(), SpellCheckError> {
    fs::write(path, render(document)).map_err(|source| SpellCheckError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn normalized_words_of(parent: &Element) -> Vec<String> {
    let mut words = Vec::new();
    for node in parent.children_named("word") {
        let word = normalize_user_dictionary_word(&node.text_content());
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// `UserDictionaryXml.ReadWords`.
pub fn read_words(document: &Document) -> Vec<String> {
    normalized_words_of(&document.root)
}

/// `UserDictionaryXml.ReadRemovedWords`.
pub fn read_removed_words(document: &Document) -> Vec<String> {
    document
        .root
        .first_child_named(REMOVED_ELEMENT_NAME)
        .map(normalized_words_of)
        .unwrap_or_default()
}

fn remove_word_nodes(parent: &mut Element) {
    parent
        .children
        .retain(|node| !matches!(node, Node::Element(element) if element.name == "word"));
}

fn word_element(word: &str) -> Node {
    let mut element = Element::new("word");
    element.children.push(Node::Text(word.to_string()));
    Node::Element(element)
}

/// `UserDictionaryXml.WriteWords`: replace accepted words, keeping other nodes.
pub fn write_words(document: &mut Document, words: &[String]) {
    remove_word_nodes(&mut document.root);
    let mut sorted = words.to_vec();
    sorted.sort();
    // Upstream inserts every `<word>` before the root's first remaining child, so
    // the accepted words stay ahead of `<removed>` and any other node, in sorted order.
    let has_anchor = !document.root.children.is_empty();
    for (offset, word) in sorted.iter().enumerate() {
        let node = word_element(word);
        if has_anchor {
            document.root.children.insert(offset, node);
        } else {
            document.root.children.push(node);
        }
    }
}

/// `UserDictionaryXml.WriteRemovedWords`.
pub fn write_removed_words(document: &mut Document, words: &[String]) {
    let Some(index) = document.root.child_index(REMOVED_ELEMENT_NAME) else {
        if words.is_empty() {
            return;
        }
        document
            .root
            .children
            .push(Node::Element(Element::new(REMOVED_ELEMENT_NAME)));
        let index = document.root.children.len() - 1;
        fill_removed_node(&mut document.root.children[index], words);
        return;
    };
    if words.is_empty() {
        document.root.children.remove(index);
        return;
    }
    fill_removed_node(&mut document.root.children[index], words);
}

fn fill_removed_node(node: &mut Node, words: &[String]) {
    let Node::Element(removed) = node else {
        return;
    };
    remove_word_nodes(removed);
    let mut sorted = words.to_vec();
    sorted.sort();
    for word in &sorted {
        removed.children.push(word_element(word));
    }
}

/// `UserDictionaryXml.RemoveFromRemovedWords`.
pub fn remove_from_removed_words(document: &mut Document, normalized_word: &str) {
    let mut removed = read_removed_words(document);
    let before = removed.len();
    removed.retain(|word| word != normalized_word);
    if removed.len() != before {
        write_removed_words(document, &removed);
    }
}

fn default_words_document() -> Document {
    Document {
        root: Element::new("words"),
    }
}

/// The file `Utilities.AddToUserDictionary` writes to: the five-letter
/// `_user.xml` when it exists, else an existing two-letter file, else the
/// five-letter name.
fn user_dictionary_target(folder: &Path, language_name: &str) -> PathBuf {
    let primary = folder.join(format!("{language_name}_user.xml"));
    if !primary.exists() && language_name.chars().count() > 2 {
        let two: String = language_name.chars().take(2).collect();
        let fallback = folder.join(format!("{}_user.xml", two.to_lowercase()));
        if fallback.exists() {
            return fallback;
        }
    }
    primary
}

/// `Utilities.AddToUserDictionary`.
pub fn add_to_user_dictionary(
    folder: &Path,
    language_name: &str,
    word: &str,
) -> Result<(), SpellCheckError> {
    let word = normalize_user_dictionary_word(word);
    if word.is_empty() {
        return Ok(());
    }
    let path = user_dictionary_target(folder, language_name);
    let mut document = if path.exists() {
        read_document(&path)?
    } else {
        default_words_document()
    };
    let mut words = read_words(&document);
    if !words.contains(&word) {
        words.push(word.clone());
    }
    write_words(&mut document, &words);
    remove_from_removed_words(&mut document, &word);
    write_document(&path, &document)
}

/// `Utilities.RemoveFromUserDictionary`.
pub fn remove_from_user_dictionary(
    folder: &Path,
    language_name: &str,
    word: &str,
) -> Result<(), SpellCheckError> {
    let word = normalize_user_dictionary_word(word);
    if word.is_empty() {
        return Ok(());
    }
    let path = folder.join(format!("{language_name}_user.xml"));
    let mut document = if path.exists() {
        read_document(&path)?
    } else {
        default_words_document()
    };
    let words: Vec<String> = read_words(&document)
        .into_iter()
        .filter(|candidate| candidate != &word)
        .collect();
    write_words(&mut document, &words);
    write_document(&path, &document)
}

/// The file holding persisted "use always" pairs for one language.
///
/// Matches `UseAlwaysListFile.GetFileName`: `<folder>/<language>_UseAlways.xml`.
pub fn use_always_list_path(folder: &Path, language_name: &str) -> PathBuf {
    folder.join(format!("{language_name}_UseAlways.xml"))
}

/// `UseAlwaysListFile.Load`: read `<UseAlways><Pair from="..." to="..." /></UseAlways>`.
///
/// A missing file is an empty list. Pairs without both attributes are ignored,
/// and the first pair for a `from` key wins, like the C# `Dictionary` load.
pub fn read_use_always_list(path: &Path) -> Result<HashMap<String, String>, SpellCheckError> {
    let mut pairs = HashMap::new();
    if !path.exists() {
        return Ok(pairs);
    }
    let document = read_document(path)?;
    for pair in document.root.children_named("Pair") {
        let Some(from) = pair
            .attributes
            .iter()
            .find(|(name, _)| name == "from")
            .map(|(_, value)| value)
        else {
            continue;
        };
        let Some(to) = pair
            .attributes
            .iter()
            .find(|(name, _)| name == "to")
            .map(|(_, value)| value)
        else {
            continue;
        };
        if !pairs.contains_key(from) {
            pairs.insert(from.clone(), to.clone());
        }
    }
    Ok(pairs)
}

/// `UseAlwaysListFile.Save`: write the pairs in a deterministic key order.
pub fn write_use_always_list(
    path: &Path,
    pairs: &HashMap<String, String>,
) -> Result<(), SpellCheckError> {
    let mut root = Element::new("UseAlways");
    let mut sorted: Vec<(&String, &String)> = pairs.iter().collect();
    sorted.sort_by(|left, right| left.0.cmp(right.0));
    for (from, to) in sorted {
        let mut pair = Element::new("Pair");
        pair.attributes.push(("from".to_string(), from.clone()));
        pair.attributes.push(("to".to_string(), to.clone()));
        root.children.push(Node::Element(pair));
    }
    write_document(path, &Document { root })
}

/// `StringExtensions.FixExtraSpaces`.
pub fn fix_extra_spaces(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() && chars[i] == ' ' {
        output.push(' ');
        i += 1;
    }
    while i < chars.len() {
        if chars[i] != ' ' {
            output.push(chars[i]);
            i += 1;
            continue;
        }
        let run_start = i;
        while i + 1 < chars.len() && chars[i + 1] == ' ' {
            i += 1;
        }
        let run_end = i + 1;
        let before = chars[run_start - 1];
        let after_break =
            run_end < chars.len() && (chars[run_end] == '\n' || chars[run_end] == '\r');
        let remove_all = before == '\n' || before == '\r' || after_break;
        if !remove_all {
            output.push(' ');
        }
        i = run_end;
    }
    output
}

fn insert_case_insensitive(set: &mut HashSet<String>, value: &str) {
    set.insert(value.to_lowercase());
}

fn contains_case_insensitive(set: &HashSet<String>, value: &str) -> bool {
    set.contains(&value.to_lowercase())
}

/// The name lists for one language, with the blacklist applied.
#[derive(Debug, Clone)]
pub struct NameList {
    names: HashSet<String>,
    multi_names: HashSet<String>,
    multi_names_upper: HashSet<String>,
    blacklist: HashSet<String>,
    shipped_names: HashSet<String>,
    folder: PathBuf,
    language_name: String,
    multi_parts: HashMap<String, Vec<String>>,
}

impl NameList {
    /// Load the name files for `language_name` (for example `en_US`).
    pub fn load(folder: &Path, language_name: &str) -> Result<Self, SpellCheckError> {
        let mut list = Self {
            names: HashSet::new(),
            multi_names: HashSet::new(),
            multi_names_upper: HashSet::new(),
            blacklist: HashSet::new(),
            shipped_names: HashSet::new(),
            folder: folder.to_path_buf(),
            language_name: language_name.to_string(),
            multi_parts: HashMap::new(),
        };
        let two: String = language_name.chars().take(2).collect();
        let user_file = folder.join(format!("{two}_names_user.xml"));
        list.load_file(&user_file, false)?;
        let shipped_file = folder.join(format!("{two}_names.xml"));
        list.load_file(&shipped_file, true)?;
        if language_name.chars().count() > 2 {
            let culture_file = folder.join(format!("{language_name}_names.xml"));
            list.load_file(&culture_file, true)?;
        }
        let common = folder.join("names.xml");
        list.load_file(&common, true)?;

        let penalty: Vec<String> = list.blacklist.iter().cloned().collect();
        for name in penalty {
            list.names.remove(&name);
            list.multi_names.remove(&name);
        }
        list.rebuild_multi_index();
        Ok(list)
    }

    fn load_file(&mut self, path: &Path, shipped: bool) -> Result<(), SpellCheckError> {
        if !path.is_file() {
            return Ok(());
        }
        let document = read_document(path).map_err(|error| SpellCheckError::Xml {
            path: path.to_path_buf(),
            message: format!("NameList: Unable to read name list file: {error}"),
        })?;
        walk_name_nodes(
            &document.root,
            false,
            &mut self.names,
            &mut self.multi_names,
            &mut self.blacklist,
            shipped.then_some(&mut self.shipped_names),
        );
        Ok(())
    }

    fn rebuild_multi_index(&mut self) {
        self.multi_names_upper = self
            .multi_names
            .iter()
            .map(|name| name.to_uppercase())
            .collect();
        self.multi_parts.clear();
        for name in &self.multi_names {
            for part in name.split(' ').filter(|part| !part.is_empty()) {
                self.multi_parts
                    .entry(part.to_string())
                    .or_default()
                    .push(name.clone());
            }
        }
    }

    /// The single-word names.
    pub fn names(&self) -> &HashSet<String> {
        &self.names
    }

    /// The multi-word names.
    pub fn multi_names(&self) -> &HashSet<String> {
        &self.multi_names
    }

    /// Every single and multi-word name.
    pub fn all_names(&self) -> Vec<String> {
        let mut all: Vec<String> = self.names.iter().cloned().collect();
        all.extend(self.multi_names.iter().cloned());
        all
    }

    /// Remove a name and persist the removal, blacklisting shipped names.
    pub fn remove(&mut self, name: &str) -> Result<bool, SpellCheckError> {
        let name = name.trim();
        let known = (name.chars().count() > 1 && self.names.contains(name))
            || self.multi_names.contains(name);
        if !known {
            return Ok(false);
        }
        self.names.remove(name);
        self.multi_names.remove(name);
        self.rebuild_multi_index();

        let file_name = self.user_file_name();
        let mut document = if file_name.is_file() {
            read_document(&file_name)?
        } else {
            default_names_document()
        };
        if self.shipped_names.contains(name)
            && let Some(index) = document.root.child_index("blacklist")
            && let Node::Element(blacklist) = &mut document.root.children[index]
        {
            blacklist.push_text_child("name", name);
        }
        if let Some(position) = document
            .root
            .children
            .iter()
            .position(|node| matches!(node, Node::Element(element) if element.name == "name" && element.text_content() == name))
        {
            document.root.children.remove(position);
        }
        write_document(&file_name, &document)?;
        Ok(true)
    }

    /// Add a name and persist it to the two-letter `_names_user.xml` file.
    pub fn add(&mut self, name: &str) -> Result<bool, SpellCheckError> {
        let name = remove_control_characters(name);
        let name = name.trim();
        if name.is_empty() || !contains_letter(name) {
            return Ok(false);
        }
        let was_blacklisted = self.blacklist.remove(name);
        let inserted = if name.contains(' ') {
            self.multi_names.insert(name.to_string())
        } else {
            self.names.insert(name.to_string())
        };
        if !inserted {
            return Ok(false);
        }
        self.rebuild_multi_index();

        let file_name = self.user_file_name();
        let mut document = if file_name.is_file() {
            read_document(&file_name)?
        } else {
            default_names_document()
        };
        if was_blacklisted
            && let Some(index) = document.root.child_index("blacklist")
            && let Node::Element(blacklist) = &mut document.root.children[index]
        {
            blacklist.children.retain(|node| match node {
                Node::Element(element) if element.name == "name" => {
                    element.text_content().trim() != name
                }
                _ => true,
            });
        }
        document.root.push_text_child("name", name);
        write_document(&file_name, &document)?;
        Ok(true)
    }

    fn user_file_name(&self) -> PathBuf {
        let two: String = self.language_name.chars().take(2).collect();
        self.folder.join(format!("{two}_names_user.xml"))
    }

    /// True when a token appears in the multi-word names, including as part of a
    /// phrase that actually occurs in `input`.
    pub fn is_in_names_multi_word_list(&self, input: &str, word: &str) -> bool {
        if input.is_empty() || word.is_empty() {
            return false;
        }
        if self.multi_names.contains(word) || self.multi_names_upper.contains(word) {
            return true;
        }
        let Some(candidates) = self.multi_parts.get(word) else {
            return false;
        };
        let text = input.replace("\r\n", " ").replace(['\n', '\r'], " ");
        let text = fix_extra_spaces(&text);
        candidates.iter().any(|name| text.contains(name))
    }

    /// Case-insensitive name lookup returning the stored spelling.
    pub fn contains_case_insensitive(&self, name: &str) -> Option<String> {
        if name.is_empty() {
            return None;
        }
        let set = if name.contains(' ') {
            &self.multi_names
        } else {
            &self.names
        };
        set.iter()
            .find(|candidate| candidate.to_lowercase() == name.to_lowercase())
            .cloned()
    }
}

fn default_names_document() -> Document {
    let mut root = Element::new("names");
    root.children.push(Node::Element(Element::new("blacklist")));
    Document { root }
}

fn walk_name_nodes(
    element: &Element,
    in_blacklist: bool,
    names: &mut HashSet<String>,
    multi: &mut HashSet<String>,
    blacklist: &mut HashSet<String>,
    mut shipped: Option<&mut HashSet<String>>,
) {
    for node in &element.children {
        let Node::Element(child) = node else {
            continue;
        };
        match child.name.as_str() {
            "name" => {
                let name = child.text_content().trim().to_string();
                if !name.is_empty() {
                    if in_blacklist {
                        blacklist.insert(name);
                    } else {
                        if let Some(shipped) = shipped.as_deref_mut() {
                            shipped.insert(name.clone());
                        }
                        if name.contains(' ') {
                            multi.insert(name);
                        } else {
                            names.insert(name);
                        }
                    }
                }
            }
            "blacklist" => {
                walk_name_nodes(child, true, names, multi, blacklist, shipped.as_deref_mut());
            }
            _ => {
                walk_name_nodes(
                    child,
                    in_blacklist,
                    names,
                    multi,
                    blacklist,
                    shipped.as_deref_mut(),
                );
            }
        }
    }
}

/// `AbbreviationList.Load`: case-insensitive abbreviations ending in a period.
pub fn load_abbreviations(folder: &Path, language_name: &str) -> HashSet<String> {
    let mut abbreviations = HashSet::new();
    if folder.as_os_str().is_empty() || language_name.is_empty() {
        return abbreviations;
    }
    let two: String = if language_name.chars().count() > 2 {
        language_name.chars().take(2).collect()
    } else {
        language_name.to_string()
    };
    add_abbreviation_file(
        &mut abbreviations,
        &folder.join(format!("{two}_abbreviations.xml")),
    );
    if language_name.chars().count() > 2 {
        add_abbreviation_file(
            &mut abbreviations,
            &folder.join(format!("{language_name}_abbreviations.xml")),
        );
    }
    abbreviations
}

fn add_abbreviation_file(abbreviations: &mut HashSet<String>, path: &Path) {
    if !path.is_file() {
        return;
    }
    let Ok(document) = read_document(path) else {
        return;
    };
    for item in document.root.children_named("Item") {
        let abbreviation = item.text_content().trim().to_string();
        if abbreviation.chars().count() > 1 && abbreviation.ends_with('.') {
            insert_case_insensitive(abbreviations, &abbreviation);
        }
    }
}

/// Convenience wrapper used by the checker: is `word` in a case-insensitive set?
pub fn set_contains_ignore_case(set: &HashSet<String>, word: &str) -> bool {
    contains_case_insensitive(set, word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_nfc_and_trims_control_and_format() {
        let decomposed = "Cafe\u{0301}\u{200B}";
        assert_eq!(normalize_user_dictionary_word(decomposed), "caf\u{00E9}");
        assert_eq!(normalize_user_dictionary_word("   "), "");
        assert_eq!(
            normalize_user_dictionary_word("\u{FEFF}Hello\u{0007}"),
            "hello"
        );
    }

    #[test]
    fn split_words_skips_apostrophe_only_tokens() {
        let words = split_words("'Hello' don't — '");
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        assert_eq!(texts, vec!["'Hello'", "don't"]);
        assert_eq!(words[0].index, 0);
        assert_eq!(words[0].length, 7);
    }

    #[test]
    fn user_dictionary_write_preserves_removed_section() {
        let mut doc = parse(
            "<words><!-- keep --><word>old</word><removed><word>bad</word></removed></words>",
        )
        .expect("parses");
        let words = vec!["zeta".to_string(), "alpha".to_string()];
        write_words(&mut doc, &words);
        let accepted: Vec<String> = doc
            .root
            .children_named("word")
            .map(Element::text_content)
            .collect();
        assert_eq!(accepted, vec!["alpha", "zeta"]);
        assert_eq!(read_removed_words(&doc), vec!["bad"]);
        assert!(
            doc.root
                .children
                .iter()
                .any(|node| matches!(node, Node::Comment(_)))
        );
        let removed_index = doc
            .root
            .child_index(REMOVED_ELEMENT_NAME)
            .expect("removed kept");
        let first_word = doc
            .root
            .children
            .iter()
            .position(|node| matches!(node, Node::Element(element) if element.name == "word"))
            .expect("word nodes");
        assert!(first_word < removed_index);
        assert_eq!(doc.root.children_named("word").count(), 2);
    }

    #[test]
    fn write_removed_words_adds_and_removes_the_section() {
        let mut doc = parse("<words><word>ok</word></words>").expect("parses");
        write_removed_words(&mut doc, &["bad".to_string()]);
        assert_eq!(read_removed_words(&doc), vec!["bad"]);
        write_removed_words(&mut doc, &[]);
        assert!(doc.root.first_child_named(REMOVED_ELEMENT_NAME).is_none());
        assert_eq!(read_words(&doc), vec!["ok"]);
    }

    #[test]
    fn fix_extra_spaces_matches_upstream_rules() {
        assert_eq!(fix_extra_spaces("  a   b  "), "  a b ");
        assert_eq!(fix_extra_spaces("a  \nb"), "a\nb");
        assert_eq!(fix_extra_spaces("a\n  b"), "a\nb");
        assert_eq!(fix_extra_spaces("a   b"), "a b");
    }

    #[test]
    fn use_always_path_uses_the_language_file_name() {
        assert_eq!(
            use_always_list_path(Path::new("/dict"), "en_US"),
            PathBuf::from("/dict/en_US_UseAlways.xml")
        );
    }

    #[test]
    fn use_always_load_handles_missing_files_and_bad_pairs() {
        let directory = tempfile::tempdir().expect("temp dir");
        let missing = directory.path().join("en_US_UseAlways.xml");
        assert!(
            read_use_always_list(&missing)
                .expect("missing is empty")
                .is_empty()
        );

        std::fs::write(
            &missing,
            "<UseAlways>\
             <Pair from=\"teh\" to=\"the\" />\
             <Pair from=\"teh\" to=\"tee\" />\
             <Pair from=\"only\" />\
             <Pair to=\"missing\" />\
             <Pair from=\"recieve\" to=\"receive\" />\
             </UseAlways>",
        )
        .expect("write list");
        let pairs = read_use_always_list(&missing).expect("reads");
        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs.get("teh").map(String::as_str), Some("the"));
        assert_eq!(pairs.get("recieve").map(String::as_str), Some("receive"));
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Test re-reads the tiny file it just wrote.
    fn use_always_write_round_trips_and_sorts_pairs() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = use_always_list_path(directory.path(), "en_US");
        let pairs = HashMap::from([
            ("zeta".to_string(), "z".to_string()),
            ("alpha & beta".to_string(), "a \"b\"".to_string()),
        ]);
        write_use_always_list(&path, &pairs).expect("writes");
        let text = std::fs::read_to_string(&path).expect("saved");
        assert!(text.contains("<UseAlways>"), "{text}");
        assert!(
            text.contains("<Pair from=\"alpha &amp; beta\" to=\"a &quot;b&quot;\" />"),
            "{text}"
        );
        assert!(
            text.find("from=\"alpha").expect("alpha") < text.find("from=\"zeta").expect("zeta"),
            "pairs are sorted by from: {text}"
        );
        assert_eq!(read_use_always_list(&path).expect("reads"), pairs);
    }

    #[test]
    fn use_always_malformed_xml_is_an_error() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = use_always_list_path(directory.path(), "en_US");
        std::fs::write(&path, "<UseAlways><Pair from=\"a\" to=\"b\">").expect("write bad xml");
        assert!(matches!(
            read_use_always_list(&path),
            Err(SpellCheckError::Xml { .. })
        ));
    }
}
