# Feature Parity Matrix — Subtitle Edit → Rust

**Source of truth:** the C# tree under `src/` (READ-ONLY). Counts are measured on this host unless marked **UNVERIFIED**.
**Related:** `AUDIT/REPOSITORY_AUDIT.md` (architecture), `AUDIT/RUST_ARCHITECTURE.md` (target design), `AUDIT/MIGRATION_PLAN.md` (phases).

## How to read this matrix

Every row carries a **Rust migration priority**:

- **P0** — land in Phase 1 (MVP). Core interchange/subtitling formats and the engine traits without which the product cannot open/save a subtitle. Judgment, not measured telemetry.
- **P1** — Phase 2. Common professional/broadcast/NLE and web formats; high-value engines and UI features.
- **P2** — Phase 3+. Rare/legacy/niche formats, image-only subpicture variants, `UnknownSubtitle` fallbacks, `JsonTypeOnlyLoad` load-only stubs, and long-tail engines/UI.

No feature is omitted because it is hard. Anything the prior audit could not verify is flagged **UNVERIFIED**.

## Rust implementation status

One hundred fifty distinct of the 429 C# identifiers had a Rust
implementation at Wave 13 (279 remained); **418 distinct identifiers now ship
on `engineering/wave12-integration` after the Wave 16 reconciliation, M2,
U3/U4/Belle merges, the Wave 17 named formats A, named batch B, CANVASs
SSTG1, Blu-ray TextST, Unknown 37–47, ARIB B-36/B24 reader and Unknown
103–108 (11 remain: 8 C# helper/base identifiers and 3 formats C# leaves
unregistered), and the 418 matrix rows carry 418 unique identifiers (no
duplicates)**. The matrix
below still describes the C# source; this table is the Rust status, and
`AUDIT/FORMAT_CAPABILITY_MATRIX.json` is the authoritative registration list
(**418 registrations: 394 text, 24 binary; 371 writable, 47 read-only**;
Wave 16 E3b, U2, U6, U5, M2, U3, U4, Belle Nuit plus `SamiYouTube`, with the
`SAMI`, `Netflix IMSC 1.1 Japanese` and `Scenarist Closed Captions`
identifiers corrected to their C# names, and Wave 17 `AbcIViewer`,
`AdobeAfterEffectsFtme`, `Cappella`, `CaptionAssistant`, read-only
`CaptionsInc`, `GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte`,
`CanvassSstg1`, read-only `TextSt`, writable `Unknown 37`–`Unknown 47`,
read-only `ARIB` and writable `Unknown 103`–`Unknown 108`).

| C# identifier(s) | Rust module | Status | Tests |
|---|---|---|---|
| `SubRip` | `srt` | Done | unit + original fixtures |
| `WebVTT` | `vtt` | Done | unit + original fixtures |
| `AdvancedSubStationAlpha` | `assa` | Done | unit + original fixture |
| `YouTubeSbv` | `sbv` | Done | unit |
| `MicroDvd` | `microdvd` | Done | unit |
| `MPlayer2` | `mpl2` | Done | unit |
| `TMPlayer` | `tmplayer` | Done | unit |
| `Lrc` | `lrc` | Done | unit |
| `Sami`, `SamiModern`, `SamiAvDicPlayer`, `SamiYouTube` | `sami`, `legacy_misc_formats_e2` | Done for the shared on-disk family (`Sami` rejects `</SYNC>`; the three subclass variants accept open and closed forms) | unit |
| `TimedText10` | `ttml` | Done for the practical TTML 1.0 subset | unit |
| `EbuTtD` | `ebuttd` | Done for the EBU-TT-D distribution profile | unit + original test sample |
| `RealTime` | `realtime` | Done | unit |
| `SubViewer20` | `subviewer` | Done | unit |
| `AvidStl` | `avidstl` | Done for the binary Avid layout; refuses overlong or non-Windows-1252 text instead of truncating it | unit |
| `Ebu` | `ebu` | Done for open and teletext EBU STL; refuses text the selected character table cannot represent and does not implement the Chinese 16-bit Unicode headers; teletext box (`0Bh`/`0Ah`) and double-height (`0Dh`) emission is available through `EbuStlTeletextOptions`/`to_bytes_with_options` (Rust defaults off, C# defaults on; open subtitling ignores the options like C#); detection rejects 1,024-byte header-only files as the C# detector does while direct loading still reads them (D-047) | unit |
| `DvbTeletext` | `dvb_teletext` | Done for the binary `.dvbttx` reader and writer, registered as `DvbTeletext` with the name `DVB Teletext`; the module family carries the Hamming and page tables, parser and writer | unit + 3 fixtures |
| `ScenaristClosedCaptions` | `scc` | Done for pop-on captions with C# colour/italic/alignment markup and drop-frame arithmetic, and for roll-up captions in the pragmatic CEA-608 RU2/RU3/RU4 plus carriage-return subset (not a full roll-up state machine; the writer emits pop-on only; C# truncation/unknown-character fallback stays a documented refusal) (D-046) | unit + C# parity |
| `AdobeEncore`, `AdobeEncoreLineTabNewLine`, `AdobeEncoreLineTabs`, `AdobeEncoreTabs`, `AdobeEncoreWithLineNumbers`, `AdobeEncoreWithLineNumbersNtsc` | `adobe_encore` | Done for all six line layouts; `LineTabNewLine` ports the C# `AutoBreakLineMoreThanTwoLines` DP with C# 43/33 defaults and continuation indentation (called only for 3+ line cues), writers strip tags with `RemoveHtmlTags(text, true)` semantics, readers replace `//` joins and alternate `@Italic@` then run `FixInvalidItalicTags`, and frame-rate-aware constructors exist (default 23.976). Remaining approximation: the short-cue split omits the C# `AutoBreakLinePrivate`/`TextSplit.AutoBreak` heuristics and language detection; no C# fixture corpus (D-048, D-051) | unit + desktop `.txt` Save-As |
| `AvidCaption`, `AvidCaptionDropFrame` | `avid_caption` | Done for both variants; the marker block, frame times and the C# bad-end-frame repair. The clock is the C# default 23.976 and the drop-frame identifier is a label, not drop-frame arithmetic (D-051) | unit + detection |
| `Spruce`, `SpruceWithSpace` | `spruce` | Done for both separator variants; style toggles, line breaks and alignment directives. The clock is the C# default 23.976 (D-051) | unit + detection |
| `JacoSub` | `jacosub` | Done; comment commands and frame times through the non-clamping C# conversion. The clock is the C# default 23.976 (D-051) | unit + detection |
| `SubViewer10` | `subviewer1` | Done; header directives, hundredths carry and round trip | unit |
| `EbuTt` | `ebu_tt` | Done as a documented subset: document structure, timing, spans, cell-grid regions, referential styles with bounded `<style>` chain resolution (depth 3, cycle guard) and colour-spelling normalization to `#rrggbb`; teletext global settings, images, embedded fonts, animation and span begin/end timing are not interpreted (D-052) | unit + detection |
| `Scenarist` | `scenarist` | Done for `hh:mm:ss:ff` cue lines with frame-rate-aware constructors (default 23.976), and the C# 24 ms end-time adjustment (D-051) | unit + detection |
| `SonyDVDArchitect`, `SonyDVDArchitectExplicitDuration`, `SonyDVDArchitectTabs`, `SonyDVDArchitectWithLineNumbers`, `SonyDVDArchitectLineAndDuration`, `SonyDVDArchitectLineDurationLength` | `sony_dvd_architect` | Done for all six centisecond, millisecond and frame variants; the module header records the deliberate C# differences | unit + detection |
| `Csv`, `Csv2`, `Csv3`, `Csv4`, `Csv5`, `CsvDaVinci`, `CsvExcel`, `CsvNuendo` | `csv_family` | Done for the eight `.csv` variants; the module header records the deliberate C# differences | unit + detection |
| `Tsv1`, `Tsv2` | `tsv` | Done for the two `.tsv` variants; registered before the chapter text formats so `AudacityLabels` does not claim integer tab-separated rows | unit + detection |
| `AudacityLabels`, `FfmpegMetadataChapters`, `OgmChapters` | `chapter_text_formats` | Done for `.txt` labels, `.ffmeta` metadata chapters and `.txt` OGM chapters | unit + detection |
| `TimedText200604` | `timed_text_drafts` | Done for the 2006-04 namespace subset: `<br>`, italic spans, style references and XML entities; the CData and Ooyala variants are not implemented | unit + detection |
| `TimedText` | `timed_text_drafts` | Done for the 2006-10 namespace subset: `<br>`, italic spans, style references and XML entities | unit + detection |
| `AvidDvd` | `avid_dvd` | Done for `number start end` cue lines with `.tif/.tiff/.png/.bmp` bitmaps and the Sonic Scenarist exclusion | unit + detection |
| `AvidLocationMarkers` | `avid_location_markers` | Done for the tab-separated marker list with the C# `FixShortDisplayTimes` repair over point cues | unit + detection |
| `AdobePremiereMarkersCsv` | `premiere_markers` | Done for the CSV export's header, tab-separated fields and drop-frame clocks | unit |
| `AdobePremierePrProj` | `premiere_prproj` | Done for the gzip-wrapped project XML's text clips; read-only, as the C# `ToText` throws | unit |
| `Spt`, `Sptx` | `spt` | Done for both binary records; read-only, because the C# writers never write record content (D-061) | unit + detection |
| `SubUrbia` | `suburbia` | Done for the JSON document's cues, comments and identifier; reads the joined lines, which the C# `StringBuilder` bug means it cannot (D-062) | unit + round trip |
| `YouTubeChapters` | `youtube_chapters` | Done for the description list's `[h:]mm:ss[sep]title` lines, including the optional hours group's backtracking and the zero entry the writer adds | unit + round trip |
| `YouTubeTimedText` | `youtube_timed_text` | Done for the `timedtext format="3"` document, its head pens, window positions and styles and its timed `<s>` runs; the `.srv3` and `.xml` alternate extensions are not representable in the `SubtitleFormat` trait and the named-colour table is hex plus a short name list | unit + round trip |
| `NetflixTimedText` | `netflix_tt` | Done for the TTML 1.0 document carrying the `>Netflix Subtitle` title and a parseable `begin`; the base loader cleanups (trim, blank-line collapse, default `{\an2}` drop) and the C# `Length > 6` alignment-strip guard are ported; the documented style-index/inheritance, div timing and header-mutation subset remains (D-060) | unit + detection |
| `NetflixImsc11Japanese` | `netflix_tt` | Done for the `.xml` document carrying the Japanese profile styling marker; region definitions, ruby and the tail trim are read/written; neither C# reader does kinsoku or long-line splitting, and the documented style-index/inheritance subset remains (D-060) | unit + detection |
| `FinalCutProXml` | `fcp_xmeml` | Done for the xmeml v5 `generatoritem` document: frame counts in child elements, the `str`/`str1`/`str2`/`sourcetext`/`text` parameter fallbacks, the style value list, and frame-rate-aware constructors (default 23.976) for the writer clock because the Rust workspace has no process-wide frame-rate setting (D-051); the writer's uuid is derived rather than a `Guid` | unit + round trip |
| `FinalCutProTestXml`, `FinalCutProTest2Xml` | `fcp_xmeml` | Done; both are the base shape with their own identifier, detection and round trip | unit + round trip |
| `FinalCutProImage` | `fcp_xmeml` | Done as a reader; the writer refuses, because the C# `ToText` throws `NotImplementedException` and writing a file that looks right and holds no cues would lose data | unit + read-only assertion |
| `FinalCutProXXml`, `FinalCutProXmlGap`, `FinalCutProXmlName`, `FinalCutProXCM` | `fcp_fcpxml` | Done for the four shape walks (`<clip`, gap title, title `name`, chapter marker); they accept any root version, as the C# markers do | unit + round trip |
| `FinalCutProXml13`, `FinalCutProXml14`, `FinalCutProXml14Text` | `fcp_fcpxml` | Done for the 1.2/1.3 and 1.4/1.5 root versions and the 1.4 title-text shape; frame-rate-aware constructors follow the pinned C# `FinalCutProXml15.cs` frame-duration/NDF-DF/format-name mapping (default 23.976), with the C# version gate | unit + round trip |
| `FinalCutProXmlCaptions` | `fcp_fcpxml` | Done for the caption lane walk, the parent-clip offset arithmetic and the sequence `tcStart`; the C# image and font fallbacks are not ported | unit + round trip |
| `FinalCutProXml15`, `…16`, `…17`, `…18`, `…19`, `…110`, `…111`, `…112`, `…113` | `fcp_fcpxml` | Done: one engine per root version, the rational media-time walk with frame-rate-aware frame duration/time scale/NDF-DF (default 23.976), per-run styling with the definitions beside `<text>`, and the duplicate-cue suppression the C# applies | unit + round trip |
| `FinalCutProXml114` | `fcp_fcpxml` | Done, including the future-version rule its `VersionRegex` carries | unit + round trip |
| `MatroskaChaptersXml` | `matroska_chapters` | Done for the `Chapters`/`ChapterAtom` document: start times, the first display title, the nested flag and the C# derived ends (next start, last chapter plus 4 s). `ChapterTimeEnd`, UIDs and language metadata are ignored exactly as the C# reader does. The writer emits sequential UIDs, `HH:MM:SS.mmm000000` starts and `und`, and flattens nested atoms as the C# writer does. Parsing is a bounded XML subset with DTDs refused, not a full `XmlDocument` | unit + fixture parity |
| `AQTitle`, `BdnXml`, `Bilibili`, `CaraokeXml` | `misc_p2_formats` | Done for the four miscellaneous text shapes; the module header records the 23.976 default clock, the dependency-free XML/JSON scanners and that BDN reads the C# writer's simplified schema | 13 unit |
| `DvdSubtitle`, `DvdSubtitleSystem`, `DvSubtitle` | `dvd_subtitle` | Done for the DVDSubtitle, DVD Subtitle System and DV Subtitle `.dv`/`.sub`/`.txt` shapes; the DV ASCII-to-Serbian-Latin mapping matches the C# reader and the module header records the strict error and default-clock limits | 17 unit |
| `DvdStudioPro`, `DvdStudioProSpace`, `DvdStudioProSpaceGraphic`, `DvdStudioProSpaceOne`, `DvdStudioProSpaceOneSemicolon` | `dvd_studio_pro` | Done for the five text variants; the graphic variant is named `DVD Studio Pro with space (graphic)` to avoid the C# name collision, and the semicolon variant reads the NTSC comment rate while writing the 23.976 default | 11 unit |
| `SwiftInterchange2`, `SwiftText`, `SwiftTextLineNoAndDur`, `SwiftTextLineNumber` | `swift_text` | Done for all four Swift text variants: frame-quantized durations, seconds within 0–59 for line#+dur and Interchange2, a blank line between cue blocks, separate `# ALIGN`/`# ROW` lines and paragraph reset on load; the module header records the deterministic video filename and placeholder date for Interchange2 | 21 unit |
| `CapMakerPlus`, `Captionate`, `CaptionateMs` | `capmaker_captionate` | Done: CapMaker Plus is a binary `.cap`, Captionate and Captionate MS are text/XML; the module header records the fixed record shape, Windows-1252 and rounding deviations | 26 unit |
| `Edius4Frames`, `Edius4Ms`, `EdiusMarkerList2Frames`, `EdiusMarkerList2Ms`, `EdiusMarkerList3Frames`, `EdiusMarkerList3Ms` | `edius_markers` | Done for the two `.xml` and four `.csv` marker shapes; CSV comments are quoted correctly on write, and the frame clock is re-derived from milliseconds | 19 unit |
| `CheetahCaptionAsc`, `CheetahCaption`, `CheetahCaptionOld` | `cheetah` | Done for the binary `.cap` pair and the `.asc` text companion using C# default settings (23.976, 24 ms gap, 1000/8000 ms bounds, 15 cps); the 200-byte `IsMine` floor is asserted against the `EA 22` header | 22 unit |
| `MacCaption10`, `NciCaption`, `NciTimedRollUpCaptions` | `maccaption_nci` | Done for MacCaption 1.0 and the NCI text roll-up format, with NCI Caption as a read-only binary `.cap`; MacCaption 1.0 reads and writes plain-text payload columns and does not reconstruct CEA-608/708 ANC payloads | 24 unit |
| `AwsTranscribeJson` | `aws_transcribe_json` | Done for the AWS Transcribe JSON transcript (items with start/end seconds and first alternative); registered as `AWS Transcribe` (`.json`), with a dependency-free JSON parser that rejects malformed documents and decodes standard JSON escapes | 7 unit |
| `CcExtractorTimedTranscript` | `cc_extractor_timed_transcript` | Done for the CCExtractor timed transcript `.ttxt` (`hh:mm:ss,mmm\|hh:mm:ss,mmm\|MODE\|text` lines, consecutive same-timestamp lines merged into one paragraph); writer emits `POP`; malformed lines are skipped and zero parsed cues fail the load | 7 unit |
| `F4Rtf`, `F4Text`, `F4Xml` | `f4_text` | Done for the three F4 containers; the inline time code stores cue end times only (first start is 0, each later start is the previous end), with round-half-to-even deciseconds | 18 unit |
| `ElrPrint`, `ELRStudioClosedCaption` | `elr_studio` | Done: ELR Studio print is text; ELRStudio Closed Caption is a read-only binary container whose detector and loader need the real path | 12 unit |
| `RhozetHarmonic`, `RhozetHarmonicImage` | `rhozet_harmonic` | Done for the text `Title` and image-path `Image` payloads in the shared `<TitlerData>` XML; malformed input fails instead of loading empty | 14 unit |
| `EZTitlesBinary`, `EZTSubtitlesProject` | `eztitles` | Done: EZT XML is a bounded text/XML reader-writer; EZTitles binary is a read-only binary `.ezt` in the binary registry, with the default 23.976 clock and frame-rate inference | 21 unit |
| `DfxpBasic`, `IsmtDfxp` | `dfxp_ismt` | Done: DFXP Basic is TTML 1.0 with the `basic` markers; HBO GO is a read-only text reader for decoded ISMT TTML and does not parse the MP4/ISMT container | 12 unit |
| `DCinemaInterop`, `DCinemaSmpte2007`, `DCinemaSmpte2010`, `DCinemaSmpte2014` | `dcinema_xml` | Done for Interop and the three SMPTE DCST namespaces; the module reads declared edit/time-code rates and couples the writer's rate to its header | 28 unit |
| `Cavena890` | `cavena890` | Done for the binary `.890` record layout; the module uses English defaults, 23.976 and a cp1252-oriented text mapping instead of full per-language glyph tables | 11 unit |
| `ItunesTimedText` | `itunes_timed_text` | Done for `.itt` detection, TTML loading and the built-in iTunes header; process-wide style/template settings and old inline styling conversion are not ported | 7 unit |
| `Lrc3DigitsMs`, `LrcNoEndTime` | `lrc_variants` | Done for the three-digit millisecond and no-end-time `.lrc` variants; ASCII digits, default gap/display bounds and no `AutoBreakLine` reflow | 9 unit |
| `SoftNiColonSub`, `SoftNiSub` | `softni` | Done for the period and colon clock variants; frames use the C# default 23.976 and the module header records the bounded-input and italic-repair differences | 8 unit |
| `TmpegEncXml` | `tmpegenc_xml` | Done for TMPGEnc VME (`.xsubtitle`), including its XML layout positions and CDATA text; bounded hand-rolled XML scanning with DTD refusal and no global settings | 8 unit |
| `SmpteTt2052` | `smpte_tt2052` | Done for the SMPTE-TT 2052 marker and TTML shape; the frame rate is read from `ttp:frameRate` or defaults to 30 fps | 6 unit |
| `Rtf1`, `Rtf2` | `rtf_legacy` | Done for the legacy RTF tokenizer and both `\pard` shapes (Rtf1 carries the reading-speed field); missing ends use the optimal-display helper | 10 unit |
| `Grid608`, `InqScribe`, `NVivoTranscript`, `OtterAi`, `PE2`, `SmartTitler`, `Ted20`, `Titra`, `ZeroG` | `misc_formats_m2` | Done for the nine text shapes; `Ted20` is read-only because the C# `ToText` returns `"Not supported!"`. The module header records the C# divergences (ASCII-only scanners, no `AutoBreakLine`/`RemoveUnneededSpaces`, Grid 608 character counting, InqScribe per-load frame rate, NVivo hour-width quirk, OtterAi negative-time formatting, PE2 trailing cue, SmartTitler font scanner, Ted20 8 KiB chunked reader) | 22 unit |
| `TSB4`, `WinCaps32` | `misc_formats_m2` | Done as binary readers; both read-only (C# `ToText` returns `"Not supported!"` / throws `NotImplementedException`); TSB4 maps code pages to `encoding_rs` labels and clamps frames | 22 unit |
| `UnknownSubtitle59`–`UnknownSubtitle69` | `unknown_subtitle_batch_u3` | Done for the 11 text shapes (all writable); the module header records the C# divergences (no `AutoBreakLine` reflow for 59/65, 23.976 default frame clock, ASCII matchers, UTF-16 suffix length, clock clamping and the hand-written XML reader for 67) | 35 unit |
| `UnknownSubtitle70`–`UnknownSubtitle80` | `unknown_subtitle_batch_u4` | Done for the 11 text shapes (all writable); the module header records the C# divergences (23.976 default frame arithmetic, stylized tag round-trip, derived end times, hand-written XML readers for 76/78, fixed-prefix alignment for 79 and `//` line breaks for 80) | 11 unit |
| `BelleNuitSubtitler` | `belle_nuit` | Done for the `.stp` plist-style `titlelist`, `/tc` clocks, style-to-ASS alignment mapping and italic repair; the writer emits the static XML skeleton and the local scanner refuses DTD-defined entities, as the module header records | 20 unit |
| `GpacTtxt`, `Dost`, `Drtic`, `Eeg708`, `Footage`, `Fte` | `named_formats_w17_b` | Done for the six text shapes; `Dost` and `Fte` are read-only because the C# `ToText` returns `"Not implemented"` and throws `NotImplementedException`. The module header records the C# divergences (GPAC `sampleTime` chaining, DOST `$DROP=` frame handling, Drtic inheriting MicroDVD with its `JRT2` header, EEG 708 next-caption end pairing, Footage 23.976 time-code arithmetic and 2000-character limit, FTE 73-byte path-read records with the C# duration recalculation) | 11 unit |
| `CanvassSstg1` | `canvass_sstg1`, `jet_database` | Done as a read-only binary `.sdb` reader over a read-only Jet 4 page reader (shared `jet_database` module); the C# `ToText` returns `"Not supported!"` and Rust returns `SerializeFailed`. The module header records the empty-database `LoadFailed` policy, unknown `iFrameType` 29.97 fallback, char-index token positions and `AwayFromZero` frame rounding | 16 unit |

No registered C# format is missing from the Rust registry: 418 of the 429
identifiers are registered and the 11 remaining are 8 C# base/helper
identifiers (`AribB24Decoder`, `AribB24Tables`, `DCinemaEditRate`,
`FormatLanguage`, `SubtitleFormat`, `SubtitleFormatLimits`, `TtmlHeadIndex`,
`WebVttAutoCaptionsCleaner`) plus 3 formats C# itself leaves out of its active
registry (`FinalDraftTemplate2`, `Idx`, `Smil30`; they exist in
`legacy_misc_formats_e2` and are deliberately unregistered, matching C#). A
family count and an identifier count are not interchangeable: one SAMI reader
covers three C# class names, and several C# classes are variants of one
on-disk shape.

## Rust quality-check status

The C# editor's `FixCommonErrors` family both detects and repairs timing and
text problems. The Rust engine detects and repairs every finding except a
sorted-order retime; each finding names its rule and threshold.

| C# source | Rust module | Status | Tests |
|---|---|---|---|
| `FixOverlappingDisplayTimes`, `FixShortDisplayTimes`, `FixLongDisplayTimes`, `FixShortGaps`, `FixEmptyLines`, `FixLongLines`, plus the reading-speed and duplicate-text checks | `subtitle-engine::validation` | Partial: reports overlaps, negative/short/long durations, a configurable minimum gap, empty cues, line count and length, reading speed and repeated visible text. All eleven C# `TextLengthCalculator` strategies are ported under their class names; the preferences panel edits the strategy and every threshold; spacing is measured against the previous cue in start-time order, and the short-gap repair walks the same order; the minimum gap defaults to the C# profile's 24 ms; an ASSA/SSA document ignores brace comments while other formats keep them as text; the C# fix rules repair every finding except a sorted-order retime, and the desktop applies them as one undo step (D-053, D-054) | 51 engine tests + desktop preference, live-check, ASSA and repair tests |

The desktop toolbar counts findings, its panel opens the selected cue's row, and
its Fix all action repairs them as one undo step, reporting what stayed unfixed.
The preferences panel selects the counting strategy and edits every threshold;
there is still no rule enable/disable list.

---

## A. Subtitle formats — all 429 handlers

`src/src/libse/SubtitleFormats/` contains **429 .cs files**: 395 concrete `SubtitleFormat` subclasses, plus `SubtitleFormat.cs`, `SubtitleFormatLimits.cs` (base/support) and `FormatLanguage.cs` (helper). All concrete handlers implement abstract `LoadSubtitle` (parse) and `ToText` (write) and `IsMine` (auto-detect).

**Kind** is derived from the overridable `IsTextBased` (defaults `true`): verified `IsTextBased => false` on `CanvassSstg1`, `EZTitlesBinary`, `Ebu`, `DvbTeletext`. All other handlers are treated as **Text** at API level (per-format image/text behaviour not re-verified per file — **UNVERIFIED** for individual rows beyond the four flagged). **Parse = Yes** for every concrete handler (abstract `LoadSubtitle`). **Write = No** only for `JsonTypeOnlyLoad1`–`6`, whose `ToText` returns `string.Empty` (load-only stubs); **Write = Yes** elsewhere. Two files present on disk are commented out of the active `AllSubtitleFormats` registry: `Idx` and `Smil30`.

Human name is each class's `Name`/`NameOfFormat` value where extractable; `<see Name property>` = the const/literal pattern was not matched by the extraction script (class name is the authoritative code identifier). After the Wave 16 reconciliation the eight rows still carrying `<see Name property>` are all non-format helper classes (`AribB24Decoder`, `AribB24Tables`, `DCinemaEditRate`, `FormatLanguage`, `SubtitleFormat`, `SubtitleFormatLimits`, `TtmlHeadIndex`, `WebVttAutoCaptionsCleaner`); every registered format row now carries its C# `Name`/`NameOfFormat` value (35 names reconciled, including `SAMI YouTube`).

| # | Class | File | Human name | Kind | Parse | Write | Priority | Notes |
|---|---|---|---|---|---|---|---|---|
| 1 | AbcIViewer | AbcIViewer.cs | ABC iView | Text | Yes | Yes | P2 |  |
| 2 | AdobeAfterEffectsFTME | AdobeAfterEffectsFTME.cs | Adobe After Effects ft-MarkerExporter | Text | Yes | Yes | P2 |  |
| 3 | AdobeEncore | AdobeEncore.cs | Adobe Encore | Text | Yes | Yes | P1 | Rust: `adobe_encore` |
| 4 | AdobeEncoreLineTabNewLine | AdobeEncoreLineTabNewLine.cs | Adobe Encore (line#/tabs/n) | Text | Yes | Yes | P1 | Rust: `adobe_encore`; author line breaks kept |
| 5 | AdobeEncoreLineTabs | AdobeEncoreLineTabs.cs | Adobe Encore (line/tabs) | Text | Yes | Yes | P1 | Rust: `adobe_encore` |
| 6 | AdobeEncoreTabs | AdobeEncoreTabs.cs | Adobe Encore (tabs) | Text | Yes | Yes | P1 | Rust: `adobe_encore` |
| 7 | AdobeEncoreWithLineNumbers | AdobeEncoreWithLineNumbers.cs | Adobe Encore w. line# | Text | Yes | Yes | P1 | Rust: `adobe_encore` |
| 8 | AdobeEncoreWithLineNumbersNtsc | AdobeEncoreWithLineNumbersNtsc.cs | Adobe Encore NTSC | Text | Yes | Yes | P1 | Rust: `adobe_encore`; semicolon time codes |
| 9 | AdobePremiereMarkersCsv | AdobePremiereMarkersCsv.cs | Adobe Premiere Markers | Text | Yes | Yes | P1 |  |
| 10 | AdobePremierePrProj | AdobePremierePrProj.cs | Adobe Premiere PrProj Xml | Text | Yes | Yes | P1 |  |
| 11 | AdvancedSubStationAlpha | AdvancedSubStationAlpha.cs | Advanced Sub Station Alpha | Text | Yes | Yes | P0 |  |
| 12 | AQTitle | AQTitle.cs | AQTitle | Text | Yes | Yes | P2 | Rust: `misc_p2_formats` |
| 13 | AribB24Decoder | AribB24Decoder.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 14 | AribB24Tables | AribB24Tables.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 15 | AribB36 | AribB36.cs | ARIB | Text | Yes | Yes | P2 |  |
| 16 | AudacityLabels | AudacityLabels.cs | Audacity labels | Text | Yes | Yes | P2 | Rust: `chapter_text_formats` |
| 17 | AvidCaption | AvidCaption.cs | Avid Caption | Text | Yes | Yes | P1 |  |
| 18 | AvidCaptionDropFrame | AvidCaptionDropFrame.cs | Avid Caption Drop Frame | Text | Yes | Yes | P1 |  |
| 19 | AvidDvd | AvidDvd.cs | Avid DVD | Text | Yes | Yes | P1 |  |
| 20 | AvidLocationMarkers | AvidLocationMarkers.cs | Avid Loc Markers | Text | Yes | Yes | P1 |  |
| 21 | AvidStl | AvidStl.cs | Avid STL | Text | Yes | Yes | P0 | Rust: `avidstl` binary reader/writer |
| 22 | AwsTranscribeJson | AwsTranscribeJson.cs | AWS Transcribe | Text | Yes | Yes | P2 | Rust: `aws_transcribe_json` |
| 23 | Ayato | Ayato.cs | Ayato | Text | Yes | Yes | P2 |  |
| 24 | BdnXml | BdnXml.cs | BDN Xml | Text | Yes | Yes | P2 | Rust: `misc_p2_formats` (also reads the C# writer's simplified schema) |
| 25 | BelleNuitSubtitler | BelleNuitSubtitler.cs | Belle Nuit Subtitler | Text | Yes | Yes | P2 |  |
| 26 | Bilibili | Bilibili.cs | Bilibili json | Text | Yes | Yes | P2 | Rust: `misc_p2_formats` |
| 27 | CanvassSstg1 | CanvassSstg1.cs | CANVASs SSTG1 | Image | Yes | Yes | P2 |  |
| 28 | CapMakerPlus | CapMakerPlus.cs | CapMaker Plus | Text | Yes | Yes | P2 | Rust: `capmaker_captionate` (binary `.cap`) |
| 29 | Cappella | Cappella.cs | Cappella | Text | Yes | Yes | P2 |  |
| 30 | CaptionAssistant | CaptionAssistant.cs | Caption Assistant | Text | Yes | Yes | P2 |  |
| 31 | Captionate | Captionate.cs | Captionate | Text | Yes | Yes | P2 | Rust: `capmaker_captionate` |
| 32 | CaptionateMs | CaptionateMs.cs | Captionate MS | Text | Yes | Yes | P2 | Rust: `capmaker_captionate` |
| 33 | CaptionsInc | CaptionsInc.cs | Caption Inc | Text | Yes | Yes | P2 |  |
| 34 | CaraokeXml | CaraokeXml.cs | Caraoke Xml | Text | Yes | Yes | P2 | Rust: `misc_p2_formats` |
| 35 | Cavena890 | Cavena890.cs | Cavena 890 | Text | Yes | Yes | P2 | Rust: `cavena890` (binary `.890`; English defaults and cp1252-oriented mapping) |
| 36 | CcExtractorTimedTranscript | CcExtractorTimedTranscript.cs | CCExtractor Timed Transcript | Text | Yes | Yes | P2 | Rust: `cc_extractor_timed_transcript` |
| 37 | CheetahCaptionAsc | CheetahCaptionAsc.cs | Cheetah Caption ASC | Text | Yes | Yes | P2 | Rust: `cheetah` (ASC text) |
| 38 | CheetahCaption | CheetahCaption.cs | Cheetah Caption | Text | Yes | Yes | P2 | Rust: `cheetah` (binary `.cap`; default settings) |
| 39 | CheetahCaptionOld | CheetahCaptionOld.cs | Cheetah Caption Old | Text | Yes | Yes | P2 | Rust: `cheetah` (binary `.cap`; default settings) |
| 40 | Chk | Chk.cs | CHK | Text | Yes | Yes | P2 |  |
| 41 | ClqttJson | ClqttJson.cs | CLQTT JSON | Text | Yes | Yes | P2 |  |
| 42 | Cmaft | Cmaft.cs | CMAF Text | Text | Yes | Yes | P2 |  |
| 43 | CombinedXml | CombinedXml.cs | Combined xml | Text | Yes | Yes | P2 |  |
| 44 | Csv2 | Csv2.cs | Csv2 | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 45 | Csv3 | Csv3.cs | Csv3 | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 46 | Csv4 | Csv4.cs | Csv4 | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 47 | Csv5 | Csv5.cs | Csv5 | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 48 | Csv | Csv.cs | Csv | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 49 | CsvDaVinci | CsvDaVinci.cs | Csv DaVinci | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 50 | CsvExcel | CsvExcel.cs | Csv Excel | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 51 | CsvNuendo | CsvNuendo.cs | Csv Nuendo | Text | Yes | Yes | P2 | Rust: `csv_family` |
| 52 | DaVinciResolveMarkerEdl | DaVinciResolveMarkerEdl.cs | DaVinci Resolve Marker EDL | Text | Yes | Yes | P2 |  |
| 53 | DCinemaEditRate | DCinemaEditRate.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 54 | DCinemaInterop | DCinemaInterop.cs | D-Cinema interop | Text | Yes | Yes | P2 | Rust: `dcinema_xml` |
| 55 | DCinemaSmpte2007 | DCinemaSmpte2007.cs | D-Cinema SMPTE 2007 | Text | Yes | Yes | P2 | Rust: `dcinema_xml` |
| 56 | DCinemaSmpte2010 | DCinemaSmpte2010.cs | D-Cinema SMPTE 2010 | Text | Yes | Yes | P2 | Rust: `dcinema_xml` |
| 57 | DCinemaSmpte2014 | DCinemaSmpte2014.cs | D-Cinema SMPTE 2014 | Text | Yes | Yes | P2 | Rust: `dcinema_xml` |
| 58 | DfxpBasic | DfxpBasic.cs | DFXP Basic | Text | Yes | Yes | P2 | Rust: `dfxp_ismt` (DFXP Basic) |
| 59 | DigiBeta | DigiBeta.cs | DigiBeta | Text | Yes | Yes | P2 |  |
| 60 | DlDd | DlDd.cs | dl dd span | Text | Yes | Yes | P2 |  |
| 61 | Dost | Dost.cs | DOST | Text | Yes | Yes | P2 |  |
| 62 | Drtic | Drtic.cs | Drtic | Text | Yes | Yes | P2 |  |
| 63 | DvbTeletext | DvbTeletext.cs | DVB Teletext | Image | Yes | Yes | P0 |  |
| 64 | DvdStudioPro | DvdStudioPro.cs | DVD Studio Pro | Text | Yes | Yes | P2 | Rust: `dvd_studio_pro` |
| 65 | DvdStudioProSpace | DvdStudioProSpace.cs | DVD Studio Pro with space | Text | Yes | Yes | P2 | Rust: `dvd_studio_pro` (same name as the graphic variant in C#) |
| 66 | DvdStudioProSpaceGraphic | DvdStudioProSpaceGraphic.cs | DVD Studio Pro with space | Image | Yes | Yes | P2 | Rust: `dvd_studio_pro` (named DVD Studio Pro with space (graphic)) |
| 67 | DvdStudioProSpaceOne | DvdStudioProSpaceOne.cs | DVD Studio Pro with one space | Text | Yes | Yes | P2 | Rust: `dvd_studio_pro` |
| 68 | DvdStudioProSpaceOneSemicolon | DvdStudioProSpaceOneSemicolon.cs | DVD Studio Pro with one space/semicolon | Text | Yes | Yes | P2 | Rust: `dvd_studio_pro` (reads the NTSC comment rate; writes the 23.976 default) |
| 69 | DvdSubtitle | DvdSubtitle.cs | DVDSubtitle | Text | Yes | Yes | P2 | Rust: `dvd_subtitle` (DVDSubtitle) |
| 70 | DvdSubtitleSystem | DvdSubtitleSystem.cs | DVD Subtitle System | Text | Yes | Yes | P2 | Rust: `dvd_subtitle` (DVD Subtitle System) |
| 71 | DvSubtitle | DvSubtitle.cs | DV Subtitle | Text | Yes | Yes | P2 | Rust: `dvd_subtitle` (DV Subtitle; the legacy ASCII-to-Serbian-Latin mapping matches the C# reader) |
| 72 | Ebu | Ebu.cs | EBU STL | Image | Yes | Yes | P0 | Rust: `ebu` binary reader/writer |
| 73 | EbuTt | EbuTt.cs | EBU-TT | Text | Yes | Yes | P0 |  |
| 74 | EbuTtD | EbuTtD.cs | EBU-TT-D | Text | Yes | Yes | P0 |  |
| 75 | Edius4Frames | Edius4Frames.cs | Edius 4 Frames | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 76 | Edius4Ms | Edius4Ms.cs | Edius 4 Ms | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 77 | EdiusMarkerList2Frames | EdiusMarkerList2Frames.cs | Edius Marker List 2 Frames | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 78 | EdiusMarkerList2Ms | EdiusMarkerList2Ms.cs | Edius Marker List 2 Ms | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 79 | EdiusMarkerList3Frames | EdiusMarkerList3Frames.cs | Edius Marker List 3 Frames | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 80 | EdiusMarkerList3Ms | EdiusMarkerList3Ms.cs | Edius Marker List 3 Ms | Text | Yes | Yes | P2 | Rust: `edius_markers` |
| 81 | Edl | Edl.cs | EDL | Text | Yes | Yes | P2 |  |
| 82 | Eeg708 | Eeg708.cs | EEG 708 | Text | Yes | Yes | P2 |  |
| 83 | ElrPrint | ElrPrint.cs | ELR Studio print | Text | Yes | Yes | P2 | Rust: `elr_studio` (ELR Studio print) |
| 84 | ELRStudioClosedCaption | ELRStudioClosedCaption.cs | ELRStudio Closed Caption | Text | Yes | Yes | P2 | Rust: `elr_studio` (read-only binary container; needs the real path) |
| 85 | ESubXf | ESubXf.cs | ESUB-XF | Text | Yes | Yes | P2 |  |
| 86 | EZTitlesBinary | EZTitlesBinary.cs | EZTitles binary | Image | Yes | Yes | P2 | Rust: `eztitles` (read-only binary `.ezt` in the binary registry) |
| 87 | EZTSubtitlesProject | EZTSubtitlesProject.cs | EZT XML | Text | Yes | Yes | P2 | Rust: `eztitles` (EZT XML) |
| 88 | F4Rtf | F4Rtf.cs | F4 Rich Text Format | Text | Yes | Yes | P2 | Rust: `f4_text` (stores cue end times only) |
| 89 | F4Text | F4Text.cs | F4 Text | Text | Yes | Yes | P2 | Rust: `f4_text` (stores cue end times only) |
| 90 | F4Xml | F4Xml.cs | F4 Xml | Text | Yes | Yes | P2 | Rust: `f4_text` (stores cue end times only) |
| 91 | FabSubtitler | FabSubtitler.cs | FAB Subtitler | Text | Yes | Yes | P2 |  |
| 92 | FfmpegMetadataChapters | FfmpegMetadataChapters.cs | FFmpeg metadata chapters | Text | Yes | Yes | P2 | Rust: `chapter_text_formats` |
| 93 | FilmEditXml | FilmEditXml.cs | Film Edit xml | Text | Yes | Yes | P2 |  |
| 94 | FinalCutProImage | FinalCutProImage.cs | Final Cut Pro Image | Image | Yes | Yes | P1 |  |
| 95 | FinalCutProTest2Xml | FinalCutProTest2Xml.cs | Final Cut Pro Test2 Xml | Text | Yes | Yes | P1 |  |
| 96 | FinalCutProTestXml | FinalCutProTextXml.cs | Final Cut Pro Test Xml | Text | Yes | Yes | P1 |  |
| 97 | FinalCutProXCM | FinalCutProXCM.cs | Final Cut Pro X Chapter Marker | Text | Yes | Yes | P1 |  |
| 98 | FinalCutProXml110 | FinalCutProXml110.cs | Final Cut Pro Xml 1.10 | Text | Yes | Yes | P1 |  |
| 99 | FinalCutProXml111 | FinalCutProXml111.cs | Final Cut Pro Xml 1.11 | Text | Yes | Yes | P1 |  |
| 100 | FinalCutProXml112 | FinalCutProXml112.cs | Final Cut Pro Xml 1.12 | Text | Yes | Yes | P1 |  |
| 101 | FinalCutProXml113 | FinalCutProXml113.cs | Final Cut Pro Xml 1.13 | Text | Yes | Yes | P1 |  |
| 102 | FinalCutProXml114 | FinalCutProXml114.cs | Final Cut Pro Xml 1.14 | Text | Yes | Yes | P1 |  |
| 103 | FinalCutProXml13 | FinalCutProXml13.cs | Final Cut Pro Xml 1.3 | Text | Yes | Yes | P1 |  |
| 104 | FinalCutProXml14 | FinalCutProXml14.cs | Final Cut Pro Xml 1.4 | Text | Yes | Yes | P1 |  |
| 105 | FinalCutProXml14Text | FinalCutProXml14Text.cs | Final Cut Pro Xml 1.4 Text | Text | Yes | Yes | P1 |  |
| 106 | FinalCutProXml15 | FinalCutProXml15.cs | Final Cut Pro Xml 1.5 | Text | Yes | Yes | P1 |  |
| 107 | FinalCutProXml16 | FinalCutProXml16.cs | Final Cut Pro Xml 1.6 | Text | Yes | Yes | P1 |  |
| 108 | FinalCutProXml17 | FinalCutProXml17.cs | Final Cut Pro Xml 1.7 | Text | Yes | Yes | P1 |  |
| 109 | FinalCutProXml18 | FinalCutProXml18.cs | Final Cut Pro Xml 1.8 | Text | Yes | Yes | P1 |  |
| 110 | FinalCutProXml19 | FinalCutProXml19.cs | Final Cut Pro Xml 1.9 | Text | Yes | Yes | P1 |  |
| 111 | FinalCutProXmlCaptions | FinalCutProXmlCaptions.cs | Final Cut Pro Xml Captions | Text | Yes | Yes | P1 |  |
| 112 | FinalCutProXml | FinalCutProXml.cs | Final Cut Pro Xml | Text | Yes | Yes | P1 |  |
| 113 | FinalCutProXmlGap | FinalCutProXmlGap.cs | Final Cut Xml Gap | Text | Yes | Yes | P1 |  |
| 114 | FinalCutProXmlName | FinalCutProXmlName.cs | Final Cut Pro Xml Name | Text | Yes | Yes | P1 |  |
| 115 | FinalCutProXXml | FinalCutProXXml.cs | Final Cut Pro X Xml | Text | Yes | Yes | P1 |  |
| 116 | FinalDraftTemplate2 | FinalDraftTemplate2.cs | Final Draft Template 2 | Text | Yes | Yes | P2 |  |
| 117 | FlashXml | FlashXml.cs | Flash Xml | Text | Yes | Yes | P2 |  |
| 118 | FLVCoreCuePoints | FLVCoreCuePoints.cs | FLVCoreCuePoints | Text | Yes | Yes | P2 |  |
| 119 | Footage | Footage.cs | Footage | Text | Yes | Yes | P2 |  |
| 120 | FormatLanguage | FormatLanguage.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 121 | Fte | Fte.cs | FTE | Text | Yes | Yes | P2 |  |
| 122 | GooglePlayJson | GooglePlayJson.cs | Google Play json | Text | Yes | Yes | P2 |  |
| 123 | GpacTtxt | GpacTtxt.cs | GPAC TTXT | Text | Yes | Yes | P2 |  |
| 124 | Gremots | Gremots.cs | Gremots json | Text | Yes | Yes | P2 |  |
| 125 | Grid608 | Grid608.cs | Grid 608 | Text | Yes | Yes | P2 |  |
| 126 | HollyStarJson | HollyStarJson.cs | HoliStar Json | Text | Yes | Yes | P2 |  |
| 127 | IaiSub | IaiSub.cs | IAI subtitle | Text | Yes | Yes | P2 |  |
| 128 | Idx | Idx.cs | VobSub index file | Text | Yes | Yes | P2 | (file present, commented out of active AllSubtitleFormats registry) |
| 129 | ImageLogicAutocaption | ImageLogicAutocaption.cs | Image Logic Autocaption | Text | Yes | Yes | P2 |  |
| 130 | InqScribe | InqScribe.cs | InqScribe 1.1 | Text | Yes | Yes | P2 |  |
| 131 | IsmtDfxp | IsmtDfxp.cs | HBO GO | Text | Yes | Yes | P2 | Rust: `dfxp_ismt` (read-only text reader for decoded ISMT TTML; no MP4/ISMT container parsing) |
| 132 | IssXml | IssXml.cs | ATS ISS | Text | Yes | Yes | P2 |  |
| 133 | ItunesTimedText | ItunesTimedText.cs | iTunes Timed Text | Text | Yes | Yes | P2 | Rust: `itunes_timed_text` (TTML subset and built-in iTunes header) |
| 134 | JacoSub | JacoSub.cs | JACOsub | Text | Yes | Yes | P2 |  |
| 135 | JsonAeneas | JsonAeneas.cs | JSON Aeneas | Text | Yes | Yes | P2 |  |
| 136 | JsonArchtime | JsonArchtime.cs | JSON Archtime project | Text | Yes | Yes | P2 |  |
| 137 | Json | Json.cs | JSON | Text | Yes | Yes | P2 |  |
| 138 | JsonTed | JsonTed.cs | JSON TED | Text | Yes | Yes | P2 |  |
| 139 | JsonType10 | JsonType10.cs | JSON Type 10 | Text | Yes | Yes | P2 |  |
| 140 | JsonType11 | JsonType11.cs | JSON Type 11 | Text | Yes | Yes | P2 |  |
| 141 | JsonType12 | JsonType12.cs | JSON Type 12 | Text | Yes | Yes | P2 |  |
| 142 | JsonType13 | JsonType13.cs | JSON Type 13 | Text | Yes | Yes | P2 |  |
| 143 | JsonType14 | JsonType14.cs | JSON Type 14 | Text | Yes | Yes | P2 |  |
| 144 | JsonType15 | JsonType15.cs | JSON Type 15 | Text | Yes | Yes | P2 |  |
| 145 | JsonType16 | JsonType16.cs | JSON Type 16 | Text | Yes | Yes | P2 |  |
| 146 | JsonType17 | JsonType17.cs | JSON Type 17 | Text | Yes | Yes | P2 |  |
| 147 | JsonType18 | JsonType18.cs | JSON Type 18 | Text | Yes | Yes | P2 |  |
| 148 | JsonType19 | JsonType19.cs | JSON Type 19 | Text | Yes | Yes | P2 |  |
| 149 | JsonType20 | JsonType20.cs | JSON Type 20 | Text | Yes | Yes | P2 |  |
| 150 | JsonType21 | JsonType21.cs | JSON Type 21 | Text | Yes | Yes | P2 |  |
| 151 | JsonType22 | JsonType22.cs | JSON Type 22 | Text | Yes | Yes | P2 |  |
| 152 | JsonType23 | JsonType23.cs | JSON Type 23 | Text | Yes | Yes | P2 |  |
| 153 | JsonType24 | JsonType24.cs | JSON Type 24 | Text | Yes | Yes | P2 |  |
| 154 | JsonType2 | JsonType2.cs | JSON Type 2 | Text | Yes | Yes | P2 |  |
| 155 | JsonType3 | JsonType3.cs | JSON Type 3 | Text | Yes | Yes | P2 |  |
| 156 | JsonType4 | JsonType4.cs | JSON Type 4 | Text | Yes | Yes | P2 |  |
| 157 | JsonType5 | JsonType5.cs | JSON Type 5 | Text | Yes | Yes | P2 |  |
| 158 | JsonType6 | JsonType6.cs | JSON Type 6 | Text | Yes | Yes | P2 |  |
| 159 | JsonType7 | JsonType7.cs | JSON Type 7 | Text | Yes | Yes | P2 |  |
| 160 | JsonType8b | JsonType8b.cs | JSON Type 8b | Text | Yes | Yes | P2 |  |
| 161 | JsonType8 | JsonType8.cs | JSON Type 8 | Text | Yes | Yes | P2 |  |
| 162 | JsonType9 | JsonType9.cs | JSON Type 9 | Text | Yes | Yes | P2 |  |
| 163 | JsonTypeOnlyLoad1 | JsonTypeOnlyLoad1.cs | JSON Type Only load 1 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 164 | JsonTypeOnlyLoad2 | JsonTypeOnlyLoad2.cs | JSON Type Only load 2 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 165 | JsonTypeOnlyLoad3 | JsonTypeOnlyLoad3.cs | JSON Type Only load 3 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 166 | JsonTypeOnlyLoad4 | JsonTypeOnlyLoad4.cs | JSON Type Only load 4 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 167 | JsonTypeOnlyLoad5 | JsonTypeOnlyLoad5.cs | JSON Type Only load 5 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 168 | JsonTypeOnlyLoad6 | JsonTypeOnlyLoad6.cs | JSON Type Only load 6 | Text | Yes | No (load-only; ToText returns empty) | P2 |  |
| 169 | KanopyHtml | KanopyHtml.cs | Kanopy Html | Text | Yes | Yes | P2 |  |
| 170 | KaraokeCdgCreatorText | KaraokeCdgCreatorText.cs | Karaoke CDG Creator text | Text | Yes | Yes | P2 |  |
| 171 | LambdaCap | LambdaCap.cs | Lambda Cap | Text | Yes | Yes | P2 |  |
| 172 | Lrc3DigitsMs | Lrc3DigitsMs.cs | LRC Lyrics ms | Text | Yes | Yes | P2 | Rust: `lrc_variants` (LRC Lyrics ms) |
| 173 | Lrc | Lrc.cs | LRC Lyrics | Text | Yes | Yes | P2 |  |
| 174 | LrcNoEndTime | LrcNoEndTime.cs | LRC Lyrics, no end time | Text | Yes | Yes | P2 | Rust: `lrc_variants` (LRC Lyrics, no end time) |
| 175 | MacCaption10 | MacCaption10.cs | MacCaption 1.0 | Text | Yes | Yes | P2 | Rust: `maccaption_nci` (plain-text payload columns; no CEA-608/708 ANC decode) |
| 176 | MacSub | MacSub.cs | MacSub | Text | Yes | Yes | P2 |  |
| 177 | MagicVideoTitler | MagicVideoTitler.cs | Magic Video Titler | Text | Yes | Yes | P2 |  |
| 178 | MatroskaChaptersXml | MatroskaChaptersXml.cs | Matroska chapters | Text | Yes | Yes | P0 | Implemented in `matroska_chapters`; see the Rust status table above |
| 179 | MediaTransData | MediaTransData.cs | MediaTransData | Text | Yes | Yes | P2 |  |
| 180 | MicroDvd | MicroDvd.cs | MicroDVD | Text | Yes | Yes | P0 |  |
| 181 | MidwayInscriberCGX | MidwayInscriberCGX.cs | Midway Inscriber CG-X | Text | Yes | Yes | P2 |  |
| 182 | MPlayer2 | MPlayer2.cs | MPlayer2 | Text | Yes | Yes | P2 |  |
| 183 | MsOfficeWorkbook | MsOfficeWorkbook.cs | MS Office Workbook | Text | Yes | Yes | P2 |  |
| 184 | NciCaption | NciCaption.cs | NCI Caption | Text | Yes | Yes | P2 | Rust: `maccaption_nci` (read-only binary `.cap`) |
| 185 | NciTimedRollUpCaptions | NciTimedRollUpCaptions.cs | NCI Timed Roll Up Captions | Text | Yes | Yes | P2 | Rust: `maccaption_nci` |
| 186 | NetflixImsc11Japanese | NetflixImsc11Japanese.cs | Netflix IMSC 1.1 Japanese | Text | Yes | Yes | P1 |  |
| 187 | NetflixTimedText | NetflixTimedText.cs | Netflix Timed Text | Text | Yes | Yes | P1 |  |
| 188 | NinsightXml | NinsightXml.cs | Ninsight Xml | Text | Yes | Yes | P2 |  |
| 189 | NkhCuePoints | NkhCuePoints.cs | NkhCuePoints | Text | Yes | Yes | P2 |  |
| 190 | NVivoTranscript | NVivoTranscript.cs | nVivo transcript | Text | Yes | Yes | P2 |  |
| 191 | OgmChapters | OgmChapters.cs | OGM Chapters | Text | Yes | Yes | P2 | Rust: `chapter_text_formats` |
| 192 | OpenDvt | OpenDvt.cs | OpenDVT | Text | Yes | Yes | P2 |  |
| 193 | Oresme | Oresme.cs | Oresme | Text | Yes | Yes | P2 |  |
| 194 | OresmeDocXDocument | OresmeDocXDocument.cs | Oresme Docx document | Text | Yes | Yes | P2 |  |
| 195 | OtterAi | OtterAi.cs | Otter AI transcription | Text | Yes | Yes | P2 |  |
| 196 | Pac | Pac.cs | PAC (Screen Electronics) | Text | Yes | Yes | P0 |  |
| 197 | PacUnicode | PacUnicode.cs | PAC Unicode (UniPac) | Text | Yes | Yes | P0 |  |
| 198 | PE2 | PE2.cs | PE2 | Text | Yes | Yes | P2 |  |
| 199 | PhoenixSubtitle | PhoenixSubtitle.cs | Phoenix Subtitle | Text | Yes | Yes | P2 |  |
| 200 | PinnacleImpression | PinnacleImpression.cs | Pinnacle Impression | Text | Yes | Yes | P2 |  |
| 201 | PlayCaptionsFreeEditor | PlayCaptionsFreeEditor.cs | Play Captions FreeEditor | Text | Yes | Yes | P2 |  |
| 202 | PListCaption | PListCaption.cs | PList Caption xml | Text | Yes | Yes | P2 |  |
| 203 | Pns | Pns.cs | PNS | Text | Yes | Yes | P2 |  |
| 204 | PodcastIndexer | PodcastIndexer.cs | PodcastIndexer | Text | Yes | Yes | P2 |  |
| 205 | ProjectionSubtitleList | ProjectionSubtitleList.cs | Projection Subtitle List | Text | Yes | Yes | P2 |  |
| 206 | QubeMasterImport | QubeMasterImport.cs | QubeMasterPro Import | Text | Yes | Yes | P2 |  |
| 207 | QuickTimeText | QuickTimeText.cs | QuickTime text | Text | Yes | Yes | P2 |  |
| 208 | Rdf1 | Rdf1.cs | Rdf1 | Text | Yes | Yes | P2 |  |
| 209 | RealTime | RealTime.cs | RealTime | Text | Yes | Yes | P2 |  |
| 210 | RhozetHarmonic | RhozetHarmonic.cs | Rhozet Harmonic | Text | Yes | Yes | P2 | Rust: `rhozet_harmonic` |
| 211 | RhozetHarmonicImage | RhozetHarmonicImage.cs | Rhozet Harmonic Image | Image | Yes | Yes | P2 | Rust: `rhozet_harmonic` (image path payload) |
| 212 | Rtf1 | Rtf1.cs | RTF 1 | Text | Yes | Yes | P2 | Rust: `rtf_legacy` |
| 213 | Rtf2 | Rtf2.cs | RTF 2 | Text | Yes | Yes | P2 | Rust: `rtf_legacy` |
| 214 | RxMarker | RxMarker.cs | RX marker | Text | Yes | Yes | P2 |  |
| 215 | SamiAvDicPlayer | SamiAvDicPlayer.cs | SAMI AVDicPlayer | Text | Yes | Yes | P2 |  |
| 216 | Sami | Sami.cs | SAMI | Text | Yes | Yes | P0 |  |
| 217 | SamiModern | SamiModern.cs | SAMI modern | Text | Yes | Yes | P0 |  |
| 218 | SamiYouTube | SamiYouTube.cs | SAMI YouTube | Text | Yes | Yes | P0 |  |
| 219 | SatBoxPng | SatBoxPng.cs | SatBox png | Image | Yes | Yes | P2 |  |
| 220 | ScenaristClosedCaptions | ScenaristClosedCaptions.cs | Scenarist Closed Captions | Text | Yes | Yes | P0 | Rust: `scc`, pop-on and roll-up captions with C# styles/alignment and drop-frame (D-046) |
| 221 | ScenaristClosedCaptionsDropFrame | ScenaristClosedCaptionsDropFrame.cs | Scenarist Closed Captions Drop Frame | Text | Yes | Yes | P0 | Rust: `scc` (`ScenaristClosedCaptionsDropFrame`, 29.97 drop-frame clock) |
| 222 | Scenarist | Scenarist.cs | Scenarist | Text | Yes | Yes | P0 | Rust: `scenarist` |
| 223 | SeImageHtmlIndex | SeImageHtmlIndex.cs | SE image HTML index | Image | Yes | Yes | P2 |  |
| 224 | SmartTitler | SmartTitler.cs | Smart Titler | Text | Yes | Yes | P2 |  |
| 225 | Smil30 | Smil30.cs | SMIL 3.0 | Text | Yes | Yes | P2 | (file present, commented out of active AllSubtitleFormats registry) |
| 226 | SmilTimesheetData | SmilTimesheetData.cs | SMIL Timesheet | Text | Yes | Yes | P2 |  |
| 227 | SmpteTt2052 | SmpteTt2052.cs | SMPTE-TT 2052 | Text | Yes | Yes | P2 | Rust: `smpte_tt2052` (TTML subset; frame rate from the document or 30 fps default) |
| 228 | SoftNiColonSub | SoftNiColonSub.cs | SoftNi colon sub | Text | Yes | Yes | P2 | Rust: `softni` (SoftNi colon sub) |
| 229 | SoftNiSub | SoftNiSub.cs | SoftNi sub | Text | Yes | Yes | P2 | Rust: `softni` (SoftNi sub) |
| 230 | Son | Son.cs | SON | Text | Yes | Yes | P2 |  |
| 231 | SonicDvdProducer | SonicDvdProducer.cs | Sonic DVD Producer | Image | Yes | Yes | P2 |  |
| 232 | SonicScenaristBitmaps | SonicScenaristBitmaps.cs | Sonic Scenarist Bitmaps | Image | Yes | Yes | P2 |  |
| 233 | SonyDVDArchitect | SonyDVDArchitect.cs | Sony DVDArchitect | Text | Yes | Yes | P0 | Rust: `sony_dvd_architect` |
| 234 | SonyDVDArchitectExplicitDuration | SonyDVDArchitectExplicitDuration.cs | Sony DVDArchitect Explicit duration | Text | Yes | Yes | P2 | Rust: `sony_dvd_architect` |
| 235 | SonyDVDArchitectLineAndDuration | SonyDVDArchitectLineAndDuration.cs | Sony DVDArchitect line/duration | Text | Yes | Yes | P2 | Rust: `sony_dvd_architect` |
| 236 | SonyDVDArchitectLineDurationLength | SonyDVDArchitectLineDurationLength.cs | Sony DVDArchitect line/dur/length | Text | Yes | Yes | P2 | Rust: `sony_dvd_architect` |
| 237 | SonyDVDArchitectTabs | SonyDVDArchitectTabs.cs | Sony DVDArchitect Tabs | Text | Yes | Yes | P2 | Rust: `sony_dvd_architect` |
| 238 | SonyDVDArchitectWithLineNumbers | SonyDVDArchitectWithLineNumbers.cs | Sony DVDArchitect w. line# | Text | Yes | Yes | P2 | Rust: `sony_dvd_architect` |
| 239 | Spc | Spc.cs | DVD Junior SPC | Text | Yes | Yes | P2 |  |
| 240 | Speechmatics | Speechmatics.cs | Speechmatics | Text | Yes | Yes | P2 |  |
| 241 | Spruce | Spruce.cs | Spruce Subtitle File | Text | Yes | Yes | P1 |  |
| 242 | SpruceWithSpace | SpruceWithSpace.cs | Spruce Subtitle With Space | Text | Yes | Yes | P1 |  |
| 243 | Spt | Spt.cs | spt | Text | Yes | Yes | P1 |  |
| 244 | Sptx | Sptx.cs | sptx | Text | Yes | Yes | P1 |  |
| 245 | SpuImage | SpuImage.cs | SPU Image | Image | Yes | Yes | P2 |  |
| 246 | StructuredTitles | StructuredTitles.cs | Structured titles | Text | Yes | Yes | P2 |  |
| 247 | SubRip | SubRip.cs | SubRip | Text | Yes | Yes | P0 |  |
| 248 | SubStationAlpha | SubStationAlpha.cs | Sub Station Alpha | Text | Yes | Yes | P0 |  |
| 249 | SubtitleEditorProject | SubtitleEditorProject.cs | Subtitle Editor Project | Text | Yes | Yes | P2 |  |
| 250 | SubtitleFormat | SubtitleFormat.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 251 | SubtitleFormatLimits | SubtitleFormatLimits.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 252 | SubUrbia | SubUrbia.cs | SubUrbia | Text | Yes | Yes | P1 |  |
| 253 | SubViewer10 | SubViewer10.cs | SubViewer 1.0 | Text | Yes | Yes | P0 |  |
| 254 | SubViewer20 | SubViewer20.cs | SubViewer 2.0 | Text | Yes | Yes | P0 |  |
| 255 | SwiftInterchange2 | SwiftInterchange2.cs | Swift Interchange File V2 | Text | Yes | Yes | P2 | Rust: `swift_text` (Swift Interchange File V2) |
| 256 | SwiftText | SwiftText.cs | Swift text | Text | Yes | Yes | P2 | Rust: `swift_text` (Swift text) |
| 257 | SwiftTextLineNoAndDur | SwiftTextLineNoAndDur.cs | Swift text line# +dur | Text | Yes | Yes | P2 | Rust: `swift_text` (Swift text line# +dur; falls back to DURATION when TIMEOUT is a placeholder) |
| 258 | SwiftTextLineNumber | SwiftTextLineNumber.cs | Swift text line# | Text | Yes | Yes | P2 | Rust: `swift_text` (Swift text line#) |
| 259 | Ted20 | Ted20.cs | TED Caption 2.0 | Text | Yes | Yes | P2 |  |
| 260 | TextST | TextST.cs | Blu-ray TextST | Text | Yes | Yes | P2 |  |
| 261 | TimeCodesOnly2 | TimeCodesOnly2.cs | Time Codes Only 2 | Text | Yes | Yes | P2 |  |
| 262 | TimedImagesXml | TimedImagesXml.cs | Timed Images XML | Image | Yes | Yes | P2 |  |
| 263 | TimedText10 | TimedText10.cs | Timed Text 1.0 | Text | Yes | Yes | P0 |  |
| 264 | TimedText200604CData | TimedText200604CData.cs | Timed Text draft 2006-04 CDATA | Text | Yes | Yes | P2 |  |
| 265 | TimedText200604 | TimedText200604.cs | Timed Text draft 2006-04 | Text | Yes | Yes | P0 | Rust: `timed_text_drafts` (2006-04) |
| 266 | TimedText200604Ooyala | TimedText200604Ooyala.cs | Timed Text draft 2006-04 Ooyala | Text | Yes | Yes | P2 |  |
| 267 | TimedTextBase64Image | TimedTextBase64Image.cs | Timed Text Base64 Image | Image | Yes | Yes | P2 |  |
| 268 | TimedText | TimedText.cs | Timed Text draft 2006-10 | Text | Yes | Yes | P0 | Rust: `timed_text_drafts` (2006-10) |
| 269 | TimedTextImage | TimedTextImage.cs | Timed Text Image | Image | Yes | Yes | P2 |  |
| 270 | TimedTextImsc11 | TimedTextImsc11.cs | Timed Text IMSC 1.1 | Text | Yes | Yes | P0 |  |
| 271 | TimedTextImscRosetta | TimedTextImscRosetta.cs | Timed Text IMSC Rosetta | Text | Yes | Yes | P2 |  |
| 272 | TimedTextNoNs | TimedTextNoNs.cs | Timed Text No Namespace | Text | Yes | Yes | P2 |  |
| 273 | TimelineAscii | TimelineAscii.cs | Timeline ascii | Text | Yes | Yes | P2 |  |
| 274 | TimelineFootageAscii | TimelineFootageAscii.cs | Timeline footage ascii | Text | Yes | Yes | P2 |  |
| 275 | TimelineMvt | TimelineMvt.cs | Timeline mvt | Text | Yes | Yes | P2 |  |
| 276 | TimeXml2 | TimeXml2.cs | Xml 2 | Text | Yes | Yes | P2 |  |
| 277 | TimeXml | TimeXml.cs | Xml | Text | Yes | Yes | P2 |  |
| 278 | TitleExchangePro | TitleExchangePro.cs | TitleExchange Pro | Text | Yes | Yes | P2 |  |
| 279 | Titra | Titra.cs | Titra | Text | Yes | Yes | P2 |  |
| 280 | TmpegEncAW5 | TmpegEncAW5.cs | TMPGEnc AW5 | Text | Yes | Yes | P2 |  |
| 281 | TmpegEncText | TmpegEncText.cs | Tmpeg Encoder Text | Text | Yes | Yes | P2 |  |
| 282 | TmpegEncXml | TmpegEncXml.cs | TMPGEnc VME | Text | Yes | Yes | P2 | Rust: `tmpegenc_xml` (TMPGEnc VME, `.xsubtitle`) |
| 283 | TMPlayer | TMPlayer.cs | TMPlayer | Text | Yes | Yes | P2 |  |
| 284 | Tmx14 | Tmx14.cs | Translation Memory xml | Text | Yes | Yes | P2 |  |
| 285 | TranscriberXml | TranscriberXml.cs | Transcriber Xml | Text | Yes | Yes | P2 |  |
| 286 | TranscriptiveJson | TranscriptiveJson.cs | Transcriptive Json | Text | Yes | Yes | P2 |  |
| 287 | TSB4 | TSB4.cs | TSB4 | Text | Yes | Yes | P2 |  |
| 288 | Tsv1 | Tsv1.cs | Tsv1 | Text | Yes | Yes | P2 | Rust: `tsv` |
| 289 | Tsv2 | Tsv2.cs | Tsv2 | Text | Yes | Yes | P2 | Rust: `tsv` |
| 290 | TtmlHeadIndex | TtmlHeadIndex.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 291 | TurboTitler | TurboTitler.cs | TurboTitler | Text | Yes | Yes | P2 |  |
| 292 | TwentyThreeJson | TwentyThreeJson.cs | TwentyThree json | Text | Yes | Yes | P2 |  |
| 293 | TwentyThreeJsonEmbed | TwentyThreeJsonEmbed.cs | TwentyThree json embed | Text | Yes | Yes | P2 |  |
| 294 | TwentyThreeJsonEmbedWebSrt | TwentyThreeJsonEmbedWebSrt.cs | TwentyThree json embed srt | Text | Yes | Yes | P2 |  |
| 295 | UleadSubtitleFormat | UleadSubtitleFormat.cs | Ulead subtitle format | Text | Yes | Yes | P2 |  |
| 296 | Ultech130 | Ultech130.cs | Ultech 1.30 Caption | Text | Yes | Yes | P2 |  |
| 297 | UniversalSubtitleFormat | UniversalSubtitleFormat.cs | Universal Subtitle Format | Text | Yes | Yes | P2 |  |
| 298 | UnknownSubtitle100 | UnknownSubtitle100.cs | Unknown 100 | Text | Yes | Yes | P2 |  |
| 299 | UnknownSubtitle101 | UnknownSubtitle101.cs | Unknown 101 | Text | Yes | Yes | P2 |  |
| 300 | UnknownSubtitle102 | UnknownSubtitle102.cs | Unknown 102 | Text | Yes | Yes | P2 |  |
| 301 | UnknownSubtitle103 | UnknownSubtitle103.cs | Unknown 103 | Text | Yes | Yes | P2 |  |
| 302 | UnknownSubtitle104 | UnknownSubtitle104.cs | Unknown 104 | Text | Yes | Yes | P2 |  |
| 303 | UnknownSubtitle105 | UnknownSubtitle105.cs | Unknown 105 | Text | Yes | Yes | P2 |  |
| 304 | UnknownSubtitle106 | UnknownSubtitle106.cs | Unknown 106 | Text | Yes | Yes | P2 |  |
| 305 | UnknownSubtitle107 | UnknownSubtitle107.cs | Unknown 107 | Text | Yes | Yes | P2 |  |
| 306 | UnknownSubtitle108 | UnknownSubtitle108.cs | Unknown 108 | Text | Yes | Yes | P2 |  |
| 307 | UnknownSubtitle10 | UnknownSubtitle10.cs | Unknown 10 | Text | Yes | Yes | P2 |  |
| 308 | UnknownSubtitle11 | UnknownSubtitle11.cs | Unknown 11 | Text | Yes | Yes | P2 |  |
| 309 | UnknownSubtitle12 | UnknownSubtitle12.cs | Unknown 12 | Text | Yes | Yes | P2 |  |
| 310 | UnknownSubtitle13 | UnknownSubtitle13.cs | Unknown 13 | Text | Yes | Yes | P2 |  |
| 311 | UnknownSubtitle14 | UnknownSubtitle14.cs | Unknown 14 | Text | Yes | Yes | P2 |  |
| 312 | UnknownSubtitle15 | UnknownSubtitle15.cs | Unknown 15 | Text | Yes | Yes | P2 |  |
| 313 | UnknownSubtitle16 | UnknownSubtitle16.cs | Unknown 16 | Text | Yes | Yes | P2 |  |
| 314 | UnknownSubtitle17 | UnknownSubtitle17.cs | Unknown 17 | Text | Yes | Yes | P2 |  |
| 315 | UnknownSubtitle18 | UnknownSubtitle18.cs | Unknown 18 | Text | Yes | Yes | P2 |  |
| 316 | UnknownSubtitle19 | UnknownSubtitle19.cs | Unknown 19 | Text | Yes | Yes | P2 |  |
| 317 | UnknownSubtitle1 | UnknownSubtitle1.cs | Unknown 1 | Text | Yes | Yes | P2 |  |
| 318 | UnknownSubtitle20 | UnknownSubtitle20.cs | Unknown 20 | Text | Yes | Yes | P2 |  |
| 319 | UnknownSubtitle21 | UnknownSubtitle21.cs | Unknown 21 | Text | Yes | Yes | P2 |  |
| 320 | UnknownSubtitle22 | UnknownSubtitle22.cs | Unknown 22 | Text | Yes | Yes | P2 |  |
| 321 | UnknownSubtitle23 | UnknownSubtitle23.cs | Unknown 23 | Text | Yes | Yes | P2 |  |
| 322 | UnknownSubtitle24 | UnknownSubtitle24.cs | Unknown 24 | Text | Yes | Yes | P2 |  |
| 323 | UnknownSubtitle25 | UnknownSubtitle25.cs | Unknown 25 | Text | Yes | Yes | P2 |  |
| 324 | UnknownSubtitle26 | UnknownSubtitle26.cs | Unknown 26 | Text | Yes | Yes | P2 |  |
| 325 | UnknownSubtitle27 | UnknownSubtitle27.cs | Unknown 27 | Text | Yes | Yes | P2 |  |
| 326 | UnknownSubtitle28 | UnknownSubtitle28.cs | Unknown 28 | Text | Yes | Yes | P2 |  |
| 327 | UnknownSubtitle29 | UnknownSubtitle29.cs | Unknown 29 | Text | Yes | Yes | P2 |  |
| 328 | UnknownSubtitle2 | UnknownSubtitle2.cs | Unknown 2 | Text | Yes | Yes | P2 |  |
| 329 | UnknownSubtitle30 | UnknownSubtitle30.cs | Unknown 30 | Text | Yes | Yes | P2 |  |
| 330 | UnknownSubtitle31 | UnknownSubtitle31.cs | Unknown 31 | Text | Yes | Yes | P2 |  |
| 331 | UnknownSubtitle32 | UnknownSubtitle32.cs | Unknown 32 | Text | Yes | Yes | P2 |  |
| 332 | UnknownSubtitle33 | UnknownSubtitle33.cs | Unknown 33 | Text | Yes | Yes | P2 |  |
| 333 | UnknownSubtitle34 | UnknownSubtitle34.cs | Unknown 34 | Text | Yes | Yes | P2 |  |
| 334 | UnknownSubtitle35 | UnknownSubtitle35.cs | Unknown 35 | Text | Yes | Yes | P2 |  |
| 335 | UnknownSubtitle36 | UnknownSubtitle36.cs | Unknown 36 | Text | Yes | Yes | P2 |  |
| 336 | UnknownSubtitle37 | UnknownSubtitle37.cs | Unknown 37 | Text | Yes | Yes | P2 |  |
| 337 | UnknownSubtitle38 | UnknownSubtitle38.cs | Unknown 38 | Text | Yes | Yes | P2 |  |
| 338 | UnknownSubtitle39 | UnknownSubtitle39.cs | Unknown 39 | Text | Yes | Yes | P2 |  |
| 339 | UnknownSubtitle3 | UnknownSubtitle3.cs | Unknown 3 | Text | Yes | Yes | P2 |  |
| 340 | UnknownSubtitle40 | UnknownSubtitle40.cs | Unknown 40 | Text | Yes | Yes | P2 |  |
| 341 | UnknownSubtitle41 | UnknownSubtitle41.cs | Unknown 41 | Text | Yes | Yes | P2 |  |
| 342 | UnknownSubtitle42 | UnknownSubtitle42.cs | Unknown 42 | Text | Yes | Yes | P2 |  |
| 343 | UnknownSubtitle43 | UnknownSubtitle43.cs | Unknown 43 | Text | Yes | Yes | P2 |  |
| 344 | UnknownSubtitle44 | UnknownSubtitle44.cs | Unknown 44 | Text | Yes | Yes | P2 |  |
| 345 | UnknownSubtitle45 | UnknownSubtitle45.cs | Unknown 45 | Text | Yes | Yes | P2 |  |
| 346 | UnknownSubtitle46 | UnknownSubtitle46.cs | Unknown 46 | Text | Yes | Yes | P2 |  |
| 347 | UnknownSubtitle47 | UnknownSubtitle47.cs | Unknown 47 | Text | Yes | Yes | P2 |  |
| 348 | UnknownSubtitle48 | UnknownSubtitle48.cs | Unknown 48 | Text | Yes | Yes | P2 |  |
| 349 | UnknownSubtitle49 | UnknownSubtitle49.cs | Unknown 49 | Text | Yes | Yes | P2 |  |
| 350 | UnknownSubtitle4 | UnknownSubtitle4.cs | Unknown 4 | Text | Yes | Yes | P2 |  |
| 351 | UnknownSubtitle50 | UnknownSubtitle50.cs | Unknown 50 | Text | Yes | Yes | P2 |  |
| 352 | UnknownSubtitle51 | UnknownSubtitle51.cs | Unknown 51 | Text | Yes | Yes | P2 |  |
| 353 | UnknownSubtitle52 | UnknownSubtitle52.cs | Unknown 52 | Text | Yes | Yes | P2 |  |
| 354 | UnknownSubtitle53 | UnknownSubtitle53.cs | Unknown 53 | Text | Yes | Yes | P2 |  |
| 355 | UnknownSubtitle54 | UnknownSubtitle54.cs | Unknown 54 | Text | Yes | Yes | P2 |  |
| 356 | UnknownSubtitle55 | UnknownSubtitle55.cs | Unknown 55 | Text | Yes | Yes | P2 |  |
| 357 | UnknownSubtitle56 | UnknownSubtitle56.cs | Unknown 56 | Text | Yes | Yes | P2 |  |
| 358 | UnknownSubtitle57 | UnknownSubtitle57.cs | Unknown 57 | Text | Yes | Yes | P2 |  |
| 359 | UnknownSubtitle58 | UnknownSubtitle58.cs | Unknown 58 | Text | Yes | Yes | P2 |  |
| 360 | UnknownSubtitle59 | UnknownSubtitle59.cs | Unknown 59 | Text | Yes | Yes | P2 |  |
| 361 | UnknownSubtitle5 | UnknownSubtitle5.cs | Unknown 5 | Text | Yes | Yes | P2 |  |
| 362 | UnknownSubtitle60 | UnknownSubtitle60.cs | Unknown 60 | Text | Yes | Yes | P2 |  |
| 363 | UnknownSubtitle61 | UnknownSubtitle61.cs | Unknown 61 | Text | Yes | Yes | P2 |  |
| 364 | UnknownSubtitle62 | UnknownSubtitle62.cs | Unknown 62 | Text | Yes | Yes | P2 |  |
| 365 | UnknownSubtitle63 | UnknownSubtitle63.cs | Unknown 63 | Text | Yes | Yes | P2 |  |
| 366 | UnknownSubtitle64 | UnknownSubtitle64.cs | Unknown 64 | Text | Yes | Yes | P2 |  |
| 367 | UnknownSubtitle65 | UnknownSubtitle65.cs | Unknown 65 | Text | Yes | Yes | P2 |  |
| 368 | UnknownSubtitle66 | UnknownSubtitle66.cs | Unknown 66 | Text | Yes | Yes | P2 |  |
| 369 | UnknownSubtitle67 | UnknownSubtitle67.cs | Unknown 67 | Text | Yes | Yes | P2 |  |
| 370 | UnknownSubtitle68 | UnknownSubtitle68.cs | Unknown 68 | Text | Yes | Yes | P2 |  |
| 371 | UnknownSubtitle69 | UnknownSubtitle69.cs | Unknown 69 | Text | Yes | Yes | P2 |  |
| 372 | UnknownSubtitle6 | UnknownSubtitle6.cs | Unknown 6 | Text | Yes | Yes | P2 |  |
| 373 | UnknownSubtitle70 | UnknownSubtitle70.cs | Unknown 70 | Text | Yes | Yes | P2 |  |
| 374 | UnknownSubtitle71 | UnknownSubtitle71.cs | Unknown 71 | Text | Yes | Yes | P2 |  |
| 375 | UnknownSubtitle72 | UnknownSubtitle72.cs | Unknown 72 | Text | Yes | Yes | P2 |  |
| 376 | UnknownSubtitle73 | UnknownSubtitle73.cs | Unknown 73 | Text | Yes | Yes | P2 |  |
| 377 | UnknownSubtitle74 | UnknownSubtitle74.cs | Unknown 74 | Text | Yes | Yes | P2 |  |
| 378 | UnknownSubtitle75 | UnknownSubtitle75.cs | Unknown 75 | Text | Yes | Yes | P2 |  |
| 379 | UnknownSubtitle76 | UnknownSubtitle76.cs | Unknown 76 | Text | Yes | Yes | P2 |  |
| 380 | UnknownSubtitle77 | UnknownSubtitle77.cs | Unknown 77 | Text | Yes | Yes | P2 |  |
| 381 | UnknownSubtitle78 | UnknownSubtitle78.cs | Unknown 78 | Text | Yes | Yes | P2 |  |
| 382 | UnknownSubtitle79 | UnknownSubtitle79.cs | Unknown 79 | Text | Yes | Yes | P2 |  |
| 383 | UnknownSubtitle7 | UnknownSubtitle7.cs | Unknown 7 | Text | Yes | Yes | P2 |  |
| 384 | UnknownSubtitle80 | UnknownSubtitle80.cs | Unknown 80 | Text | Yes | Yes | P2 |  |
| 385 | UnknownSubtitle81 | UnknownSubtitle81.cs | Unknown 81 | Text | Yes | Yes | P2 |  |
| 386 | UnknownSubtitle83 | UnknownSubtitle83.cs | Unknown 83 | Text | Yes | Yes | P2 |  |
| 387 | UnknownSubtitle84 | UnknownSubtitle84.cs | Unknown 84 | Text | Yes | Yes | P2 |  |
| 388 | UnknownSubtitle85 | UnknownSubtitle85.cs | Unknown 85 | Text | Yes | Yes | P2 |  |
| 389 | UnknownSubtitle86 | UnknownSubtitle86.cs | Unknown 86 | Text | Yes | Yes | P2 |  |
| 390 | UnknownSubtitle87 | UnknownSubtitle87.cs | Unknown 87 | Text | Yes | Yes | P2 |  |
| 391 | UnknownSubtitle88 | UnknownSubtitle88.cs | Unknown 88 | Text | Yes | Yes | P2 |  |
| 392 | UnknownSubtitle89 | UnknownSubtitle89.cs | Unknown 89 | Text | Yes | Yes | P2 |  |
| 393 | UnknownSubtitle8 | UnknownSubtitle8.cs | Unknown 8 | Text | Yes | Yes | P2 |  |
| 394 | UnknownSubtitle90 | UnknownSubtitle90.cs | Unknown 90 | Text | Yes | Yes | P2 |  |
| 395 | UnknownSubtitle91 | UnknownSubtitle91.cs | Unknown 91 | Text | Yes | Yes | P2 |  |
| 396 | UnknownSubtitle92 | UnknownSubtitle92.cs | Unknown 92 | Text | Yes | Yes | P2 |  |
| 397 | UnknownSubtitle93 | UnknownSubtitle93.cs | Unknown 93 | Text | Yes | Yes | P2 |  |
| 398 | UnknownSubtitle94 | UnknownSubtitle94.cs | Unknown 94 | Text | Yes | Yes | P2 |  |
| 399 | UnknownSubtitle95 | UnknownSubtitle95.cs | Unknown 95 | Text | Yes | Yes | P2 |  |
| 400 | UnknownSubtitle96 | UnknownSubtitle96.cs | Unknown 96 | Text | Yes | Yes | P2 |  |
| 401 | UnknownSubtitle97 | UnknownSubtitle97.cs | Unknown 97 | Text | Yes | Yes | P2 |  |
| 402 | UnknownSubtitle98 | UnknownSubtitle98.cs | Unknown 98 | Text | Yes | Yes | P2 |  |
| 403 | UnknownSubtitle99 | UnknownSubtitle99.cs | Unknown 99 | Text | Yes | Yes | P2 |  |
| 404 | UnknownSubtitle9 | UnknownSubtitle9.cs | Unknown 9 | Text | Yes | Yes | P2 |  |
| 405 | UTSubtitleXml | UTSubtitleXml.cs | UT Subtitle xml | Text | Yes | Yes | P2 |  |
| 406 | Utx | Utx.cs | UTX | Text | Yes | Yes | P2 |  |
| 407 | UtxFrames | UtxFrames.cs | UTX (frames) | Text | Yes | Yes | P2 |  |
| 408 | VideoCdDat | VideoCdDat.cs | Video CD DAT | Text | Yes | Yes | P2 |  |
| 409 | VideoIndexerJson | VideoIndexerJson.cs | Video Indexer Transcript | Text | Yes | Yes | P2 |  |
| 410 | VidIcelandic | VidIcelandic.cs | Vid Icelandic | Text | Yes | Yes | P2 |  |
| 411 | VocapiaSplit | VocapiaSplit.cs | Vocapia Split | Text | Yes | Yes | P2 |  |
| 412 | WebVttAutoCaptionsCleaner | WebVttAutoCaptionsCleaner.cs | <see Name property> | Text | Yes | Yes | P2 |  |
| 413 | WebVTT | WebVTT.cs | WebVTT | Text | Yes | Yes | P0 |  |
| 414 | WebVTTFileWithLineNumber | WebVTTFileWithLineNumber.cs | WebVTT File with# | Text | Yes | Yes | P0 |  |
| 415 | WebVttThumbnail | WebVttThumbnail.cs | WebVTT based thumbnails | Image | Yes | Yes | P2 |  |
| 416 | WhisperRaw2 | WhisperRaw2.cs | Whisper Raw 2 | Text | Yes | Yes | P2 |  |
| 417 | WhisperRaw | WhisperRaw.cs | Whisper Raw | Text | Yes | Yes | P2 |  |
| 418 | WinCaps32 | WinCaps32.cs | Wincaps W32 | Text | Yes | Yes | P2 |  |
| 419 | WistiaJson | WistiaJson.cs | Wistia json | Text | Yes | Yes | P2 |  |
| 420 | Wsb | Wsb.cs | WSB | Text | Yes | Yes | P2 |  |
| 421 | Xif | Xif.cs | XIF | Text | Yes | Yes | P2 |  |
| 422 | Xmp | Xmp.cs | XMP | Text | Yes | Yes | P2 |  |
| 423 | YouTubeAnnotations | YouTubeAnnotations.cs | YouTube Annotations | Text | Yes | Yes | P2 |  |
| 424 | YouTubeChapters | YouTubeChapters.cs | YouTube chapters | Text | Yes | Yes | P1 |  |
| 425 | YouTubeSbv | YouTubeSbv.cs | YouTube sbv | Text | Yes | Yes | P1 |  |
| 426 | YouTubeTimedText | YouTubeTimedText.cs | YouTube timed text srv3 | Text | Yes | Yes | P1 |  |
| 427 | YouTubeTranscript | YouTubeTranscript.cs | YouTube Transcript | Text | Yes | Yes | P2 |  |
| 428 | YouTubeTranscriptOneLine | YouTubeTranscriptOneLine.cs | YouTube Transcript one line | Text | Yes | Yes | P2 |  |
| 429 | ZeroG | ZeroG.cs | Zero G | Text | Yes | Yes | P2 |  |

### Format coverage summary (derived, not per-file re-verified)

| Category | Count | Basis |
|---|---|---|
| Total `.cs` files in `SubtitleFormats/` | 429 | `ls .../SubtitleFormats/*.cs \| wc -l` (measured) |
| Concrete `SubtitleFormat` subclasses | 395 | `grep -l "class .* : SubtitleFormat"` (measured) |
| Base/support (not handlers) | 3 | `SubtitleFormat.cs`, `SubtitleFormatLimits.cs`, `FormatLanguage.cs` |
| Image-based (`IsTextBased => false`) | 4 | `CanvassSstg1`, `EZTitlesBinary`, `Ebu`, `DvbTeletext` (measured `grep`) |
| Load-only (`ToText` returns empty) | 6 | `JsonTypeOnlyLoad1`–`6` (measured by reading `JsonTypeOnlyLoad1.cs`) |
| Present on disk, commented out of active registry | 2 | `Idx`, `Smil30` (commented `// new ...()` in `SubtitleFormat.cs`) |
| Generic fallback family | 107 | `UnknownSubtitle1`–`108` minus 82 (measured) |
| JSON-type family | 30 | `Json`, `JsonType2`–`24`, `JsonType8b`, `JsonAeneas`, `JsonArchtime`, `JsonTed`, `JsonTypeOnlyLoad1`–`6` (measured from file list) |

Known text/interchange core (P0 candidates): SubRip (.srt), SubStationAlpha/SSA, AdvancedSubStationAlpha/ASS, WebVTT, TTML/IMSC1 variants (`TimedText`, `TimedTextImsc11`, `TimedText200604`, `EbuTt`, `EbuTtD`), EBU/STL (`Ebu`), SubViewer, MicroDVD, SAMI, Scenarist (SCC), Avid STL, PAC, D-Cinema, Matroska chapters.

---

## B. Container / embedded formats

| Component | Files (measured) | What it supports | Priority | Notes |
|---|---|---|---|---|
| Matroska | `ContainerFormats/Matroska/*` (4 files: `MatroskaFile.cs`, `MatroskaSubtitle.cs`, `MatroskaTrackInfo.cs`, `MatroskaClosedCaptionReader.cs`) + `MatroskaChaptersXml.cs` | MKV embedded subtitles (SRT/ASS/VobSub/PGS), chapters, closed captions | P0 | Core container for MKV workflows |
| MP4 | `ContainerFormats/Mp4/` (~34 files: `Mp4Parser.cs`, boxes `Box.*`/`Mvhd`/`Trak`/`Mdhd`/`Elst`/`CmafParser.cs`, `Mp4TtmlHelper.cs`, `Mp4VobSubPalette.cs`, `Mp4ClosedCaptionWriter.cs`, `Mp4FragmentedSubtitleTrack.cs`, `Vttc.cs`) | MP4/MOV/CMAF embedded TTML, VobSub, closed captions, chapters (`Chpl`), edit lists | P0 | Core container |
| Transport Stream | `ContainerFormats/TransportStream/` (~28 files: `TransportStreamParser.cs`, PAT/PMT/descriptors, `AribCaptionParser.cs`, `DvbSubPes.cs`, teletext segments, `ManzanitaTransportStreamParser.ts`...) | TS/DVB subtitles, ARIB (Japan), teletext, closed caption extraction | P1 | Broadcast/capture workflows |
| Program Stream | `ContainerFormats/ProgramStream/` (3 files: `ProgramStreamClosedCaptionReader/Writer.cs`, `UmdVideoSubtitleReader.cs`) | MPEG-PS DVD-like captions, UMd video subtitles | P1 | DVD/VOB workflows |
| MXF (D-Cinema) | `ContainerFormats/MaterialExchangeFormat/` (6 files: `MxfParser.cs`, `KlvPacket.cs`, `TimedTextMxfResource/Writer.cs`, `KeyIdentifier.cs`, `PartitionStatus.cs`) | D-Cinema SMPTE interop, edit rate, SMPTE 2007/2010/2014, timed text in MXF | P1 | DCP/mastering; used by `SonyDVDArchitect`/DCinema format family |
| XSub | `ContainerFormats/XSub.cs`, `XSubParser.cs` | AVI XSub image subtitles | P2 | Niche legacy |
| BluRaySup | `libse/BluRaySup/` | Blu-ray sup subpicture parsing | P1 | OCR source for `seconv --ocr-engine` image paths |
| VobSub | `libse/VobSub/` | VobSub .sub/.idx | P1 | OCR source |
| CDG | `libse/CDG/` | CDG+Graphics karaoke | P2 | Karaoke niche |
| Cea608 / Cea708 | `libse/Cea608/`, `libse/Cea708/` | CEA-608/708 closed captions (608: 32×4, `SccFontStyle`, `SccPositionAndStyle`) | P1 | Broadcast captions |

---

## C. OCR engines

| Engine | Source | Kind | Offline-capable | Priority | Notes |
|---|---|---|---|---|---|
| Tesseract | `Features/Ocr/Engines/TesseractOcr.cs`, download `DownloadTesseract*` | local binary + language packs | yes | P0 | Bundled binaries in C#; Rust: `ocr-engine` runs an installed Tesseract CLI and bundles nothing |
| PaddleOCR | `Features/Ocr/Engines/PaddleOcr.cs`, `PaddleOcrDownloadType.cs`, `PaddleOcrModels.cs` | downloaded model | yes | P1 | Standalone + python variants |
| CrispEmbed | `Features/Ocr/Engines/CrispEmbedOcr.cs`, `CrispEmbedBackend/Model/ModelDisplay`, `CrispEmbedSettings/*` | local GGUF/embedding | yes (loopback) | P1 | Guarded by offline handler even though loopback-only |
| llama.cpp (vision) | `Features/Ocr/Engines/LlamaCppOcr.cs` | local GGUF | yes | P1 | Server URL is a user setting → guarded |
| Ollama (vision) | `Features/Ocr/Engines/OllamaOcr.cs` | local or remote host | user-gated | P1 | Blocked by offline mode unless loopback |
| Google Vision | `Features/Ocr/Engines/GoogleVisionOcr.cs` | cloud | no (blocked offline) | P2 | Requires user key |
| Google Lens | `Features/Ocr/Engines/GoogleLensOcr.cs`, `GoogleLensOcrSharp.cs` | cloud | **no** | P2 | Historical embedded credential removed; user must supply own key (`SeOcr.GoogleLensApiKey`, empty by default, fail-closed) — SEC-1 |
| Azure Vision / Amazon Rekognition | `OcrEngineType` enum lists them | cloud | no | P2 | Declared in enum; verify live implementation **UNVERIFIED** |
| Mistral OCR | `Features/Ocr/Engines/MistralOcr.cs` | cloud/API | no | P2 | |
| Glm OCR | `Features/Ocr/Engines/GlmOcr.cs` | API/local? | **UNVERIFIED** | P2 | |
| AppleVision | `Features/Ocr/Engines/AppleVisionOcr.cs` | macOS | yes | P2 | macOS-only |
| BinaryImageCompare / nOCR | `Features/Ocr/BinaryOcr/`, `Features/Ocr/NOcr/` | built-in training-based | yes | P1 | nOCR training/history UI; nOCR tests fail on this host's fonts (environment limit) |
| OCR fallbacks | `OcrFixLineResultExtensions`, `OcrLoneDashFixer`, `PreProcessing*`, `OcrHtmlExporter`, `OcrSubtitle*` container readers | line fixing, preprocessing, image-container subtitle reading | — | P1 | `OcrSubtitleBluRay/MkvBluRay/MkvDvb/Mp4VobSub/TransportStream/UmdVideo/VobSub/WebVttImages` |

OCR engine `OcrEngineType` enum lists **17 types**; 21 engine `.cs` files in `Features/Ocr/Engines/` (measured).

---

## D. Speech-to-text (STT / ASR) engines — 33 identifier assets

Assets under `src/src/ui/Assets/SpeechToText/*.txt` (**33 .txt files**, measured). Engine classes live in `libuilogic/AudioToText/` (model helpers) and `ui/Features/Video/SpeechToText/Engines/` (`ICrispAsrEngine`, `IOnlineSttEngine`, `ISpeechToTextEngine`, `WhisperEngineFactory`, `Qwen3AsrCppEngine`, `WhisperCppEngine`, `WhisperEngineConstMe/Cpp/CppCuBlas/CppVulkan/CTranslate2/OpenAi/PurfviewFasterWhisperXxl/WhisperX`, `CrispAsrVadModel`).

| Id (asset) | Family | Local/Cloud | Arabic (per prior audit) | Priority | Notes |
|---|---|---|---|---|---|
| WhisperCPP | whisper.cpp | local (CPU) | large-v3 option | P0 | |
| WhisperCPPcuBLAS | whisper.cpp | local (CUDA) | — | P1 | GPU path UNVERIFIED (no GPU) |
| WhisperCPPVulkan | whisper.cpp | local (Vulkan) | — | P1 | GPU path UNVERIFIED |
| WhisperCTranslate2 | CTranslate2 / faster-whisper | local | — | P1 | |
| WhisperOpenAI | OpenAI Whisper API | cloud | — | P2 | key required |
| WhisperX | WhisperX | local/cloud | — | P1 | alignment |
| PurfviewFasterWhisperXXL | faster-whisper XXL | local | — | P1 | |
| PurfviewFasterWhisper | faster-whisper | local | — | P1 | |
| WhisperConst-me | const-me | local | — | P1 | |
| Qwen3ASRCPP | Qwen3-ASR | local | — | P0 | benchmarked (FLEURS ar_eg) |
| OpenAICompatibleServer | OpenAI-compatible | cloud/self-host | — | P1 | loopback exempt |
| OpenRouter | OpenRouter | cloud | — | P2 | key required |
| AlibabaQwen3Asr | DashScope Qwen3-ASR | cloud | — | P2 | key required |
| CrispASRParakeet | Crisp ASR | local server | — | P0 | |
| CrispASRCanary | Crisp ASR | local server | — | P0 | |
| CrispASRCohere | Crisp ASR | local server | **Cohere-transcribe** local Arabic option | P0 | Arabic coverage |
| CrispASRFireRed | Crisp ASR | local server | — | P1 | |
| CrispASRFun-ASRNano / Fun-ASRMLTNano | Crisp ASR | local server | — | P1 | |
| CrispASRGigaAM | Crisp ASR | local server | — | P1 | |
| CrispASRGLM | Crisp ASR | local server | — | P1 | |
| CrispASRGranite | Crisp ASR | local server | — | P1 | |
| CrispASRIndex-Echo | Crisp ASR | local server | — | P1 | |
| CrispASRJais | Crisp ASR | local server | Arabic model | P1 | |
| CrispASRKyutai | Crisp ASR | local server | — | P1 | |
| CrispASRMega | Crisp ASR | local server | — | P1 | |
| CrispASRMOSSDiarize | Crisp ASR (diarize) | local server | diarization | P1 | pyannote 3.1 |
| CrispASROmni | Crisp ASR | local server | — | P1 | |
| CrispASRQwen3 | Crisp ASR | local server | — | P1 | |
| CrispASRSenseVoice | Crisp ASR | local server | — | P1 | |
| CrispASRVoxtral | Crisp ASR | local server | — | P1 | |
| CrispASRARK | Crisp ASR | local server | — | P1 | |
| CrispASRCommon | Crisp ASR | shared | — | P1 | |

Related: VAD (silero), diarization (pyannote 3.1), `ForcedAligner`/`ForcedAlignPlanner`, `CrispAsrAlignOnlyRunner`, `SpeechToTextTimingFixer`, `ScriptSyncService` (P0/P1 sync layer). Real ASR inference **not measured** on this host (no model fits in RAM, no GPU) — WER/latency claims UNVERIFIED except the single FLEURS run cited in `ASR_BENCHMARKS.md`.

---

## E. Translation engines — 27 `IAutoTranslator` implementers

Files in `src/src/libuilogic/AutoTranslate/`; **27 implementers** measured (28 files referencing `IAutoTranslator` minus the interface itself). Transport: HTTP; cloud engines blocked by default-on `OfflineMode` before the socket opens; loopback exempt.

| Engine | File | Local/self-hosted | Priority | Notes |
|---|---|---|---|---|
| NLLB-200 (API) | `NoLanguageLeftBehindApi.cs` | yes (user server) | P0 | CC-BY-NC distilled 600M referenced |
| NLLB-200 (Serve) | `NoLanguageLeftBehindServe.cs` | yes (user server) | P0 | |
| llama.cpp | `LlamaCppTranslate.cs` | yes (spawned loopback) | P0 | |
| Ollama | `OllamaTranslate.cs` | yes (`localhost:11434`) | P0 | |
| LM Studio | `LmStudioTranslate.cs` | yes (loopback) | P0 | |
| Crisp ASR MADLAD | `CrispAsrMadladTranslate.cs` | yes (in-process/local server) | P0 | |
| LibreTranslate | `LibreTranslate.cs` | yes (self-hostable URL) | P1 | user-supplied URL |
| Anthropic | `AnthropicTranslate.cs` | cloud | P2 | key required |
| ApiRoute | `ApiRouteTranslate.cs` | cloud (user route) | P2 | |
| Baidu | `BaiduTranslate.cs` | cloud | P2 | key required |
| ChatGPT / OpenAI | `ChatGptTranslate.cs` | cloud | P2 | key required |
| DeepL | `DeepLTranslate.cs` | cloud | P2 | key required |
| DeepSeek | `DeepSeekTranslate.cs` | cloud | P2 | key required |
| Gemini | `GeminiTranslate.cs` | cloud | P2 | key required |
| Google v1 | `GoogleTranslateV1.cs` | cloud | P2 | key required |
| Google v2 | `GoogleTranslateV2.cs` | cloud | P2 | key required |
| Groq | `GroqTranslate.cs` | cloud | P2 | key required |
| Lara | `LaraTranslate.cs` | cloud | P2 | key required |
| Microsoft Translator | `MicrosoftTranslator.cs` | cloud | P2 | key required |
| Mistral | `MistralTranslate.cs` | cloud | P2 | key required |
| MyMemory | `MyMemoryApi.cs` | cloud | P2 | key required |
| NVIDIA | `NvidiaTranslate.cs` | cloud | P2 | key required |
| OpenAI-compatible | `OpenAiCompatibleTranslate.cs` | cloud/self-host | P1 | |
| OpenRouter | `OpenRouterTranslate.cs` | cloud | P2 | key required |
| Opper | `OpperTranslate.cs` | cloud | P2 | key required |
| Papago | `PapagoTranslate.cs` | cloud | P2 | key required |
| Perplexity | `PerplexityTranslate.cs` | cloud | P2 | key required |
| OpenCodeGo | `OpenCodeGoTranslate.cs` | cloud | P2 | |

Supporting: `IAutoTranslator.cs`, `ILineBreakPreservingTranslator.cs`, `LlamaCppPrompt.cs`, `LlmTranslatePrompt.cs`, `TranslateStrategy.cs`, `TranslationEchoGuard.cs`, `TranslationShiftGuard.cs`, `LlamaCppAdvanced/` (glossary, batch-size governor, advanced client/protocol).

Arabic model quality selection (best 3 by measured Arabic quality) **NOT done** — blocked by hardware (`IMPLEMENTATION_PLAN.md` §3.1).

---

## F. Text-to-speech engines — 34 `ITtsEngine` implementations

`Features/Video/TextToSpeech/Engines/`; **34 `: ITtsEngine` implementers** measured. Voice catalogs: 8 `*.json` under `Assets/TextToSpeech/` (AllTalkVoices, AzureVoices, ElevenLabsVoices, GoogleVoices, MistralVoices, MurfVoices, OpenRouterTtsModels, PiperVoices).

| Engine | File | Priority | Notes |
|---|---|---|---|
| AllTalk | `AllTalk.cs` | P1 | |
| Azure Speech | `AzureSpeech.cs` | P1 | cloud |
| Breeze TTS (AudioCpp) | `BreezeTtsAudioCpp.cs` | P2 | |
| Chatterbox TTS C++ | `ChatterboxTtsCpp.cs` | P1 | |
| Confucius4 TTS CrispAsr | `Confucius4TtsCrispAsr.cs` | P1 | |
| CosyVoice3 CrispAsr | `CosyVoice3CrispAsr.cs` | P1 | |
| Dots TTS CrispAsr | `DotsTtsCrispAsr.cs` | P1 | |
| Edge TTS | `EdgeTts.cs` | P1 | |
| ElevenLabs | `ElevenLabs.cs` | P1 | cloud |
| F5 TTS CrispAsr | `F5TtsCrispAsr.cs` | P1 | |
| FireRed TTS 3 AudioCpp | `FireRedTts3AudioCpp.cs` | P2 | |
| Fish TTS AudioCpp | `FishTtsAudioCpp.cs` | P2 | |
| Google Speech | `GoogleSpeech.cs` | P1 | cloud (`Google.Cloud.TextToSpeech.V1`) |
| Higgs TTS AudioCpp | `HiggsTtsAudioCpp.cs` | P2 | |
| IndexTTS 2.5 AudioCpp | `IndexTts25AudioCpp.cs` | P1 | license window (`IndexTts25License`) |
| IndexTTS CrispAsr | `IndexTtsCrispAsr.cs` | P1 | |
| Irodori TTS CrispAsr | `IrodoriTtsCrispAsr.cs` | P2 | |
| Kokoro TTS C++ | `KokoroTtsCpp.cs` | P1 | |
| Kugel Audio AudioCpp | `KugelAudioAudioCpp.cs` | P2 | |
| Mistral Speech | `MistralSpeech.cs` | P1 | cloud |
| Moss TTS CrispAsr | `MossTtsCrispAsr.cs` | P1 | |
| Murf | `Murf.cs` | P1 | cloud |
| OmniVoice CrispAsr | `OmniVoiceCrispAsr.cs` | P1 | |
| OmniVoice TTS C++ | `OmniVoiceTtsCpp.cs` | P1 | |
| OpenAI-compatible speech | `OpenAiCompatibleSpeech.cs` | P1 | |
| OpenAI Realtime speech | `OpenAiRealtimeSpeech.cs` | P2 | |
| Piper | `Piper.cs` | P0 | MIT voices (`rhasspy/piper-voices`) |
| Pocket TTS CrispAsr | `PocketTtsCrispAsr.cs` | P2 | |
| Qwen3 TTS C++ | `Qwen3TtsCpp.cs` | P1 | |
| Qwen3 TTS CrispAsr | `Qwen3TtsCrispAsr.cs` | P1 | |
| Supertonic CrispAsr | `SupertonicCrispAsr.cs` | P2 | |
| VibeVoice CrispAsr | `VibeVoiceCrispAsr.cs` | P1 | |
| VoxCPM2 CrispAsr | `VoxCPM2CrispAsr.cs` | P2 | |
| Voxtral TTS AudioCpp | `VoxtralTtsAudioCpp.cs` | P2 | |
| Zonos TTS CrispAsr | `ZonosTtsCrispAsr.cs` | P1 | |

Supporting: `ITtsEngine.cs`, `TtsEngineCatalog.cs`, `TtsOutputFolder.cs`, `IPerLineCloneEngine.cs`, voice cloning (`VoiceReferenceTranscript`, `VoiceCloneImporter`, `PerLineReferenceStaging`, `CloneReferenceCleaning/SidonAudioCpp`), actor voices, review/history, download/installer. Arabic TTS quality **not measured** (no model could run on this host).

---

## G. UI features (`src/src/ui/Features/`)

| Feature area | Directories (measured) | Notable capabilities | Priority | Notes |
|---|---|---|---|---|
| Main editor | `Main/` | cue list, editing, timing | P0 | |
| Edit | `Edit/` | find/replace, casing, merge/split, duration adjustment (`AdjustDuration`) | P0 | |
| Files | `Files/` | open/save, import plain text, forced-aligner setup | P0 | |
| Subtitle comparison | `Files/Compare/` | two-file cue alignment, difference flags, counts and word statistics | P1 | Rust: `subtitle-engine::compare` and `subtitle-edit-cli compare` port the comparison core of `CompareAligner`/`CompareViewModel` with 14 engine tests and 6 CLI tests; no desktop compare window, in-cell character highlighting, merge actions or `HH:MM:SS:FF` display-equality mode (CHANGELOG 2026-12-17) |
| Spell-check | `SpellCheck/` | `SpellCheckManager` change-all rewrite and UseAlways list, spell-check window, per-word change/undo | P1 | Rust: engine in `crates/spellcheck` (71 tests; 2027-01-02 adds `no_break_after` — `NoBreakAfterListFile` merged list + user overlay, `CanBreak` rules, save/preserve API, 28 module tests with documented regex/cache approximations), CLI `spellcheck` verb (2026-12-27; 2027-01-01 adds `--change-all`/`--no-use-always` and replacement reporting), and a desktop spell-check panel (`apps/desktop/src/spell.rs`, 2026-12-30; 2027-01-01 adds per-word undo, ignore all, add-name, UseAlways editor with `spell_remember_use_always`, change-all rewrite and `<lang>_UseAlways.xml` persistence — D-108 FIXED). Remaining engine internals (no bundled dictionaries, external backend only, scalar indices, no local auto-break consumer) are D-110 PARTIAL; token-boundary change-all and localized helper errors fixed 2026-12-31 (D-113, D-114) |
| Options/Settings | `Options/` | General (offline mode toggle), languages, proxy | P0 | `OfflineMode` default on |
| OCR | `Ocr/` | OCR window, engines, download, binary/nOCR training, fallback DB, color chooser | P1 | |
| Subtitle styling | `Assa/`, `Ssa/`, `WebVtt/`, `Ytt/` | ASS/SSA/WebVTT/YTT styling and conversion | P1 | |
| Sync | `Sync/` | time-code adjustment, frame rate, SMPTE | P1 | |
| Tools | `Tools/` | improve time codes, speech-to-text transcript, TTS | P1 | |
| Translate | `Translate/` | auto-translate row, dictionary, post-process | P1 | |
| Video / ASR | `Video/SpeechToText/` | ASR engines, model download, timing fixer, quality report | P1 | Rust `asr-engine` ports `SpeechToTextTimingFixer` (`timing_fix.rs`: `shorten_via_wave_peaks`, `sort_and_remove_overlaps`, `shorten_long_duration`) and `SpeechToTextQualityReport` (`quality.rs`: `analyze`, counts, log string) with 20 module tests (2027-01-02); no CLI/desktop wiring or quality-report UI yet |
| Video / TTS | `Video/TextToSpeech/` | 34 engines, voice cloning, review, actor mapping | P1 | |
| Help | `Help/` | about, screenshots | P2 | |

UI shell: Avalonia 12.2.1, CommunityToolkit.Mvvm, compiled bindings, Fluent2 theme + Inter font, Optris icons, SkiaSharp/HarfBuzz. **UNVERIFIED:** Windows/macOS runtime behavior; interactive input and GPU compositing (not tested on this host). Arabic RTL present (`RightToLeftMode`, `fix-rtl` effect) and visually verified.

**Rust desktop shell additions (2026-12-30, expanded 2027-01-01).** The iced desktop has a ten-menu bar (File, Edit, Subtitle, Video, Audio, Tools, AI, View, Window, Help) and a searchable command palette (`Ctrl/Cmd+Shift+P`) rendered from `apps/desktop/src/commands.rs` (**66 commands in 10 categories**, labels/keywords in English and Arabic; 895 identical EN+AR locale keys — 870 at the menu expansion plus 25 spell-check keys), shell-aware command availability, a spell-check panel (`apps/desktop/src/spell.rs`), and an **Update center** over the new `crates/updater` crate (Ed25519-signed HTTPS manifest, SHA-256/size verification, portable staged install, manual rollback). C# has no direct equivalent of the in-process updater or the palette; since 2026-12-31 the updater has pending-update health confirmation/auto-rollback and expiry/rotation metadata (D-116 fixed with pre-`main` residual, D-117 `PARTIAL`: no production feed/pinned trust anchor). The command surface still does not cover the full C# menu/window breadth (compare, ASSA styles, many Tools windows).

---

## H. CLI features (`src/src/seconv/`, `seconv`)

`Program.cs` + `Commands/ConvertCommand.cs` + `Commands/FormatsCommand.cs`; verbs: `convert` (default), `formats`, `info`, `lint`, `optimize-nocr`. Spectre.Console.

| Capability | Evidence | Priority |
|---|---|---|
| Multi-pattern input (quoted or comma-separated `*.srt,*.ass`) | `ConvertCommand.Settings` `[Description]` on input argument | P0 |
| Output format by name (no spaces) | `--format` option | P0 |
| JSON per-file results (`--json`) | `--json` option | P1 |
| Quiet / verbose (`--quiet`/`--verbose`) | options | P1 |
| Speed change (`--speed N%`, e.g. 125 / 80) | `--speed` | P1 |
| Duration adjust (`--adjust-duration ms`) | `--adjust-duration` | P1 |
| ASS style file (`--assa-style`) | `--assa-style` | P1 |
| Burn-in to video via ffmpeg (`--burn-in-video`) + encoder args + effects (fade, font-kerning, font-size-change, scroll-up/down, rotate-in, tilt-bounce, font-size-bounce-in, fix-rtl) | `--burn-in-video`, `--burn-in-ffmpeg-args`, `--effects` | P1 |
| Font file for D-Cinema MXF (`--font-file`) | `--font-file` | P2 |
| D-Cinema MXF reel length (`--dcinema-reel-length`) | `--dcinema-reel-length` | P2 |
| EBU header file (`--ebu-header`) | `--ebu-header` | P2 |
| Encoding (`--encoding`, `--assume-encoding`, `source` to keep detected) | `--encoding`/`--assume-encoding` | P0 |
| Forced subtitles only (`--forced-only all|only|both`) | `--forced-only` | P1 |
| Frame rate (`--frame-rate`) | `--frame-rate` | P1 |
| Input folder (`--input-folder`) | `--input-folder` | P1 |
| Multiple-replace rules + custom-format XML (`--replace-rules`) | `--replace-rules` | P1 |
| Plain-text output (merge/unbreak/blank-line) | plain-text options | P2 |
| OCR engine (`--ocr-engine tesseract|nocr|binaryocr|ollama|llamacpp|paddle|applevision`) + language/model/endpoint/prompt | `--ocr-engine` + `--ocr-*` options | P1 |
| Fix common OCR errors (`--fix-common-errors` + Hunspell dictionaries + `*_OCRFixReplaceList.xml`) | `--fix-common-errors` | P1 |
| Time-codes only for image sources (`--time-codes-only`, no OCR) | `--time-codes-only` | P1 |
| Color isolation on/off (VobSub/PGS) | `--no-vobsub-color-isolation`, `--no-pgs-color-isolation` | P1 |
| OCR → ASSA alignment tag (`--ocr-assa-alignment`) | `--ocr-assa-alignment` | P1 |
| Ollama endpoint/model (`--ollama-endpoint`, `--ollama-model`) | `--ollama-endpoint`/`--ollama-model` | P1 |
| Auto-translate (`--auto-translate de,fr,da` + source language) | `--auto-translate`/`--auto-translate-source-language` | P1 |
| List formats (`formats`), file info (`info`), lint (`lint`), optimize-nocr | `FormatsCommand`, `RunInfoCommand`, `RunLintCommand`, `RunOptimizeNOcrCommand` | P1 |

Measured: 50,000-cue SRT → ASS in 0.72 s, 162 MB peak RSS; `seconv --help` exits 0; Arabic SRT→ASS/WebVTT byte-identical from packaged tarball.

**Rust CLI status (2027-01-02).** `apps/cli/src/main.rs` exposes 12
subcommands (`formats`, `info`, `streams`, `extract`, `compare`, `convert`,
`edit`, `repair`, `align`, `translate`, `lint`, `spellcheck`) and 38 long
flags (23 at 2026-12-27; 2027-01-01 adds `spellcheck --change-all FROM=TO` and
`--no-use-always`; 2027-01-02 adds `convert --settings`, `--profile`,
`--encoding`, `--input-encoding-fallback` and `lint --settings`; wave 26 adds
`convert --offset`, `--fps`, `--target-fps`, `--change-speed`,
`--adjust-duration`, `--delete-first`, `--delete-last`, `--delete-contains`
and `--renumber`, plus `--targetfps`/`--adjustduration` aliases). `lint` ports
the C# `SubtitleLinter` rules, exact messages, JSON shape, pattern expansion,
exit codes and `--settings` threshold overrides (FP-012/FP-014/FP-013 in
`AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`); `convert` ports the C# encoding
selection/BOM/fallback policy, the lenient `seconv` settings JSON schema with
unknown-key warnings and `--profile` overlays, and the C#
`ApplyTransformsAndSaveAsync` timing/cleanup transforms in upstream order
(offset, frame rate, speed, duration adjust, deletions, renumber); `spellcheck`
is a local-only verb with no upstream `seconv` equivalent. The Rust CLI
remains a subset/alternative rather than a full `seconv` port: C#
`HelpDisplay.cs` has 131 `ShowParameter` entries (10 subcommands + 121
options/flags), and Rust has no equivalents for burn-in/effects, OCR options,
translation providers, ASSA styles, replace rules, plain-text/merge options,
image outputs or the FCE/RF fix flags (D-112).

---

## I. Settings (`src/src/libse/Settings/`)

| Settings class | File | Priority | Notes |
|---|---|---|---|
| Settings (root) | `Settings.cs` | P0 | |
| GeneralSettings | `GeneralSettings.cs` | P0 | `OfflineMode` default `true` |
| SubtitleSettings | `SubtitleSettings.cs` | P0 | |
| ToolsSettings | `ToolsSettings.cs` | P1 | |
| BeautifyTimeCodesSettings | `BeautifyTimeCodesSettings.cs` | P2 | |
| ProxySettings | `ProxySettings.cs` | P1 | |
| RemoveTextForHearingImpairedSettings | `RemoveTextForHearingImpairedSettings.cs` | P2 | |

Persisted as JSON in user settings directory; no settings-directory relocation (`BACKWARD_COMPATIBILITY.md`). Model folders resolved per engine (`~/.cache/whisper`, `~/.cache/huggingface/hub`) — no unified model registry (**UNVERIFIED** claim that none exists; stated in `ARCHITECTURE.md` §6).

---

## J. Spell-check dictionaries (`src/src/libse/Dictionaries/`)

| Component | File | Priority | Notes |
|---|---|---|---|
| Name list | `NameList.cs`, `NameListIndex.cs` | P0 | custom names |
| Abbreviation list | `AbbreviationList.cs` | P0 | |
| No-break-after list | `NoBreakAfterListFile.cs`, `NoBreakAfterItem.cs`, `NoBreakAfterListInfo.cs` | P1 | Ported 2027-01-02 in `crates/spellcheck/src/no_break_after.rs`: merged shipped + `_User.xml` list load, `CanBreak` rules, `save_user_changes`/`save_items`/`preserve_added_items`; 28 tests; documented approximations: Rust regex subset, no cross-call cache |
| User dictionary | `UserDictionaryXml.cs` | P0 | |
| Word splitting | `StringWithoutSpaceSplitToWords.cs` | P1 | |
| Hunspell binding | `WeCantSpell.Hunspell` 7.0.1 (NuGet) | P0 | LGPL/MPL/GPL tri-licence upstream; licence file only |

**Rust implementation (2026-12-27).** New crate `crates/spellcheck` (28th
library crate) ports `SpellChecker`, `SpellCheckWordLists`, the name,
abbreviation, removed-word and user-dictionary XML lists (preserving unknown
nodes on write), word splitting, the duplicate-word/double-line helpers and an
external local dictionary backend (`enchant-2`, `hunspell` or `aspell` in
ispell `-a` pipe mode; 30 s timeout, 4 MiB stdout cap, suggestions capped at
10). `apps/cli` adds `lint` and `spellcheck` verbs. No dictionary data is
bundled; a missing backend, list or matched file is an error, never a silent
pass. 2027-01-01 spell-check parity slice: the engine ports the `SpellCheckManager`
change-all rewrite and `<lang>_UseAlways.xml` list, and the desktop panel adds
per-word undo, ignore all, add-name, a UseAlways editor and the
`spell_remember_use_always` preference (D-108 FIXED); the CLI `spellcheck`
verb accepts `--change-all FROM=TO` and `--no-use-always` and reports
automatic replacements. 2027-01-02 spell-check engine slice: `no_break_after`
(`NoBreakAfterListFile.cs`, 28 module tests) ports the merged shipped + user
no-break-after lists, `CanBreak` rules with Portuguese region tracking and the
`SaveUserChanges`/`SaveItems`/`PreserveAddedItems` write API, with documented
approximations (Rust `regex` subset, no cross-call cache, no auto-break
consumer yet); `asr-engine` gains the speech-to-text timing fixer and quality
report modules (D-110 updated, not closed). Still not ported: bundled
dictionaries, Voikko/in-process Hunspell, UTF-16 indices, and a local
auto-break consumer for the no-break-after rules (D-110 PARTIAL).
Token-boundary change-all and localized helper errors were fixed on
2026-12-31 (D-113, D-114). Details and tests:
`AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md` §C and `AUDIT/FINAL_TEST_EVIDENCE.md`.

---

## K. Localisation / languages (`src/src/ui/Assets/Languages/`)

**36 `.json` files** (measured): Arabic, Azerbaijani, Bulgarian, Catalan, Central Kurdish, ChineseSimplified, ChineseTraditional, Croatian, Czech, Danish, Dutch, English, Finnish, French, German, Greek, Hebrew, Hungarian, Indonesian, Italian, Japanese, Korean, Macedonian, Norwegian, Persian, Polish, Portuguese, Portuguese (Brazil), Romanian, Russian, Spanish, Swedish, Thai, Turkish, Ukrainian, Vietnamese.

- English + Arabic each **5,452 leaf strings** (measured; originally 5,450/5,450 at audit).
- **0 placeholder mismatches** in Arabic; gate `ArabicTranslationCoverageTests` (3 tests) fails the build on drift.
- Case-insensitive JSON (`SeLanguageJsonContext`, `PropertyNameCaseInsensitive = true`); PascalCase top-level keys occur.
- RTL layout: `RightToLeftMode`, `fix-rtl` burn-in effect; verified visually (headless + real X11).

---

## Parity tracking method (proposed)

A machine-readable checklist (one row per format/engine/feature above) should live in `AUDIT/parity.tsv` or `tests/parity/` with columns: `area, id, csharp_file, rust_crate/module, status (not_started/in_progress/verified), parity (full/partial/none), evidence`. Each Rust port must add a test exercising the same input/output as the C# counterpart; the gate compares format-by-format round-trip output bytes where deterministic. See `AUDIT/MIGRATION_PLAN.md` §4.
