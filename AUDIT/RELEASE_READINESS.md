# Release Readiness — 2026-12-14 at `engineering/wave5-ocr-timeline` (Wave 6 code `3878499`)

Statuses: **READY**, **PARTIAL**, **NOT READY**, **NOT VERIFIED**. A release
requires every row to be READY or an explicitly accepted limitation; today none
of the release-only rows is closed, so **the repository is not release-ready**,
and this page says why in numbers rather than adjectives.

## Readiness matrix

| Row | Status | Evidence at this head | What closes it |
|---|---|---|---|
| Workspace builds | **READY** | `cargo check --workspace --locked` exit 0 | — |
| Test suite green | **READY** locally | 994 tests, 0 failed, 0 ignored at `3878499`, summed from 62 result lines; no hosted run at this head | push and run CI |
| fmt, clippy, docs | **READY** | all three exit 0 with warnings denied at `3878499` | — |
| Cross-platform compile + test | **PARTIAL** | hosted CI is 11/11 on Ubuntu, Windows and macOS at `78794eb` (recorded, not re-run at this head) | re-run on the current head |
| Cross-platform desktop runtime | **NOT VERIFIED** | only Linux launches the shell; hosted runners show no window | a platform smoke test |
| Fuzz smoke | **READY** (recorded) | Fuzz `49153295310` green with both targets | re-run on the current head |
| Dependency advisories | **PARTIAL** | 2 allowed warnings, both reasoned in `AUDIT/SECURITY_REVIEW.md` | upstream fixes |
| Secret scanning | **READY** for the committed tree | gitleaks scanned 198 commits and 5.10 MB at `3878499` and 199 commits and 5.18 MB at `ca72dcc` with no leaks; the page's own commit changes Markdown only. The upstream credential is out of scope here | owner rotation |
| Portable release archives | **PARTIAL** | tagless dry runs built both binaries plus 28 CycloneDX SBOMs on four targets; since PR #22 the dry run also validates every archive (existence, non-empty, checksums, version metadata) and attests provenance — see `AUDIT/RELEASE_VERIFICATION.md` | — |
| **Tag-gated publication** | **NOT VERIFIED** | the `release` job is tag-gated and was skipped on every dry run; no GitHub Release, no `SHA256SUMS` published, no attestation published exists | a tagged dispatch |
| **Installers** | **NOT READY** | no MSI/MSIX, no dmg/pkg, no AppImage/deb/rpm | per-platform packaging toolchains |
| **Code signing** | **NOT READY** | no certificate, no signed artifact | certificates and a signing step |
| **Update path** | **NOT READY** | no updater, no channel, no rollback | a designed update mechanism |
| User documentation | **PARTIAL** | README plus AUDIT/ reconcile at this head; there is no user guide | a user guide |
| Feature completeness | **NOT READY** | 70 of 429 C# format identifiers; no local ASR/TTS; no playback; `AUDIT/CURRENT_STATE_REPORT.md` §C | the roadmap in `AUDIT/UPDATED_ROADMAP.md` |

## Definition of done, against the mission's twelve requirements

| Requirement | State |
|---|---|
| Stable Rust workspace | MET |
| Professional desktop UI | PARTIAL — a working editor, not a polished product |
| Core subtitle editing functionality | MET for the shipped formats |
| Broad and verified subtitle-format compatibility | NOT MET — 68/429 |
| Cross-platform application builds | MET for archives |
| Audio and video processing | PARTIAL — analysis, constant-offset sync and burn-in; no playback or output |
| Functional local AI inference | NOT MET — OCR only |
| Functional optional cloud AI integrations | NOT MET — one adapter, loopback-tested |
| Arabic-first speech recognition evaluation | NOT MET |
| OCR and forced alignment | PARTIAL — OCR runs on images and samples the video midpoint of up to 500 eligible cues in document order, and a global constant-offset sync is wired to the media panel; there is no forced-alignment runtime, drift correction or word timing |
| Translation and TTS | PARTIAL — translation through the gated adapter |
| Offline-by-default privacy enforcement | MET in code, unverified against live endpoints |
| Secure model management | PARTIAL — an OS-keyring credential source and a durable model store; no remote registry service |
| Automated testing and fuzzing | MET |
| CI/CD and release packaging | PARTIAL — dry-run archives only |
| User and developer documentation | PARTIAL |
| Verified licensing and dependency compliance | MET — cargo-deny, licence policy |

## Release blockers, in order

1. Tag-gated publication has never run (13.5).
2. No installer and no signing.
3. 362 C# format identifiers unimplemented.
4. No local ASR or TTS runtime; no playback or audio output.
5. No independent review of the whole codebase; the named security boundaries
   were re-reviewed CLEAN on 2026-12-14.

## Recommended release sequence

1. Finish Phase 1 format parity and re-run the seven gates on the head.
2. Run a **tagged** dry run in a private fork or with a pre-release tag to make
   the publication job execute, capture `SHA256SUMS` and the attestation, and
   only then mark publication VERIFIED.
3. Add the platform installers one target at a time, each verified by a clean
   install on the target OS.
4. Add the user guide and the release notes, then cut a version.
## Branch protection applied 2026-12-13 (wave 4)

`main` was unprotected when this wave opened, which the mission brief had
already flagged. It now requires the eleven CI status checks
(`check`, `clippy` and `test` on ubuntu, windows and macOS, plus `desktop`
and `fmt`), a linear history, and blocks force pushes and deletions. Two
deliberate choices:

- **No required approving review.** No human reviewer is available to this
  project, and the mission provides an alternative that is now in use: an
  independent agent review (`wave4` Agent R) whose findings are integrated
  by the coordinator. When a human reviewer joins, this becomes the first
  setting to change.
- **`enforce_admins` off.** The coordinator's integration merge stays
  possible; every required check still gates it.

The external SonarCloud check is not in the required set: it is cancelled
with "last analysis has failed" (D-032), its findings are being fixed in
`wave4/sonar-quality`, and a check that cannot pass must not silently block
integration. It becomes a required check only after the analysis succeeds.
