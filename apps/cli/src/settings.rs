//! Lenient settings loading for `--settings`.
//!
//! Mirrors the C# `SeConvSettings` and its `JsonOptions`: `//` and `/* */`
//! comments outside strings, trailing commas, case-insensitive camelCase keys,
//! nullable properties, and unknown-key reporting.
//!
//! Only the keys the Rust CLI consumes are applied (the `general.*` lint
//! thresholds and `general.currentFrameRate`, the source rate for
//! `convert --target-fps` when `--fps` is absent). Every other recognised key
//! is accepted but not acted on, and
//! any key this build does not recognise is collected as a dotted path with its
//! original spelling so the CLI can warn about typos instead of silently
//! producing default output (upstream issue #12437).
//!
//! `--profile NAME` overlays the named `profiles.<name>` body on top of the
//! base `general.*` thresholds, as the C# `ApplyToLibSe(profileName)` does;
//! an unknown profile name fails with the C# message naming the available
//! profiles. Profile names are matched exactly (the C# `Dictionary<string, T>`
//! lookup is case-sensitive).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value};

use crate::lint::LintThresholds;

/// The most bytes a settings file may hold, so a huge file cannot cause an
/// unbounded allocation.
const MAX_SETTINGS_BYTES: u64 = 1 << 20; // 1 MiB

/// Canonical (camelCase) key names recognised at the top level.
const TOP_LEVEL_KEYS: &[&str] = &[
    "general",
    "tools",
    "removeTextForHearingImpaired",
    "exportImages",
    "profiles",
];

/// Canonical keys of the `general` section (mirrors `GeneralSection`).
const GENERAL_KEYS: &[&str] = &[
    "subtitleLineMaximumLength",
    "subtitleMinimumDisplayMilliseconds",
    "subtitleMaximumDisplayMilliseconds",
    "currentFrameRate",
    "defaultFrameRate",
    "minimumMillisecondsBetweenLines",
    "maxNumberOfLines",
    "mergeLinesShorterThan",
    "subtitleMaximumCharactersPerSeconds",
    "subtitleOptimalCharactersPerSeconds",
    "subtitleMaximumWordsPerMinute",
    "dialogStyle",
    "continuationStyle",
];

/// Canonical keys of the `tools` section (mirrors `ToolsSection`).
const TOOLS_KEYS: &[&str] = &[
    "mergeShortLinesMaxGap",
    "mergeShortLinesOnlyContinuous",
    "llamaCppPrompt",
    "ollamaPrompt",
    "lmStudioPrompt",
    "ocrUseWordSplitList",
    "llamaCppAdvanced",
];

/// Canonical keys of `tools.llamaCppAdvanced` (mirrors `LlamaCppAdvancedSection`).
const LLAMA_CPP_ADVANCED_KEYS: &[&str] = &[
    "batchSize",
    "historyPairs",
    "followingLines",
    "maxContextCharacters",
    "wholeSubtitleAsContext",
    "synopsis",
    "glossary",
    "formality",
    "keepLineBreaks",
    "requestJson",
    "prompt",
    "temperature",
    "topP",
    "topK",
    "repeatPenalty",
    "maxTokens",
    "contextSize",
    "serverArguments",
    "serverArgumentsOnly",
];

/// Canonical keys of the `removeTextForHearingImpaired` section
/// (mirrors `RemoveHiSection`).
const REMOVE_HI_KEYS: &[&str] = &[
    "removeTextBetweenBrackets",
    "removeTextBetweenParentheses",
    "removeTextBetweenCurlyBrackets",
    "removeTextBetweenQuestionMarks",
    "removeTextBetweenCustom",
    "removeTextBetweenCustomBefore",
    "removeTextBetweenCustomAfter",
    "removeTextBetweenOnlySeparateLines",
    "removeTextBeforeColon",
    "removeTextBeforeColonOnlyIfUppercase",
    "removeTextBeforeColonOnlyOnSeparateLine",
    "removeInterjections",
    "removeInterjectionsOnlyOnSeparateLine",
    "removeIfContains",
    "removeIfAllUppercase",
    "removeIfContainsText",
    "removeIfOnlyMusicSymbols",
];

/// Canonical keys of the `exportImages` section (mirrors `ExportImagesSection`).
const EXPORT_IMAGES_KEYS: &[&str] = &[
    "fontName",
    "fontSize",
    "fontColor",
    "isBold",
    "outlineColor",
    "outlineWidth",
    "shadowColor",
    "shadowWidth",
    "backgroundColor",
    "backgroundCornerRadius",
    "boxType",
    "boxPaddingLeft",
    "boxPaddingRight",
    "boxPaddingTop",
    "boxPaddingBottom",
    "lineSpacingPercent",
    "isFullFrame",
    "useAssaStyles",
    "fullFrameBackgroundColor",
    "mode3D",
    "depth3D",
    "alignment",
    "contentAlignment",
    "bottomTopMargin",
    "leftRightMargin",
];

/// A loaded settings file: the lint thresholds it overlays and any keys it
/// uses that this build does not recognise.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// Lint thresholds with the `general.*` overrides applied; anything the
    /// file leaves unset keeps [`LintThresholds::default`].
    pub lint_thresholds: LintThresholds,
    /// `general.currentFrameRate` when set: the source frame rate for
    /// `convert --target-fps` when `--fps` is absent.
    pub current_frame_rate: Option<f64>,
    /// Dotted unknown-key paths with original spelling, in deterministic order.
    pub unknown_keys: Vec<String>,
}

/// An error while loading a `--settings` file.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The file does not exist.
    #[error("Settings file not found: {path}")]
    NotFound {
        /// The path that was not found.
        path: String,
    },
    /// The file is empty, only whitespace, or JSON `null`.
    #[error("Settings file is empty or null: {path}")]
    Empty {
        /// The path that was empty.
        path: String,
    },
    /// The file could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The path that failed.
        path: String,
        /// The operating-system error.
        source: std::io::Error,
    },
    /// The file is larger than the 1 MiB settings size cap.
    #[error("settings file is larger than {limit} bytes")]
    TooLarge {
        /// The byte cap.
        limit: u64,
    },
    /// The file is not valid lenient JSON.
    #[error("failed to parse settings JSON: {detail}")]
    Parse {
        /// A human-readable parse detail.
        detail: String,
    },
    /// The top-level JSON value is not an object.
    #[error("top-level of settings file must be a JSON object")]
    TopLevelNotObject,
    /// A recognised key holds a value of the wrong type or out of range.
    #[error("settings key '{key}' {detail}")]
    Field {
        /// The key with the problem (original spelling).
        key: String,
        /// What was wrong with the value.
        detail: String,
    },
    /// `--profile` named a profile the settings file does not define.
    #[error("Profile '{name}' not found in settings. Available: {available}")]
    ProfileNotFound {
        /// The requested profile name.
        name: String,
        /// The defined profile names, or `(none defined)`.
        available: String,
    },
}

/// Load and parse the settings file at `path` without a profile overlay.
pub fn load_settings(path: &Path) -> Result<Settings, SettingsError> {
    load_settings_for_profile(path, None)
}

/// Load and parse the settings file at `path`, overlaying the named
/// `profiles.<name>` body on top of the base `general.*` thresholds when
/// `profile` is `Some`.
///
/// Missing file, empty/null JSON, read failures, size cap, parse failures,
/// unknown profile names and wrongly-typed or out-of-range consumed thresholds
/// all produce an error the CLI reports as
/// `error: Loading --settings file: <detail>` and exits 2.
pub fn load_settings_for_profile(
    path: &Path,
    profile: Option<&str>,
) -> Result<Settings, SettingsError> {
    let path_str = path.to_string_lossy().to_string();

    let mut file = File::open(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SettingsError::NotFound {
                path: path_str.clone(),
            }
        } else {
            SettingsError::Io {
                path: path_str.clone(),
                source: error,
            }
        }
    })?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer).map_err(|error| SettingsError::Io {
            path: path_str.clone(),
            source: error,
        })?;
        if read == 0 {
            break;
        }
        if bytes.len() as u64 + read as u64 > MAX_SETTINGS_BYTES {
            return Err(SettingsError::TooLarge {
                limit: MAX_SETTINGS_BYTES,
            });
        }
        bytes.extend_from_slice(&buffer[..read]);
    }

    let text = String::from_utf8(bytes).map_err(|error| SettingsError::Parse {
        detail: format!("file is not UTF-8: {error}"),
    })?;
    // A UTF-8 BOM is common for files saved on Windows; the C# JSON reader
    // ignores it, so strip it before parsing.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.trim().is_empty() {
        return Err(SettingsError::Empty { path: path_str });
    }

    let value =
        parse_lenient_json(text.trim()).map_err(|detail| SettingsError::Parse { detail })?;
    if value.is_null() {
        return Err(SettingsError::Empty { path: path_str });
    }
    let Value::Object(map) = value else {
        return Err(SettingsError::TopLevelNotObject);
    };

    let mut settings = Settings::default();
    walk_object(
        &map,
        "",
        Scope::Root {
            apply_thresholds: true,
        },
        &mut settings,
    )?;

    if let Some(profile_name) = profile {
        let profiles = map
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("profiles"))
            .map(|(_, value)| value)
            .filter(|value| !value.is_null())
            .and_then(Value::as_object);
        let available = match profiles {
            Some(profiles) if !profiles.is_empty() => {
                profiles.keys().cloned().collect::<Vec<_>>().join(", ")
            }
            _ => "(none defined)".to_string(),
        };
        let Some(profile_value) = profiles.and_then(|profiles| profiles.get(profile_name)) else {
            return Err(SettingsError::ProfileNotFound {
                name: profile_name.to_string(),
                available,
            });
        };
        if !profile_value.is_null() {
            let profile_map = as_object(profile_value, profile_name)?;
            // Second walk: the base thresholds are already in `settings`, so
            // only the profile's own keys overwrite them (C#
            // `ApplyBaseSections` runs base first, then `profile.ApplyBaseSections`).
            // Unknown keys were already collected by the first walk (which
            // visits every profile regardless of the selection), so the
            // overlay walk discards its own copy.
            let mut overlay = Settings {
                lint_thresholds: settings.lint_thresholds,
                current_frame_rate: settings.current_frame_rate,
                unknown_keys: Vec::new(),
            };
            walk_object(
                profile_map,
                &format!("profiles.{profile_name}."),
                Scope::Root {
                    apply_thresholds: true,
                },
                &mut overlay,
            )?;
            settings.lint_thresholds = overlay.lint_thresholds;
            settings.current_frame_rate = overlay.current_frame_rate;
        }
    }
    Ok(settings)
}

/// Which part of the settings schema an object is being walked as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// The top level, or a profile body (which is itself a full settings object).
    Root { apply_thresholds: bool },
    /// `general` (or a profile's `general`).
    General { apply_thresholds: bool },
    /// `tools`.
    Tools,
    /// `tools.llamaCppAdvanced`.
    LlamaCppAdvanced,
    /// `removeTextForHearingImpaired`.
    RemoveHi,
    /// `exportImages`.
    ExportImages,
}

/// The canonical keys recognised in each schema scope.
fn scope_keys(scope: Scope) -> &'static [&'static str] {
    match scope {
        Scope::Root { .. } => TOP_LEVEL_KEYS,
        Scope::General { .. } => GENERAL_KEYS,
        Scope::Tools => TOOLS_KEYS,
        Scope::LlamaCppAdvanced => LLAMA_CPP_ADVANCED_KEYS,
        Scope::RemoveHi => REMOVE_HI_KEYS,
        Scope::ExportImages => EXPORT_IMAGES_KEYS,
    }
}

/// Parse lenient JSON (`//` and `/* */` comments, trailing commas) into a
/// [`Value`].
fn parse_lenient_json(input: &str) -> Result<Value, String> {
    let mut parser = LenientParser::new(input);
    let value = parser.parse_value()?;
    parser.skip_ws_and_comments()?;
    if parser.pos != parser.input.len() {
        return Err("trailing data after JSON value".to_string());
    }
    Ok(value)
}

/// Recognise known keys and collect unknown ones, walking a JSON object whose
/// keys are matched case-insensitively against the canonical names for its
/// schema scope. `prefix` is the dotted path already accumulated (with a
/// trailing dot for nested objects).
///
/// Unknown keys are collected in a deterministic order that mirrors the C#
/// `SeConvSettings.GetUnknownKeys`: the unknown keys at this level first, then
/// the nested sections in their fixed schema order (`general`, `tools`,
/// `tools.llamaCppAdvanced`, `removeTextForHearingImpaired`, `exportImages`,
/// `profiles`).
fn walk_object(
    map: &Map<String, Value>,
    prefix: &str,
    scope: Scope,
    settings: &mut Settings,
) -> Result<(), SettingsError> {
    let known = scope_keys(scope);

    // Unknown keys at this level, before recursing into known sections.
    for key in map.keys() {
        if !known.iter().any(|name| name.eq_ignore_ascii_case(key)) {
            settings.unknown_keys.push(format!("{prefix}{key}"));
        }
    }

    match scope {
        Scope::Root { apply_thresholds } => {
            for section in [
                "general",
                "tools",
                "removeTextForHearingImpaired",
                "exportImages",
                "profiles",
            ] {
                let Some((key, value)) = map
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(section))
                else {
                    continue;
                };
                if value.is_null() {
                    // `null` for a known section means absent.
                    continue;
                }
                let sub_map = as_object(value, key)?;
                match section {
                    "general" => walk_object(
                        sub_map,
                        &format!("{prefix}general."),
                        Scope::General { apply_thresholds },
                        settings,
                    )?,
                    "tools" => {
                        walk_object(sub_map, &format!("{prefix}tools."), Scope::Tools, settings)?
                    }
                    "removeTextForHearingImpaired" => walk_object(
                        sub_map,
                        &format!("{prefix}removeTextForHearingImpaired."),
                        Scope::RemoveHi,
                        settings,
                    )?,
                    "exportImages" => walk_object(
                        sub_map,
                        &format!("{prefix}exportImages."),
                        Scope::ExportImages,
                        settings,
                    )?,
                    "profiles" => {
                        for (name, profile) in sub_map {
                            if profile.is_null() {
                                continue;
                            }
                            let profile_map = as_object(profile, name)?;
                            // Every profile body is walked for unknown keys
                            // here (C# `CollectUnknownKeys` visits all
                            // profiles); the selected profile's thresholds
                            // are applied by a second walk in
                            // `load_settings_for_profile`.
                            walk_object(
                                profile_map,
                                &format!("{prefix}profiles.{name}."),
                                Scope::Root {
                                    apply_thresholds: false,
                                },
                                settings,
                            )?;
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        Scope::General { apply_thresholds } => {
            for (key, value) in map {
                if value.is_null() {
                    // `null` for a known property means absent (upstream properties are nullable).
                    continue;
                }
                let Some(canonical) = known.iter().find(|name| name.eq_ignore_ascii_case(key))
                else {
                    continue;
                };
                match *canonical {
                    // Values are parsed and validated even when this walk only
                    // collects unknown keys (unselected profiles), because the C#
                    // typed deserialiser rejects a bad value in any profile.
                    "subtitleLineMaximumLength" => {
                        let value = parse_int_ge1(value, key)?;
                        if apply_thresholds {
                            settings.lint_thresholds.max_line_length = value;
                        }
                    }
                    "maxNumberOfLines" => {
                        let value = parse_int_ge1(value, key)?;
                        if apply_thresholds {
                            settings.lint_thresholds.max_lines = value;
                        }
                    }
                    "subtitleMinimumDisplayMilliseconds" => {
                        let value = parse_int_ge0(value, key)?;
                        if apply_thresholds {
                            settings.lint_thresholds.min_display_ms = value;
                        }
                    }
                    "subtitleMaximumDisplayMilliseconds" => {
                        let value = parse_int_ge0(value, key)?;
                        if apply_thresholds {
                            settings.lint_thresholds.max_display_ms = value;
                        }
                    }
                    "minimumMillisecondsBetweenLines" => {
                        let value = parse_int_ge0(value, key)?;
                        if apply_thresholds {
                            settings.lint_thresholds.min_gap_ms = value;
                        }
                    }
                    "currentFrameRate" => {
                        let value = parse_double_gt0(value, key)?;
                        if apply_thresholds {
                            settings.current_frame_rate = Some(value);
                        }
                    }
                    // Known but not consumed by the Rust CLI yet: accepted, no
                    // warning.
                    _ => {}
                }
            }
        }
        Scope::Tools => {
            if let Some((key, value)) = map
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("llamaCppAdvanced"))
                && !value.is_null()
            {
                let sub_map = as_object(value, key)?;
                walk_object(
                    sub_map,
                    &format!("{prefix}llamaCppAdvanced."),
                    Scope::LlamaCppAdvanced,
                    settings,
                )?;
            }
        }
        // Other known-but-unconsumed sections: keys are validated against the
        // schema above; their values do not affect the CLI yet.
        Scope::LlamaCppAdvanced | Scope::RemoveHi | Scope::ExportImages => {}
    }
    Ok(())
}

/// Require a value to be a JSON object.
fn as_object<'a>(value: &'a Value, key: &str) -> Result<&'a Map<String, Value>, SettingsError> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(SettingsError::Field {
            key: key.to_string(),
            detail: format!("must be an object, got {value}"),
        }),
    }
}

/// Parse `value` as an integer, requiring `>= 1`.
fn parse_int_ge1(value: &Value, key: &str) -> Result<usize, SettingsError> {
    let n = json_as_i64(value, key)?;
    if n < 1 {
        return Err(SettingsError::Field {
            key: key.to_string(),
            detail: format!("must be an integer >= 1, got {n}"),
        });
    }
    usize::try_from(n).map_err(|_| SettingsError::Field {
        key: key.to_string(),
        detail: format!("must be an integer >= 1, got {n}"),
    })
}

/// Parse `value` as an integer, requiring `>= 0`.
fn parse_int_ge0(value: &Value, key: &str) -> Result<i64, SettingsError> {
    let n = json_as_i64(value, key)?;
    if n < 0 {
        return Err(SettingsError::Field {
            key: key.to_string(),
            detail: format!("must be an integer >= 0, got {n}"),
        });
    }
    Ok(n)
}

/// Parse `value` as a JSON number, requiring a finite value greater than zero.
fn parse_double_gt0(value: &Value, key: &str) -> Result<f64, SettingsError> {
    let number = value.as_f64().filter(|number| number.is_finite());
    match number {
        Some(number) if number > 0.0 => Ok(number),
        _ => Err(SettingsError::Field {
            key: key.to_string(),
            detail: format!("must be a number greater than 0, got {value}"),
        }),
    }
}

/// Interpret `value` as a JSON integer, reporting `key` on a type error.
fn json_as_i64(value: &Value, key: &str) -> Result<i64, SettingsError> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| {
                number.as_f64().and_then(|f| {
                    if f.is_finite() && f.fract() == 0.0 {
                        Some(f as i64)
                    } else {
                        None
                    }
                })
            })
            .ok_or_else(|| SettingsError::Field {
                key: key.to_string(),
                detail: format!("must be an integer, got {value}"),
            }),
        _ => Err(SettingsError::Field {
            key: key.to_string(),
            detail: format!("must be an integer, got {value}"),
        }),
    }
}

/// A lenient JSON parser: comments and trailing commas accepted.
struct LenientParser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> LenientParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_and_comments(&mut self) -> Result<(), String> {
        loop {
            while self.pos < self.input.len() && self.input[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.pos + 1 < self.input.len()
                && self.input[self.pos] == b'/'
                && self.input[self.pos + 1] == b'/'
            {
                // Line comment: consume to end of line.
                self.pos += 2;
                while self.pos < self.input.len() && self.input[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if self.pos + 1 < self.input.len()
                && self.input[self.pos] == b'/'
                && self.input[self.pos + 1] == b'*'
            {
                // Block comment: consume to `*/`; an unterminated comment is
                // invalid JSON.
                self.pos += 2;
                let mut closed = false;
                while self.pos + 1 < self.input.len() {
                    if self.input[self.pos] == b'*' && self.input[self.pos + 1] == b'/' {
                        self.pos += 2;
                        closed = true;
                        break;
                    }
                    self.pos += 1;
                }
                if !closed {
                    return Err("unterminated block comment".to_string());
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.input.get(self.pos).copied();
        self.pos += 1;
        byte
    }

    fn expect_literal(&mut self, bytes: &[u8]) -> Result<(), String> {
        for &expected in bytes {
            match self.next() {
                Some(actual) if actual == expected => {}
                _ => {
                    return Err(format!(
                        "expected literal {}",
                        String::from_utf8_lossy(bytes)
                    ));
                }
            }
        }
        Ok(())
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_ws_and_comments()?;
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => Ok(Value::String(self.parse_string()?)),
            Some(b't') => {
                self.expect_literal(b"true")?;
                Ok(Value::Bool(true))
            }
            Some(b'f') => {
                self.expect_literal(b"false")?;
                Ok(Value::Bool(false))
            }
            Some(b'n') => {
                self.expect_literal(b"null")?;
                Ok(Value::Null)
            }
            Some(b) if b.is_ascii_digit() || b == b'-' => self.parse_number(),
            Some(b) => Err(format!("unexpected character {b:?}")),
            None => Err("unexpected end of input".to_string()),
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        self.next(); // consume '{'
        let mut map = Map::new();
        loop {
            self.skip_ws_and_comments()?;
            if self.peek() == Some(b'}') {
                self.next();
                break;
            }
            let key = self.parse_string()?;
            self.skip_ws_and_comments()?;
            if self.next() != Some(b':') {
                return Err("expected ':' after object key".to_string());
            }
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws_and_comments()?;
            match self.peek() {
                Some(b',') => {
                    self.next();
                    continue;
                }
                Some(b'}') => {
                    self.next();
                    break;
                }
                _ => return Err("expected ',' or '}' after object property".to_string()),
            }
        }
        Ok(Value::Object(map))
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.next(); // consume '['
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments()?;
            if self.peek() == Some(b']') {
                self.next();
                break;
            }
            let value = self.parse_value()?;
            items.push(value);
            self.skip_ws_and_comments()?;
            match self.peek() {
                Some(b',') => {
                    self.next();
                    continue;
                }
                Some(b']') => {
                    self.next();
                    break;
                }
                _ => return Err("expected ',' or ']' after array item".to_string()),
            }
        }
        Ok(Value::Array(items))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut hex = [0u8; 4];
        for slot in &mut hex {
            *slot = self
                .next()
                .ok_or_else(|| "unterminated unicode escape".to_string())?;
        }
        let text = std::str::from_utf8(&hex).map_err(|_| "invalid unicode escape".to_string())?;
        u16::from_str_radix(text, 16).map_err(|_| "invalid unicode escape".to_string())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.next() != Some(b'"') {
            return Err("expected string".to_string());
        }
        // Collect raw UTF-8 bytes and encoded escapes; unescaped bytes are
        // copied verbatim so non-ASCII keys/values stay intact.
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.next() {
                Some(b'"') => {
                    return String::from_utf8(out)
                        .map_err(|_| "invalid UTF-8 in string".to_string());
                }
                Some(b'\\') => {
                    let escaped = self
                        .next()
                        .ok_or_else(|| "unterminated string escape".to_string())?;
                    match escaped {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let first = self.parse_hex4()?;
                            let code = if (0xD800..=0xDBFF).contains(&first) {
                                // A high surrogate must be followed by a low
                                // surrogate escape to form one code point.
                                if self.peek() == Some(b'\\')
                                    && self.input.get(self.pos + 1) == Some(&b'u')
                                {
                                    self.pos += 2;
                                    let second = self.parse_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&second) {
                                        0x1_0000
                                            + ((u32::from(first) - 0xD800) << 10)
                                            + (u32::from(second) - 0xDC00)
                                    } else {
                                        0xFFFD
                                    }
                                } else {
                                    0xFFFD
                                }
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                0xFFFD
                            } else {
                                u32::from(first)
                            };
                            let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                            let mut buffer = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                        }
                        other => return Err(format!("invalid escape \\{other:?}")),
                    }
                }
                Some(byte) => out.push(byte),
                None => return Err("unterminated string".to_string()),
            }
        }
    }

    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while self.pos < self.input.len() {
            let b = self.input[self.pos];
            if b.is_ascii_digit() || b == b'.' || b == b'e' || b == b'E' || b == b'+' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text = std::str::from_utf8(&self.input[start..self.pos])
            .map_err(|_| "invalid number".to_string())?;
        serde_json::from_str::<Value>(text).map_err(|error| format!("invalid number: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    use tempfile::tempdir;

    fn write_temp(dir: &tempfile::TempDir, name: &str, contents: &str) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, contents).expect("fixture writes");
        path
    }

    #[test]
    fn lenient_json_accepts_comments_and_trailing_commas() {
        let input = r#"{
            // a line comment
            "general": { /* block comment */
                "subtitleLineMaximumLength": 40,
                "maxNumberOfLines": 1,
            },
            "tools": {"llamaCppAdvanced": {"batchSize": 4}},
        }"#;
        let value = parse_lenient_json(input).expect("parses");
        assert_eq!(value["general"]["subtitleLineMaximumLength"], 40);
        assert_eq!(value["general"]["maxNumberOfLines"], 1);
        assert_eq!(value["tools"]["llamaCppAdvanced"]["batchSize"], 4);
    }

    #[test]
    fn missing_file_errors() {
        let dir = tempdir().expect("dir");
        let path = dir.path().join("nope.json");
        let err = load_settings(&path).unwrap_err();
        assert!(
            err.to_string().contains("Settings file not found:"),
            "{err}"
        );
    }

    #[test]
    fn empty_and_null_json_error() {
        let dir = tempdir().expect("dir");
        for contents in ["", "   ", "null"] {
            let path = write_temp(&dir, "empty.json", contents);
            let err = load_settings(&path).unwrap_err();
            assert!(
                err.to_string().contains("Settings file is empty or null:"),
                "{err} for {contents:?}"
            );
        }
    }

    #[test]
    fn top_level_must_be_an_object() {
        let dir = tempdir().expect("dir");
        for contents in ["[1,2]", "42", "\"str\"", "true"] {
            let path = write_temp(&dir, "top.json", contents);
            let err = load_settings(&path).unwrap_err();
            assert!(
                err.to_string() == "top-level of settings file must be a JSON object",
                "{err} for {contents:?}"
            );
        }
    }

    #[test]
    fn unknown_keys_are_dotted_and_deterministic() {
        let dir = tempdir().expect("dir");
        let contents = r#"{
            "typo": 1,
            "general": {"typo": 2, "subtitleLineMaximumLength": 30},
            "tools": {"typo": 3, "llamaCppAdvanced": {"typo": 4}},
            "removeTextForHearingImpaired": {"typo": 5},
            "exportImages": {"typo": 6},
            "profiles": {"demo": {"general": {"typo": 7}}}
        }"#;
        let path = write_temp(&dir, "keys.json", contents);
        let settings = load_settings(&path).expect("loads");
        assert_eq!(
            settings.unknown_keys,
            vec![
                "typo",
                "general.typo",
                "tools.typo",
                "tools.llamaCppAdvanced.typo",
                "removeTextForHearingImpaired.typo",
                "exportImages.typo",
                "profiles.demo.general.typo",
            ],
            "{:?}",
            settings.unknown_keys
        );
        assert_eq!(settings.lint_thresholds.max_line_length, 30);
    }

    #[test]
    fn full_known_schema_warns_nothing() {
        let dir = tempdir().expect("dir");
        let contents = r##"{
            "general": {
                "subtitleLineMaximumLength": 43,
                "subtitleMinimumDisplayMilliseconds": 1000,
                "subtitleMaximumDisplayMilliseconds": 8000,
                "minimumMillisecondsBetweenLines": 24,
                "maxNumberOfLines": 2,
                "currentFrameRate": 23.976,
                "defaultFrameRate": 23.976,
                "mergeLinesShorterThan": 0,
                "subtitleMaximumCharactersPerSeconds": 20.0,
                "subtitleOptimalCharactersPerSeconds": 14.7,
                "subtitleMaximumWordsPerMinute": 160.0,
                "dialogStyle": "DashBothLinesWithSpace",
                "continuationStyle": "NoneTrailingDots"
            },
            "tools": {
                "mergeShortLinesMaxGap": 0,
                "mergeShortLinesOnlyContinuous": false,
                "llamaCppPrompt": "translate {0} to {1}: {2}",
                "ollamaPrompt": "translate {0} to {1}: {2}",
                "lmStudioPrompt": "translate {0} to {1}: {2}",
                "ocrUseWordSplitList": false,
                "llamaCppAdvanced": {
                    "batchSize": 4, "historyPairs": 0, "followingLines": 0,
                    "maxContextCharacters": 0, "wholeSubtitleAsContext": false,
                    "synopsis": null, "glossary": null, "formality": "default",
                    "keepLineBreaks": true, "requestJson": null, "prompt": null,
                    "temperature": -1.0, "topP": 1.0, "topK": 0, "repeatPenalty": 1.0,
                    "maxTokens": 0, "contextSize": 0, "serverArguments": null,
                    "serverArgumentsOnly": false
                }
            },
            "removeTextForHearingImpaired": {
                "removeTextBetweenBrackets": false, "removeTextBetweenParentheses": false,
                "removeTextBetweenCurlyBrackets": false, "removeTextBetweenQuestionMarks": false,
                "removeTextBetweenCustom": false, "removeTextBetweenCustomBefore": null,
                "removeTextBetweenCustomAfter": null, "removeTextBetweenOnlySeparateLines": false,
                "removeTextBeforeColon": false, "removeTextBeforeColonOnlyIfUppercase": false,
                "removeTextBeforeColonOnlyOnSeparateLine": false, "removeInterjections": false,
                "removeInterjectionsOnlyOnSeparateLine": false, "removeIfContains": false,
                "removeIfAllUppercase": false, "removeIfContainsText": null, "removeIfOnlyMusicSymbols": false
            },
            "exportImages": {
                "fontName": "Arial", "fontSize": 50, "fontColor": "#FFFFFF", "isBold": false,
                "outlineColor": "#000000FF", "outlineWidth": 2.5, "shadowColor": "#000000FF",
                "shadowWidth": 0, "backgroundColor": "#000000FF", "backgroundCornerRadius": 0,
                "boxType": "none", "boxPaddingLeft": 0, "boxPaddingRight": 0, "boxPaddingTop": 0,
                "boxPaddingBottom": 0, "lineSpacingPercent": 100, "isFullFrame": false,
                "useAssaStyles": false, "fullFrameBackgroundColor": "#000000FF", "mode3D": "none",
                "depth3D": 0, "alignment": "bottom-center", "contentAlignment": "center",
                "bottomTopMargin": 0, "leftRightMargin": 0
            },
            "profiles": {}
        }"##;
        let path = write_temp(&dir, "schema.json", contents);
        let settings = load_settings(&path).expect("loads");
        assert!(
            settings.unknown_keys.is_empty(),
            "{:?}",
            settings.unknown_keys
        );
    }

    #[test]
    fn case_insensitive_keys_and_null_absent() {
        let dir = tempdir().expect("dir");
        let contents =
            r#"{"GENERAL": {"SUBTITLELINEMAXIMUMLENGTH": null, "maxnumberoflines": 1}} "#;
        let path = write_temp(&dir, "case.json", contents);
        let settings = load_settings(&path).expect("loads");
        assert!(
            settings.unknown_keys.is_empty(),
            "{:?}",
            settings.unknown_keys
        );
        assert_eq!(settings.lint_thresholds.max_line_length, 43); // default, null absent
        assert_eq!(settings.lint_thresholds.max_lines, 1);
    }

    #[test]
    fn bad_threshold_type_or_range_errors() {
        let dir = tempdir().expect("dir");
        let cases = [
            (
                r#"{"general": {"subtitleLineMaximumLength": "40"}}"#,
                "must be an integer",
            ),
            (r#"{"general": {"subtitleLineMaximumLength": 0}}"#, ">= 1"),
            (r#"{"general": {"maxNumberOfLines": -1}}"#, ">= 1"),
            (
                r#"{"general": {"subtitleMinimumDisplayMilliseconds": -5}}"#,
                ">= 0",
            ),
        ];
        for (contents, expect) in cases {
            let path = write_temp(&dir, "bad.json", contents);
            let err = load_settings(&path).unwrap_err();
            assert!(err.to_string().contains(expect), "{err} for {contents:?}");
        }
    }

    #[test]
    fn profile_overlay_overrides_base_thresholds_only() {
        let dir = tempdir().expect("dir");
        let contents = r#"{
            "general": {"subtitleLineMaximumLength": 30, "maxNumberOfLines": 2},
            "profiles": {
                "demo": {"general": {"subtitleLineMaximumLength": 38, "maxNumberOfLines": 1}},
                "empty": {},
                "nothing": null
            }
        }"#;
        let path = write_temp(&dir, "profile.json", contents);

        let base = load_settings_for_profile(&path, None).expect("base loads");
        assert_eq!(base.lint_thresholds.max_line_length, 30);
        assert_eq!(base.lint_thresholds.max_lines, 2);

        let demo = load_settings_for_profile(&path, Some("demo")).expect("profile loads");
        assert_eq!(demo.lint_thresholds.max_line_length, 38);
        assert_eq!(demo.lint_thresholds.max_lines, 1);
        // Thresholds the profile does not mention keep the base value and the
        // C# defaults clamps at save time are not re-applied.
        assert_eq!(
            demo.lint_thresholds.min_display_ms,
            base.lint_thresholds.min_display_ms
        );

        let empty = load_settings_for_profile(&path, Some("empty")).expect("empty profile");
        assert_eq!(empty.lint_thresholds, base.lint_thresholds);

        let nothing = load_settings_for_profile(&path, Some("nothing")).expect("null profile");
        assert_eq!(nothing.lint_thresholds, base.lint_thresholds);
    }

    #[test]
    fn unknown_profile_names_the_available_profiles() {
        let dir = tempdir().expect("dir");
        let contents = r#"{"profiles": {"demo": {}, "other": {}}}"#;
        let path = write_temp(&dir, "profiles.json", contents);
        let err = load_settings_for_profile(&path, Some("missing")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Profile 'missing' not found in settings. Available: demo, other"
        );

        let no_profiles = write_temp(&dir, "none.json", "{}");
        let err = load_settings_for_profile(&no_profiles, Some("demo")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Profile 'demo' not found in settings. Available: (none defined)"
        );
    }

    #[test]
    fn profile_bad_threshold_is_rejected() {
        let dir = tempdir().expect("dir");
        let contents = r#"{"profiles": {"demo": {"general": {"maxNumberOfLines": 0}}}}"#;
        let path = write_temp(&dir, "bad-profile.json", contents);
        // The base load validates every profile body even when it is not
        // selected, as C# deserialisation rejects the bad value.
        let err = load_settings(&path).unwrap_err();
        assert!(err.to_string().contains("maxNumberOfLines"), "{err}");
    }

    #[test]
    fn missing_fields_keep_defaults() {
        let dir = tempdir().expect("dir");
        let contents = r#"{"general": {"maxNumberOfLines": 1}}"#;
        let path = write_temp(&dir, "partial.json", contents);
        let settings = load_settings(&path).expect("loads");
        assert_eq!(settings.lint_thresholds.max_lines, 1);
        assert_eq!(
            settings.lint_thresholds.max_line_length,
            LintThresholds::default().max_line_length
        );
        assert_eq!(
            settings.lint_thresholds.min_display_ms,
            LintThresholds::default().min_display_ms
        );
        assert_eq!(settings.current_frame_rate, None);
    }

    #[test]
    fn current_frame_rate_is_loaded_and_overlaid_by_profile() {
        let dir = tempdir().expect("dir");
        let contents = r#"{
            "general": {"currentFrameRate": 25.0},
            "profiles": {"ntsc": {"general": {"currentFrameRate": 23.976}}}
        }"#;
        let path = write_temp(&dir, "fps.json", contents);
        let base = load_settings(&path).expect("base loads");
        assert_eq!(base.current_frame_rate, Some(25.0));
        let ntsc = load_settings_for_profile(&path, Some("ntsc")).expect("profile loads");
        assert_eq!(ntsc.current_frame_rate, Some(23.976));
    }

    #[test]
    fn bad_current_frame_rate_is_rejected() {
        let dir = tempdir().expect("dir");
        for contents in [
            r#"{"general": {"currentFrameRate": "25"}}"#,
            r#"{"general": {"currentFrameRate": 0}}"#,
            r#"{"general": {"currentFrameRate": -25}}"#,
        ] {
            let path = write_temp(&dir, "bad-fps.json", contents);
            let err = load_settings(&path).unwrap_err();
            assert!(
                err.to_string().contains("currentFrameRate"),
                "{err} for {contents}"
            );
        }
    }
}
