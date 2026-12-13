# Changelog

All notable changes to the Rust Edition are recorded here. The format follows
Keep a Changelog; the project is pre-1.0, so nothing is guaranteed stable yet.

## [Unreleased]

### Timing and text checks — 2026-12-13

#### Added

- `subtitle-engine` validation: a document is checked against the C# rule
  profile's default thresholds — 25 characters per second, 43 characters per
  line, two lines, a one-to-eight-second display, no overlaps and no repeated
  visible text. Findings carry errors for negative durations and overlaps and
  warnings for the quality rules. Characters are Unicode grapheme clusters
  after SSA and HTML tags are removed, so Arabic letters and combining marks
  count as a viewer reads them; comment cues are skipped.
- A desktop checks panel: the toolbar shows the finding count, the panel lists
  each finding with its threshold, and selecting a finding opens its row. The
  check is recomputed for the rendered document, so an edit cannot leave a
  stale report on screen; it never changes the subtitle.

#### Limits

- Only the default `CalcAll` character-count shape is ported. The C# build also
  offers no-space, CJK, Arabic-diacritic and composition strategies, and a
  user-editable rule profile; none of them is implemented.
- The document model does not retain the format it was read from, so an ASSA
  brace comment is counted as visible text rather than skipped the way the C#
  editor skips it for an ASSA/SSA document (D-054).
- Spacing is checked against the previous cue in document order, not against
  cues sorted by start time, and there is no auto-fix. The minimum gap defaults
  to 0 rather than the C# profile's 24 ms, so back-to-back cues are not
  reported as short gaps unless a caller configures a gap.
- The desktop does not expose a preferences editor for the thresholds.

The engine suite grows to 21 tests (15 for validation), the desktop suite to
51, and the workspace from 492 to 510.

### Format and desktop wave — 2026-12-13

#### Added

- Avid Caption and Avid Caption Drop Frame (`.txt`): the marker block,
  `hh:mm:ss:ff` frame times at the C# default 23.976 rate, multi-line cues and
  the writer's repair for the end frames Avid rejects (02/07/12/17/22/27). The
  drop-frame identifier changes the frame label to `;` and otherwise uses the
  same arithmetic, as the C# pair does (D-051).
- Spruce Subtitle File and Spruce Subtitle With Space (`.stl`, text): `$`
  header directives, frame times, `^I`/`^B`/`^U` style toggles, `|` line breaks,
  and `{\anX}` alignment round-tripping through `$VertAlign`/`$HorzAlign`.
- SubViewer 1.0 (`.sub`): the `[INFORMATION]` header, hundredths carry in the
  writer, and detection ahead of SubViewer 2.0's looser shapes.
- JACOsub (`.jss`): comment/command lines, frame times through the C#
  non-clamping `FramesToMilliseconds`, style-tag stripping and round trip.
- EBU-TT Part 1 (`.xml`, `.ttml`, `.dfxp`): the `documentEbuttVersion` marker,
  TTML clock/offset/frame times, spans to box/font/italic/bold/underline,
  cell-grid regions, `margin_v`, `{\anX}` mapping and a referential style
  writer. The generic TTML reader now rejects a document carrying the EBU-TT
  marker so this reader owns it. Global teletext settings, images, embedded
  fonts, animation, span timing, deep inheritance and GSI metadata projection
  remain documented limits (D-052).
- Recent files in the desktop shell: a bounded, de-duplicated list persisted
  beside the configuration directory, a one-click recent strip, a clear action,
  and pruning when a remembered file no longer exists.
- Autosave recovery: a dirty document is snapshotted in its own format once per
  five-second interval, with a JSON sidecar naming the source path and format.
  Restore and Discard actions recover or remove drafts; a successful save or a
  fresh open removes the snapshot. Snapshots are written atomically and read
  through a size cap; a non-UTF-8 source path restores as an unnamed document
  rather than losing the work.
- Command-key shortcuts for new, open, save, save-as, undo and redo, using the
  platform command modifier; unmodified keys stay available to text fields.

#### Fixed

- `Document::insert_after` inserted at `index + 1` without clamping, so making
  the first paragraph in an empty document panicked; Insert also refused when
  no row was selected. An empty document now accepts its first paragraph, a
  past-the-end index appends, and Insert creates or appends (D-049).
- The atomic-write test exposed a temporary path built with `PathBuf::push`,
  which appends a directory component; the suffix is now built on the
  `OsString` so `file.tmp` lands beside `file`.

The format crate grows from 174 to 202 unit tests; the desktop suite from 25 to
48; the workspace from 441 to 492.

### Completion wave — 2026-12-13

#### Added

- EBU-TT-D (`.xml`): a real reader/writer for the distribution profile, with
  prefixed or unprefixed TTML, clock/offset/`dur` times, nested spans,
  referential and inline italic/bold/colour, `xml:lang` inheritance and
  top/bottom regions. Detection follows the C# markers and excludes EBU-TT
  Part 1 and Netflix IMSC 1.1 Japanese.
- Avid STL (`.stl`): a binary reader/writer with the 1,024-byte header,
  128-byte TTI blocks, Windows-1252 text and C#-compatible first-block
  detection. This also adds the byte-oriented `BinarySubtitleFormat` registry
  and desktop open/save path. The port refuses a cue over 112 bytes or
  characters outside Windows-1252 instead of truncating or replacing them, and
  recognises the writer's own 1,024-byte empty header.
- Scenarist Closed Captions (`.scc`): a CEA-608 pop-on reader/writer with the
  C# loader's frame timing, doubled-code handling, PAC row breaks, the basic,
  special and extended character sets, the C# centering PAC tables, and
  C#-compatible transliteration of characters with no 608 code. Roll-up
  captions, 608 colour/italic/alignment markup and drop-frame label
  arithmetic are documented limits.
- EBU STL (`.stl`): a binary reader/writer for the broadcast GSI/TTI layout,
  with ISO 6937 (including combining accents), the ISO 8859-5/-6/-7/-8 tables,
  open-subtitle italics/underline/box tags, teletext colour/style codes, header
  preservation and frame-rate conversion. The writer refuses text the selected
  character table cannot represent instead of writing replacement marks; the
  Chinese 16-bit Unicode headers, teletext box/double-height emission and the
  fresh header's language/local-time defaults are documented limits.
- Adobe Encore (`.txt`): six line layouts behind one module — the plain
  space-separated form, the four-digit line-number forms, tab-separated forms,
  and the NTSC semicolon time code. Times are frames on the C# default 23.976
  rate with the writer's carry into the next second; `@Italic@` is restored to
  `<i>`/`</i>`, and `//` and carriage returns become line breaks where the
  layout defines them. `LineTabNewLine` keeps the author's line breaks instead
  of rebalancing through editor settings, and italic repair closes a dangling
  tag rather than running the full C# repair.
- Nine more formats: YouTube SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI,
  TTML 1.0, RealText and SubViewer 2.0. With EBU-TT-D, Avid STL, EBU STL, SCC
  and the six Adobe Encore layouts, the build now registers seventeen format
  families covering twenty-four C# identifiers, with round-trip and detection
  tests (174 unit and 10 parity tests in the format crate).
- Legacy encoding detection through `chardetng` and `encoding_rs`: the original
  windows-1251 fixture now keeps its Cyrillic text, and a new windows-1256
  fixture keeps its Arabic text. Valid UTF-8 and BOM-selected UTF-16 are
  unchanged.
- A detection/parser/writer fuzz target that runs every registered format on
  arbitrary decoded bytes, in addition to the existing time-code target.
- Desktop merge and whole-document timing shift, both undoable; the desktop
  suite is now 25 tests, including Save-As through every shipped extension and
  the Adobe Encore `.txt` layout.
- Hosted release dry runs for Linux x86_64, Windows x86_64, macOS arm64 and
  macOS x64, with both binaries, README, LICENSE, 28 per-package CycloneDX
  SBOMs and SHA-256 values recorded in `AUDIT/FINAL_ENGINEERING_REPORT.md`.
- CodeQL, gitleaks, cargo-audit, cargo-deny and SBOM results on GitHub-hosted
  runners, plus a fuzz smoke job that fails on a finding, bounds itself with
  libFuzzer and runs on the nightly toolchain `cargo-fuzz` requires.

#### Fixed

- The model downloader counted a buffered chunk before it reached the file,
  which could corrupt a resumed download; each chunk is flushed first.
- The desktop could not merge rows or retime the whole document.
- LRC/TMPlayer/SBV arithmetic is checked and offsets must be finite; hostile
  input cannot overflow a debug build or poison a timestamp.
- A one-cue MPlayer2 file is detected; blank trailing lines are not errors.
- The undo stack is bounded at 256 snapshots and ignores no-op edits.
- The fuzz job built with the wrong toolchain, swallowed failures and asserted
  a time-code round-trip outside its display range. It now runs on a pinned
  nightly, fails on a finding, and its first genuinely executed run passed in
  `49062981219`.
- The parser fuzz target found a panic in the ASS event splitter: it sliced at
  byte nine, which cuts through any multibyte character after the keyword.
  Payloads now start after the colon, so `Comment:` and `Picture:` no longer
  lose a character either; the centisecond parser uses a checked slice.
- The TTML writer hardcoded `xml:lang="en"`, so an Arabic or French document
  came back as English. It now writes the first cue's language, keeps each
  cue's own tag, and drops values that are not BCP-47-shaped. Untagged cues
  also inherit the root `<tt>` language on read instead of losing it.
- `cargo doc` now builds with warnings denied in the Ubuntu CI check job; the
  first run of that gate exposed and fixed an unescaped generic in a core doc
  comment.
- EBU-TT-D rejects a multibyte colour value instead of slicing through a UTF-8
  character, and keeps a real space between two spans instead of dropping it
  with the layout indentation.
- The EBU STL writer lost the hour when a rounded frame carried 59:59.999 into
  the next hour, and wrapped the last second before 99 hours to 99:00:00. It now
  carries through minutes into the hour and refuses a carry past the 99-hour
  field; a regression test covers both ends.

#### Known limits

- 398 of the 429 C# format identifiers are still unimplemented. The twenty-two
  shipped families cover thirty-one identifiers; the parity matrix counts
  identifiers, not families.
- Adobe Encore uses the C# default 23.976 frame rate and writes four fields on
  a fixed clock; a dropped/duplicated NTSC frame is not modelled beyond the
  semicolon label. `LineTabNewLine` keeps author line breaks rather than
  applying the C# editor's line-length rebalancing. Avid Caption, Spruce and
  JACOsub share the fixed-clock limit, and their drop-frame identifiers are
  labels, not drop-frame arithmetic (D-051).
- EBU-TT Part 1 is a documented subset: global teletext settings, images,
  embedded fonts, animation, `<span>` timing, deep style inheritance and GSI
  metadata projection are not interpreted; unknown cue elements are dropped
  while their text is kept (D-052).
- SCC decoding is the pop-on subset: roll-up captions are skipped, 608 colour,
  italic and alignment codes are not carried into the cue text, the timecode
  frame field is read at 30 fps, and a drop-frame separator is accepted without
  applying drop-frame arithmetic. Avid STL refuses text over 112 bytes or
  outside Windows-1252 rather than truncating it; the C# version truncates.
- EBU STL refuses text the selected character table cannot represent, does not
  implement the C# writer's Chinese 16-bit Unicode headers, does not emit
  teletext box/double-height codes, and accepts a 1,024-byte header-only file
  that the C# detector rejects. A colour tag read from a file whose header says
  open subtitling is not written back, and an en dash reads back as an em dash
  because both use the 0D0h code.
- No local ASR/OCR/TTS/translation runtime, video preview, waveform or AI panel
  executes.
- No installer or signed artifact exists, and tag-triggered publication has not
  run.
- Windows and macOS compile and test, but their desktop windows are not
  launched in CI.

### Added (earlier wave — counts and format list are historical)
- Cargo workspace: 26 crates + CLI + desktop stub, toolchain pinned to 1.100.0,
  workspace lints (clippy `-D warnings`), rustfmt config.
- GitHub CI: fmt/clippy/test/check across ubuntu+windows+macos; security scans
  (gitleaks, cargo-audit, cargo-deny, CodeQL, SBOM); fuzz smoke; release
  automation with provenance attestation and SHA-256 checksums. All actions
  pinned to verified SHAs.
- Security policy and tooling: `deny.toml` (GPL/LGPL/CC-BY-NC deny-by-default),
  `.gitleaks.toml`, `clippy.toml` (untrusted-input rules), `SECURITY.md`.
- `subtitle-formats`: SubRip (.srt), WebVTT (.vtt) and SubStation Alpha
  (.ass/.ssa) parsers and writers, ported from the C# implementation and
  verified against the original repository's own fixture files.
- `ai-orchestrator`: the eight provider traits from
  `AUDIT/AI_PROVIDER_ARCHITECTURE.md` §5 with contract tests, plus the privacy
  gate (destination classification, offline hard-block, loopback exemption).
- `database`, `settings`, `gpu-runtime`, `subtitle-engine`, `application`
  crate skeletons.
- `ai-orchestrator`: the gated invoker (a denial never reaches the provider),
  the router (the failure classes of the design's §10.2, with a privacy denial
  ending the walk), and an OpenAI-compatible cloud adapter - translation,
  generation and streaming - tested against a loopback server this repo starts
  itself.
- `model-manager`: the model store - SHA-256 verification streamed against the
  published vector, verified-then-rename installation, digest-conflict refusal,
  free-space/RAM/VRAM checks against caller-supplied measurements - plus the
  download path with resume, pause, cancel and truncation refused in flight,
  and the HTTP `Range` source a real download takes.
- `asr-engine`: the FAST/BALANCED/MAXIMUM ACCURACY profiles as code, carrying
  the Arabic evidence measured in this repository rather than a model card.
- Migration mappings for the original's providers: the 32 translation entries
  and the 35 STT identifiers, each fact read from the C# sources.
- Desktop application: the production shell on iced, with open/save/new,
  insert/delete/split, undo/redo, a virtualized 10,000-row grid and a text
  editor, all driving a document model that is tested without a window.

### Fixed (earlier wave)
- Workspace passes `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` (173 tests) locally and on
  all three CI operating systems.