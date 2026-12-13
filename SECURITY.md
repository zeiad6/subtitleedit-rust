# Security Policy — SubtitleRust

This file is the security policy of the Rust reengineering of Subtitle Edit
(upstream C# tree at `src/`, read-only reference). It is written before the
Cargo workspace exists; the CI commands that enforce it are specified in
`AUDIT/SECURITY_BASELINE.md` and run from Wave 2 onward.

## Supported versions

| Version | Supported |
|---|---|
| unreleased (pre-1.0) | yes — security fixes land on `main` only |
| 1.x (placeholder) | TBD at first release |
| 0.x (placeholder) | TBD at first release |

PLACEHOLDER: fill this table when Agent 02 cuts the first version tag. Until
then only `main` receives security fixes.

## Reporting a vulnerability

Please report vulnerabilities **privately**, never in a public issue:

1. GitHub "Report a vulnerability" (private vulnerability reporting / Security
   Advisories) on this repository — preferred once the repo is public.
2. Fallback: email `security@PLACEHOLDER.invalid` (replace with the maintainer
   address at first release; the address is published in `SECURITY.md` and in
   `/.well-known/security.txt`).

Please include: affected version/commit, a description of the impact, and a
reproducer (a subtitle/media/model file is ideal — these are untrusted input
by design). We aim to acknowledge within **72 hours**, triage within **7 days**,
and publish a fix or mitigation with coordinated disclosure. We will credit
reporters unless they ask not to be.

**Scope:** memory-safety or panic/DoS bugs reachable from an untrusted subtitle,
OCR image, or media/container file; unsafe-FFI misuse; offline-mode bypass;
credential disclosure (in binaries, config, logs, or git history); model or
plugin download tampering; archive-extraction escapes; CI/release supply-chain
issues. Out of scope: issues that require the user to knowingly run a malicious
local plugin executable they installed themselves (see plugin rules below —
plugins are still hash/signature-verified before install).

## Offline by default

Cloud features (translation APIs, cloud OCR/TTS, model downloads) are
**off unless the user explicitly enables them**. The port of the upstream
control (`src/src/libuilogic/Http/OfflineMode.cs`, default-on) must be the
single gate for all outbound requests:

- every outbound request goes through one guarded HTTP client (port of
  `HttpClientFactoryWithProxy.cs`); a bare `reqwest::Client` in product code is
  a review defect;
- the guard resolves the destination **before** connecting and follows
  redirects itself, so every hop is checked;
- only loopback destinations are exempt (127.0.0.0/8, ::1, localhost) for
  local model servers (Ollama, llama.cpp, whisper.cpp); wildcard bind addresses
  (0.0.0.0, [::]) are rejected;
- downloads of models/plugins are also gated: with offline mode on, nothing is
  fetched, and local engines are used instead.

Residual boundary (documented upstream, SEC-2): this is application-level
enforcement, not an OS firewall; a plugin or external process outside the
reviewed process has its own network behavior.

## Credential handling

- Vendor API keys (translation, OCR, TTS, …) are **user-supplied at runtime**
  and stored only in the OS secure storage via the `keyring` crate
  (Secret Service / Keychain / Windows Credential Manager).
- Never write credentials to settings files, logs, crash reports, environment
  variables, or the model/plugin manifests. Never embed any key in source or
  binaries — the full-history gitleaks gate (`.gitleaks.toml`) enforces this.
- Upstream history note (SEC-1 in `AUDIT/SECURITY_AUDIT.md`): a real Google
  Lens API key was committed upstream in `src/ui/Logic/Ocr/GoogleLens/Constants.cs`.
  It remains readable in the upstream repository's history and in a local
  checkout of `src/`; it is not present in this Rust repository's tracked
  history or HEAD tree, and scans of HEAD report no findings. It must stay
  rotated/revoked by its owner; the Rust port must not read, copy, or fall
  back to it. No gitleaks allowlist suppresses `google-api-key`/`gcp-api-key`.
- When a credential is sent, it goes only in an auth header to the configured
  endpoint, over HTTPS, through the offline-gated client.
- **Current desktop status (2026-12-13, D-058):** `cloud-providers` takes a
  `CredentialSource` and never reads settings itself. The desktop AI panel
  resolves the bearer token from the environment variable whose *name* the user
  enters, at the moment of the call; `preferences.json` stores the name, the
  endpoint, the model, the language pair and the remote-consent flag, never the
  token. No token is written to the document, logs or crash output. OS keyring
  storage is not implemented yet, so the keychain rule above is not yet met by
  the desktop panel; this is tracked in `AUDIT/DEFECT_REGISTER.md` and is not
  described as keyring-backed.

## AI request boundary

- The desktop calls translation only through `ai-orchestrator`'s invoker. The
  endpoint is classified before a socket opens: a loopback literal runs under
  Local Only, and a remote endpoint requires the translation category opt-in
  plus the user's explicit consent checkbox. A gate denial for a remote
  endpoint without consent is reported as such, not retried around the gate.
- Cue text is capped at 200 non-empty cues of 20,000 characters per run. One
  cue fails, the run applies nothing; the translated values replace document
  text as one undo step, and only when that cue still holds the text the run
  started from.
- A token variable name is not a secret, but treat it as configuration: it is
  stored in `preferences.json` so the panel can reopen with the same source.

## Model and plugin download verification

User-supplied model and plugin downloads are supply-chain input:

- **SHA-256 manifest is mandatory.** A download without a publisher-pinned
  SHA-256 and declared size is rejected (port of `src/src/libuilogic/Models/ModelStore.cs`
  and `DownloadHashManager`; do not invent hashes for unknown URLs).
- HTTPS only; certificate validation on; redirects re-validated against the
  offline gate.
- Resumable `.part` downloads with correct 200/206 range handling; disk-space
  precheck with safety margin; atomic publication (rename into place only after
  the hash matches); per-model install lock; symlink refusal; revalidation of
  installed files (hash + size) before use.
- Model IDs must be contained beneath the model root (reject `..` path
  traversal); archive extraction must refuse rooted/escaping entries and
  validate symlink targets (zip-slip; port of `src/src/ui/Logic/Compression/ZipUnpacker.cs`).
- **Plugin binaries additionally require a signature or a hash pinned in the
  plugin index.** Gap found in the upstream: `src/src/ui/Logic/Plugins/PluginIndex.cs`
  entries carry download URLs but no hash/signature fields — the Rust port must
  add them and refuse unsigned/unhashed plugins. (UNVERIFIED whether the
  upstream online index serves hashes out-of-band; the local manifest does not.)
- Plugins run as child processes (port of `PluginRunner.cs`): JSON request/
  response over a fresh temp directory, no shell, least-privilege environment,
  no credentials passed to the child, output size-capped and parsed defensively.
- Model licences (CC-BY-NC etc., see `AUDIT/DEPENDENCY_AUDIT.md` §3) are enforced
  by the manifest: a non-commercial-licensed model is marked as such and never
  offered in a commercial build.

## Dependency, license, and SBOM policy

- `deny.toml` at the repo root is the license gate: MIT/Apache-2.0/BSD/
  Unicode/Zlib allowlist; GPL/LGPL/AGPL denied by default and admitted only via
  a reviewed `[[licenses.exceptions]]` entry behind an off-by-default feature
  (FFmpeg/libmpv native builds are GPL — see `AUDIT/DEPENDENCY_AUDIT.md` §2).
- `cargo deny check` (advisories, bans, licenses, sources), `cargo audit`, and
  `cargo vet` run in CI on every PR; a new RUSTSEC advisory fails the build.
- Every release ships an SBOM (SPDX or CycloneDX via `cargo sbom` /
  `cargo cyclonedx`) and a `SHA256SUMS` file; `THIRD-PARTY-NOTICES.md` and
  `MODEL-LICENSES.md` from upstream must be carried into the Rust repo.
- Fuzz targets for the highest-risk parsers live under `fuzz/` per
  `AUDIT/FUZZING_PLAN.md` and run in CI (nightly + on parser changes).
