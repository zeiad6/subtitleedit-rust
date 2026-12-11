# Fuzzing Plan — SubtitleRust (cargo-fuzz / libFuzzer)

Owner: AGENT 09. Status: **plan only** — the Rust workspace and the ported
parsers do not exist yet. No fuzzing has been run (the upstream audit lists
"no comprehensive fuzzing campaign over the 429 subtitle parsers" as not
verified — `AUDIT/SECURITY_AUDIT.md` §4). This document defines the harnesses
Wave 2/3 must register.

Why fuzz first: the product's core input is untrusted files — 429 subtitle
formats (`src/src/libse/SubtitleFormats/`, 429 `.cs` files), binary subtitle
formats, containers, images, model headers. In C# these bugs are mostly
panics; in the Rust port the same input must never cause UB (any `unsafe`),
a panic, a hang, or an unbounded allocation.

## 1. Layout and tooling

Standard cargo-fuzz layout at the workspace root (created by
`cargo fuzz init`, excluded from the default workspace members):

```
fuzz/
  Cargo.toml            # libfuzzer-sys dependency, one binary per target
  targets/              # one .rs file per fuzz target below
  corpus/<target>/      # local corpora — NOT committed (gitignored)
  seeds/<target>/       # small committed seed files (see §4)
  dictionaries/         # .dict files per format family (committed)
  artifacts/            # crashes — NOT committed
```

Rules for every target:

- `#![no_main]`, `libfuzzer_sys::fuzz_target!(|data: &[u8]| { ... })`.
- **No network, no filesystem writes, no process spawning, no time-based
  behavior** inside targets. Deterministic only.
- Feed the parser through the same entry point the product uses (port of
  `Subtitle.Parse` / `SubtitleFormat.LoadSubtitle`,
  `src/src/libse/Common/Subtitle.cs:127-237`,
  `src/src/libse/SubtitleFormats/SubtitleFormat.cs:655`), never a test-only
  shortcut.
- Wrap the call in `std::panic::catch_unwind` so a panic is a crash report,
  not a process abort mid-run; any panic on untrusted input is a bug.
- Input budget: `-max_len=1048576` (1 MiB) default, smaller (64 KiB) for
  header-heavy formats; `-rss_limit_mb=2560`, `-timeout=25`.
- Parser-internal caps (port of upstream limits, e.g.
  `src/src/libse/SubtitleFormats/SubtitleFormatLimits.cs`) must be exercised
  by the harness, not bypassed.

Commands (run in Wave 2+, not now — no parsers exist yet):

```sh
cargo fuzz add <target_name>
cargo fuzz run <target_name> -- -max_len=1048576 -dict=fuzz/dictionaries/<fam>.dict
cargo fuzz run <target_name> -- -max_total_time=600          # CI smoke per PR on touched parsers
cargo fuzz cmin <target_name>                                 # minimize corpus
cargo fuzz run <target_name> -- fuzz/artifacts/<target>/crash-*   # reproduce a finding
```

CI: PRs touching a parser run that parser's target for 5–10 min; a nightly
job runs all targets longer (hours). Crashes are triaged per §6.

## 2. Fuzz targets (priority order)

Entry-point names refer to the Rust ports of the cited C# files.

### P0 — binary / stateful parsers (first wave)

| Target | Rust entry point (port of) | C# evidence | Why first |
|---|---|---|---|
| `vobsub_idx` + `vobsub_sub` | `vobsub::parse_idx`, `vobsub::parse_sub` | `src/src/libse/VobSub/Idx.cs`, `VobSubParser.cs`, `VobSubPack.cs`, `Mpeg2Header.cs`, `PacketizedElementaryStream.cs` | MPEG-PS parsing, RLE subtitle decode, IFO (`IfoParser.cs`); classic OOB/overflow |
| `vobsub_pair` | combined .idx+.sub | same dir | two-file input: split fuzz input at a marker byte (e.g. first `\0\0\0\0`) into idx/sub halves — custom split, do not fuzz a joined blob blindly |
| `bluray_sup` | `bluraysup::parse_pgs` | `src/src/libse/BluRaySup/BluRaySupParser.cs`, `BluRaySupPicture.cs`, `BluRaySupEncodedBitmap.cs`, `ImageObjectFragment.cs` | PGS segment state machine + RLE bitmap; OOB in crop/offset logic (`SubPictureCropOffsetTest.cs` exists upstream) |
| `cea608` | `cea608::parse_ccdata` (SCC/MCC bytes → 608) | `src/src/libse/Cea608/CcDataC608Parser.cs`, `ClosedCaptionDecoder.cs`, `SccBytePairs.cs`, `GetCcDataHelper.cs` | real samples exist (`sample_mcc_cea608_only.mcc`, `sample_mcc_cea608_708.mcc`) |
| `cea708` | `cea708::parse_dtvcc` | `src/src/libse/Cea708/DtvccServiceDecoder.cs`, `Smpte291M.cs`, `CcDataSection.cs`, `Commands/` | 708 service-block state machine, window/row allocations |
| `matroska_ebml` | `matroska::parse_file` | `src/src/libse/ContainerFormats/Matroska/MatroskaFile.cs`, `Ebml/Element.cs`, `Ebml/ElementId.cs` | EBML varint/length parsing, nested elements, huge declared sizes |
| `mp4_boxes` | `mp4::parse` | `src/src/libse/ContainerFormats/Mp4/Mp4Parser.cs`, `CmafParser.cs`, `Boxes/`, `SampleToChunkMap.cs` | box length/count arithmetic, sample tables |
| `mpegts` | `ts::parse` incl. DVB subtitle segments, teletext, Manzanita | `src/src/libse/ContainerFormats/TransportStream/TransportStreamParser.cs`, `DvbSubPes.cs`, `SubtitleSegment.cs`, `RegionCompositionSegment.cs`, `ObjectDataSegment.cs`, `Teletext*.cs`, `ManzanitaTransportStreamParser.cs`, `ProgramMapTable*.cs` | 188-byte packet state machine; DVB sub composition; teletext hamming |
| `cdg` | `cdg::parse_packet_stream` | `src/src/libse/CDG/Packet.cs`, `Instruction.cs`, `CdgGraphics.cs` | 24-byte packet graphics commands, scroll/copy ops |

### P1 — binary subtitle formats, archives, model headers

| Target | Port of |
|---|---|
| `ebu_stl` | `SubtitleFormats/Ebu.cs` (EBU STL, `IBinaryPersistableSubtitle`) |
| `pac`, `cavena890`, `chk`, `eztitles_binary`, `nci_caption`, `avid_stl`, `textst`, `wincaps32`, `canvass_sstg1`, `iai_sub`, `pns`, `spt`, `ted20`, `ayato`, `capmakerplus`, `cheetah_caption`, `dvb_teletext`, `elr_studio_cc` | the same-named files in `src/src/libse/SubtitleFormats/` (all `IBinaryPersistableSubtitle` / `BinaryReader` users — verified by grep) |
| `idx` / `spu_image` | `SubtitleFormats/Idx.cs`, `SpuImage.cs` |
| `xsub` | `ContainerFormats/XSubParser.cs` |
| `mxf` | `ContainerFormats/MaterialExchangeFormat/` + sample `src/tests/libse/Files/sample_mxf_429-5_asdcplib.xml` |
| `zip_unpack` | `src/src/ui/Logic/Compression/ZipUnpacker.cs`, `SevenZipExtractor/Unpacker.cs`, `SubtitleFormats/AdobePremierePrProj.cs` — regression for zip-slip/symlink escape (SEC-4) + zip-bomb (cap uncompressed size) |
| `docx_oresme` | `SubtitleFormats/OresmeDocXDocument.cs` |
| `jetdb_mdb` / `ms_office_ole` | `Common/JetDatabaseReader.cs`, `SubtitleFormats/MsOfficeWorkbook.cs` (OLE compound files) |
| `gguf_header` | `src/src/libuilogic/AudioToText/GgufHeader.cs` — model files are user-downloaded input |
| `ocr_bitmap` | image decode of embedded images (`SubtitleFormats/SatBoxPng.cs`, `TimedTextBase64Image.cs`) + `libuilogic/Ocr/NikseBitmap2.cs`, `NOcrDb.cs`, `BinaryOcrDb.cs` |

### P2 — dispatch + text/JSON formats

| Target | Port of | Notes |
|---|---|---|
| `subtitle_format_dispatch` | `Subtitle.Parse` + `ConcurrentSubtitleParser.cs` + `DetectEncoding/EncodingTools.cs` | one target, whole-file input; runs detection + the winning format — this is the product's real front door over all 429 formats; catches panics/hangs/regex-DoS in text parsers |
| `json_formats` | `SubtitleFormats/JsonType2.cs` … `JsonType24.cs`, `Json*.cs` | one target iterating all JSON formats (they share shape) |
| `ass_ssa_tags` | `AdvancedSubStationAlpha.cs`, `SubStationAlpha.cs` | override-tag parser (`\pos`, `\clip`, drawing tags) — classic complexity/panic ground |
| `ttml_dottxt` | `TimedText*.cs`, `TtmlHeadIndex.cs`, `SmpteTt2052.cs`, `DfxpBasic.cs`, `IsmtDfxp.cs` | XML-ish formats; ensure the XML parser is `quick-xml`/`roxmltree` with entity expansion disabled |
| `sami_html` | `Sami*.cs`, `KanopyHtml.cs` | HTML parsing |

## 3. Dictionaries (committed under `fuzz/dictionaries/`)

- `srt_ass.dict`: `-->`, `HH:MM:SS,mmm`, `[Script Info]`, `Dialogue:`, `\an8`, `\pos(`, `Style:`
- `ebml.dict`: EBML IDs `0x1A45DFA3` (EBML header), `0x18538067` (Segment), `0x1549A966` (Info), `0x1654AE6B` (Tracks), `0x1F43B675` (Cluster), `0x1C53BB6B` (Cues)
- `mp4.dict`: fourccs `moov`, `trak`, `mdia`, `stbl`, `stsd`, `stts`, `stsc`, `stsz`, `stco`, `co64`, `mdat`, `tfdt`, `sgpd`
- `mpegts.dict`: `0x47` sync byte, table ids `0x42` (PMT PAT `0x00`), `0x59` (DVB subtitle descriptor), PES header `0x000001`
- `pgs.dict`: PGS segment types `0x14` (PCS), `0x15` (WDS), `0x16` (PDS), `0x17` (ODS), `0x80` (END)
- `cea608.dict`: control codes `0x14 0x20` …, preamble `0x14 0x2F`, SCC header `0x47 0x41 0x39 0x34`
- `stl.dict`: EBU STL GSI `0x47 0x53 0x49` magic, TTI blocks
- `zip.dict`: `PK\x03\x04`, `PK\x01\x02`, `PK\x05\x06`, `../`

## 4. Corpus seeds (real files already in this repo)

Committed under `fuzz/seeds/<target>/` (copied from the read-only C# tree in
Wave 2; sizes are small enough to commit):

- `src/tests/libse/Files/sample_mcc_cea608_only.mcc` → seeds for `cea608`
- `src/tests/libse/Files/sample_mcc_cea608_708.mcc` → seeds for `cea608`, `cea708`
- `src/tests/libse/Files/teletext_x26_enhancements.dvbttx` → `mpegts` (teletext)
- `src/tests/libse/Files/sample_mxf_429-5_asdcplib.xml` → `mxf`
- `src/tests/libse/Files/sample_WebVTT_AppleTV.webvtt` and `auto_detect_*.srt` (5 files, incl. windows-1250/1251/1254 encodings) → `subtitle_format_dispatch`, encoding detection
- `src/tests/seconv/Fixtures/test.srt`, `test2.srt`, `test.ass`, `test.ssa`, `test.vtt`, `test2.vtt` → `subtitle_format_dispatch`, `ass_ssa_tags`, `json_formats`

Additional seeds: the upstream tests embed binary blobs inline —
`src/tests/libse/VobSub/{VobSubParserTest,HdDvdSupParserTest,IfoParserTest,SubPictureTest,DvdSubtitleRipperTest}.cs`,
`src/tests/libse/BluRaySup/BluRaySupParser{RawPgs,Matroska}Test.cs` and siblings,
`src/tests/libse/Cea608/*Test.cs`, `src/tests/libse/Cea708/*Test.cs`,
`src/tests/libse/ContainerFormats/*Test.cs` all contain `byte[]` literals.
Wave 2 must extract those arrays into seed files for `vobsub_*`, `bluray_sup`,
`cea608/708`, `matroska_ebml`, `mp4_boxes`, `mpegts`, `cdg`.
UNVERIFIED: individual blob sizes (not measured here); if any blob is >256 KiB
it becomes a minimized corpus entry instead of a committed seed.

## 5. Harness example (shape Wave 2 fills in)

```rust
// fuzz/targets/bluray_sup.rs
#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = std::panic::catch_unwind(|| {
        if let Ok(sub) = bluraysup::parse_pgs(data) {   // port of BluRaySupParser.cs
            let _ = sub.to_string();                    // force full materialization
        }
    });
});
```

The dispatch target is the same shape around the ported
`subtitle::parse_auto(data)` with a size cap and a wall-clock guard inside
the harness (e.g. reject inputs whose declared counts exceed a budget).

## 6. Crash triage flow

1. Reproduce: `cargo fuzz run <target> -- <crash-file>`; minimize with `cargo fuzz tmin`.
2. Classify: memory-safety (release blocker), panic (bug, fix), hang/OOM
   (bug, add input caps), false positive in harness (fix harness).
3. Fix in the parser, add the minimized input as a regression seed, reference
   the issue in the commit. Never commit the raw multi-MB artifact.
4. All P0 crashes block release; P1/P2 crashes block the affected format's
   "supported" claim until fixed.

## 7. Out of scope for fuzzing (and why)

- Real FFI calls into ffmpeg/libmpv/whisper.cpp (Miri + layout tests instead —
  see `AUDIT/SECURITY_BASELINE.md` §4); fuzzing a native lib needs its own
  harness in that project, not here. UNVERIFIED: whether upstream ever fuzzed
  the native libs.
- Network paths (offline gate makes them unreachable in-product unless the
  user enables cloud features; those are covered by code review + the
  credential rules in `SECURITY.md`, not by libFuzzer).
- Plugin child-process protocol: covered by manifest hash/signature checks
  and capped-output parsing tests, not fuzzing the child.
