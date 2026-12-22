# Subtitle Formats — Implementation Progress

> **Historical wave record.** The sections below start with the first three
> formats. 418 distinct of the 429 C# identifiers now ship (Wave 17/18 after
> the Wave 16 reconciliation, M2, U3/U4/Belle batch, named formats A, named
> batch B, CANVASs SSTG1, Blu-ray TextST, Unknown 37–47, the ARIB B-36/B24
> reader and Unknown 103–108; 418 registrations, 11 remain — 8 C# helper/base
> identifiers and 3 formats C# itself leaves unregistered — no duplicate
> identifiers); when this page disagrees with `IMPLEMENTATION_STATUS.md` or
> the tests, those are authoritative.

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

## Deliberately deferred at the time (now partly landed)

1. **Non-UTF-8 encodings** — landed in the wave-3 batch via `chardetng` and
   `encoding_rs`; the original windows-1251 fixture and a windows-1256 Arabic
   fixture are parity tests.
2. **WebVTT** — landed in wave 2 (header, identifiers, cue settings, magic,
   notes).
3. **ASS/SSA** — landed in wave 2 (sections, `Format:`/`Dialogue:` order,
   styles, `\N`/`\h`, actor/extra).
4. **JSON-family formats** (`JsonTypeOnlyLoad` in C#) remain unimplemented.

## Wave 3 (2026-12-13)

| Format | Scope | Tests |
|---|---|---|
| SAMI (`.smi`) | Classic open and closed forms, STYLE header, next-sync or estimated end, entities, malformed tags | 6 |
| TTML 1.0 (`.ttml`, `.dfxp`) | Clock/offset/frame times, frame-rate multiplier, `dur`, language/region/style, round trip; document and cue language preserved; no styling/region interpretation | 9 |
| RealText (`.rt`) | Short timestamps, explicit/implicit ends, 8 s ceiling, static timed Window, round trip | 7 |
| SubViewer 2.0 (`.sub`) | INFORMATION header, `[br]`, SSA style tags, digit-count fractions, hundredths carry | 6 |
| Markup helpers | Bounded tag/attribute scanning; no entity expansion or DTD | 4 |
| Entity decoder | Single pass, bounded reference, NUL-to-replacement, unknown references preserved | 1 |
| Legacy encodings | windows-1251 Cyrillic and windows-1256 Arabic fixtures | 2 parity |

At the end of wave 3 the crate had 93 unit tests and 9 fixture-parity tests. The
detection/parser/writer fuzz target found an ASS byte-slice panic on multibyte
input, fixed at `99fa9e2` with three parser tests and a registry-level
hostile-input test. `fdf18bc` stopped the TTML writer replacing the document
language with English; `286e0c3` makes untagged cues inherit the root `<tt>`
language. Fuzz `49074302261` now passes both targets while probing detection
under every registered extension.

## Wave 4 (2026-12-13)

| Format | Scope | Tests |
|---|---|---|
| EBU-TT-D (`.xml`) | Distribution-profile markers, prefixed or unprefixed TTML, clock/offset/`dur` times, nested spans, referential and inline italic/bold/colour, `xml:lang` inheritance, top/bottom regions, round trip; detection excludes EBU-TT Part 1 and Netflix IMSC 1.1 Japanese | 11 |
| Avid STL (`.stl`) | Binary 1,024-byte header and 128-byte TTI blocks, Windows-1252 text, first-block detection, empty blocks skipped; the writer refuses overlong or non-CP1252 text instead of truncating it | 11 + 1 registry |
| Scenarist Closed Captions (`.scc`) | Pop-on CEA-608 with the C# frame timing and redundancy handling, PAC row breaks, basic/special/extended character sets, C# centering PACs, transliteration; roll-up, 608 styling and drop-frame arithmetic are documented limits | 14 |
| EBU STL (`.stl`) | Binary GSI header and 128-byte TTI blocks, ISO 6937 with combining accents, ISO 8859-5/-6/-7/-8 tables, open-subtitle italics/underline/box tags, teletext colour/style codes, header preservation, frame conversion and TTI splitting; refuses text the table cannot represent, and the Chinese 16-bit headers are not implemented (D-047) | 27 + 1 registry |

The EbuTtD reader follows the C# `ReadParagraph`/`BuildText` semantics: whitespace-only
text inside a span is a separator, layout indentation is not, and white is the
default colour. Avid STL added the byte-oriented `BinarySubtitleFormat` path;
EBU STL reuses it for the other `.stl` family, and SCC reused the text path.
At the end of wave 4 the format crate had 157 unit tests and 10 fixture-parity
tests; the workspace had 423 tests. Two EBU-TT-D implementation-review defects
were fixed before the first hosted run: a multibyte colour value could split a
UTF-8 boundary in `parse_color`, and a real space between two spans was dropped
with the indentation. Both have regression tests.

### SCC CEA-608 styling and drop-frame parity (`b6fda92`)

The pop-on SCC support from wave 4 was extended to the C# `ScenaristClosedCaptions`
behaviour: the reader restores the style table's foreground colours, italics and
alignment (`{\an1}`–`{\an9}`), the writer emits mid-row style codes, centered PACs,
extended-character fallbacks and the C# markup cleanup, the drop-frame registration
reads and writes `;` labels on the 29.97 clock with skipped frames, and adjacent
cues get the default 24 ms gap. A 28-test C# parity suite covers the C# regression
cases (timing, raw-data rejection, styles, alignment, music notes, colours and
drop-frame labels). Roll-up captions and C# truncation/space fallback remain
documented limits; the format crate now has 494 unit, 28 SCC parity, 11 fixture
and 2 capability-matrix tests.

## Wave 5 (2026-12-13)

| Format | Scope | Tests |
|---|---|---|
| Adobe Encore (`.txt`) | Six layouts: plain space-separated fields, `line#`/tabs/newline, line/tabs with `//`, tabs with carriage-return breaks, line-numbered, and NTSC semicolon time codes. Shared 23.976 fps frame clock with `ToHHMMSSFF` carry, detection exclusions for DVD/Pinnacle/SON/UnknownSubtitle66/RTF, `@Italic@` restoration, and a desktop `.txt` Save-As round trip. `LineTabNewLine` keeps author line breaks; limits in D-048 | 17 + 1 desktop |

The format crate now has 174 unit tests and 10 fixture-parity tests; the
workspace has 441 tests. The six Adobe Encore identifiers share one module, so
the family count rises by one while the identifier count rises by six. There is
no C# fixture corpus for the family; parity rests on the loader/writer shape,
frame conversion and round-trip tests, and the documented settings-dependent
line rebalancing is not performed.

## Wave 6 (2026-12-13)

| Format | Scope | Tests |
|---|---|---|
| Avid Caption (`.txt`) | Normal and drop-frame variants: marker block, `hh:mm:ss:ff` times at the C# default 23.976 rate, the writer's bad-end-frame repair (02/07/12/17/22/27), multi-line cues, `<br/>` normalization. The drop-frame identifier changes the frame label to `;` but uses the same arithmetic, as the C# pair does; D-051 | 12 |
| Spruce (`.stl`, text) | `Spruce` and `SpruceWithSpace`: `$` header directives, frame times, `^I`/`^B`/`^U` style toggles, `\|` line breaks, `{\anX}` to `$VertAlign`/`$HorzAlign` and back; fixed 23.976 clock, D-051 | 13 |
| SubViewer 1.0 (`.sub`) | `[INFORMATION]` header, `hh:mm:ss.ff,hh:mm:ss.ff` cues, blank-line separation, hundredths carry in the writer; registered before SubViewer 2.0's looser shapes | 10 |
| JACOsub (`.jss`) | `#` comment/command lines, `hh:mm:ss.ff` frame times through the C# non-clamping conversion, style-tag stripping, round trip; fixed 23.976 clock, D-051 | 10 |
| EBU-TT Part 1 (`.xml`, `.ttml`, `.dfxp`) | `documentEbuttVersion` marker, TTML clock/offset/frame times, spans to `<box>`/`<font>`/`<i>`/`<b>`/`<u>`, cell-grid regions, `margin_v`, `{\anX}` mapping, referential style writer, entity and malformed-document handling; documented subset in D-052 | 21 |

The registry now asks the frame-based families before TMPlayer, because their
`hh:mm:ss:ff` lines also parse as a loose TMPlayer cue. Generic TTML rejects a
document carrying the EBU-TT marker, so the specific reader owns it. A review
of the new `fsutil` tests found that `PathBuf::push` appends a path component
rather than a suffix, so the temporary file landed one directory below the
target; the suffix is now built on the `OsString` before commit, and the
atomic-write tests pass. At the end of wave 6 the format crate has 202 unit
tests and 10 fixture-parity tests; the workspace has 492 tests. The later
validation, media/OCR and format waves raise those numbers to 223 crate unit
tests and 572 workspace tests; the format crate's parity tests stay at 10. The
batch CLI wave leaves the format crate unchanged and raises the workspace to
588 tests over 59 result lines; the desktop OCR wave raises it to 601.

## Wave 10 (2026-12-18)

| Format | Scope | Tests |
|---|---|---|
| DVB Teletext (`.dvbttx`, binary) | `DvbTeletext` reads and writes DVB Teletext pages through the `dvb_teletext` module family (`hamming`, `tables`, `tables_data`, `teletext`, `parser`, `writer`), with three fixtures for X/26 enhancements and X/28 colour-map and national-option pages | 3 fixtures |

The registry now measures **76 registrations (69 text, 7 binary), 72 writable,
4 read-only, covering 74 of the 429 C# identifiers (355 remain)**. Local
verification at `891d480` is crate-scoped: fmt, clippy `-D warnings`, rustdoc
`-D warnings`, `cargo test -p subtitle-formats --locked` (549 unit + 28 SCC
parity + 11 fixture-parity + 2 capability-matrix) and `cargo test -p testing
--locked` (5 + 4). The integration branch's local workspace gate after
`221d2f7` passes: `cargo test --workspace --locked` 1375 passed / 0 failed /
0 ignored over 65 result lines (strict media-ocr-equivalent 1301 over 61
lines, no skip), fmt/clippy/rustdoc clean, audit/deny exit 0, gitleaks no
leaks. Hosted CI, push and PR have not run yet.

## Wave 11 (2026-12-19)

| Format | Scope | Tests |
|---|---|---|
| CSV family (`.csv`) | `Csv`, `Csv2`, `Csv3`, `Csv4`, `Csv5`, `Csv DaVinci`, `Csv Excel` and `Csv Nuendo` in `csv_family.rs`; module header documents the deliberate differences from the C# readers and writers | 45 |
| TSV (`.tsv`) | `Tsv1` and `Tsv2` in `tsv.rs` | 16 |
| Chapter text formats (`.txt`, `.ffmeta`) | `AudacityLabels`, `FfmpegMetadataChapters` and `OgmChapters` in `chapter_text_formats.rs` | 25 |
| Sony DVD Architect (`.sub`, `.txt`) | `SonyDvdArchitect` plus `SonyDvdArchitectExplicitDuration`, `SonyDvdArchitectTabs`, `SonyDvdArchitectWithLineNumbers`, `SonyDvdArchitectLineAndDuration` and `SonyDvdArchitectLineDurationLength` in `sony_dvd_architect.rs` | 29 |

The registry now measures **94 registrations (87 text, 7 binary), 90 writable,
4 read-only, covering 92 distinct of the 429 C# identifiers (337 remain)**;
the two duplicate identifiers are pre-existing (Netflix Timed Text and
Scenarist Closed Captions Drop Frame). The CSV family and TSV registrations
precede the chapter text formats so `AudacityLabels` does not claim integer
tab-separated rows; the desktop dialog filter adds `"tsv"` and `"ffmeta"`.
Local verification at `45dcf76`: `cargo test -p subtitle-formats --locked`
runs 658 unit + 28 SCC parity + 11 fixture-parity + 2 capability-matrix
tests; the workspace gate passes 1484 tests (strict media-ocr-equivalent 1410
over 61 result lines, no skip), fmt/clippy/rustdoc clean, `cargo audit` exit 0
with 2 allowed warnings, `cargo deny check` exit 0, gitleaks 308 commits /
7.07 MB no leaks. The integration branch is local and not pushed.

## Wave 12 (2026-12-19)

`engineering/wave12-integration` at `e22c2eb` merges 24 local branches and adds
**56 registrations in 21 modules** (317 module tests):

| Module | Formats | Tests |
|---|---|---|
| `misc_p2_formats` | AQTitle, BDN Xml, Bilibili json, Caraoke Xml | 13 |
| `dvd_subtitle` | DVDSubtitle, DVD Subtitle System, DV Subtitle | 17 |
| `dvd_studio_pro` | five DVD Studio Pro text variants | 11 |
| `swift_text` | Swift text, line#, line# +dur, Swift Interchange File V2 | 21 |
| `capmaker_captionate` | CapMaker Plus (binary), Captionate, Captionate MS | 26 |
| `edius_markers` | six Edius marker formats | 19 |
| `cheetah` | Cheetah Caption (binary), Cheetah Caption Old (binary), Cheetah Caption ASC | 22 |
| `maccaption_nci` | MacCaption 1.0, NCI Caption (binary, read-only), NCI Timed Roll Up Captions | 24 |
| `f4_text` | F4 Text, F4 Rich Text Format, F4 Xml | 18 |
| `elr_studio` | ELR Studio print, ELR Studio Closed Caption (read-only) | 12 |
| `rhozet_harmonic` | Rhozet Harmonic, Rhozet Harmonic Image | 14 |
| `eztitles` | EZT XML, EZTitles binary (read-only) | 21 |
| `dfxp_ismt` | DFXP Basic, HBO GO (read-only) | 12 |
| `dcinema_xml` | D-Cinema interop and SMPTE 2007/2010/2014 | 28 |
| `cavena890` | Cavena 890 (binary) | 11 |
| `itunes_timed_text` | iTunes Timed Text | 7 |
| `lrc_variants` | LRC Lyrics ms, LRC Lyrics, no end time | 9 |
| `softni` | SoftNi sub, SoftNi colon sub | 8 |
| `tmpegenc_xml` | TMPGEnc VME | 8 |
| `smpte_tt2052` | SMPTE-TT 2052 | 6 |
| `rtf_legacy` | RTF 1, RTF 2 | 10 |

The registry now measures **150 registrations (137 text, 13 binary), 142
writable, 8 read-only, covering 148 distinct of the 429 C# identifiers (281
remain)**; the two duplicate identifiers (Netflix Timed Text and Scenarist
Closed Captions Drop Frame) are pre-existing. Format-inherent limits are
documented in the registry round-trip test and the module headers. Local
verification at `e22c2eb`: `cargo test -p subtitle-formats --locked` runs 975
unit + 28 SCC parity + 11 fixture-parity + 2 capability-matrix = 1016 tests;
the workspace gate passes 1847 tests (strict media-ocr-equivalent 1773 over 61
result lines, no skip), fmt/clippy/rustdoc clean, `cargo audit` exit 0 with 2
allowed warnings, `cargo deny check` exit 0, gitleaks 343 commits / 8.23 MB no
leaks. The integration branch is local and not pushed.

## Next batches (from FEATURE_PARITY.md)

- The text formats with the widest C# fixture coverage.
- The remaining P0 broadcast formats (the P0 aliases after PAC and DVB
  Teletext).
- Adobe After Effects, Premiere and the long-tail text formats.
- Image formats (VobSub/BluRaySup/CDG) and container-embedded subtitles
  (Matroska/MP4), which depend on `media-pipeline` landing first.