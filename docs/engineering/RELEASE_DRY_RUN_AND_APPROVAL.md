# Release Dry Run and Owner Approval Gate (D-033)

Status: **dry-run / approval preparation only. No tag was created and no
GitHub Release was published.** Final publication is owner-gated
(`docs/engineering/OWNER_ACTIONS.md` OA-7). A dry run is evidence, not a
release.

## 1. Proposed release metadata (for owner approval)

| Field | Proposed value | Source / status |
| --- | --- | --- |
| Version | `0.1.0` | Workspace `Cargo.toml` (all crate manifests share it) |
| Tag | `v0.1.0` | Tag pattern `v<semver>`; **NOT CREATED** |
| Release title | `Subtitle Edit Rust v0.1.0` | Proposed; owner may edit |
| Target commit | Exact final `main` SHA after all verification (recorded in the mission registry and final report) | Owner must tag only this SHA |
| Release notes | Generated from repository history by `ncipollo/release-action` (`generateReleaseNotes: true`) plus notes below | Owner review required |
| Signing status | Public signing policy **empty**; signed artifacts are owner-gated (OA-1/OA-3/OA-4/OA-5). Dry run reports `UNSIGNED` and does not verify package/manifest signatures | `packaging/keys/release-signing-policy.env` |
| Publication state | 0 tags, 0 GitHub Releases | Must remain so until OA-7 approval |

Proposed release notes summary (owner may revise):

> Subtitle Edit Rust 0.1.0 - first public preview of the Rust desktop/CLI
> subtitle editor with SBOM, portable Linux/Windows archives, raw desktop
> update binaries, Linux `.deb`/`.rpm`, and an unsigned Windows installer.
> See the attached `SHA256SUMS`, CycloneDX SBOMs and provenance attestation
> (on a signed tag run). Signing/notarization status is stated per artifact;
> do not claim production signing before the owner provisions it.

## 2. Release workflow design and least privilege

`.github/workflows/release.yml`:

- **`build`** (ubuntu + windows matrix): release binaries, portable archives,
  raw update binaries, unsigned `.deb`/`.rpm`, unsigned NSIS installer,
  installer verification (`verify_windows_installer.ps1` default
  `SignatureMode=NotSigned`), SBOM (`cargo-cyclonedx`), Wine emulator and
  clean Ubuntu 26.04 / Fedora 44 container install checks.
- **`release`** (tag or `workflow_dispatch dry_run=true`, `contents: read`):
  collects artifacts, writes `SHA256SUMS`, validates versions/contents/raw
  binaries/checksums, runs `release_verify.sh --allow-unsigned` when the
  policy is empty (or checksum-only with a provisioned policy), prints the
  ephemeral signed-manifest dry run (`release_dryrun`), and uploads the
  `release-validation` artifact. It has no signing secrets and no write
  permission.
- **`publish`** (tag push only, `dry_run != true`): protected GitHub
  environment `release-signing` with required reviewers configured by the
  owner (OA-3); job permissions limited to `contents: write`, `id-token:
  write`, `attestations: write`. Downloads `release-validation`, requires a
  provisioned public policy + owner secrets (fails closed otherwise), runs
  `release_sign.sh`, verifies with `release_verify.sh --require-manifest
  --version`, attests build provenance and publishes the GitHub Release.
- A manual dispatch with `dry_run=true` never enters `publish`, never sees
  secrets and never publishes. No workflow runs on `pull_request` with
  secrets. Actions are pinned to commit SHAs; `persist-credentials: false`;
  default permissions `contents: read`.

## 3. Dry-run checklist (D-033 scope)

- [ ] Version consistency: workspace `Cargo.toml`, crate manifests,
      `--version` outputs, `.deb`/`.rpm` metadata, installer product version.
- [ ] Changelog / release notes reviewed by owner (no fabricated claims;
      signing status stated honestly).
- [ ] Platform matrix validated on hosted runners:
      - Linux x86_64 portable `tar.gz`, raw update binary
        (`subtitle-edit-desktop-linux-x64`), `.deb`, `.rpm`.
      - Windows x86_64 portable `zip`, raw update binary
        (`subtitle-edit-desktop-windows-x64.exe`), NSIS installer.
      - macOS: currently **not included in the release dry-run matrix**
        (owner decision recorded 2026-12-31 in `release.yml`; packaging/signing
        tooling is prepared but not built by `release.yml`). Do not list macOS
        artifacts in a release until built/signed per OA-5.
- [ ] `SHA256SUMS` generated and verified (all files listed, no extra/missing
      files).
- [ ] SBOM artifacts (CycloneDX JSON per workspace package) produced.
- [ ] License files (`LICENSE`, `README.md`) inside archives/installers.
- [ ] Signing status recorded: UNSIGNED dry run warning present; owner policy
      still empty; Windows Authenticode unsigned; macOS ad-hoc/not notarized
      (not in release).
- [ ] Updater feed: dry-run signed manifest example runs with ephemeral key;
      **no production feed/trust anchor activated** (D-122 owner-gated).
- [ ] Install/upgrade/rollback evidence: clean container installs (`.deb`,
      `.rpm`), silent Windows installer install/uninstall, Wine portable
      checks; updater E2E signed-feed install/rollback tests pass in
      workspace tests (D-126).
- [ ] Documentation: `README.md`, `docs/USER_GUIDE.md`,
      `docs/engineering/UPDATE_SYSTEM.md`, security/limitations and owner
      actions up to date.
- [ ] Full hosted CI/Security/Fuzz/Release dry-run green on the exact final
      SHA; run IDs recorded below.

## 4. Hosted verification evidence (updated after final runs)

Recorded on the exact final commit; pending runs are marked explicitly:

| Workflow | Ref/SHA | Run ID | Result |
| --- | --- | --- | --- |
| CI (`ci.yml` incl. fmt, clippy, tests ubuntu/windows, macos, updater-stress, desktop Xvfb, media-ocr) | `PENDING_FINAL_CI` | `PENDING` | `PENDING` |
| Security (`security.yml`: gitleaks, audit, deny, codeql, sbom) | `PENDING_FINAL_CI` | `PENDING` | `PENDING` |
| Fuzz (`fuzz.yml`) | `PENDING_FINAL_CI` | `PENDING` | `PENDING` |
| Arabic benchmark (`arabic-benchmark.yml`) | `PENDING_FINAL_CI` | `PENDING` | `PENDING` |
| Release dry run (`release.yml`, `dry_run=true`) | `PENDING_FINAL_CI` | `PENDING` | `PENDING` |

Historical baseline (before this wave): `main@d6fd109` CI run `53262602565`
(11 jobs) and Arabic run `53262602594` passed; those runs do **not** verify
the new final SHA.

## 5. Owner approval block (do not fill without owner decision)

- Owner approval for tag/publication: **NOT GIVEN**
- Approved final SHA: **EMPTY**
- Approved tag: **NOT CREATED**
- Approved signing status: **UNSIGNED / owner-gated**
- Required owner prerequisites before publication: OA-1/OA-3 (and OA-4/OA-5
  if Windows/macOS signed artifacts are advertised).
- Action if any dry-run check fails: fix and re-run on the new SHA; never
  tag a failing or unverified commit.

## 6. What "not a release" means

The dry run builds and validates artifacts on hosted runners, uploads them as
workflow artifacts only (30-day retention) and leaves the repository with no
tag, no GitHub Release and no production feed. `ncipollo/release-action`
only runs in the protected `publish` job on a real tag push after owner
approval. Publication is the irreversible step and requires OA-7.
