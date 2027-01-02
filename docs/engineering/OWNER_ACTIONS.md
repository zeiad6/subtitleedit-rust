# Owner Actions

This is the single list of actions that only the repository owner can
authorize or perform. Everything in the repository fails closed or reports a
warning until the relevant item is completed. None of these actions were
performed, no production key/certificate was generated, and no tag or
release was created. Do not paste private keys, passwords, API keys or
certificate exports into issues, commits, logs or pull requests.

| ID | Action | Issue(s) | Why it is owner-gated |
| --- | --- | --- | --- |
| OA-1 | Create production update trust keys and signed root | D-117, D-122 | Root private keys are offline owner custody; production trust anchor is a security policy decision |
| OA-2 | Activate the production HTTPS update feed | D-122, D-117, D-126 | Requires production hosting, signed root/manifests and owner approval to advertise updates |
| OA-3 | Configure `release-signing` environment and release secrets | D-118, D-033 | Repository admin settings and private signing keys/secrets |
| OA-4 | Provision Windows Authenticode certificate and sign installer | D-019 | Certificate purchase/HSM custody and publisher identity |
| OA-5 | Provision macOS Developer ID and notarization credentials | D-118, D-019 | Apple Developer Program membership, certificates and notary credentials |
| OA-6 | Rotate/revoke exposed upstream Google Lens API key | D-015 | Key belongs to the upstream C# repository/account owner, not this repo |
| OA-7 | Approve final tag and publish release | D-033 | Public release is an irreversible owner decision |

## OA-1 Production update trust keys and signed root

- **Why:** The updater verifies root metadata and manifests only against
  keys pinned by the owner. The repository intentionally contains no
  production key, anchor or production feed. `update_feed_url` and
  `update_trust_anchor` default to empty and fail closed.
- **Prerequisites/account permissions:** Owner/custodian control of the
  repository; offline storage (password manager, hardware token, offline
  media) for root key files. Recommended root threshold 2 (two custodians or
  two offline media in separate locations) plus one online key.
- **Exact action:** Follow `docs/engineering/UPDATE_TRUST_AND_FEED.md` sections
  3-4: generate Ed25519 root keys (threshold >= 2) and an online key outside
  the repository; fill an owner-side copy of
  `packaging/feed/trust-root-policy.template.json`; sign `trust-root-v1.json`
  with `trust_root_tool --policy ... --signing-key-file ... --root-pin ...
  --output ...`; verify offline with `--verify-envelope`. Keep root private
  keys offline; never commit them or store root keys in CI.
- **Config locations:** Owner-side policy/envelope files; once authorized,
  public root envelope + public config (from
  `packaging/feed/production-feed-config.template.json`) and the client pinned
  anchor/feed decision. The template status
  `NOT_ACTIVATED_TEMPLATE_ONLY` must be replaced only by an authorized change.
- **Validation:** `trust_root_tool --verify-envelope` returns success under
  the owner pin; `verify_update_manifest` verifies a signed test manifest
  against the root; rotation drill verifies cross-signed v2 and rejects a
  revoked online key. Local E2E already exercises the same code paths with
  throwaway test keys.
- **Rollback:** Withdraw/stop serving the feed and keep the old signed root;
  for a bad root transition, publish the next root version cross-signed by
  the previous accepted root threshold, or issue an out-of-band advisory for
  bootstrap re-pinning. Never lower `root_version` or reuse revoked keys.
- **Security implications:** Root key compromise allows arbitrary update
  signing; use threshold >= 2, offline custody and documented rotation.
  There is no transparency log; owners accept that residual limitation.
- **Do not:** fabricate production anchor values, commit private keys, use
  `feed_generator` output (always `TEST-ONLY-*`) as production material, or
  enable auto-adoption of `next_trust_anchor`.

## OA-2 Activate the production HTTPS update feed

- **Why:** No authorized production feed URL/host exists, so real users
  cannot receive updates yet.
- **Account permissions:** Owner control of the HTTPS domain/hosting and
  ability to publish release artifacts.
- **Exact action:** Host signed root envelopes, channel manifests
  (`stable`/`beta`/`nightly`, per platform/architecture) and raw executable
  artifacts at HTTPS URLs recorded in the owner-approved public config.
  Publish manifests with the online key using the protected release process
  (`scripts/release_sign.sh` / `release_dryrun`); keep `archive` empty and
  list only raw executables. Update client pinned anchor/feed only after
  OA-1.
- **Config locations:** `packaging/feed/production-feed-config.template.json`
  (copy to owner-side live config), production hosting, and the client
  preference defaults once approved.
- **Validation:** Fetch manifests over HTTPS only; verify with
  `verify_update_manifest` against the pinned anchor; run the desktop update
  center against a disposable install; confirm replay, downgrade, expiry,
  wrong channel/platform/arch and tampered artifact rejections.
- **Rollback:** Stop advertising/remove the manifest or mark it expired;
  restore the previous signed manifest (clients reject downgrade so publish a
  new higher patch instead), or rotate/revoke the online key per OA-1.
- **Security implications:** Feed availability and TLS trust affect update
  delivery; a signed malicious manifest is equivalent to code execution on
  clients, so manifests must only be signed by the protected release path.
  Do not serve manifests from HTTP or user-controlled mirrors without the
  same signed-manifest verification.

## OA-3 Configure protected `release-signing` environment and secrets

- **Why:** The publish job in `.github/workflows/release.yml` accesses
  project signing secrets and writes the public GitHub release only on a tag
  push inside the protected `release-signing` environment. Dry-run dispatches
  remain read-only and never receive secrets.
- **Account permissions:** Repository admin (environments, secrets, rulesets,
  tag protection, branch protection) and access to the signing key material.
- **Exact action:**
  1. Generate the owner OpenPGP release key and the Ed25519 manifest signing
     key per `packaging/keys/README.md`. Do not reuse root keys from OA-1.
  2. Create GitHub environment `release-signing` with required reviewers
     (owner/custodian) and restrict deployment branches/tags to `v*` tags on
     protected branches. Configure tag protection/rulesets so only the owner
     or release manager can push `v*` tags.
  3. Store secrets only on that environment (or repository secrets if the
     environment restricts access): `RELEASE_GPG_PRIVATE_KEY`,
     `RELEASE_GPG_PASSPHRASE`, `RELEASE_MANIFEST_SIGNING_KEY_BASE64`.
  4. Commit only the public policy values in
     `packaging/keys/release-signing-policy.env`
     (`RELEASE_GPG_FINGERPRINT`, `RELEASE_MANIFEST_TRUST_ANCHOR`,
     `RELEASE_MANIFEST_KEY_ID`) and the public key
     `packaging/keys/release-signing.asc`.
  5. Keep PR/branch workflows secret-free; never echo secrets or passphrase in
     logs; `permissions: contents: read` stays the workflow default.
- **Config locations:** GitHub repository settings -> Environments
  (`release-signing`) and Secrets; `.github/workflows/release.yml`;
  `packaging/keys/release-signing-policy.env`.
- **Validation:** Tagless dry-run dispatch prints UNSIGNED warning and passes
  without secrets; a tag (after OA-7 approval) waits for environment approval,
  runs `release_sign.sh`, `release_verify.sh --require-manifest --version`,
  attests provenance and publishes. Locally, `scripts/release_signing_selftest.sh`
  proves sign/verify/reject logic with throwaway keys.
- **Rollback:** Remove/rotate the compromised secret in GitHub; revoke the
  OpenPGP key and publish a new policy fingerprint in a new commit; revoke/rotate
  the online key via OA-1; restrict or disable the environment/secrets.
- **Security implications:** Anyone able to approve the environment or push a
  tag could publish signed artifacts. Use required reviewers, least privilege,
  protected tags and audit environment deployments. Never put secrets in
  repository/PR variables or commit them.

## OA-4 Windows Authenticode signing (production)

- **Why:** The NSIS installer is currently unsigned; Windows SmartScreen warns
  until a trusted Authenticode signature exists. A temporary test certificate
  proves mechanics only and must never be presented as publisher trust.
- **Account permissions/business:** Owner purchase/control of a code-signing
  certificate (OV/EV or cloud HSM-backed) issued to the publisher legal
  identity; access to custodian credentials/HSM.
- **Exact action:**
  1. Obtain an Authenticode code-signing certificate for the legal publisher
     identity; store the private key in an HSM/secure store (PFX export only
     into a protected release environment if required).
  2. On a protected Windows signing runner/profile, expose the certificate in
     `Cert:\CurrentUser\My` or provide the PFX via
     `WINDOWS_SIGNING_PFX_PASSWORD` (never command-line password).
  3. Sign the installer after `scripts/build_windows_installer.ps1` produces
     it: `pwsh -File scripts/sign_windows_installer.ps1 -Installer <setup.exe>
     -CertificateThumbprint <sha1>` (or `-PfxPath <pfx>`). The script uses
     SHA-256 and RFC 3161 timestamping (default
     `http://timestamp.digicert.com`), verifies `Status == Valid` and
     timestamp presence, and never prints secrets.
  4. Verify: `pwsh -File scripts/verify_windows_installer.ps1 -Installer
     <setup.exe> -SignatureMode Signed -ExpectedSignerThumbprint <sha1>
     -ExpectedSignerSubject "<publisher>"` (default mode remains `NotSigned`
     for the unsigned dry run). Include the signed installer in the release
     inventory and recompute `SHA256SUMS` before signing/verification.
  5. Note SmartScreen reputation builds over time per certificate/publisher;
     signing does not instantly eliminate warnings on fresh certificates.
- **Config locations:** Protected Windows signing profile/runner and secret
  store (`WINDOWS_SIGNING_PFX_PASSWORD` if PFX); no certificate or private key
  in the repository. Local-safe test only:
  `scripts/sign_windows_installer.ps1 -TestCertificate` (ephemeral self-signed
  cert, never production trust).
- **Validation:** `Get-AuthenticodeSignature` returns `Valid` with a timestamp
  certificate; installer install/uninstall still passes
  `verify_windows_installer.ps1 -SignatureMode Signed`; on another machine,
  Digital Signatures property shows the publisher and timestamp.
- **Rollback:** Revoke the certificate at the CA, remove it from the
  environment/runner, publish a re-signed release with a new certificate and
  updated verification thumbprint; withdraw affected artifacts if compromised.
- **Security implications:** Protect the private key (HSM strongly
  recommended); anyone holding it can sign malware as the publisher. Do not
  disable signature checks, bypass SmartScreen or use the test certificate
  for public releases.

## OA-5 macOS Developer ID signing and notarization

- **Why:** Current macOS DMG builds are ad-hoc signed only; they are not
  Developer ID signed and not notarized, so Gatekeeper blocks normal
  distribution (D-019/D-118). Gatekeeper must never be bypassed.
- **Account permissions:** Apple Developer Program membership (Organization
  recommended), a Developer ID Application certificate with private key,
  App Store Connect access for notarytool credentials.
- **Exact action:**
  1. Create/obtain a `Developer ID Application` certificate and install it in
     a macOS signing keychain accessible only on the protected macOS runner.
  2. Provide notarytool credentials either as a keychain profile
     (`MACOS_NOTARY_KEYCHAIN_PROFILE` / `--notary-profile`) or an App Store
     Connect API key (`MACOS_NOTARY_KEY_PATH`, `MACOS_NOTARY_KEY_ID`,
     `MACOS_NOTARY_ISSUER_ID`) stored as protected secrets/runner files.
  3. On macOS run: `scripts/build_macos_dmg.sh --binary-dir target/release
     --output-dir dist --sign-identity "<Developer ID Application: ... (TEAMID)>"
     --notarize --notary-profile "<profile>"`. The script signs nested
     executables and the app with `--options runtime --timestamp
     --entitlements packaging/macos/entitlements.plist`, signs the DMG,
     submits with `xcrun notarytool submit --wait`, staples with
     `xcrun stapler staple`, validates with `stapler validate` and assesses
     with `spctl` (Gatekeeper). It fails closed on any error.
  4. Review `packaging/macos/entitlements.plist` (currently deliberately empty
     hardened-runtime exceptions) before signing; any added exception requires
     documented justification.
- **Config locations:** Protected macOS runner keychain, environment secrets
  for notary credentials, `packaging/macos/entitlements.plist`,
  `scripts/build_macos_dmg.sh`. Never store `.p8` keys, passwords or
  certificates in the repository.
- **Validation:** `codesign --verify --deep --strict --verbose=2` on the app
  and DMG, `codesign -dv --verbose=4` shows `runtime` flag and Developer ID
  authority, `xcrun stapler validate <dmg>`, `spctl --assess --type open
  --context context:primary-signature -v <dmg>` accepted,
  `spctl --assess --type execute -vv "/Volumes/.../Subtitle Edit.app"`
  accepted, and `xcrun notarytool log` shows `Accepted`. Download the DMG via
  a browser/curl to apply quarantine and launch from Finder on a clean Mac.
- **Rollback:** Stop distributing the DMG, revoke the Developer ID
  certificate and notary credentials in Apple Developer/App Store Connect,
  remove secrets, rebuild and notarize a replacement under a new
  certificate/profile. An already-stapled bad build cannot be un-notarized;
  withdraw it and publish a fixed version.
- **Security implications:** Notarization credentials and Developer ID key
  allow distribution of trusted macOS software; protect keychains and limit
  environment approvers. Never pass `--no-quarantine`, disable Gatekeeper,
  strip quarantine attributes or use ad-hoc signing for production
  distribution.

## OA-6 Rotate/revoke upstream Google Lens API key (D-015)

- **Why:** A real Google Lens API key was compiled into the upstream C#
  repository (`src/ui/Logic/Ocr/GoogleLens/Constants.cs` in upstream history
  and the ignored local `src/` reference checkout). The Rust repository's
  tracked history/tree has no copy, but the key must still be revoked by its
  owner because historical source/binaries remain public.
- **Account permissions:** Owner of the Google Cloud/Google API project and
  upstream C# repository maintainers. This repository cannot rotate it.
- **Exact action:** See
  `docs/engineering/GOOGLE_LENS_CREDENTIAL_ROTATION.md`: identify the exact
  credential without printing it, restrict or delete it in Google Cloud
  Console / API & Services credentials, issue a replacement only for approved
  users, monitor/quota new key, keep the current fail-closed behavior
  (`SeOcr.GoogleLensApiKey` empty by default; users supply their own key or
  use local OCR offline). Consider notifying upstream maintainers and
  reviewing historical release binaries, but do not rewrite/rewrite history
  without owner decision.
- **Config locations:** Google Cloud Console credentials for the upstream
  project; upstream C# repository settings; local ignored `src/` checkout
  should be treated as exposed and not used to distribute secrets.
- **Validation:** Old key requests fail (HTTP 400/401/403) from a controlled
  test; new key not embedded in any source/distributed binary; Rust
  gitleaks/Cargo checks remain clean.
- **Rollback:** Key deletion/replacement is one-way for the old key; keep an
  audited record of the rotation, monitor usage alerts, and if the new key is
  exposed rotate again. Do not restore the old key.
- **Security implications:** API abuse/billing on the owner's project and
  unauthorized OCR access; rotate promptly, enable billing/quota alerts and
  API key restrictions.

## OA-7 Final tag and publication approval (D-033)

- **Why:** All hosted CI, security, fuzz and Release dry-run checks must pass
  on the exact final SHA; the release is not published until the owner
  explicitly approves the proposed version, tag, title, notes, artifact
  inventory, checksums and signing status.
- **Account permissions:** Owner/release manager with tag push rights and
  access to approve the protected `release-signing` environment.
- **Exact action:**
  1. Review `docs/engineering/RELEASE_DRY_RUN_AND_APPROVAL.md` and the latest
     dry-run artifact (`release-validation`) plus CI results on the final
     `main` SHA.
  2. Confirm OA-1..OA-5 as required for this release (at minimum OA-3 for
     signing; production announcements need OA-4/OA-5 for Windows/macOS
     artifacts if listed).
  3. Create and push the approved annotated tag `v<semver>` on the exact
     approved SHA (or approve the release manager's tag action). Do not tag
     an unverified commit.
  4. Approve the `release-signing` environment deployment when the tag
     workflow requests it; watch signing, `release_verify.sh`, provenance
     attestation and publication succeed. Verify the GitHub Release assets
     and `SHA256SUMS` against the artifact.
  5. Record the tag SHA, run IDs and publication outcome in the registry and
     release evidence.
- **Config locations:** Git tags, GitHub Release, protected environment
  approvals. `version` lives in workspace `Cargo.toml` and crate manifests;
  release notes are generated from commits/notes.
- **Validation:** Release workflow run is green on the tag SHA; published
  assets match `SHA256SUMS`; signatures verify against the public policy;
  SBOMs attached; provenance attestation exists; installers/packages verified
  per platform.
- **Rollback:** A published GitHub Release can be marked draft/withdrawn or
  its assets removed; never move/delete a published tag silently after
  distribution without an advisory. Publish a new patch version for fixes;
  rotate keys/certs per OA-1..OA-5 if signing material is compromised.
- **Security implications:** Publishing a release distributes binaries to
  users. Only approve from the protected environment after verifying the
  exact SHA, dry-run evidence and signatures. Never treat a dry run as a
  release.

## Explicit non-actions

- No production trust anchor, key, certificate, feed or secret was created or
  activated in this work.
- No tag, GitHub Release or public distribution was created.
- No temporary/test signing certificate is production trust.
- D-015 belongs to the upstream owner and remains blocked until rotated.
