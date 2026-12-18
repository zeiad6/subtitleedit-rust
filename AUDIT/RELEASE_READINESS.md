# Release Readiness — 2026-12-18 (Wave 9 full run; Wave 10 update)

Statuses: **READY**, **PARTIAL**, **NOT READY**, **NOT VERIFIED**. A release
requires every row to be READY or an explicitly accepted limitation; none of
the release-only rows is closed, so **the repository is not release-ready**.

This page supersedes the earlier wave-5 and wave-8 snapshots. Every row below
was re-measured or re-run on the Wave 9 code unless it says otherwise.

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
| Workspace builds | **READY** | fmt, workspace clippy `-D warnings` and rustdoc `-D warnings` exit 0 on the Wave 10 integration branch after `221d2f7` | — |
| Test suite green | **READY** locally | 1375 passed, 0 failed, 0 ignored over 65 result lines at `221d2f7` (Wave 10 includes 39 `ui-components` tests and 194 desktop tests); strict media-ocr-equivalent 1301 passed, 0 failed, 0 ignored over 61 lines with no skip; hosted CI run `50382251883` at `0eacbcc` has all 12 jobs green | — |
| Cross-platform compile + test | **PARTIAL** | wave-4 fixes restored at `1e330a8`; hosted CI at `6c796c4` exposed the D-095 `media-ocr` hang fixed at `ae3ee52`, and CI at `d941c5b` exposed the D-096 Windows/macOS `test` hang fixed at `dc4c430`; hosted re-run recorded in the final report | verify the fix head on Ubuntu, Windows and macOS |
| Cross-platform desktop runtime | **NOT VERIFIED** | only Linux launches the shell | a platform smoke test |
| Fuzz smoke | **PARTIAL** | earlier wave fuzz green (`49153295310`); not re-run at `2881327` | re-run |
| Dependency advisories | **PARTIAL** | `cargo audit` at `221d2f7` exit 0, 2 allowed warnings (`ttf-parser` RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253; D-055) | upstream fixes |
| Licence/bans/sources | **READY** | `cargo deny check` exit 0 | — |
| Secret scanning | **READY** for the tree | gitleaks 8.30.1 over the Wave 10 integration ancestry (301 commits, 6.81 MB at `221d2f7`): no leaks | owner rotation for upstream credential |
| Portable release archives | **PARTIAL** (recorded) | Release dry run `50382473724` at `0eacbcc` built all four targets and the SBOM and completed the dry-run job after one rerun (first `aarch64-apple-darwin` attempt cancelled before steps) | tag-gated publish |
| **Tag-gated publication** | **NOT VERIFIED** | the release job is tag-gated and was skipped on every dry run | a tagged dispatch |
| **Installers** | **NOT READY** | no MSI/MSIX, dmg/pkg, AppImage/deb/rpm | per-platform packaging toolchains |
| **Code signing** | **NOT READY** | no certificate, no signed artifact | certificates and a signing step |
| **Update path** | **NOT READY** | no updater, no channel, no rollback | a designed update mechanism |
| User documentation | **PARTIAL** | README plus AUDIT/ reconcile at this head; no user guide | a user guide |
| Feature completeness | **NOT READY** | 74 of 429 C# identifiers (355 remain); 76 registrations (69 text, 7 binary), 72 writable, 4 read-only, with DVB Teletext at `891d480`; W10-02 localization merged at `0b2ce33`, local workspace gate green at `221d2f7`; real ASR/TTS binaries not exercised; playback engine has fake sinks only | roadmap in `AUDIT/UPDATED_ROADMAP.md` |

## Definition of done

| Requirement | State |
|---|---|
| Stable Rust workspace | MET |
| Professional desktop UI | PARTIAL — working editor; shell localized; all desktop panels and the status/error boundaries are wired through the localization helpers by W10-02 (merged at `0b2ce33`) |
| Core subtitle editing functionality | MET for the shipped formats |
| Broad and verified subtitle-format compatibility | NOT MET — 74/429 |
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
| User and developer documentation | PARTIAL |
| Verified licensing and dependency compliance | MET — cargo-deny, licence policy |

## Release blockers, in order

1. Tag-gated publication has never run.
2. No installer and no signing.
3. 355 C# format identifiers unimplemented.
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
