# Subtitle Formats — Implementation Progress

> **Historical wave record.** This page covers the first three formats only.
> Eight formats now ship; current per-format evidence is in
> `IMPLEMENTATION_STATUS.md` and `FEATURE_PARITY.md`.

Wave 2 of the migration (`AUDIT/MIGRATION_PLAN.md` phase 1). All claims below
were verified by running the tests cited; nothing is claimed that did not pass.

## Implemented

### SubRip (.srt) — parse + emit, COMPLETE for wave 2 scope

Port of `src/src/libse/SubtitleFormats/SubRip.cs` by Agent 03, repaired and
integrated by MAIN:

- Time-code-line-anchored reader (not a state machine): any line that parses as
  `start --> end` starts a cue; intervening lines are the text, minus blanks and
  the next cue's trailing number.
- Malformed-input tolerance ported from the C# reader: `.`/`;`/`:`/Arabic comma
  as decimal separator, missing hours/milliseconds, 1–4 digit fields, arrow
  variants (`->`, `—>`, `-- >`, `- -`), stray spaces, letter-O-for-zero, trailing
  position info.
- Error reporting matches the C# messages (`Line {0} - error reading time
  code: {1}`, `Line {0} - expected subtitle number: {1}`) with the C#
  `MaxErrorsLength` cap.
- Text helpers ported from `Utilities.cs`: `remove_ssa_tags` (incl. the
  drawing-command drop and comment-block policy), BOM-selecting `decode`
  (UTF-8 / UTF-16 LE+BE; lossless otherwise), line-break splitting.
- Frame conversion matches the C# double arithmetic exactly — verified that
  `FramesToMillisecondsMax999(12)` is 500, not 501, because the same f64
  arithmetic lands at 500.49999999999994 and `MidpointRounding.AwayFromZero`
  rounds that down.

Tests: 13 lib tests + 4 fixture-parity tests (17 total, all green). Fixtures are
the original repository's own files (`src/tests/seconv/Fixtures/test.srt`,
`test2.srt`, `src/tests/libse/Files/auto_detect_windows-1251.srt`), copied under
`crates/subtitle-formats/tests/fixtures/`.

### WebVTT (.vtt) — parse + emit, COMPLETE for wave 2 scope

Port of `WebVTT.cs` (practical subset, documented in the module header):
`WEBVTT` magic, header metadata, `NOTE`/`STYLE`/`REGION` blocks before the
first cue, optional cue identifiers (skipped on load and not re-emitted, which
matches the C# writer), timing lines in `HH:MM:SS.mmm` and short `MM:SS.mmm`
forms, cue settings preserved for round-trip, `<c...>` class and inline
`<timestamp>` tag stripping on load, `X-TIMESTAMP-MAP` parsed-but-ignored
(settings-gated in C#).

Tests: 8 unit tests + 3 fixture-parity tests (fixtures are the original's
`test.vtt`/`test2.vtt`).

### SubStation Alpha (.ass/.ssa) — parse + emit, COMPLETE for wave 2 scope

Port of `AdvancedSubStationAlpha.cs` (practical subset, documented in the
module header): section tracking (`[Script Info]`, `[V4+ Styles]`, `[V4 Styles]`,
`[Events]`, `[Fonts]`, `[Graphics]`), `Format:` field-order parsing with the
trailing-text comma walk (text commas survive) and a full-split fallback for
nonstandard orders, clipboard-style bare event lines, text normalization
(`\N`/`\n` → line breaks, `\h` → space), verbatim header carry-over (comments
and blank lines survive the round trip), `[Fonts]`/`[Graphics]` footer, and
`H:MM:SS.cc` time codes.

Tests: 7 unit tests + 1 fixture-parity test (the original's `test.ass`,
byte-stable round trip).

Note: the C# defaults the field indices to Layer/Start/End/Style/Name/...
before the `Format:` line is seen; the Rust port does the same (this was a real
defect found by the integration tests).

## Verified defects found during integration (agent self-report vs measured)

| Claim in agent work | Measured truth |
|---|---|
| `\u007F` char literals | invalid Rust (JS-style escapes); fixed to `\u{7F}` |
| fullwidth `；` semicolon | syntax error; fixed |
| `(s, e) = bounds[0]` over 3-tuples | type error; fixed |
| `groups = group_count` (usize→i32) | type error; cast fixed |
| `remove_ssa_tags` drops untagged drawings | C# fast-path returns them unchanged; test corrected, tagged-drawing drop ported |
| frames→ms rounding "away from zero gives 501" | C# arithmetic gives 500; test corrected |

## Deliberately deferred (wave 3+)

1. **Non-UTF-8 encodings** (windows-1250/1251/1254, Russian/Danish samples):
   needs `src/src/libse/DetectEncoding` ported. Fixture test documents the gap.
2. **WebVTT** (header block, cue identifiers, cue settings, `WEBVTT` magic,
   timestamp `.` separator, notes/comments).
3. **ASS/SSA** (Sections, `[Events]` `Format:`/`Dialogue:` field order, styles,
   `\N`/`\h` in text, actor/extra fields on `Paragraph`).
4. **JSON-family formats** (`JsonTypeOnlyLoad` in C#) and the remaining 426
   formats per `AUDIT/FEATURE_PARITY.md` priority order.

## Next batches (from FEATURE_PARITY.md)

- Batch 2 (P0): WebVTT, SubStation Alpha, Timed Text / TTML, EBU STL (binary).
- Batch 3 (P0/P1): the text formats with the widest test coverage in the C#
  suites (Adobe, Advanced SubStation variants, Sami, MicroDVD, SubViewer, …).
- Batch 4 (P1/P2): image formats (VobSub/BluRaySup/CDG) and container-embedded
  subtitles (Matroska/MP4), which depend on `media-pipeline` landing first.