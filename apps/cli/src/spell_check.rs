//! CLI spell checking built on the `spellcheck` crate.
//!
//! The checker engine is the port of the C# spell-check manager
//! (`SpellCheckWordLists`, `SpellChecker`, name lists, user dictionaries and
//! abbreviations). Dictionary answers come from a local external checker
//! (`enchant-2`, `hunspell` or `aspell` in ispell pipe mode); no dictionary
//! data is bundled and no network service is used. A missing backend or a
//! dictionary the tool cannot load is an error, never a silently clean file.

use std::path::{Path, PathBuf};

use serde::Serialize;
use spellcheck::{
    IspellBackend, SpellCheckConfig, SpellCheckError, SpellChecker, find_system_backend,
};

use crate::CliError;

/// Options for one spell-check run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellCheckOptions {
    /// Dictionary code such as `en_US`; also names the word and name lists.
    pub language: String,
    /// Folder holding `<code>_se.xml`, name, abbreviation and user lists.
    pub dictionary_folder: Option<PathBuf>,
    /// External ispell-compatible executable; `None` looks on `PATH`.
    pub spell_binary: Option<PathBuf>,
    /// Accept English words spelled with a dropped `g` (`runnin'`).
    pub treat_in_apostrophe_as_ing: bool,
    /// Session-only `FROM=TO` pairs applied while scanning, never written to
    /// `<language>_UseAlways.xml`.
    pub change_all: Vec<(String, String)>,
    /// Ignore the persisted `<language>_UseAlways.xml` list even when a
    /// dictionary folder is supplied.
    pub no_use_always: bool,
}

/// One misspelled word in a subtitle file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpellCheckIssue {
    /// 1-based paragraph number.
    #[serde(rename = "paragraphNumber")]
    pub paragraph_number: usize,
    /// The word as it appears in the text.
    pub word: String,
    /// Character index of the word in the paragraph text.
    pub index: usize,
    /// Dictionary suggestions, already filtered and capped.
    pub suggestions: Vec<String>,
}

/// All findings for one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpellCheckReport {
    /// The path as the pattern expansion produced it.
    pub path: String,
    /// Misspellings in paragraph and word order.
    pub issues: Vec<SpellCheckIssue>,
    /// Automatic use-always replacements applied while scanning; the file
    /// itself is not rewritten.
    pub replacements: usize,
}

impl SpellCheckReport {
    /// True when the file has no misspellings.
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }
}

/// The outcome of checking every matched file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellCheckSummary {
    /// One report per file, in input order.
    pub reports: Vec<SpellCheckReport>,
}

impl SpellCheckSummary {
    /// Total misspelled words across all files.
    pub fn total_issues(&self) -> usize {
        self.reports.iter().map(|report| report.issues.len()).sum()
    }

    /// Number of files with no misspellings.
    pub fn clean_files(&self) -> usize {
        self.reports
            .iter()
            .filter(|report| report.is_clean())
            .count()
    }

    /// Total automatic use-always replacements across all files.
    pub fn total_replacements(&self) -> usize {
        self.reports.iter().map(|report| report.replacements).sum()
    }

    /// True when at least one word was flagged.
    pub fn has_issues(&self) -> bool {
        self.total_issues() > 0
    }

    /// Render the summary as camelCase, indented JSON like the lint report.
    pub fn render_json(&self) -> Result<String, CliError> {
        let payload = SpellCheckPayload {
            total_files: self.reports.len(),
            clean_files: self.clean_files(),
            total_issues: self.total_issues(),
            total_replacements: self.total_replacements(),
            files: self
                .reports
                .iter()
                .map(|report| SpellCheckFileJson {
                    path: &report.path,
                    issue_count: report.issues.len(),
                    replacements: report.replacements,
                    issues: &report.issues,
                })
                .collect(),
        };
        serde_json::to_string_pretty(&payload).map_err(|error| CliError::Json(error.to_string()))
    }

    /// Render the summary as plain text.
    pub fn render_text(&self) -> String {
        let mut output = String::new();
        for report in &self.reports {
            if report.is_clean() {
                output.push_str(&format!("✓ {} (clean)\n", report.path));
            } else {
                output.push_str(&format!(
                    "⚠ {} ({} issues)\n",
                    report.path,
                    report.issues.len()
                ));
                output.push_str("  #   Word                 Index  Suggestions\n");
                for issue in &report.issues {
                    output.push_str(&format!(
                        "  {:<3} {:<20} {:<6} {}\n",
                        issue.paragraph_number,
                        issue.word,
                        issue.index,
                        issue.suggestions.join(", ")
                    ));
                }
            }
            if report.replacements > 0 {
                output.push_str(&format!(
                    "  {} automatic use-always replacement(s)\n",
                    report.replacements
                ));
            }
        }
        let total = self.total_issues();
        output.push('\n');
        if total == 0 {
            output.push_str(&format!("All {} file(s) clean.\n", self.reports.len()));
        } else {
            output.push_str(&format!(
                "{total} issue(s) across {} file(s).\n",
                self.reports.len()
            ));
        }
        let replacements = self.total_replacements();
        if replacements > 0 {
            output.push_str(&format!(
                "{replacements} automatic use-always replacement(s) applied.\n"
            ));
        }
        output
    }
}

#[derive(Debug, Serialize)]
struct SpellCheckPayload<'a> {
    #[serde(rename = "totalFiles")]
    total_files: usize,
    #[serde(rename = "cleanFiles")]
    clean_files: usize,
    #[serde(rename = "totalIssues")]
    total_issues: usize,
    #[serde(rename = "totalReplacements")]
    total_replacements: usize,
    files: Vec<SpellCheckFileJson<'a>>,
}

#[derive(Debug, Serialize)]
struct SpellCheckFileJson<'a> {
    path: &'a str,
    #[serde(rename = "issueCount")]
    issue_count: usize,
    replacements: usize,
    issues: &'a [SpellCheckIssue],
}

/// Validate one `FROM=TO` pair, trimming both sides; `raw` names the value in
/// the error message so a bad flag value is recognisable.
fn checked_change_all_pair(from: &str, to: &str, raw: &str) -> Result<(String, String), CliError> {
    let from = from.trim();
    let to = to.trim();
    if from.is_empty() || to.is_empty() {
        return Err(CliError::Usage(format!(
            "invalid --change-all value \"{raw}\": expected FROM=TO"
        )));
    }
    if from == to {
        return Err(CliError::Usage(format!(
            "invalid --change-all value \"{raw}\": FROM and TO must differ"
        )));
    }
    Ok((from.to_string(), to.to_string()))
}

/// Parse one `FROM=TO` session pair given on the command line.
///
/// The first `=` splits the pair, both sides are trimmed, and an empty side or
/// an equal pair is rejected.
pub fn parse_change_all_pair(value: &str) -> Result<(String, String), CliError> {
    let Some((from, to)) = value.split_once('=') else {
        return Err(CliError::Usage(format!(
            "invalid --change-all value \"{value}\": expected FROM=TO"
        )));
    };
    checked_change_all_pair(from, to, value)
}

/// Build the checker: resolve the backend, prove it can judge a word, then
/// load the language lists when a folder was supplied.
fn build_checker(options: &SpellCheckOptions) -> Result<SpellChecker, CliError> {
    if options.language.trim().is_empty() {
        return Err(CliError::Usage(
            "spell checking requires a language code (for example en_US)".to_string(),
        ));
    }
    for (from, to) in &options.change_all {
        checked_change_all_pair(from, to, &format!("{from}={to}"))?;
    }
    let binary = match &options.spell_binary {
        Some(binary) => binary.clone(),
        None => find_system_backend().ok_or_else(|| {
            CliError::Usage(
                "no spell checker found on PATH (looked for enchant-2, hunspell, aspell); pass --spell-binary"
                    .to_string(),
            )
        })?,
    };
    if !binary.is_file() {
        return Err(CliError::Usage(format!(
            "spell checker {} is not a file",
            binary.display()
        )));
    }
    let backend = IspellBackend::new(&binary, options.language.clone());
    // A missing dictionary or a broken tool must fail here, not produce an
    // empty batch and a falsely clean file.
    backend
        .check_words(&["hello".to_string()])
        .map_err(CliError::SpellCheck)?;
    let config = SpellCheckConfig::new()
        .with_treat_in_apostrophe_as_ing(options.treat_in_apostrophe_as_ing)
        .with_remember_use_always_list(!options.no_use_always);
    let mut checker = SpellChecker::with_config(Box::new(backend), config);
    if let Some(folder) = &options.dictionary_folder {
        if !folder.is_dir() {
            return Err(CliError::Usage(format!(
                "dictionary folder {} is not a directory",
                folder.display()
            )));
        }
        checker
            .load_language(folder, &options.language)
            .map_err(CliError::SpellCheck)?;
    } else {
        checker.set_language_name(&options.language);
    }
    // Session pairs join the change-all map after the persisted list, so a
    // duplicate key keeps the first entry (first wins, silently).
    for (from, to) in &options.change_all {
        checker.add_session_change_all_word(from, to);
    }
    Ok(checker)
}

/// Spell-check every file matching `patterns`.
///
/// The whole run fails (no partial report) when the backend, the language
/// lists or any matched subtitle file cannot be loaded.
pub fn spell_check_files(
    patterns: &[String],
    options: &SpellCheckOptions,
) -> Result<SpellCheckSummary, CliError> {
    let files = crate::lint::expand_patterns(patterns);
    if files.is_empty() {
        return Err(CliError::Usage("No files matched.".to_string()));
    }
    let checker = build_checker(options)?;
    let mut loaded = Vec::with_capacity(files.len());
    for file in &files {
        let loaded_subtitle = crate::load(Path::new(file))?;
        loaded.push((file.clone(), loaded_subtitle.subtitle));
    }

    let mut reports = Vec::with_capacity(loaded.len());
    for (file, subtitle) in loaded {
        let texts: Vec<&str> = subtitle
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        checker
            .prefetch_texts(&texts)
            .map_err(CliError::SpellCheck)?;
        let mut issues = Vec::new();
        let mut report_replacements = 0usize;
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let mut current = paragraph.text.clone();
            let mut cursor = 0usize;
            let mut replacements = 0usize;
            loop {
                let scan = checker
                    .scan_paragraph(&current, cursor)
                    .map_err(CliError::SpellCheck)?;
                replacements += scan.replaced;
                current = scan.text;
                let Some(issue) = scan.issue else {
                    break;
                };
                issues.push(SpellCheckIssue {
                    paragraph_number: index + 1,
                    word: issue.word.text,
                    index: issue.word.index,
                    suggestions: issue.suggestions,
                });
                cursor = issue.word_index + 1;
            }
            report_replacements += replacements;
        }
        reports.push(SpellCheckReport {
            path: file,
            issues,
            replacements: report_replacements,
        });
    }
    Ok(SpellCheckSummary { reports })
}

/// Format a spell-check error for callers that do not use [`CliError`].
pub fn spell_error_message(error: &SpellCheckError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_counts_and_json_shape() {
        let summary = SpellCheckSummary {
            reports: vec![
                SpellCheckReport {
                    path: "a.srt".to_string(),
                    issues: Vec::new(),
                    replacements: 2,
                },
                SpellCheckReport {
                    path: "b.srt".to_string(),
                    issues: vec![SpellCheckIssue {
                        paragraph_number: 2,
                        word: "Helo".to_string(),
                        index: 4,
                        suggestions: vec!["Hello".to_string()],
                    }],
                    replacements: 0,
                },
            ],
        };
        assert_eq!(summary.clean_files(), 1);
        assert_eq!(summary.total_issues(), 1);
        assert_eq!(summary.total_replacements(), 2);
        assert!(summary.has_issues());
        let json = summary.render_json().expect("json serializes");
        let value: serde_json::Value = serde_json::from_str(&json).expect("json parses");
        assert_eq!(value["totalFiles"], 2);
        assert_eq!(value["cleanFiles"], 1);
        assert_eq!(value["totalIssues"], 1);
        assert_eq!(value["totalReplacements"], 2);
        assert_eq!(value["files"][0]["replacements"], 2);
        assert_eq!(value["files"][1]["replacements"], 0);
        assert_eq!(value["files"][1]["issueCount"], 1);
        assert_eq!(value["files"][1]["issues"][0]["paragraphNumber"], 2);
        assert_eq!(value["files"][1]["issues"][0]["word"], "Helo");
        assert_eq!(value["files"][1]["issues"][0]["index"], 4);
        assert_eq!(value["files"][1]["issues"][0]["suggestions"][0], "Hello");
        let text = summary.render_text();
        assert!(text.contains("✓ a.srt (clean)"), "{text}");
        assert!(
            text.contains("  2 automatic use-always replacement(s)\n"),
            "{text}"
        );
        assert!(text.contains("⚠ b.srt (1 issues)"), "{text}");
        assert!(text.contains("1 issue(s) across 2 file(s)."), "{text}");
        assert!(
            text.contains("2 automatic use-always replacement(s) applied.\n"),
            "{text}"
        );
    }

    #[test]
    fn empty_summary_is_clean() {
        let summary = SpellCheckSummary {
            reports: Vec::new(),
        };
        assert_eq!(summary.total_issues(), 0);
        assert_eq!(summary.clean_files(), 0);
        assert_eq!(summary.total_replacements(), 0);
        assert!(!summary.has_issues());
        assert!(summary.render_text().contains("All 0 file(s) clean."));
        assert!(
            !summary
                .render_text()
                .contains("automatic use-always replacement"),
            "{}",
            summary.render_text()
        );
    }

    #[test]
    fn parse_change_all_pair_accepts_and_rejects_values() {
        assert_eq!(
            parse_change_all_pair("teh=the").expect("a plain pair"),
            ("teh".to_string(), "the".to_string())
        );
        assert_eq!(
            parse_change_all_pair(" teh = the ").expect("a spaced pair"),
            ("teh".to_string(), "the".to_string())
        );
        for invalid in ["nope", "=the", "teh="] {
            let error = parse_change_all_pair(invalid).expect_err("an invalid pair");
            let message = error.to_string();
            assert!(message.contains("expected FROM=TO"), "{message}");
            assert!(message.contains(invalid), "{message}");
        }
        let error = parse_change_all_pair("same=same").expect_err("an equal pair");
        let message = error.to_string();
        assert!(message.contains("FROM and TO must differ"), "{message}");
        assert!(message.contains("same=same"), "{message}");
    }

    #[test]
    fn build_checker_rejects_directly_built_invalid_pairs() {
        let invalid = SpellCheckOptions {
            language: "en_US".to_string(),
            dictionary_folder: None,
            spell_binary: None,
            treat_in_apostrophe_as_ing: false,
            change_all: vec![(String::new(), "the".to_string())],
            no_use_always: false,
        };
        let Err(error) = build_checker(&invalid) else {
            panic!("an empty side is refused");
        };
        assert!(matches!(error, CliError::Usage(_)), "{error:?}");
        assert!(error.to_string().contains("expected FROM=TO"), "{error}");

        let equal = SpellCheckOptions {
            change_all: vec![("same".to_string(), " same ".to_string())],
            ..invalid
        };
        let Err(error) = build_checker(&equal) else {
            panic!("an equal pair is refused");
        };
        assert!(
            error.to_string().contains("FROM and TO must differ"),
            "{error}"
        );
    }
}
