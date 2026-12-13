# Security Baseline — SubtitleRust (Rust reengineering of Subtitle Edit)

> **Historical baseline.** This threat model was written before the Rust
> workspace existed, so its "commands Wave 2 must run" are plans, not results.
> Current gates and residual risks are in `CURRENT_STATE.md`,
> `SECURITY_AUDIT.md` and `DEFECT_REGISTER.md`.

Owner: AGENT 09 — security & supply chain. Written before the Cargo workspace
exists (Agent 02 creates it). Nothing here has been executed: there is no
`Cargo.lock` yet, so `cargo audit` / `cargo deny` are **commands Wave 2 must
run**, listed in §6 — not results.

Evidence base: `AUDIT/SECURITY_AUDIT.md` (upstream findings SEC-1..SEC-6),
`AUDIT/DEPENDENCY_AUDIT.md` (licences, native components, model licences), and
the read-only C# tree at `src/`. Every parser claim below cites a real path in
`src/`; items I could not verify are marked **UNVERIFIED**.

---

## 1. Why this port is a security-sensitive rewrite

The upstream parses **429 subtitle formats** (`src/src/libse/SubtitleFormats/`
contains exactly 429 `.cs` files), many of them binary, plus container/media
parsing, OCR on images, and FFI to native media/inference libraries. In C#,
the worst outcome of a malformed file is usually an exception; in Rust the
same bug class is memory unsafety if any `unsafe` is involved, and a panic/DoS
even in safe code. The Rust port must therefore be **fuzz-first** for parsers
and **unsafe-minimal** at the FFI boundary.

The format dispatch entry points (ports of these are the fuzz front doors):

- `src/src/libse/SubtitleFormats/SubtitleFormat.cs` — `AllSubtitleFormats`
  (line 177), `IsMine` (line 623), abstract `LoadSubtitle` (line 655).
- `src/src/libse/Common/ConcurrentSubtitleParser.cs` — parallel format
  probing (`Activator.CreateInstance` per format, line 85).
- `src/src/libse/Common/Subtitle.cs` — `Subtitle.Parse(...)` overloads
  (lines 127–237).
- `src/src/libse/DetectEncoding/EncodingTools.cs` — encoding guesswork on raw
  bytes before any parser runs.

## 2. Threat model

| # | Asset / entry point | Threat | Evidence (real paths in `src/`) | Planned control |
|---|---|---|---|---|
| T1 | Text subtitle formats (majority of the 429) | panic/DoS, algorithmic complexity (regex, huge lines), encoding confusion | `src/src/libse/SubtitleFormats/*.cs` (e.g. `SubRip.cs`, `AdvancedSubStationAlpha.cs`, 24 `JsonType*.cs`, `Sami.cs`, `TtmlHeadIndex.cs`); encoding via `src/src/libse/DetectEncoding/EncodingTools.cs` | size-capped reads (clippy.toml bans `fs::read`/`read_to_end`), per-parser timeouts in tests, fuzz target `subtitle_format_dispatch` + per-family targets, no regex on unbounded input |
| T2 | Binary subtitle formats | OOB read/write, integer overflow, RLE decompression bombs, huge allocations | `src/src/libse/VobSub/` (`VobSubParser.cs`, `HdDvdSupParser.cs`, `SpDvdSupParser.cs`, `IfoParser.cs`, `Mpeg2Header.cs`, `PacketizedElementaryStream.cs`, `VobSubPack.cs`); `src/src/libse/BluRaySup/` (`BluRaySupParser.cs`, `BluRaySupPicture.cs`, `BluRaySupEncodedBitmap.cs`); `src/src/libse/Cea608/` (`CcDataC608Parser.cs`, `ClosedCaptionDecoder.cs`, `SccBytePairs.cs`); `src/src/libse/Cea708/` (`DtvccServiceDecoder.cs`, `Smpte291M.cs`, `CcDataSection.cs`); `src/src/libse/CDG/` (`Packet.cs`, `CdgGraphics.cs`); in `SubtitleFormats/`: `Ebu.cs`, `Pac.cs`, `Cavena890.cs`, `Chk.cs`, `EZTitlesBinary.cs`, `NciCaption.cs`, `AvidStl.cs`, `TextST.cs`, `WinCaps32.cs`, `CanvassSstg1.cs`, `IaiSub.cs`, `Pns.cs`, `Spt.cs`, `Ted20.cs`, `Ayato.cs`, `CapMakerPlus.cs`, `CheetahCaption.cs`, `CheetahCaptionOld.cs`, `DvbTeletext.cs`, `ELRStudioClosedCaption.cs` (all implement `IBinaryPersistableSubtitle`, `src/src/libse/Interfaces/IBinaryPersistableSubtitle.cs`, or use `BinaryReader`/`ReadBytes`) | checked arithmetic, `u32::try_from` at every length, bounded alloc (`Vec::try_reserve`), no `set_len` (banned in clippy.toml), fuzz P0 targets (§5) |
| T3 | Container / media parsing | malformed EBML/boxes/segments → OOB, huge memory, infinite loops | `src/src/libse/ContainerFormats/Matroska/MatroskaFile.cs` + `Ebml/Element.cs`, `Mp4/Mp4Parser.cs` + `CmafParser.cs` + `Boxes/`, `TransportStream/TransportStreamParser.cs` (DVB subtitle segments `DvbSubPes.cs`, teletext `Teletext*.cs`, `ManzanitaTransportStreamParser.cs`), `ProgramStream/`, `MaterialExchangeFormat/` (MXF), `XSubParser.cs`; entry from UI: `src/src/ui/Features/Shared/EmbeddedSubtitleLoader.cs` (`LoadFromMatroska/TransportStream/Mp4`) | same as T2 + element-count/size caps, loop iteration caps, fuzz targets |
| T4 | OCR / image input | crafted PNG/BMP/TIFF in subtitle-embedded images (`SatBoxPng.cs`, `TimedTextBase64Image.cs`, `RhozetHarmonicImage.cs`), bitmap OCR DBs (`src/src/libuilogic/Ocr/NOcrDb.cs`, `BinaryOcrDb.cs`, `NikseBitmap2.cs`, `ImageSplitterItem2.cs`) | decode via memory-safe image crates only (no hand-rolled decoders); never shell out to external OCR binaries on untrusted images; fuzz image decode + OCR DB parse |
| T5 | FFI boundary | UB from wrong layouts/signatures; panics crossing FFI; native CVEs (ffmpeg, libmpv, vlc) | `src/src/ui/Logic/VideoPlayers/Ffmpeg/` (FFmpeg.AutoGen bindings), `LibMpvDynamic/NativeMethods.cs`, `LibVlcDynamic/`, `Ffmpeg/Audio/PulseAudioSink.cs`, `WaveOutAudioSink.cs` (winmm), `src/src/ui/Logic/Media/MacFileTypes.cs` (objc), `src/src/libuilogic/HarfBuzzNativeFix.cs`, `Ocr/AppleVision/` (`LibraryImport`, unsafe — noted in `LibUiLogic.csproj` line 11) | `unsafe` confined to thin shim modules with `// SAFETY:` comments (`clippy::undocumented_unsafe_blocks = deny`), `catch_unwind` at every FFI entry, no panic across FFI, layout tests vs C headers, Miri on shims (§4); native lib CVEs tracked via Trivy/OSV in CI (upstream gap: native CVEs not covered by NuGet audit — DEPENDENCY_AUDIT §4) |
| T6 | Network egress / cloud features | data exfiltration of subtitles/audio; offline-mode bypass; credential leak in logs/URLs | `src/src/libuilogic/Http/OfflineMode.cs` (default-on gate, loopback-only exemption), `HttpClientFactoryWithProxy.cs`, `LegacyDownloader.cs` (WebRequest bypass — needs explicit check); API-key users: `src/src/libuilogic/AutoTranslate/*.cs` (~20 providers), `Ocr/Service/GoogleCloudVisionApi.cs`, `src/src/ui/Logic/Ocr/GoogleLens/LensCore.cs`, TTS | single guarded client for all egress (port of OfflineMode); keys only from OS keyring, never logged; gitleaks on history; new bare HTTP client = review defect (SEC-2 rule carried over) |
| T7 | Model supply chain | mirror substitution, truncation, tampering of GGUF/whisper/ONNX models; malicious model files parsed locally | `src/src/libuilogic/Models/ModelStore.cs` (SHA-256 manifest, `.part` resume, atomic publish, symlink refusal — SEC-3), `ModelManifest.cs`, `AudioToText/GgufHeader.cs` (GGUF header parse), external engines: `LlamaCpp/LlamaCppServerManager.cs` (spawns llama-server), `AudioToText/Whisper*.cs` (external whisper processes) | mandatory SHA-256+size before publish; HTTPS; revalidate installed files; GGUF/whisper model files parsed with the same bounded-reader rules as T2; UNVERIFIED: upstream `DownloadHashManager` coverage is partial (SEC-3) — the port must wire **every** downloader through the verified store |
| T8 | Plugin system | malicious/compromised plugin download; plugin reads user data; zip-slip on plugin pack | `src/src/ui/Logic/Plugins/` — `PluginRunner.cs` (child process, JSON over temp files), `PluginDownloadService.cs`, `PluginIndex.cs` (URLs **without hash/signature fields — gap**), `PluginManifest.cs`; archive handling `src/src/ui/Logic/Compression/ZipUnpacker.cs`, `SevenZipExtractor/Unpacker.cs` | plugin index must carry SHA-256 (+ optional ed25519/minisign signature) per platform binary; refuse unsigned; run child with no credentials, capped output, temp-dir isolation; zip-slip regression tests (SEC-4 controls must be re-proven in Rust) |
| T9 | Archive / compound-document formats | zip-slip, OLE/zip bomb, parser CVEs in doc formats | `SubtitleFormats/AdobePremierePrProj.cs` (zip), `OresmeDocXDocument.cs` (docx), `Common/JetDatabaseReader.cs` (MS Access .mdb), `SubtitleFormats/MsOfficeWorkbook.cs` (OLE) | archive extraction with path containment + symlink checks + uncompressed-size cap; prefer well-fuzzed crates (`zip`, `docx-rs`-style) over hand-rolled; fuzz targets |
| T10 | Secrets in repo / binaries / history | credential disclosure (SEC-1: historical Google Lens key in upstream history) | upstream `src/ui/Logic/Ocr/GoogleLens/Constants.cs` (removed in current tree; still in history) | `.gitleaks.toml` full-history gate, no `google-api-key`/`gcp-api-key` allowlist; key rotation owned by upstream key owner; keys never embedded; `cargo deny` + binary secret scan (Trivy) in release CI |
| T11 | Build / CI / release supply chain | action hijack, excessive tokens, artifact tampering | upstream posture in SEC-5 / DEPENDENCY_AUDIT §6 (SHA-pinned actions, least-privilege permissions, SPDX SBOM, SHA256SUMS, provenance) — **the Rust repo's `.github/workflows` do not exist in this snapshot** (UNVERIFIED whether the fork keeps upstream workflows) | recreate the same gates for Rust: SHA-pinned actions, `permissions: contents: read` default, cargo-deny + cargo audit + clippy `-D warnings` + gitleaks + CodeQL + SBOM (cargo-sbom/cyclonedx) + attestations on release; lockfile committed and CI builds with `--locked` |

## 3. Rust-specific rules that make the above enforceable

1. All parsers are safe Rust; `unsafe` only in the FFI shim modules listed in
   T5, each `unsafe` block with a `// SAFETY:` comment
   (`clippy::undocumented_unsafe_blocks = "deny"`).
2. No panic across FFI: `std::panic::catch_unwind` at every extern entry point;
   `extern "C"` fns return error codes. (Also `panic = "abort"` is NOT used —
   tests need unwinding.)
3. Checked arithmetic in parsers; `clippy::arithmetic_side_effects` denied.
4. All untrusted reads are size-capped (`fs::read`, `read_to_end` are
   disallowed methods — see `clippy.toml`).
5. No `transmute`, no `Vec::set_len` (disallowed in `clippy.toml`).
6. Every downloader goes through one verified-download module (T7); every
   HTTP call through one offline-gated client (T6).
7. Dependencies: only crates.io, no wildcards, no git deps (`deny.toml`
   `[sources]`); license allowlist with reviewed exceptions only.

## 4. Miri plan for unsafe code

Miri (nightly) checks UB in `unsafe` Rust — it cannot call real native
libraries, so the plan is:

- **Miri-runnable:** all pure-Rust unsafe in parsers (byte-slice → struct
  reads, pointer arithmetic in RLE/bitmap decode, any `from_raw_parts`),
  plus the FFI shim modules tested against **mock** extern fns compiled into
  the test binary (same signatures, safe Rust bodies) so layout/marshalling
  code is still exercised.
- **Layout tests (not Miri):** `static_assert` size/align checks of every
  `#[repr(C)]` struct against the C headers of ffmpeg/libmpv/whisper.cpp
  versions we bind (build script with `bindgen` + checked-in expectations).
- **CI:** a nightly job runs `cargo miri test -p <shim-crates>` on the unsafe
  modules; Miri is not run on the full workspace (too slow) — the unsafe
  surface is deliberately tiny so this is feasible. UNVERIFIED: exact
  shim-crate list until Agent 02 creates the FFI crates.
- Miri flags UB (misaligned reads, OOB, uninitialized reads); findings are
  treated as release blockers.

## 5. Highest-risk parsers, prioritised for fuzzing first

Full harness plan with seeds: `AUDIT/FUZZING_PLAN.md`. Priority order
(binary/stateful formats first — they are where C# memory-safety bugs would
become Rust UB):

- **P0** — `VobSub` (`VobSub/VobSubParser.cs`, `HdDvdSupParser.cs`, `SpDvdSupParser.cs`, `IfoParser.cs`, `Mpeg2Header.cs`), `BluRaySup` PGS (`BluRaySup/BluRaySupParser.cs`, `BluRaySupPicture.cs`, ODS fragment reassembly), CEA-608 (`Cea608/CcDataC608Parser.cs`, `.scc`/`.mcc`), CEA-708 (`Cea708/DtvccServiceDecoder.cs`, `Smpte291M.cs`), Matroska/EBML (`ContainerFormats/Matroska/MatroskaFile.cs`, `Ebml/Element.cs`), MP4 boxes (`ContainerFormats/Mp4/Mp4Parser.cs`, `Boxes/`), MPEG-TS incl. DVB subtitles/teletext/Manzanita (`ContainerFormats/TransportStream/`), CDG (`CDG/Packet.cs`).
- **P1** — binary subtitle formats in `SubtitleFormats/`: `Ebu.cs` (STL), `Pac.cs`, `Cavena890.cs`, `Chk.cs`, `EZTitlesBinary.cs`, `NciCaption.cs`, `AvidStl.cs`, `TextST.cs`, `WinCaps32.cs`, `CanvassSstg1.cs`, `IaiSub.cs`, `Pns.cs`, `Spt.cs`, `Ted20.cs`, `Ayato.cs`, `CapMakerPlus.cs`, `CheetahCaption(Old).cs`, `DvbTeletext.cs`, `ELRStudioClosedCaption.cs`, `Idx.cs`, `SpuImage.cs`; archives/documents `AdobePremierePrProj.cs`, `OresmeDocXDocument.cs`, `JetDatabaseReader.cs`, `MsOfficeWorkbook.cs`; `XSubParser.cs`, MXF; GGUF header (`AudioToText/GgufHeader.cs`); zip unpacker (`ui/Logic/Compression/ZipUnpacker.cs`).
- **P2** — the format-dispatch fuzz target over all 429 (catches panics/regex-DoS/encoding issues in text formats), the ~24 `JsonType*.cs` JSON formats, `AdvancedSubStationAlpha.cs` tag parser, OCR bitmap/DB parse (`Ocr/NOcrDb.cs`, `BinaryOcrDb.cs`, image decode).

## 6. CI checks Wave 2 must run (commands — not run now, no Cargo.lock yet)

```sh
# dependency & advisory gates (fail the PR)
cargo audit                        # RUSTSEC, needs committed Cargo.lock
cargo deny check                   # uses deny.toml: advisories|bans|licenses|sources
cargo deny check advisories        # after `cargo deny fetch` for a fresh DB
cargo vet --locked                 # supply-chain diff review of new deps (optional but recommended)

# lint gates
cargo clippy --workspace --all-targets --all-features -- -D warnings   # uses clippy.toml
cargo fmt --check

# tests incl. unsafe validation
cargo test --workspace --locked
cargo +nightly miri test -p <ffi-shim-crates>          # see §4
cargo fuzz run <target> -- -max_total_time=600         # smoke; full runs nightly (see FUZZING_PLAN.md)

# secrets & static analysis
gitleaks protect --source . --redact --report-path gitleaks-report.json        # PR scope
gitleaks protect --source . --redact --baseline-path <clean-base>              # full history, stays red on real findings
# CodeQL (rust, security-extended queries) on every PR — port of the upstream Security workflow

# SBOM & license artifacts on release
cargo sbom --output-format spdx-json > sbom.spdx.json     # or: cargo cyclonedx
cargo deny check licenses                                  # license compliance evidence
sha256sum <release artifacts> > SHA256SUMS
# build provenance attestation (cosign) on release artifacts
```

Release gating (port of SEC-5): SHA-pinned actions, least-privilege
`permissions:`, `--locked` builds, all security jobs green on the exact
release SHA before artifacts are published. UNVERIFIED: whether the fork
inherits the upstream `.github/workflows` — recreate them if absent.

## 7. `[workspace.lints]` snippet for Agent 02 (root Cargo.toml)

Agent 02 owns the root `Cargo.toml`; this is the exact block to add. It pairs
with `clippy.toml` at the same root.

```toml
[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "deny"
rust_2018_idioms = "deny"
missing_docs = "warn"

[workspace.lints.clippy]
# correctness & safety first: any of these is a bug or a review defect
all = "deny"                              # correctness, suspicious, style, complexity
pedantic = "deny"                         # checked arithmetic, casts, docs on public items
cargo = "warn"                            # cargo manifest hygiene
undocumented_unsafe_blocks = "deny"
missing_safety_doc = "deny"
arithmetic_side_effects = "deny"          # parsers must use checked math
unwrap_used = "deny"                      # tests are exempt via clippy.toml allow-* flags
expect_used = "deny"
panic = "deny"                            # parsers return Err on malformed input
indexing_slicing = "warn"                 # prefer get()/checked access in parsers
uninlined_format_args = "deny"
# disallowed-methods etc. come from clippy.toml
```

Note: `unwrap_used`/`expect_used`/`panic` denials apply to library code; tests
are exempted by `allow-unwrap-in-tests`/`allow-expect-in-tests` in
`clippy.toml`. If `pedantic = "deny"` proves too noisy during Wave 2 bring-up,
drop it to `"warn"` temporarily — but never below `all = "deny"`, and record
the decision here.

## 8. SBOM & license compliance

- Every release ships SPDX or CycloneDX SBOM (`cargo sbom` / `cargo cyclonedx`)
  plus `SHA256SUMS` and provenance attestations.
- `deny.toml` enforces the license allowlist (MIT/Apache-2.0/BSD/Unicode/Zlib);
  GPL/LGPL native components (FFmpeg GPL builds, libmpv) stay **optional,
  runtime-linked, off by default**, and any copyleft *crate* needs a reviewed
  `[[licenses.exceptions]]` entry (policy in `deny.toml` header).
- Carry over `THIRD-PARTY-NOTICES.md` and `MODEL-LICENSES.md`; non-commercial
  models (CC-BY-NC-4.0, DEPENDENCY_AUDIT §3) must be marked and never shipped
  in commercial builds. Model weights are never committed to git.

## 9. Open items / UNVERIFIED

- No fuzzing campaign has ever run over the 429 parsers (SEC-4 "Not verified"
  upstream) — `AUDIT/FUZZING_PLAN.md` is the plan; nothing has been fuzzed yet.
- Upstream `DownloadHashManager` coverage is partial (SEC-3) — port must make
  verified download universal. UNVERIFIED which legacy downloaders exist
  beyond those named in SECURITY_AUDIT.md §SEC-3.
- Plugin index hash/signature gap (T8) — UNVERIFIED whether the upstream online
  index serves hashes out-of-band; the local `PluginIndex.cs` manifest has none.
- Native-library CVE coverage (ffmpeg/libmpv/skia) is not proven by NuGet/RUSTSEC
  feeds (DEPENDENCY_AUDIT §4) — CI adds Trivy fs + OSV scanner for binaries.
- This snapshot of `src/` contains no `.github/workflows` — UNVERIFIED what
  CI the fork inherits; Wave 2 recreates the gates listed in §6.
- Historical Google Lens key (SEC-1) still requires rotation by its owner; not
  verifiable from this workspace.
