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
            files: self
                .reports
                .iter()
                .map(|report| SpellCheckFileJson {
                    path: &report.path,
                    issue_count: report.issues.len(),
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
                continue;
            }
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
    files: Vec<SpellCheckFileJson<'a>>,
}

#[derive(Debug, Serialize)]
struct SpellCheckFileJson<'a> {
    path: &'a str,
    #[serde(rename = "issueCount")]
    issue_count: usize,
    issues: &'a [SpellCheckIssue],
}

/// Build the checker: resolve the backend, prove it can judge a word, then
/// load the language lists when a folder was supplied.
fn build_checker(options: &SpellCheckOptions) -> Result<SpellChecker, CliError> {
    if options.language.trim().is_empty() {
        return Err(CliError::Usage(
            "spell checking requires a language code (for example en_US)".to_string(),
        ));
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
    let config =
        SpellCheckConfig::new().with_treat_in_apostrophe_as_ing(options.treat_in_apostrophe_as_ing);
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
        for (index, paragraph) in subtitle.paragraphs.iter().enumerate() {
            let misspelled = checker
                .find_misspelled_words(&paragraph.text)
                .map_err(CliError::SpellCheck)?;
            for word in misspelled {
                issues.push(SpellCheckIssue {
                    paragraph_number: index + 1,
                    word: word.text,
                    index: word.index,
                    suggestions: Vec::new(),
                });
            }
        }
        if !issues.is_empty() {
            let words: Vec<String> = issues.iter().map(|issue| issue.word.clone()).collect();
            let suggestions = checker
                .get_suggestions_batch(&words)
                .map_err(CliError::SpellCheck)?;
            for (issue, list) in issues.iter_mut().zip(suggestions) {
                issue.suggestions = list;
            }
        }
        reports.push(SpellCheckReport { path: file, issues });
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
                },
                SpellCheckReport {
                    path: "b.srt".to_string(),
                    issues: vec![SpellCheckIssue {
                        paragraph_number: 2,
                        word: "Helo".to_string(),
                        index: 4,
                        suggestions: vec!["Hello".to_string()],
                    }],
                },
            ],
        };
        assert_eq!(summary.clean_files(), 1);
        assert_eq!(summary.total_issues(), 1);
        assert!(summary.has_issues());
        let json = summary.render_json().expect("json serializes");
        let value: serde_json::Value = serde_json::from_str(&json).expect("json parses");
        assert_eq!(value["totalFiles"], 2);
        assert_eq!(value["cleanFiles"], 1);
        assert_eq!(value["totalIssues"], 1);
        assert_eq!(value["files"][1]["issueCount"], 1);
        assert_eq!(value["files"][1]["issues"][0]["paragraphNumber"], 2);
        assert_eq!(value["files"][1]["issues"][0]["word"], "Helo");
        assert_eq!(value["files"][1]["issues"][0]["index"], 4);
        assert_eq!(value["files"][1]["issues"][0]["suggestions"][0], "Hello");
        let text = summary.render_text();
        assert!(text.contains("✓ a.srt (clean)"), "{text}");
        assert!(text.contains("⚠ b.srt (1 issues)"), "{text}");
        assert!(text.contains("1 issue(s) across 2 file(s)."), "{text}");
    }

    #[test]
    fn empty_summary_is_clean() {
        let summary = SpellCheckSummary {
            reports: Vec::new(),
        };
        assert_eq!(summary.total_issues(), 0);
        assert_eq!(summary.clean_files(), 0);
        assert!(!summary.has_issues());
        assert!(summary.render_text().contains("All 0 file(s) clean."));
    }
}
