# Release Readiness — 2026-12-18 (Wave 9 full run; Wave 10, Wave 11 and Wave 12 updates)

Statuses: **READY**, **PARTIAL**, **NOT READY**, **NOT VERIFIED**. A release
requires every row to be READY or an explicitly accepted limitation; none of
the release-only rows is closed, so **the repository is not release-ready**.

This page supersedes the earlier wave-5 and wave-8 snapshots. Every row below
was re-measured or re-run on the Wave 9 code unless it says otherwise.

**Wave 12 update (2026-12-19).** `engineering/wave12-integration` at `e22c2eb`
merges 24 local branches and adds 56 registrations in 21 modules, the desktop
batch converter and settings, RTL layout wiring with 537 message IDs per
language, a bounded keyframe sweep, CLI benchmarks and `docs/USER_GUIDE.md`;
the registry now measures 150 registrations (137 text, 13 binary), 142
writable, 8 read-only, covering 148 distinct of 429 C# identifiers (281
remain). The branch passes the local workspace gate: fmt, workspace clippy
`-D warnings` and rustdoc `-D warnings` clean; `cargo test --workspace
--locked` 1847 passed / 0 failed / 0 ignored over 65 result lines; strict
media-ocr-equivalent 1773 passed / 0 failed / 0 ignored over 61 lines with no
skip; `cargo test -p subtitle-formats --locked` 1016 tests; `cargo audit` exit
0 with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 343 commits /
8.23 MB, no leaks. The branch is local and not pushed; no hosted run exists
for Wave 12, and draft PR #42 at `62761e4` remains the separate playback
slice.

**Wave 11 update (2026-12-19).** `engineering/wave11-integration` at `45dcf76`
merges the chapter text formats (`75371c6`), Sony DVD Architect variants
(`f5b45b0`) and CSV/TSV formats (`76abfc0`); the registry now measures 94
registrations (87 text, 7 binary), 90 writable, 4 read-only, covering 92
distinct of 429 C# identifiers (337 remain). The branch passes the local
workspace gate: fmt, workspace clippy `-D warnings` and rustdoc `-D warnings`
clean; `cargo test --workspace --locked` 1484 passed / 0 failed / 0 ignored
over 65 result lines; strict media-ocr-equivalent 1410 passed / 0 failed / 0
ignored over 61 lines with no skip; `cargo audit` exit 0 with 2 allowed
warnings; `cargo deny check` exit 0; gitleaks 308 commits / 7.07 MB, no leaks.
The branch is local and not pushed; the separate playback slice is draft PR
#42 at `62761e4`.

**Wave 10 update (2026-12-18).** DVB Teletext is implemented at `891d480` on
`engineering/wave10-teletext-l10n`; the registry now measures 76 registrations
(69 text, 7 binary), 72 writable, 4 read-only, covering 74 of 429 C# identifiers
(355 remain). W10-02 desktop localization is merged at `0b2ce33` (from
`7a07ba2` on `engineering/wave10-l10n`; 478 message IDs per language, 49 new).
The Wave 10 integration branch passes the local workspace gate after the
`.dvbttx` dialog fix `221d2f7`: fmt, workspace clippy `-D warnings`, rustdoc
`-D warnings`; `cargo test --workspace --locked` 1375 passed / 0 failed / 0
ignored over 65 result lines; strict media-ocr-equivalent 1301 passed / 0
failed / 0 ignored over 61 lines with no skip; `cargo audit` exit 0 with 2
allowed warnings; `cargo deny check` exit 0; gitleaks 301 commits / 6.81 MB,
no leaks. Pushed as draft PR #35. Hosted at `0eacbcc`: CI `50382251883` 12/12,
Security `50382444113` 5/5, Fuzz `50382457550` green, and Release dry run
`50382473724` green after a rerun (first attempt's `aarch64-apple-darwin` job
was cancelled before steps while no runner was assigned).

## Readiness matrix

| Row | Status | Evidence at this head | What closes it |
|---|---|---|---|
| Workspace builds | **READY** | fmt, workspace clippy `-D warnings` and rustdoc `-D warnings` exit 0 on the Wave 12 integration branch at `e22c2eb` | — |
| Test suite green | **READY** locally | 1847 passed, 0 failed, 0 ignored over 65 result lines at `e22c2eb` (233 desktop tests; `subtitle-formats` 1016); strict media-ocr-equivalent 1773 passed, 0 failed, 0 ignored over 61 lines with no skip; the last hosted run is Wave 10 CI `50382251883` at `0eacbcc` (12/12 green), and the Wave 12 integration branch is not yet pushed | — |
| Cross-platform compile + test | **PARTIAL** | wave-4 fixes restored at `1e330a8`; hosted CI at `6c796c4` exposed the D-095 `media-ocr` hang fixed at `ae3ee52`, and CI at `d941c5b` exposed the D-096 Windows/macOS `test` hang fixed at `dc4c430`; hosted re-run recorded in the final report | verify the fix head on Ubuntu, Windows and macOS |
| Cross-platform desktop runtime | **NOT VERIFIED** | only Linux launches the shell | a platform smoke test |
| Fuzz smoke | **PARTIAL** | earlier wave fuzz green (`49153295310`); not re-run at `2881327` | re-run |
| Dependency advisories | **PARTIAL** | `cargo audit` at `e22c2eb` exit 0, 2 allowed warnings (`ttf-parser` RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253; D-055) | upstream fixes |
| Licence/bans/sources | **READY** | `cargo deny check` exit 0 | — |
| Secret scanning | **READY** for the tree | gitleaks over the Wave 12 integration ancestry (343 commits, 8.23 MB at `e22c2eb`): no leaks | owner rotation for upstream credential |
| Portable release archives | **PARTIAL** (recorded) | Release dry run `50382473724` at `0eacbcc` built all four targets and the SBOM and completed the dry-run job after one rerun (first `aarch64-apple-darwin` attempt cancelled before steps) | tag-gated publish |
| **Tag-gated publication** | **NOT VERIFIED** | the release job is tag-gated and was skipped on every dry run | a tagged dispatch |
| **Installers** | **NOT READY** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm | per-platform packaging toolchains |
| **Code signing** | **NOT READY** | no certificate, no signed artifact | certificates and a signing step |
| **Update path** | **NOT READY** | no updater, no channel, no rollback | a designed update mechanism |
| User documentation | **READY** in-tree | `docs/USER_GUIDE.md` documents the desktop workflow, side panels, preferences, localization/RTL, shortcuts, CLI and formats; README, CHANGELOG and AUDIT/ reconcile at `e22c2eb` | — |
| Feature completeness | **NOT READY** | 148 distinct of 429 C# identifiers (281 remain); 150 registrations (137 text, 13 binary), 142 writable, 8 read-only, with Wave 12's 56 registrations in 21 modules merged at `e22c2eb`; local workspace gate green at `e22c2eb` (not pushed); real ASR/TTS binaries not exercised; playback engine has fake sinks only (draft PR #42 at `62761e4`) | roadmap in `AUDIT/UPDATED_ROADMAP.md` |

## Definition of done

| Requirement | State |
|---|---|
| Stable Rust workspace | MET |
| Professional desktop UI | PARTIAL — working editor; shell localized (`en`/`ar`, 537 IDs each); RTL layout and batch/preferences panels wired at `e22c2eb`; playback and audio output still absent |
| Core subtitle editing functionality | MET for the shipped formats |
| Broad and verified subtitle-format compatibility | NOT MET — 148/429 distinct identifiers (150 registrations) |
| Cross-platform application builds | MET for archives; hosted CI re-run pending at this head |
| Audio and video processing | PARTIAL — analysis, constant-offset sync, two-point linear drift correction, burn-in; playback engine has fake-sink tests only, no real output or continuous video |
| Functional local AI inference | PARTIAL — OCR runs Tesseract; whisper.cpp and piper/espeak-ng adapters pass fake-tool tests, real binaries absent |
| Optional cloud AI integrations | NOT MET — one adapter, loopback-tested |
| Arabic-first speech recognition evaluation | NOT MET — no model/runtime installed; no WER measured |
| OCR and forced alignment | PARTIAL — OCR on images and video midpoints; constant-offset sync and linear two-point drift correction; no forced alignment or word timing |
| Translation and TTS | PARTIAL — gated translation adapter; TTS adapter exists, real binary unverified |
| Offline-by-default privacy enforcement | MET in code, unverified against live endpoints |
| Secure model management | PARTIAL — OS-keyring credential source and durable store; no remote registry |
| Automated testing and fuzzing | MET locally at this head; fuzz not re-run |
| CI/CD and release packaging | PARTIAL — dry-run archives at earlier heads |
| User and developer documentation | MET for the in-tree docs — `docs/USER_GUIDE.md`, README, CHANGELOG and AUDIT/ reconcile at `e22c2eb` |
| Verified licensing and dependency compliance | MET — cargo-deny, licence policy |

## Release blockers, in order

1. Tag-gated publication has never run.
2. No installer and no signing.
3. 281 C# format identifiers unimplemented.
4. Real ASR/TTS binaries and any real audio output unverified; no continuous video playback.
5. Hosted CI has not been re-run at this head; cross-platform runtime unmeasured.
6. No independent review of the whole codebase; the wave-8 security review
   covers the merged slice (`crates/security/WAVE8_SECURITY_REVIEW.md`).

## Recommended release sequence

1. Push this branch, run hosted CI/security/fuzz at the pushed head, fix any
   platform failure, then continue format parity.
2. Exercise whisper-cli/piper/espeak-ng on a machine that has them and record
   a reproducible Arabic WER before claiming speech recognition.
3. Wire the playback engine to a real audio sink and desktop transport.
4. Run the tagged dry run, add installers and signing, then the user guide.
