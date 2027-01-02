//! "Do not break after" list files and the `Utilities.CanBreak` rules.
//!
//! Ports `NoBreakAfterListFile`, `NoBreakAfterListInfo`,
//! `NoBreakAfterItem` and the `CanBreak` half of `Utilities` from the C#
//! product: the shipped `<lang>_NoBreakAfterList.xml` plus the user
//! overlay `<lang>_NoBreakAfterList_User.xml`, where `<Item>` entries are
//! added to the shipped list and `<Removed>` entries take shipped items
//! out of it. [`save_user_changes`], [`save_items`] and
//! [`preserve_added_items`] write the same overlay format the C# editor
//! uses.
//!
//! Two deliberate approximations: regex entries are compiled by the Rust
//! `regex` crate, which accepts a subset of .NET regex syntax (no
//! lookaround or backreferences; matching runs in linear time, so upstream's
//! `RegexOptions.Compiled` and timeout have no counterpart), and the active
//! list is not cached across calls (upstream caches it per language and
//! exposes `ResetNoBreakAfterList`), so edits are visible on the next call
//! without a reset.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::SpellCheckError;
use crate::dictionary::read_document;
use crate::xml::{Document, Element, Node, render};

/// The root element name of a list file.
const ROOT_ELEMENT: &str = "NoBreakAfterList";

/// The shipped list file name suffix: "`<lang>_NoBreakAfterList.xml`".
pub const FILE_NAME_SUFFIX: &str = "_NoBreakAfterList.xml";
/// The user overlay file name suffix: "`<lang>_NoBreakAfterList_User.xml`".
pub const USER_FILE_NAME_SUFFIX: &str = "_NoBreakAfterList_User.xml";

/// The `<Item>` element name.
pub const ITEM_ELEMENT: &str = "Item";
/// The `<Removed>` element name.
pub const REMOVED_ELEMENT: &str = "Removed";
/// The attribute that marks an item as a regular expression.
pub const REGEX_ATTRIBUTE: &str = "RegEx";

/// One `<Item>` or `<Removed>` entry of a no-break-after list file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoBreakAfterEntry {
    /// The entry text; for regex entries the pattern.
    pub text: String,
    /// True when the text is a regular expression.
    pub is_regex: bool,
}

impl NoBreakAfterEntry {
    /// Creates an entry.
    pub fn new(text: impl Into<String>, is_regex: bool) -> Self {
        Self {
            text: text.into(),
            is_regex,
        }
    }
}

/// One effective list item: a literal entry or a compiled regular expression.
#[derive(Debug, Clone)]
pub struct NoBreakAfterItem {
    regex: Option<regex::Regex>,
    text: String,
}

impl NoBreakAfterItem {
    /// Creates a literal item, like `new NoBreakAfterItem(string text)`.
    pub fn literal(text: impl Into<String>) -> Self {
        Self {
            regex: None,
            text: text.into(),
        }
    }

    /// Creates a regex item by compiling the pattern, like
    /// `new NoBreakAfterItem(Regex regex, string text)`.
    pub fn regex(pattern: impl Into<String>) -> Result<Self, SpellCheckError> {
        let pattern = pattern.into();
        let regex = regex::Regex::new(&pattern)
            .map_err(|error| SpellCheckError::InvalidRegex(error.to_string()))?;
        Ok(Self {
            regex: Some(regex),
            text: pattern,
        })
    }

    /// The item text, like `NoBreakAfterItem.Text`.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// True when the item is a regex item.
    pub fn is_regex(&self) -> bool {
        self.regex.is_some()
    }

    /// Matches `line`, like `NoBreakAfterItem.IsMatch(string line)`.
    pub fn is_match(&self, line: &str) -> bool {
        if line.is_empty() || self.text.is_empty() {
            return false;
        }
        match &self.regex {
            Some(regex) => regex.is_match(line),
            None => ends_with_whole_word(line, &self.text),
        }
    }
}

/// The effective "do not break after" list plus the facts `CanBreak` needs.
#[derive(Debug, Clone)]
pub struct NoBreakAfterListInfo {
    /// The effective items, in list order.
    pub items: Vec<NoBreakAfterItem>,
    /// True when at least one item is a regex, which needs a string.
    pub has_regex: bool,
    /// The multi-word items (literal entries containing a space), or `None`
    /// when the list has none.
    pub multi_word_items: Option<Vec<NoBreakAfterItem>>,
}

impl NoBreakAfterListInfo {
    /// The empty list, like `NoBreakAfterListInfo.Empty`.
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            has_regex: false,
            multi_word_items: None,
        }
    }

    /// Builds the info from list entries, like the C# loop that turns
    /// `NoBreakAfterListFile.LoadMerged` entries into items.
    pub fn from_entries(
        entries: impl IntoIterator<Item = NoBreakAfterEntry>,
    ) -> Result<Self, SpellCheckError> {
        let mut items = Vec::new();
        let mut has_regex = false;
        let mut multi_word_items: Vec<NoBreakAfterItem> = Vec::new();
        for entry in entries {
            if entry.is_regex {
                let item = NoBreakAfterItem::regex(&entry.text)?;
                has_regex = true;
                items.push(item);
            } else {
                // The C# item constructor trims leading whitespace from literal text.
                let item = NoBreakAfterItem::literal(entry.text.trim_start());
                if item.text().contains(' ') {
                    multi_word_items.push(item.clone());
                }
                items.push(item);
            }
        }
        Ok(Self {
            items,
            has_regex,
            multi_word_items: if multi_word_items.is_empty() {
                None
            } else {
                Some(multi_word_items)
            },
        })
    }
}

/// The user overlay file name for a shipped list file name
/// ("en_NoBreakAfterList.xml" gives "en_NoBreakAfterList_User.xml").
pub fn get_user_file_name(file_name: &str) -> String {
    if ends_with_ignore_case(file_name, FILE_NAME_SUFFIX) {
        format!(
            "{}{}",
            &file_name[..file_name.len() - FILE_NAME_SUFFIX.len()],
            USER_FILE_NAME_SUFFIX
        )
    } else {
        // Path.ChangeExtension(file_name, null) + "_User.xml"
        let path = Path::new(file_name);
        let mut result = PathBuf::new();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            result.push(parent);
        }
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        result.push(format!("{stem}_User.xml"));
        result.to_string_lossy().into_owned()
    }
}

/// The path of the no-break-after list file for `language_name`: the
/// regional list first ("pt-BR" and "pt_BR" find pt_BR_NoBreakAfterList.xml),
/// then the language's own list (pt_NoBreakAfterList.xml), which is used
/// for all regions when there is no regional one.
pub fn no_break_after_list_path(folder: &Path, language_name: &str) -> PathBuf {
    let language_name = effective_language_name(language_name);
    let Some(separator_index) = language_name.find(['-', '_']) else {
        return folder.join(format!("{language_name}{FILE_NAME_SUFFIX}"));
    };
    if separator_index == 0 {
        return folder.join(format!("{language_name}{FILE_NAME_SUFFIX}"));
    }
    let language = language_name[..separator_index].to_lowercase();
    let region = &language_name[separator_index + 1..];
    let regional_name = format!("{language}_{}{}", region.to_uppercase(), FILE_NAME_SUFFIX);
    let regional = folder.join(&regional_name);
    let regional_user = folder.join(get_user_file_name(&regional_name));
    if regional.is_file() || regional_user.is_file() {
        return regional;
    }
    let exact = folder.join(format!("{language_name}{FILE_NAME_SUFFIX}"));
    if exact.is_file() {
        return exact;
    }
    folder.join(format!("{language}{FILE_NAME_SUFFIX}"))
}

/// The user overlay path for a language name: the user file of the
/// resolved shipped list.
pub fn no_break_after_list_user_path(folder: &Path, language_name: &str) -> PathBuf {
    let shipped = no_break_after_list_path(folder, language_name);
    let name = shipped.to_string_lossy().into_owned();
    PathBuf::from(get_user_file_name(&name))
}

/// The effective list info for a language name: the resolved list file
/// (shipped plus user overlay) with regex entries compiled.
///
/// An empty language name yields the empty list without touching the disk,
/// like the C# `GetNoBreakAfterListInfo`.
pub fn no_break_after_list_info(
    folder: &Path,
    language_name: &str,
) -> Result<NoBreakAfterListInfo, SpellCheckError> {
    if language_name.is_empty() {
        return Ok(NoBreakAfterListInfo::empty());
    }
    let path = no_break_after_list_path(folder, language_name);
    let entries = load_merged(&path.to_string_lossy())?;
    NoBreakAfterListInfo::from_entries(entries)
}

/// Reads the `<Item>` entries of a list file. A missing file is empty.
pub fn load_items(file_name: &str) -> Result<Vec<NoBreakAfterEntry>, SpellCheckError> {
    load_element_entries(file_name, ITEM_ELEMENT)
}

/// The effective list: the shipped items minus the user's removed entries,
/// plus the user's added entries, in that order and without duplicates.
pub fn load_merged(file_name: &str) -> Result<Vec<NoBreakAfterEntry>, SpellCheckError> {
    let user_file_name = get_user_file_name(file_name);
    let removed: HashSet<NoBreakAfterEntry> =
        load_element_entries(&user_file_name, REMOVED_ELEMENT)?
            .into_iter()
            .collect();
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for entry in load_items(file_name)?
        .into_iter()
        .chain(load_items(&user_file_name)?)
    {
        if !removed.contains(&entry) && seen.insert(entry.clone()) {
            result.push(entry);
        }
    }
    Ok(result)
}

/// Saves `wanted` as the effective list for `file_name` by writing only the
/// difference against the shipped file to the user overlay file, like the C#
/// `NoBreakAfterListFile.SaveUserChanges`. With no difference the overlay
/// file is deleted.
pub fn save_user_changes(
    file_name: &str,
    wanted: impl IntoIterator<Item = NoBreakAfterEntry>,
) -> Result<(), SpellCheckError> {
    let shipped = load_items(file_name)?;
    let shipped_set: HashSet<NoBreakAfterEntry> = shipped.iter().cloned().collect();
    let mut wanted_seen = HashSet::new();
    let mut wanted_list = Vec::new();
    for entry in wanted {
        if wanted_seen.insert(entry.clone()) {
            wanted_list.push(entry);
        }
    }
    let wanted_set: HashSet<NoBreakAfterEntry> = wanted_list.iter().cloned().collect();
    let added: Vec<NoBreakAfterEntry> = wanted_list
        .iter()
        .filter(|entry| !shipped_set.contains(*entry))
        .cloned()
        .collect();
    let mut removed_seen = HashSet::new();
    let removed: Vec<NoBreakAfterEntry> = shipped
        .iter()
        .filter(|entry| !wanted_set.contains(*entry) && removed_seen.insert((*entry).clone()))
        .cloned()
        .collect();
    write_user_file(&get_user_file_name(file_name), &added, &removed)
}

/// Writes a plain list file with `items`, like the C# `SaveItems` (used for a
/// language without a shipped file).
pub fn save_items(
    file_name: &str,
    items: impl IntoIterator<Item = NoBreakAfterEntry>,
) -> Result<(), SpellCheckError> {
    let items: Vec<NoBreakAfterEntry> = items.into_iter().collect();
    write_list_file(file_name, &items, &[])
}

/// Keeps items the previous shipped file had and the new one lacks as user
/// additions, like the C# `PreserveAddedItems`. Removals can't be told apart
/// from upstream changes and are not carried over.
pub fn preserve_added_items(
    file_name: &str,
    previous_items: impl IntoIterator<Item = NoBreakAfterEntry>,
) -> Result<(), SpellCheckError> {
    let user_file_name = get_user_file_name(file_name);
    let shipped: HashSet<NoBreakAfterEntry> = load_items(file_name)?.into_iter().collect();
    let user_items = load_items(&user_file_name)?;
    let user_removed = load_element_entries(&user_file_name, REMOVED_ELEMENT)?;
    let known: HashSet<NoBreakAfterEntry> = user_items
        .iter()
        .chain(user_removed.iter())
        .cloned()
        .collect();

    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for entry in previous_items {
        if !shipped.contains(&entry) && !known.contains(&entry) && seen.insert(entry.clone()) {
            missing.push(entry);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }

    let added: Vec<NoBreakAfterEntry> = user_items.into_iter().chain(missing).collect();
    write_user_file(&user_file_name, &added, &user_removed)
}

/// Port of the C# `Utilities.CanBreak(string s, int index, string language)`.
///
/// `index` is the byte offset of the break character: the character at
/// `index` is the one that may not start a new line, and the text before
/// it (`s[..index]`) is the head. `info` replaces the upstream
/// `Tools.UseNoLineBreakAfter` switch: `None` selects the legacy rules
/// (head ending "mr."/"dr."), `Some` selects the no-break-after list
/// rules. An out-of-range or non-character-boundary index returns `false`.
pub fn can_break(
    s: &str,
    index: usize,
    language: &str,
    info: Option<&NoBreakAfterListInfo>,
) -> bool {
    if index >= s.len() || !s.is_char_boundary(index) {
        return false;
    }
    let next_char = match s[index..].chars().next() {
        Some(next_char) => next_char,
        None => return false,
    };
    if !matches!(next_char, ' ' | '\r' | '\n' | '\t') {
        return false;
    }
    let head = &s[..index];
    if let Some(info) = info {
        // The list matches with EndsWith, so only the text before the break
        // point is needed; a regex entry matches anywhere in that text.
        let prefix = &s[..index];
        for item in &info.items {
            if item.is_match(prefix) {
                return false;
            }
        }
        // A multi-word entry means the whole phrase must stay together, so
        // also forbid a break between its words (issue #9631).
        if let Some(multi_word_items) = &info.multi_word_items {
            let next_space = next_space_from(s, index + 1);
            if next_space > index + 1 {
                let phrase = &s[..next_space];
                for item in multi_word_items {
                    if item.is_match(phrase) {
                        return false;
                    }
                }
            }
        }
    } else if ends_with_ignore_case(head, " mr.") || ends_with_ignore_case(head, " dr.") {
        return false;
    }
    if head.ends_with("? -") || head.ends_with("! -") || head.ends_with(". -") {
        return false;
    }
    if next_char == ' '
        && language == "fr"
        && index + 1 < s.len()
        && matches!(
            s[index + 1..].chars().next(),
            Some('?') | Some('!') | Some('.')
        )
    {
        return false;
    }
    true
}

// ===== C# `LanguageAutoDetect.LastDetectedPortugueseRegion` =====

static LAST_PORTUGUESE_REGION: Mutex<Option<String>> = Mutex::new(None);

/// Remembers the Portuguese region detected from subtitle text, like
/// `LanguageAutoDetect.LastDetectedPortugueseRegion`, so a plain "pt"
/// language name resolves the regional list.
pub fn set_last_detected_portuguese_region(region: Option<&str>) {
    if let Ok(mut guard) = LAST_PORTUGUESE_REGION.lock() {
        *guard = region.map(|region| region.to_string());
    }
}

/// The remembered Portuguese region, if any.
pub fn last_detected_portuguese_region() -> Option<String> {
    match LAST_PORTUGUESE_REGION.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn effective_language_name(language_name: &str) -> String {
    if language_name == "pt"
        && let Some(region) = last_detected_portuguese_region()
    {
        return format!("{language_name}_{region}");
    }
    language_name.to_string()
}

// ===== list file reading =====

fn read_list_document(path: &Path) -> Result<Option<Document>, SpellCheckError> {
    if !path.is_file() {
        return Ok(None);
    }
    let document = read_document(path)?;
    Ok(Some(document))
}

fn attribute_of<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn entries_of_element(document: &Document, element_name: &str) -> Vec<NoBreakAfterEntry> {
    let mut entries = Vec::new();
    for node in document.root.children_named(element_name) {
        let text = node.text_content();
        // Like C# `Load`, only an empty inner text is skipped; whitespace-only
        // entries are kept (a literal becomes an empty item after TrimStart).
        if text.is_empty() {
            continue;
        }
        let is_regex = attribute_of(node, REGEX_ATTRIBUTE)
            .is_some_and(|value| value.eq_ignore_ascii_case("true"));
        entries.push(NoBreakAfterEntry { text, is_regex });
    }
    entries
}

fn load_element_entries(
    file_name: &str,
    element_name: &str,
) -> Result<Vec<NoBreakAfterEntry>, SpellCheckError> {
    let path = Path::new(file_name);
    let Some(document) = read_list_document(path)? else {
        return Ok(Vec::new());
    };
    Ok(entries_of_element(&document, element_name))
}

fn write_user_file(
    user_file_name: &str,
    added: &[NoBreakAfterEntry],
    removed: &[NoBreakAfterEntry],
) -> Result<(), SpellCheckError> {
    if added.is_empty() && removed.is_empty() {
        let path = Path::new(user_file_name);
        if path.exists() {
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(SpellCheckError::Io {
                        path: path.to_path_buf(),
                        source,
                    });
                }
            }
        }
        return Ok(());
    }
    write_list_file(user_file_name, added, removed)
}

fn write_list_file(
    file_name: &str,
    items: &[NoBreakAfterEntry],
    removed: &[NoBreakAfterEntry],
) -> Result<(), SpellCheckError> {
    let mut root = Element::new(ROOT_ELEMENT);
    append_entries(&mut root, ITEM_ELEMENT, items);
    append_entries(&mut root, REMOVED_ELEMENT, removed);
    let path = Path::new(file_name);
    let text = render(&Document { root });
    std::fs::write(path, text).map_err(|source| SpellCheckError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn append_entries(root: &mut Element, element_name: &str, entries: &[NoBreakAfterEntry]) {
    for entry in entries {
        let mut node = Element::new(element_name);
        if entry.is_regex {
            // C# writes bool.TrueString ("True"); readers match it case-insensitively.
            node.attributes
                .push((REGEX_ATTRIBUTE.to_string(), "True".to_string()));
        }
        node.children.push(Node::Text(entry.text.clone()));
        root.children.push(Node::Element(node));
    }
}

/// Port of `NoBreakAfterItem.EndsWithWholeWord`: the line must end with
/// the entry text, and the character before the entry (if any) must be
/// a space.
fn ends_with_whole_word(line: &str, text: &str) -> bool {
    if !line.ends_with(text) {
        return false;
    }
    let offset = line.len() - text.len();
    if offset == 0 {
        return true;
    }
    line[..offset].ends_with(' ')
}

/// Port of `head.EndsWith(suffix, StringComparison.OrdinalIgnoreCase)`.
fn ends_with_ignore_case(head: &str, suffix: &str) -> bool {
    if head.len() < suffix.len() {
        return false;
    }
    head.as_bytes()[head.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

/// Port of `s.IndexOf(' ', from)`: the byte index of the first space at
/// or after `from`, or the string length when there is none.
fn next_space_from(s: &str, from: usize) -> usize {
    if from > s.len() {
        return s.len();
    }
    for (offset, ch) in s[from..].char_indices() {
        if ch == ' ' {
            return from + offset;
        }
    }
    s.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Serializes the two tests that touch the process-global Portuguese
    /// region state; the state is reset when the guard drops so a panicking
    /// test cannot leak `BR` into later path-resolution tests.
    static PORTUGUESE_REGION_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct PortugueseRegionGuard {
        _guard: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for PortugueseRegionGuard {
        fn drop(&mut self) {
            set_last_detected_portuguese_region(None);
        }
    }

    fn lock_portuguese_region_test() -> PortugueseRegionGuard {
        let guard = PORTUGUESE_REGION_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        set_last_detected_portuguese_region(None);
        PortugueseRegionGuard { _guard: guard }
    }

    fn write_list(dir: &Path, file_name: &str, xml: &str) {
        std::fs::write(dir.join(file_name), xml).expect("write list file");
    }

    fn path_str(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn get_user_file_name_appends_user_suffix() {
        assert_eq!(
            get_user_file_name("/dict/en_NoBreakAfterList.xml"),
            "/dict/en_NoBreakAfterList_User.xml"
        );
    }

    #[test]
    fn load_items_reads_literal_regex_entries_and_skips_only_empty_ones() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file_name = "en_NoBreakAfterList.xml";
        write_list(
            dir.path(),
            file_name,
            r#"<NoBreakAfterList><Item>Dr</Item><Item>Mr.</Item><Item RegEx="true">^\d+$</Item><Item RegEx="TRUE">a+b</Item><Item></Item><Item>   </Item></NoBreakAfterList>"#,
        );
        let entries = load_items(&path_str(&dir.path().join(file_name))).expect("loads");
        let texts: Vec<&str> = entries.iter().map(|entry| entry.text.as_str()).collect();
        // C# `Load` skips only an empty inner text; a whitespace-only entry is
        // kept and becomes an empty literal item after TrimStart.
        assert_eq!(texts, vec!["Dr", "Mr.", "^\\d+$", "a+b", "   "]);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.is_regex)
                .collect::<Vec<bool>>(),
            vec![false, false, true, true, false]
        );
        let mut info_entries = entries.clone();
        info_entries.pop();
        let info = NoBreakAfterListInfo::from_entries(info_entries).expect("info");
        assert_eq!(info.items.len(), 4);
    }

    #[test]
    fn load_merged_removes_user_removed_entries_and_dedups() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "en_NoBreakAfterList.xml",
            "<NoBreakAfterList><Item>Mr.</Item><Item>Dr.</Item><Item>Prof.</Item></NoBreakAfterList>",
        );
        write_list(
            dir.path(),
            "en_NoBreakAfterList_User.xml",
            "<NoBreakAfterList><Item>Prof.</Item><Item>NEW</Item><Removed>Dr.</Removed></NoBreakAfterList>",
        );
        let entries =
            load_merged(&path_str(&dir.path().join("en_NoBreakAfterList.xml"))).expect("loads");
        let texts: Vec<&str> = entries.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(texts, vec!["Mr.", "Prof.", "NEW"]);
    }

    #[test]
    fn same_text_with_different_is_regex_are_both_kept() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "en_NoBreakAfterList.xml",
            "<NoBreakAfterList><Item>foo</Item></NoBreakAfterList>",
        );
        write_list(
            dir.path(),
            "en_NoBreakAfterList_User.xml",
            r#"<NoBreakAfterList><Item RegEx="true">foo</Item></NoBreakAfterList>"#,
        );
        let entries =
            load_merged(&path_str(&dir.path().join("en_NoBreakAfterList.xml"))).expect("loads");
        let flags: Vec<bool> = entries.iter().map(|entry| entry.is_regex).collect();
        assert_eq!(flags, vec![false, true]);
    }

    #[test]
    fn user_items_are_kept_when_shipped_file_is_absent() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "en_NoBreakAfterList_User.xml",
            "<NoBreakAfterList><Item>NEW</Item></NoBreakAfterList>",
        );
        let entries =
            load_merged(&path_str(&dir.path().join("en_NoBreakAfterList.xml"))).expect("loads");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "NEW");
    }

    #[test]
    fn missing_files_give_an_empty_list() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("en_NoBreakAfterList.xml");
        assert!(load_merged(&path_str(&missing)).expect("loads").is_empty());
        assert!(load_items(&path_str(&missing)).expect("loads").is_empty());
    }

    #[test]
    fn invalid_regex_is_an_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "en_NoBreakAfterList.xml",
            r#"<NoBreakAfterList><Item RegEx="true">[</Item></NoBreakAfterList>"#,
        );
        let entries =
            load_items(&path_str(&dir.path().join("en_NoBreakAfterList.xml"))).expect("loads");
        assert!(entries[0].is_regex);
        assert!(matches!(
            NoBreakAfterListInfo::from_entries(entries),
            Err(SpellCheckError::InvalidRegex(_))
        ));
        assert!(matches!(
            NoBreakAfterItem::regex("["),
            Err(SpellCheckError::InvalidRegex(_))
        ));
    }

    #[test]
    fn item_literal_match_requires_ordinal_end_and_preceding_space() {
        let item = NoBreakAfterItem::literal("Dr.");
        assert!(item.is_match("Hello Dr."));
        assert!(item.is_match("Dr."));
        assert!(!item.is_match("Hello Dr"));
        assert!(!item.is_match("Hello Dr. now"));
        assert!(!item.is_match("xDr."));
        assert!(!item.is_match(""));
        let regex_item = NoBreakAfterItem::regex(r"\d+$").expect("compiles");
        assert!(regex_item.is_match("abc123"));
        assert!(!regex_item.is_match("abc"));
    }

    #[test]
    fn list_info_exposes_items_has_regex_and_multi_word_items() {
        let entries = vec![
            NoBreakAfterEntry::new("Dr.", false),
            NoBreakAfterEntry::new(r"^\d+$", true),
            NoBreakAfterEntry::new("SORT OF", false),
        ];
        let info = NoBreakAfterListInfo::from_entries(entries).expect("info");
        assert!(info.has_regex);
        assert_eq!(info.items.len(), 3);
        assert_eq!(info.multi_word_items.as_ref().map(Vec::len), Some(1));
        assert_eq!(info.multi_word_items.as_ref().unwrap()[0].text(), "SORT OF");
        assert!(info.items.iter().any(|item| item.text() == "Dr."));
        assert!(info.items.iter().any(|item| item.is_regex()));
    }

    #[test]
    fn list_path_prefers_regional_then_exact_then_base() {
        let _region_guard = lock_portuguese_region_test();
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "pt_NoBreakAfterList.xml",
            "<NoBreakAfterList><Item>ao</Item></NoBreakAfterList>",
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt_BR"),
            dir.path().join("pt_NoBreakAfterList.xml")
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt"),
            dir.path().join("pt_NoBreakAfterList.xml")
        );

        write_list(
            dir.path(),
            "pt_BR_NoBreakAfterList.xml",
            "<NoBreakAfterList><Item>pro</Item></NoBreakAfterList>",
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt_BR"),
            dir.path().join("pt_BR_NoBreakAfterList.xml")
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt-BR"),
            dir.path().join("pt_BR_NoBreakAfterList.xml")
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt"),
            dir.path().join("pt_NoBreakAfterList.xml")
        );
    }

    #[test]
    fn list_path_uses_regional_user_file_and_detected_portuguese_region() {
        let _region_guard = lock_portuguese_region_test();
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "pt_BR_NoBreakAfterList_User.xml",
            "<NoBreakAfterList><Item>user</Item></NoBreakAfterList>",
        );
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt_BR"),
            dir.path().join("pt_BR_NoBreakAfterList.xml")
        );

        set_last_detected_portuguese_region(Some("BR"));
        assert_eq!(
            no_break_after_list_path(dir.path(), "pt"),
            dir.path().join("pt_BR_NoBreakAfterList.xml")
        );
        set_last_detected_portuguese_region(None);
    }

    #[test]
    fn user_path_is_the_user_file_of_the_resolved_list() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_list(
            dir.path(),
            "en_NoBreakAfterList.xml",
            "<NoBreakAfterList><Item>Dr</Item></NoBreakAfterList>",
        );
        assert_eq!(
            no_break_after_list_user_path(dir.path(), "en"),
            dir.path().join("en_NoBreakAfterList_User.xml")
        );
    }

    fn shipped_fixture(dir: &Path) -> std::path::PathBuf {
        write_list(
            dir,
            "en_NoBreakAfterList.xml",
            r#"<NoBreakAfterList><Item>Mr.</Item><Item>Dr.</Item><Item RegEx="True">^\d+$</Item></NoBreakAfterList>"#,
        );
        dir.join("en_NoBreakAfterList.xml")
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Test re-reads the tiny files it just wrote.
    fn save_user_changes_writes_only_difference_and_leaves_shipped_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        let shipped_before = std::fs::read_to_string(&shipped).expect("reads");
        let wanted = vec![
            NoBreakAfterEntry::new("Mr.", false),
            NoBreakAfterEntry::new(r"^\d+$", true),
            NoBreakAfterEntry::new("Prof.", false),
        ];
        save_user_changes(&path_str(&shipped), wanted).expect("saves");

        assert_eq!(
            std::fs::read_to_string(&shipped).expect("reads"),
            shipped_before
        );
        let user = dir.path().join("en_NoBreakAfterList_User.xml");
        assert_eq!(
            load_items(&path_str(&user)).expect("loads"),
            vec![NoBreakAfterEntry::new("Prof.", false)]
        );
        assert_eq!(
            load_merged(&path_str(&shipped)).expect("loads"),
            vec![
                NoBreakAfterEntry::new("Mr.", false),
                NoBreakAfterEntry::new(r"^\d+$", true),
                NoBreakAfterEntry::new("Prof.", false),
            ]
        );
    }

    #[test]
    fn replacing_shipped_file_keeps_user_edits() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        // Removes "Dr." and adds "Prof." relative to the shipped file.
        save_user_changes(
            &path_str(&shipped),
            vec![
                NoBreakAfterEntry::new("Mr.", false),
                NoBreakAfterEntry::new(r"^\d+$", true),
                NoBreakAfterEntry::new("Prof.", false),
            ],
        )
        .expect("saves");

        write_list(
            dir.path(),
            "en_NoBreakAfterList.xml",
            r#"<NoBreakAfterList><Item>Mr.</Item><Item>Dr.</Item><Item>Mrs.</Item><Item RegEx="True">^\d+$</Item></NoBreakAfterList>"#,
        );
        assert_eq!(
            load_merged(&path_str(&shipped)).expect("loads"),
            vec![
                NoBreakAfterEntry::new("Mr.", false),
                NoBreakAfterEntry::new("Mrs.", false),
                NoBreakAfterEntry::new(r"^\d+$", true),
                NoBreakAfterEntry::new("Prof.", false),
            ]
        );
    }

    #[test]
    fn save_user_changes_back_to_shipped_deletes_user_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        let user = dir.path().join("en_NoBreakAfterList_User.xml");
        save_user_changes(
            &path_str(&shipped),
            vec![NoBreakAfterEntry::new("Mr.", false)],
        )
        .expect("saves");
        assert!(user.exists());

        let shipped_items = load_items(&path_str(&shipped)).expect("loads");
        save_user_changes(&path_str(&shipped), shipped_items).expect("saves");
        assert!(!user.exists());
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Test re-reads the tiny file it just wrote.
    fn regex_and_text_with_same_value_are_different_entries() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        let mut wanted = load_items(&path_str(&shipped)).expect("loads");
        wanted.push(NoBreakAfterEntry::new(r"^\d+$", false));
        save_user_changes(&path_str(&shipped), wanted).expect("saves");

        let merged = load_merged(&path_str(&shipped)).expect("loads");
        assert_eq!(
            merged.iter().filter(|entry| entry.text == r"^\d+$").count(),
            2
        );
        let user = dir.path().join("en_NoBreakAfterList_User.xml");
        let user_xml = std::fs::read_to_string(&user).expect("reads");
        assert!(user_xml.contains(r"<Item>^\d+$</Item>"));
    }

    #[test]
    fn preserve_added_items_keeps_items_missing_from_new_shipped_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        let previous = vec![
            NoBreakAfterEntry::new("Mr.", false),
            NoBreakAfterEntry::new("Dr.", false),
            NoBreakAfterEntry::new(r"^\d+$", true),
            NoBreakAfterEntry::new("Prof.", false),
            NoBreakAfterEntry::new(r"St\.", true),
        ];
        preserve_added_items(&path_str(&shipped), previous).expect("saves");

        let user = dir.path().join("en_NoBreakAfterList_User.xml");
        let user_items = load_items(&path_str(&user)).expect("loads");
        assert_eq!(
            user_items,
            vec![
                NoBreakAfterEntry::new("Prof.", false),
                NoBreakAfterEntry::new(r"St\.", true),
            ]
        );
        assert!(user_items[1].is_regex);
    }

    #[test]
    fn preserve_added_items_nothing_added_writes_no_user_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let shipped = shipped_fixture(dir.path());
        let current = load_items(&path_str(&shipped)).expect("loads");
        preserve_added_items(&path_str(&shipped), current).expect("saves");
        assert!(!dir.path().join("en_NoBreakAfterList_User.xml").exists());
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // Test re-reads the tiny file it just wrote.
    fn save_items_writes_plain_list_file_and_escapes_xml() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("xx_NoBreakAfterList.xml");
        let entries = vec![
            NoBreakAfterEntry::new("SORT OF", false),
            NoBreakAfterEntry::new("A & B <x>", false),
            NoBreakAfterEntry::new(r"\d+", true),
        ];
        save_items(&path_str(&file), entries.clone()).expect("saves");
        assert_eq!(load_items(&path_str(&file)).expect("loads"), entries);

        let content = std::fs::read_to_string(&file).expect("reads");
        assert!(content.contains("<NoBreakAfterList>"));
        assert!(content.contains(r#"<Item RegEx="True">\d+</Item>"#));
        assert!(content.contains("<Item>A &amp; B &lt;x&gt;</Item>"));

        let empty = dir.path().join("yy_NoBreakAfterList.xml");
        save_items(&path_str(&empty), Vec::new()).expect("saves");
        assert!(load_items(&path_str(&empty)).expect("loads").is_empty());
    }

    #[test]
    fn can_break_rejects_non_break_characters() {
        assert!(!can_break("Hello world", 1, "en", None));
        assert!(!can_break("Hello world", 99, "en", None));
    }

    #[test]
    fn can_break_allows_ordinary_breaks() {
        assert!(can_break("Hello world", 5, "en", None));
        assert!(can_break("Hello world", 5, "fr", None));
    }

    #[test]
    fn can_break_blocks_mr_and_dr_without_a_list() {
        assert!(!can_break("Hello mr. world", 9, "en", None));
        assert!(!can_break("Hello dr. world", 9, "en", None));
    }

    #[test]
    fn can_break_blocks_dialog_markers_after_head() {
        assert!(!can_break("What? - now", 7, "en", None));
        assert!(!can_break("What! - now", 7, "en", None));
        assert!(!can_break("What. - now", 7, "en", None));
    }

    #[test]
    fn can_break_blocks_french_break_before_question() {
        assert!(!can_break("a b ? c", 3, "fr", None));
        assert!(can_break("a b ? c", 3, "en", None));
    }

    #[test]
    fn can_break_list_mode_blocks_matching_items() {
        let info = NoBreakAfterListInfo::from_entries(vec![NoBreakAfterEntry::new("Dr.", false)])
            .expect("info");
        assert!(!can_break("Hello Dr. world", 9, "en", Some(&info)));
        assert!(can_break("Hello Dr. world", 5, "en", Some(&info)));
        let regex_info =
            NoBreakAfterListInfo::from_entries(vec![NoBreakAfterEntry::new(r"\bword$", true)])
                .expect("info");
        assert!(!can_break("the word end", 8, "en", Some(&regex_info)));
    }

    #[test]
    fn can_break_list_mode_blocks_multi_word_phrases() {
        let info =
            NoBreakAfterListInfo::from_entries(vec![NoBreakAfterEntry::new("SORT OF", false)])
                .expect("info");
        // Byte 11 is the space between "SORT" and "OF": the head does not end
        // with the phrase, only the multi-word pass up to the next space does.
        assert_eq!(&"HE WAS SORT OF WEIRD"[11..12], " ");
        assert!(!can_break("HE WAS SORT OF WEIRD", 11, "en", Some(&info)));
        // A break before the phrase's first word is still allowed.
        assert!(can_break("HE WAS SORT OF WEIRD", 6, "en", Some(&info)));
    }

    #[test]
    fn can_break_rejects_non_boundary_and_empty_language_list_is_empty() {
        // 'é' is two bytes, so byte 1 is not a character boundary.
        assert!(!can_break("é x", 1, "en", None));

        let dir = tempfile::tempdir().expect("temp dir");
        let info = no_break_after_list_info(dir.path(), "").expect("info");
        assert!(info.items.is_empty());
        assert!(!info.has_regex);
        assert!(info.multi_word_items.is_none());
    }

    #[test]
    fn can_break_list_mode_skips_legacy_mr_rules() {
        assert!(!can_break("Hello mr. world", 9, "en", None));
        assert!(can_break(
            "Hello mr. world",
            9,
            "en",
            Some(&NoBreakAfterListInfo::empty())
        ));
    }
}
