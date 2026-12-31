# Release pipeline verification

What the release path proves in the cloud today, and what it does not. Written by the
coordinator after PR #22 (branch `engineering/ci-release-verification`, commits
`820169c`/`8784aca`, merged as `7b98f02`) and the dry run that branch executed.

## 1. What the pipeline does

`release.yml` builds the CLI and desktop binaries on the workflow's four targets,
generates the SBOMs, assembles `dist/`, writes `SHA256SUMS`, and then:

- **Validates, loudly** (`Validate release artifacts`): every expected archive must
  exist and be non-empty; `sha256sum -c SHA256SUMS` must pass; the CLI (and desktop,
  when it answers `--version`) must match the workspace `Cargo.toml` version. A
  missing artifact, an empty archive, a checksum mismatch or a version-metadata
  mismatch fails the job.
- **Attests** build provenance over `dist/*`.
- **Publishes only on a tag** (`refs/tags/v*`): the `ncipollo/release-action` step is
  gated by `startsWith(github.ref, 'refs/tags/')`; a dispatch never reaches it.
- A `dry_run` dispatch input (default `true`) runs the whole packaging and validation
  path and uploads `dist/*` as a `release-validation` artifact instead of publishing.

## 2. Evidence (each run on its own head)

| Run | Head | Event | Conclusion |
|---|---|---|---|
| `49852896398` | `8784aca` | workflow_dispatch (dry run) | success — packaging, SBOM, checksums, validation, attestation, evidence upload |
| `49856494663` | `8784aca` | pull_request (the PR's own 12-job CI) | success |

## 3. What a real tag run would still add

Creation of the GitHub Release object, attachment of the artifacts to it, the
auto-generated release notes and `makeLatest` — the steps the tag gate exists for.
They have never executed; no tag has been pushed.

## 4. Explicitly NOT VERIFIED

| Item | Why |
|---|---|
| GitHub Release object creation | tag-gated; no tag has ever been pushed |
| Code signing | no certificates exist in this repository; nothing is signed |
| Platform installers (MSI/dmg/AppImage) | not part of the current release path |
| Update channel and rollback | not implemented |

## 5. Rule that stays

No release is published from a dispatch. The dry run exists so the packaging path is
proven continuously; publication remains a human action on a tag.
## 6. 2026-12-31 update — cloud emulators, project-owned signing, macOS packages stopped

Sections 1–5 above are the historical Wave 2 record. The current release path
differs as follows:

- **Build matrix:** Linux x64 (`ubuntu-latest`) and Windows x64
  (`windows-latest`) only. macOS archives and `.dmg` packages are intentionally
  not built (owner decision, 2026-12-31); macOS still compiles/tests in
  `ci.yml`. `scripts/build_macos_dmg.sh` remains but is not called by the
  release workflow.
- **Cloud emulator jobs (required by `release`):**
  - `emulator-windows`: `ubuntu-latest`, installs `wine`, `wine64`,
    `wine32:i386`, `xvfb`, `unzip`, and runs `scripts/verify_windows_wine.sh`
    against the Windows x64 portable zip and NSIS setup in a throwaway prefix
    (portable CLI/desktop `--version`/`--help`; silent install; files,
    shortcuts and uninstall registry; installed binaries; silent uninstall).
  - `emulator-linux`: `ubuntu-latest`, installs the `.deb` in a clean pinned
    `ubuntu:26.04@sha256:a8417def...` container and the `.rpm` in a clean
    pinned `fedora:44@sha256:15da97ed...` container, checking both binaries,
    `subtitle-edit.desktop` and hicolor icons 16–512.
- **Validation:** the `release` job copies all artifacts into `dist/`,
  generates `SHA256SUMS`, validates archive members, `.deb`/`.rpm` metadata
  and contents, Windows setup PE/members and binary/package versions.
- **Signing gate:** `release` installs `debsigs`/`gnupg`, runs
  `scripts/release_signing_selftest.sh` (throwaway keys), then:
  - policy + owner secrets present → `scripts/release_sign.sh` signs
    `.deb`/`.rpm`/`SHA256SUMS.asc`/manifest and self-verifies;
  - empty policy on a non-tag dry run → `scripts/release_verify.sh
    --allow-unsigned` verifies checksums and reports `UNSIGNED` with a warning;
  - tag run or inconsistent policy/secrets → fail closed.
- **Manifest dry run:** still runs with an ephemeral key (`release_dryrun`)
  over the Linux/Windows archives only.
- **Publication/attestation:** unchanged — tag-gated publication, attestation
  skipped in dry run; no tag has been pushed and no GitHub Release exists.
- **Hosted result:** tagless dry run `52897539106` on `e03afad` passed
  **6/6** (cloud Linux/Windows builds, SBOM, Wine emulator, clean Ubuntu
  26.04/Fedora 44 containers, release validation + signing selftest +
  `UNSIGNED` dry-run gate + ephemeral manifest dry run) and uploaded
  `release-validation` artifact `18301579110` (37 files, 36-line
  `SHA256SUMS`, all entries OK); push CI `52897535050` 11/11. Earlier dry runs
  exposed the Wine `wineserver` path, Fedora 43 glibc 2.42 vs binary glibc
  2.43 (`D-120`) and a Wine prefix cleanup race, all fixed. Linux binaries
  therefore require glibc 2.43 or newer. Full details:
  `AUDIT/FINAL_TEST_EVIDENCE.md` §11.3.
