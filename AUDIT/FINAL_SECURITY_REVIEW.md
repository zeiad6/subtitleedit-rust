# Final Security Review — 2026-12-27

Scope: the "Final Product Completion & Upstream Competitive Parity" mission on
`zeiad6/subtitleedit-rust`. The change surface reviewed is
`f3a336e1649f8703af32f15205c230b547bf7ff7..a01e3ea` plus the documentation
commit that follows it: the new `crates/spellcheck` crate, the `lint` and
`spellcheck` CLI verbs, the `remove_html_tags` wrapper in `subtitle-formats`,
and one test-helper timeout change in `apps/desktop/src/media.rs`. Everything
here was verified by a command on this host or a hosted GitHub Actions run;
the independent second-model review could not be obtained (see
`AUDIT/FINAL_COMPLETION_BASELINE.md` §5) and is **not** claimed.

## 1. Verdict

| Area | Result |
|---|---|
| New critical or high findings | None found |
| New medium findings | None open; one hardening gap found in self-review and fixed before this report (XML nesting bound, §4) |
| Secrets | No leaks: local gitleaks scanned 547 commits (~22.14 MB) with 0 findings at `7bccae2`; hosted Security run `52182576503` `gitleaks` job success (`no leaks found`) |
| Telemetry | None: source grep over `crates/` and `apps/` found no analytics, crash-reporting or telemetry SDK or endpoint |
| Offline gate | Unchanged and intact: `Settings::offline_mode` defaults to `true`; gate tests pass (§3) |
| Dependencies | `cargo audit` exit 0 with 5 allowed warnings; `cargo deny check` exit 0 (advisories, bans, licenses, sources ok); local yanked-crate check timed out (§7), compensating hosted Security `audit` job success on `7bccae2` |
| Privacy-gate weakening | None: no new HTTP dependency, no new client construction, no local→cloud fallback added |
| Upstream C# reference tree | Not modified during this mission (its 5 pre-existing working-tree lines date from 2026-12-11) |

## 2. Secrets and repository hygiene

| Check | Command / source | Result |
|---|---|---|
| History secret scan | `gitleaks detect --no-banner --redact` (gitleaks 8.30.1) | at `a01e3ea`: 545 commits, ~22,001,928 bytes, **no leaks found**, exit 0; rerun at `7bccae2`: **547 commits, ~22,141,370 bytes, no leaks found**, exit 0 |
| Onward scan | Hosted Security workflow `gitleaks` job (full history) | Run `52182576503` on `7bccae2`: `gitleaks` job success; log reports 521 commits scanned, 21.16 MB, `no leaks found` |
| Secrets in the diff | Reviewed diff `f3a336e..7bccae2` (code: 4,881 insertions across 15 files; then `114197f` test helper edit and `7bccae2` Markdown records) | No credentials, tokens, keys, cookies or local paths with secrets; gitleaks rerun at `7bccae2` found none |
| History operations | `git log --oneline f3a336e..7bccae2` | Five linear commits on `main` (`cd7443f`, `8f50469`, `a01e3ea`, `114197f`, `7bccae2`); no force-push, no reset, no rewrite, no tag, no release |
| Untracked preservation | `git status --short` | `.opencode/state/`, `@agent-templates`, `SubtitleEdit` left untracked and unmodified |
| Reference tree | `git -C /root/Downloads/Subtitle status --short` | 5 pre-existing lines dated 2026-12-11 (before this mission); no file under it was written during the mission |
| Crate publish flag | `crates/spellcheck/Cargo.toml` | `publish = false`, like the other workspace crates |

## 3. Privacy gate and offline behaviour

The offline gate is unchanged by this mission and remains enforced where it
was:

- `crates/settings/src/lib.rs`: `Settings::offline_mode` defaults to `true`
  (line 102); `is_offline()` and `set_offline_mode()` drive it; tests
  `a_fresh_session_*`/`offline_mode_can_be_turned_off_and_on`/round-trip
  tests cover default and toggling.
- `crates/application/src/lib.rs`: `is_offline()` reflects settings;
  `ApplicationCommand::SetOfflineMode` reaches it; tests
  `a_fresh_session_has_no_document_and_is_offline`,
  `the_offline_mode_command_reaches_the_settings`, persistence and restoration.
- `crates/ai-orchestrator/src/privacy.rs`: the gate refuses any destination
  that leaves the machine when `offline` is set, while loopback stays allowed;
  tests `the_offline_switch_denies_every_destination_that_leaves_the_machine`,
  `offline_keeps_local_work_and_refuses_every_remote_shape`,
  `hybrid_denies_a_remote_category_that_has_not_opted_in`.
- `crates/cloud-providers/src/lib.rs`: providers state in their contract that
  they are only reached through the gate; no provider can be constructed
  outside it.
- No new HTTP client, no new network dependency: the diff adds only
  `unicode-normalization 0.1.26` (dependency `tinyvec`) besides the workspace
  `spellcheck` package; `regex 1.13.2` was already locked. A grep of the
  closure tree found `reqwest::Client` construction only in the existing
  gated `cloud-providers/src/openai_compatible.rs` and
  `model-manager/src/http_source.rs`.
- The new spell-check code performs **no network I/O**. It reads local word
  lists and spawns a locally installed dictionary process
  (`enchant-2`, `hunspell` or `aspell`). A missing backend, dictionary or
  list is a typed error (CLI exit 2), never a silent pass and never a
  fallback to a remote service.
- Telemetry check: `grep -rniE 'telemetry|sentry|mixpanel|posthog|bugsnag|crash.?report|google.analytics'`
  over `crates/` and `apps/` returned no product matches (only comments
  asserting the absence of telemetry and unrelated audio "amplitude" lines).

## 4. New attack surface: spell-check list XML parser

The word/name/abbreviation/user-dictionary files are user-supplied XML. The
hand-written parser in `crates/spellcheck/src/xml.rs` was reviewed line by
line:

| Property | Implementation | Evidence |
|---|---|---|
| No DTD / entity expansion | `<!...>` declarations are skipped without interpretation; no external entity resolution; the parser never fetches anything | `xml.rs` parser branches; `decode_html_entities` only knows named `amp/lt/gt/quot/apos/nbsp` and numeric references |
| Entity length bound | `decode_html_entities` accepts at most 12 characters between `&` and `;` | `subtitle-formats/src/text.rs` `MAX_ENTITY_LENGTH` |
| Iterative parse | Elements are attached through an explicit stack; parsing itself does not recurse | `xml.rs` `parse`/`attach_element` |
| Nesting bound | Elements nested deeper than `MAX_DEPTH = 64` are refused with `XmlError::TooDeep`; this bounds recursion in `text_content`, `render` and `Drop` | Added during this mission after self-review (commit `a01e3ea`); unit test `refuses_documents_nested_deeper_than_the_limit` accepts 64 and refuses 65 |
| File size bound | Every list file is read through `Read::take(MAX_LIST_BYTES)`, 8 MiB | `crates/spellcheck/src/dictionary.rs` `MAX_LIST_BYTES` |
| Round-trip preservation | Unknown elements, attributes and comments are kept when rewriting a user dictionary, so rewriting cannot silently drop data the code does not own | `xml.rs` `Node::Comment`, attribute storage; unit tests |
| Paths | List file names are built from the language code (`{name}_user.xml`, `{name}_se.xml`, `{two}_user.xml`, …) inside the operator-supplied dictionary folder; no path is taken from file content | `checker.rs`, `dictionary.rs` |

Residual risk: a very large (within 8 MiB) sibling list is parsed linearly
and is bounded by the size cap; malformed XML fails with a typed error.

## 5. External process execution (`IspellBackend`)

`crates/spellcheck/src/backend.rs` runs a local dictionary tool. The process
boundary was reviewed:

| Control | Implementation |
|---|---|
| No shell | `std::process::Command::new(&self.binary)` with `argv` only; no `sh -c`, no string interpolation into a command line |
| Argument construction | `-a -d <dictionary>` (aspell additionally `--encoding=utf-8` and optional `--dict-dir=<folder>`); binary kind chosen from the binary's file name; dictionary name comes from the CLI `--language` value |
| Environment | `DICPATH` set only when a dictionary folder is supplied |
| Process group | Unix: `command.process_group(0)` so the child cannot outlive a timeout in the same group; timeout path sends `kill -9` to the group, then `child.kill()` and `wait()` |
| Input validation | Empty words and words containing `\n` or `\r` are rejected before anything is written to stdin (no protocol injection into the ispell pipe) |
| Output bounds | stdout 4 MiB, stderr 8 KiB, suggestions capped at `MAX_SUGGESTIONS = 10` |
| Timeout | 30 s default (`DEFAULT_TIMEOUT`), override only through the library API; polling loop with bounded sleep |
| Failure mode | Missing binary, non-zero/impossible start, timeout, over-size output or unparsable protocol is a typed `SpellCheckError::Backend`; the CLI maps it to exit 2 and does not report a clean file |
| Blocking | Reader threads are joined in `thread::scope`; no detached thread is left holding the pipes |

The binary path is operator-supplied (`--spell-binary`) or discovered from a
fixed list of known names on `PATH`; it is not taken from a list file or
subtitle content. This is the same trust level as the existing ffmpeg /
whisper-cli / tesseract adapters.

## 6. CLI input handling (`lint` and `spellcheck`)

- `lint` reads subtitle files and prints a report; it never writes to any
  input or output file. Its only writes in the crate are in a unit test's
  temporary directory.
- Pattern expansion (`lint.rs`): a bare path that exists as a file (or has no
  wildcard) is kept trimmed; otherwise the parent directory is enumerated with
  `read_dir`, regular files only, matched against `*`/`?` wildcards, sorted
  and de-duplicated case-insensitively. Entries that are not directories or
  are unreadable are skipped; there is no recursion and no traversal outside
  the named directory. A pattern list that names nothing is an error (exit 1).
- `spellcheck` reads subtitle files, list files and the dictionary folder; it
  never writes files in this mission's CLI. Missing patterns, missing
  backend, missing list folder and unreadable matched files are all errors
  (exit 2), with no silent pass.
- Load errors in `lint` become a `load-error` issue in the JSON report and
  force exit 1, so a corrupt input cannot look clean.
- No new `unwrap`/`expect` on user input paths in product code: the modules
  return `Result`/typed errors; `cli` maps them to the documented exit codes.

## 7. Dependencies, advisories and supply chain

| Gate | Command | Result |
|---|---|---|
| Advisories | `cargo audit` (cargo-audit 0.23.0) | Loaded 1,695 advisories, scanned 514 crate dependencies, exit 0, **5 allowed warnings**: RUSTSEC-2026-0192 `ttf-parser 0.25.1` unmaintained; RUSTSEC-2026-0371 `zbus_names` unmaintained; RUSTSEC-2026-0370 `zvariant` unmaintained; RUSTSEC-2026-0372 `zvariant_derive` unmaintained; RUSTSEC-2026-0253 `lru 0.16.4` unsound |
| Yanked-crate check | local `cargo audit` | **Not verified locally**: `couldn't check if the package is yanked: registry: request could not be completed in the allotted timeframe` (host registry timeout, D-111). Compensating hosted check: Security run `52182576503` on `7bccae2`, `audit` job **success**; log shows 1,695 advisories loaded, 514 crate dependencies scanned, `5 allowed warnings found` and no yanked-crate timeout error |
| Policy | `cargo deny check` (cargo-deny 0.22.3) | `advisories ok, bans ok, licenses ok, sources ok`, exit 0, 22 duplicate-version warnings (pre-existing, tracked) |
| New licence | `deny.toml` | `Unicode-3.0` is already an allowed licence (used by `unicode-ident`/`unicode-normalization`) |
| Lockfile | `cargo tree -p spellcheck --locked --offline` | New external dependency is `unicode-normalization 0.1.26` → `tinyvec`; `regex 1.13.2` and `subtitle-formats` were already in the workspace |
| Hosted supply chain | Security workflow | Run `52182576503` on `7bccae2` **5/5 success**: gitleaks (full history), `cargo audit --file Cargo.lock`, `cargo deny check`, CodeQL (Rust, `build-mode: none`), CycloneDX SBOM job. All read-only `permissions: contents: read`; CodeQL has `security-events: write` only for upload. Recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §6.3 |

The five advisory warnings are accepted and tracked (D-030, D-055 and the
zbus/zvariant unmaintained notices) with the documented re-evaluation
condition in `AUDIT/DEPENDENCY_REVIEW.md` and `AUDIT/DEFECT_REGISTER.md`; the
mission added no new suppression.

## 8. Findings raised and resolved during closure

| ID | Finding | Severity | Resolution |
|---|---|---|---|
| SR-01 | The hand-written XML list parser built an arbitrarily deep element tree from a user-supplied list; `text_content`, `render` and `Drop` recurse on it | Medium (hardening) | Fixed in `a01e3ea`: `MAX_DEPTH = 64` with typed `XmlError::TooDeep` and a boundary unit test |
| SR-02 | Windows-only clippy failure (`needless_return`) in the `#[cfg(windows)]` wildcard matcher, found by hosted CI run 52178100488, not by the Linux-local run | Low (CI correctness) | Fixed in `8f50469`; Windows clippy job green on `a01e3ea`; rule stored in error memory (`platform-cfg-clippy`) |

No open critical, high or medium security defect was introduced by this
mission. Pre-existing external blockers (D-015 upstream credential rotation,
D-019 signing, D-033 publication, D-018 hardware audio, D-023/D-024/D-105
platform limits, D-032 SonarCloud) remain as recorded in
`AUDIT/DEFECT_REGISTER.md` and `AUDIT/FINAL_RELEASE_READINESS.md`.

## 9. Limits of this review

- It is a direct review by the primary agent, backed by executable gates and
  hosted runs; no independent second model reviewed it (provider failures
  recorded in the baseline).
- The Rust CodeQL analysis and the SBOM job are hosted results: Security run
  `52182576503` on `7bccae2` succeeded 5/5, including `codeql`, `sbom` and
  `audit` (`AUDIT/FINAL_TEST_EVIDENCE.md` §6.3). The local yanked-crate check
  did not complete, so "not yanked" is not claimed from local evidence; the
  hosted `audit` job completing without a yanked-crate timeout is the
  compensating evidence.
- Fuzzing of the new XML parser was not added as a fuzz target in this
  mission; the parser's bounds are covered by unit tests (§4). The existing
  Fuzz workflow targets were re-run on `7bccae2` as run `52182587709`
  (`fuzz-smoke` success; `AUDIT/FINAL_TEST_EVIDENCE.md` §6.3).
- No dynamic analysis of the third-party dictionary binaries
  (`enchant-2`, `hunspell`, `aspell`) was performed; they are assumed to be
  the host's installed packages at the versions listed in
  `AUDIT/FINAL_COMPLETION_BASELINE.md`.

## 10. Mission addendum — UI/UX, toolchain and updater review (2026-12-30)

Scope: the 2026-12-30 mission work on `main` (base `22ce4df`): desktop
command registry/menu bar/command palette, desktop spell-check panel, the new
`crates/updater` crate and desktop Update center, release dry-run workflow
edits, the `zbus`/`zvariant` lockfile bump and the removed stale `deny.toml`
ignore. Details of the updater threat model are in
`AUDIT/UPDATE_SECURITY_REVIEW.md`; engineering behavior is in
`docs/engineering/UPDATE_SYSTEM.md`.

### 10.1 New surfaces reviewed

| Surface | Evidence (code read) | Security notes |
|---|---|---|
| Command registry / menu / palette | `apps/desktop/src/commands.rs` (35 commands at that mission, ids unique, 4 tests; expanded to 66 commands in 10 categories on 2027-01-01 — see §11); `apps/desktop/src/app.rs` (`menu_bar`, `menu_dropdown`, `palette_overlay`, `handle_palette_command`); `a11y.rs` shortcut capture | No new file, process, network or shell entry point: every command resolves to an existing `Message`; unavailable commands render disabled. Palette filtering is in-memory over static labels/keywords. `Ctrl/Cmd+Shift+P` is handled globally by `overlay_key_message` (toggles the palette; iced's `listen_with` sees the key even after a text field captured it), arrow/Enter/Escape handling is guarded in `update`, and ordinary shortcut bindings are suppressed while a menu or palette is open (`subscription` `overlay_open`). |
| Desktop spell-check panel | `apps/desktop/src/spell.rs` (5 tests); `apps/desktop/src/app.rs` (`spellcheck_panel`, scan/apply/change-all/ignore/add handlers); `preferences.rs` sanitization | Uses the existing `spellcheck` crate and its local backend resolution (`enchant-2`/`hunspell`/`aspell`, configured binary path). Spawns a local child process with argument lists (no shell); no network I/O. The only write is the user-dictionary add inside the configured dictionary folder through the `spellcheck` crate. Paths and language come from the preferences/user input and are not used to escape a destination path by this module. Residual issues at mission review: D-113, D-114 (both fixed 2026-12-31; see §10.5) and D-110 (upstream internals absent). |
| Updater crate and Update center | `crates/updater/src/lib.rs` (15 tests), `apps/desktop/src/app.rs` update handlers, `preferences.rs` update fields, `release.yml` dry-run step | Reviewed in `AUDIT/UPDATE_SECURITY_REVIEW.md`: Ed25519 signature verified over exact payload bytes with `ring`, HTTPS-only artifact URLs, SHA-256 + exact size checks, schema/channel/target/semver validation, bounded reads, safe file names, staging with `create_new`, package-managed path refusal, no embedded key, offline gating. The crate has no network I/O; the desktop performs HTTPS GET with `reqwest`. Residual risks at mission review: user-supplied URL/key (no pinned production anchor), no expiry/key-rotation metadata, manual rollback and unused `discard_backup` (D-116, D-117). D-116 and most of D-117 were remediated on 2026-12-31; pinned production anchor/feed and automated rotation adoption remain open (§10.5). |
| Settings | `apps/desktop/src/preferences.rs` | New fields (`update_manifest_url`, `update_channel`, `update_trust_anchor`, `spell_language`, `spell_dictionary_folder`, `spell_binary`) are plain strings persisted in `preferences.json` with the existing sanitization tests (`update_and_spell_preferences_round_trip_and_sanitize`). No secrets are stored; no API keys or signing keys are added. `offline_mode` remains `true` by default. |
| Workflow | `.github/workflows/release.yml` | Release job toolchain pinned to Rust 1.100.0; signed-manifest dry-run step uses an ephemeral Ed25519 key generated inside the job and runs `cargo run --locked -p updater --example release_dryrun`; already tag/dry-run gated with `contents: read`. YAML parsed successfully with PyYAML on 2026-12-30. |

### 10.2 Supply-chain gate results on the mission tree (2026-12-30)

| Gate | Command | Result |
|---|---|---|
| Lockfile bump | `cargo update -p zbus --precise 5.19.2` | `zbus`/`zbus_macros` 5.19.0→5.19.2, `zvariant` 5.15.1→5.15.2, `zvariant_utils` 4.2.0→4.2.1; resolves RUSTSEC-2026-0740 and RUSTSEC-2026-0741 |
| Policy | `cargo deny check` | exit 0 in 20 s: `advisories ok, bans ok, licenses ok, sources ok`; stale `RUSTSEC-2026-0724` ignore removed (`ignore = []`) |
| Advisories | `cargo audit` | exit 0 in 35 s: 1,712 advisories, 515 crate dependencies, **5 allowed warnings** (RUSTSEC-2026-0192 `ttf-parser 0.25.1`, -0371 `zbus_names`, -0370 `zvariant`, -0372 `zvariant_derive`, -0253 `lru 0.16.4`); no yanked-check timeout message |
| Secrets | `gitleaks git --config .gitleaks.toml` | exit 0, no leaks, 548 commits / 22.16 MB |
| Updater dry run | `cargo run --locked -p updater --example release_dryrun` with 4 dummy artifacts | exit 0, PASS: signed envelope 2042 bytes verified against the ephemeral key, all 4 targets (linux/x86_64, windows/x86_64, macos/aarch64, macos/x86_64) show 0.0.1→0.1.0 with SHA-256 match, tampered bytes rejected, wrong-anchor envelope rejected (`/tmp/opencode/mission-dryrun.log`) |

The two advisories that failed the first audit/deny run (RUSTSEC-2026-0740
soundness in `zbus`, RUSTSEC-2026-0741 in `zvariant`) are now resolved in the
locked graph; the five remaining warnings are the pre-existing accepted set
(D-030, D-055 and the zbus/zvariant unmaintained notices). No new suppression
was added; one obsolete suppression was removed.

### 10.3 Open findings from this mission

Recorded in `AUDIT/DEFECT_REGISTER.md`: D-113 (substring change-all), D-114
(English-only spell helper errors), D-115 (English updater error detail in
localized wrapper), D-116 (manual rollback / unused `discard_backup` /
`BackupExists`), D-117 (no expiry/key-rotation metadata or pinned anchor).
None is critical or high; D-116 and D-117 are medium. Remediation status as of
2026-12-31: D-113/D-114/D-115 fixed; D-116 fixed with a pre-`main`-failure
residual; D-117 `PARTIAL` (pinned production anchor/feed, automated rotation
adoption and transparency log remain open).

### 10.5 Post-review remediation (2026-12-31)

- Spell-check change-all now rewrites whole word tokens (`replace_all_word`),
  fixing the substring over-replacement (D-113). Spell helper and update
  center errors are typed snapshots mapped to EN+AR locale keys
  (`SpellError`/`SpellFailure`, `UpdateProblem`/`UpdateFlowError`), with raw
  transport/I/O detail only as a fallback (D-114/D-115).
- Updater manifest validation adds mandatory `expires_at` (strict UTC, after
  `published_at`, lifetime ≤ 365 days), 24 h future clock-skew rejection at
  check time, optional `key_id` shape validation and optional 32-byte
  `next_trust_anchor` (validated, surfaced as `next_key_fingerprint`, never
  auto-adopted). Evidence: `crates/updater/src/lib.rs` tests named in
  `AUDIT/UPDATE_SECURITY_REVIEW.md` §9.1. No pinned production feed/anchor or
  transparency log exists (D-117 `PARTIAL`).
- Pending updates: `install_verified_update` writes a bounded, validated
  `<target>.pending-update` marker after the verified replace and rolls back
  if marker writing fails; `begin_pending_update_launch` classifies `Trial`
  (first launch) vs `NeedsRollback` (unconfirmed second launch);
  `confirm_pending_update` discards `<target>.previous` and clears the marker;
  `rollback_pending_update` restores the backup and clears the marker. Desktop
  `main.rs` rolls back and respawns the restored binary with original
  arguments (stderr diagnostic + degraded start on spawn failure); the app
  confirms after a 30 s health window and retries failures after 60 s with a
  localized error; manual rollback clears the marker (D-116). Residual: a
  binary that never reaches `main` is not recovered by an external watchdog;
  no real GUI signed-feed upgrade/restart cycle was run on Windows/macOS or a
  Linux desktop session (Linux `main.rs` paths are covered by script-fixture
  unit tests).

### 10.4 Limits

- The updater security review is code-read plus unit tests and an in-memory
  dry run; no live signed-feed download, staging and relaunch was exercised
  (no portable install/relaunch harness on this headless host), and no
  Windows/macOS rename semantics were tested.
- The spell-check panel was tested with helper unit tests and shell tests; a
  real dictionary scan was not exercised in this mission's gates (the host has
  `enchant-2`/`aspell` but no configured dictionary folder in the fixtures).
- No independent second-model security review was obtained; the review is by
  the primary agent with executable gate evidence.
- Hosted Security/CodeQL/SBOM runs on the mission commit are recorded after
  push in `AUDIT/FINAL_TEST_EVIDENCE.md` and the handover.

## 11. Continuation — ten-menu / 66-command surface (2027-01-01, base `aa67b99`)

Scope: the uncommitted change set extending `apps/desktop/src/commands.rs`,
`apps/desktop/src/app.rs`, `crates/ui-components/src/locale.rs`, docs and the
screenshot capture script on top of `aa67b99`.

| Surface | Evidence (code read) | Security notes |
|---|---|---|
| Command registry / menu / palette | `apps/desktop/src/commands.rs` (66 commands, 10 categories, ids unique, 6 registry tests); `app.rs` `message_for_command`, `command_available`, `menu_bar`, `menu_dropdown`, palette filtering | No new filesystem, process, network, shell or FFI entry point: all 31 added commands dispatch to pre-existing `Message` handlers with existing validation/credit gates. `command_available` fails closed when a prerequisite state is missing (disabled in menus, hidden in palette); it cannot expand reach, only restrict. Palette filtering remains in-memory over static labels/keywords. |
| Locale catalogues | `crates/ui-components/src/locale.rs` | 5 menu keys and 31 command labels added to both English and Arabic catalogues; parity tests confirm identical 870-key sets and no duplicate IDs. No new external data or secrets. |
| Capture tooling | `scripts/capture_desktop_screenshots.sh` | Screen capture under Xvfb with hardcoded click coordinates and a synthetic bilingual fixture; no network, no repository writes outside the output directory argument. `bash -n` clean. |

- The menu/locale/screenshot change set introduced no new dependency,
  lockfile change, capability, permission, network call or secret.
  `unsafe_code = "forbid"` is unchanged. (A lockfile-only advisory response
  was added after the first hosted Security run — see §11.1.)
- Local gate results and hosted Security/gitleaks results on the pushed
  commit are recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` §12.
- Residual security gates (signed update trust chain, owner signing keys,
  D-117/D-118/D-019) are unchanged from §10.

### 11.1 Post-push advisory response — RUSTSEC-2026-0752 (2027-01-01)

- The first hosted Security run on the continuation commit `92302ff`
  (`53069155566`) passed `codeql`, `gitleaks` and `sbom` but failed `deny`
  (`advisories FAILED, bans ok, licenses ok, sources ok`) and `audit`
  (`error: 1 vulnerability found!`) on **RUSTSEC-2026-0752**: "A deadlock can
  stop a D-Bus service from answering calls" (`GHSA-jpqc-cvpm-8cx4`, CVSS 5.5
  medium, published 2026-12-31, patched `^5.19.3` / `>= 6.12.0`). The advisory
  database gained the entry after the 2026-12-31 green Security run; no
  project code changed in between.
- Dependency path: `cloud-providers → keyring → zbus-secret-service-keyring-store
  → secret-service → zbus` (desktop/CLI credential-store integration).
- Remediation in commit `0cc9665`: `cargo update -p zbus --precise 5.19.3`
  raises `zbus` and `zbus_macros` 5.19.2→5.19.3 (checksums verified in
  `Cargo.lock`); the same lockfile solve re-selected the already-present
  `windows-sys 0.59.0` for five transitive crates (`errno`, `mio`, `rustix`,
  `tempfile`, `winapi-util`); no `Cargo.toml`, source, test or workflow file
  changed. `deny.toml` updates only the explanatory comment while `ignore`
  stays empty.
- Local re-verification: `cargo deny check` exit 0 (`advisories ok, bans ok,
  licenses ok, sources ok`), `cargo audit --file Cargo.lock` exit 0 with the
  five unchanged allowed warnings, `gitleaks git` exit 0 (no leaks), and the
  full fmt/check/clippy/test/rustdoc gate block passes (3014 tests passed,
  0 failed, 0 ignored). Evidence and hosted re-run results are in
  `AUDIT/FINAL_TEST_EVIDENCE.md` §12.5–§12.6; error-memory row
  `dcac7bb4-0367-4163-813c-ddb205621745`.
- Hosted re-verification on `0cc9665`: Security `53071320205` passed **5/5**
  (`codeql`, `gitleaks`, `audit`, `sbom`, `deny`; `audit` 5 allowed warnings,
  no vulnerability; `deny` `advisories ok, bans ok, licenses ok, sources ok`;
  `gitleaks` `no leaks found`), and CI `53071303251` (11/11), Arabic ASR
  `53071303190` (1/1), Fuzz `53071326642` (1/1) and the tagless Release dry
  run `53071313898` (6/6, `UNSIGNED` dry-run gate, artifact 36/36 checksums)
  also passed.
