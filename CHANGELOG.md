# Changelog

All notable changes to the Rust Edition are recorded here. The format follows
Keep a Changelog; the project is pre-1.0, so nothing is guaranteed stable yet.

## [Unreleased]

### Wave 28 updater lifecycle, recovery, trust and release hardening — 2027-01-02

#### Added

- `updater` download module: cancellable, pausable streaming download
  (`DownloadWriter`, `CancellationToken`, `ResourceLimits`, persisted
  `.part.meta` with URL, size, SHA-256 and validators), incremental SHA-256,
  fixed 64 KiB I/O buffers and an 8 MiB per-operation memory budget; the whole
  artifact is never buffered in memory (`MAX_ARTIFACT_BYTES` is a 2 GiB sanity
  ceiling). A 576 MiB streaming stress test runs in the `updater-stress` CI
  job.
- `updater` state machine (`state.rs`): single-install generation tokens,
  explicit transitions, idempotent cancellation and deterministic concurrency
  rules.
- `updater` transactional lifecycle (`transaction.rs`): exclusive lock,
  crash-recovery journal, verified `.previous` backup, bounded post-install
  health probe, idempotent confirm/rollback, failed-version retry window and
  structured diagnostics.
- `updater` package detection (`package.rs`): apt/dnf/rpm/pacman/flatpak/snap,
  Homebrew/macOS bundle and Windows installer detection with user handoff
  guidance; portable installs keep writability/disk/rollback handling.
- `updater` trust module (`trust.rs`): TUF-style Ed25519 root/online keys,
  thresholds, cross-signed rotation, revocation, expiry, replay and downgrade
  protection.
- Test-only signed-feed generator (`feed_generator --test-only`), offline owner
  `trust_root_tool` and template-only feed configuration in `packaging/feed/`.
- Desktop update transport (`update_task.rs`): cancellable HTTPS Range download
  with ETag/Last-Modified resume validation, safe restart fallback, persisted
  pause metadata and transactional install; 20 signed-feed E2E tests
  (`update_e2e.rs`) using ephemeral test keys and a local TLS server.
- D-019/D-118 preparation: `scripts/sign_windows_installer.ps1`, extended
  `scripts/verify_windows_installer.ps1`, macOS `packaging/macos/entitlements.plist`
  and `build_macos_dmg.sh --sign-identity/--notarize`; the release workflow is
  split into a read-only `release` validation job and a tag-only `publish` job
  in the protected `release-signing` environment.
- Engineering docs: `OWNER_ACTIONS.md`, `UPDATE_TRUST_AND_FEED.md`,
  `GOOGLE_LENS_CREDENTIAL_ROTATION.md`, `NATIVE_GUI_VALIDATION.md`,
  `AUDIO_VALIDATION.md`, `DEPENDENCY_ADVISORIES.md`,
  `RELEASE_DRY_RUN_AND_APPROVAL.md`; `UPDATE_SYSTEM.md` sections 16-20.

#### Changed

- Release manifest verification and dry-run tooling stream artifact hashing
  with bounded buffers.
- `.github/workflows/ci.yml` adds `updater-stress`; `.github/workflows/release.yml`
  no longer exposes signing secrets to the validation job.

#### Security

- Production trust material remains owner-gated (`NOT_ACTIVATED_TEMPLATE_ONLY`);
  no production key, feed, tag or release was created.
- Dependency advisories re-verified (RUSTSEC-2026-0192 `ttf-parser 0.25.1`,
  RUSTSEC-2026-0253 `lru 0.16.4`) without forced overrides.

### Wave 27 updater — manifest client policy enforcement (D-124) — 2027-01-02

#### Added

- `update` crate: `UpdateError::ClientTooOld { current, min_supported }` and
  `CheckOutcome::UpdateAvailable { version, artifact, mandatory }`.
  `validate_manifest` now rejects a `min_supported_version` that is newer than
  the release `version`; `check_for_update_at` refuses a running client below
  the declared floor instead of offering an unsupported direct update, and
  carries `mandatory` from the manifest into the outcome.
- Desktop update center: `UpdateOffer.mandatory`; mandatory offers cannot be
  postponed (`RemindUpdateLater` keeps the offer and sets
  `update.mandatory_required`), the panel shows `update.mandatory_notice` and
  omits **Remind later**, the collapsed badge uses `update.badge_mandatory`,
  check status/history use `update.available_mandatory` /
  `update.history_available_mandatory`, and `UpdateProblem::ClientTooOld`
  shows a localized message (`update.error.client_too_old`) telling the user
  to install the latest release manually. New English and Arabic catalogue
  entries with placeholder parity.

#### Changed

- `release_dryrun` reports `mandatory update available` for mandatory
  manifests and fails verification when `--current` is below the declared
  `min_supported_version`.
- D-124 moves from `OPEN` to `PARTIAL`: the policy gap is fixed; download
  cancellation/resume, the 512 MiB in-memory download buffer, the
  stale-generation install race and package-managed detection/installer
  handoff remain open. No production feed, key, tag or release was created.

#### Tests

- Updater: `mandatory_flag_and_min_supported_version_are_enforced` (below
  floor, at floor, floor equal to release, floor newer than release rejected,
  unset floor); 22 -> 23 tests. Desktop:
  `mandatory_updates_cannot_be_postponed_and_client_floor_is_localized`;
  376 -> 377 tests. Workspace: 3156 passed, 0 failed, 0 ignored across 72
  result lines.

### Wave 26 CLI — `seconv` convert timing and cleanup transforms — 2027-01-02

#### Added

- `convert` gains the C# `seconv` timing/cleanup options in
  `SubtitleConverter.ApplyTransformsAndSaveAsync` order: `--offset` (plain
  milliseconds or `:`, `,`, `.` separated `ss:ms`, `mm:ss:ms`, `hh:mm:ss:ms`
  forms with repeated leading `+`/`-` toggling), `--fps` + `--target-fps`
  (whole-millisecond frame-rate conversion), `--change-speed PERCENT`
  (scales times by `100 / PERCENT`, rounded half away from zero),
  `--adjust-duration MS` (adds to every cue end while keeping the minimum
  display time, gap to the next cue and maximum display length),
  `--delete-first COUNT`, `--delete-last COUNT`, `--delete-contains TEXT`
  (case-sensitive) and `--renumber START` (applied after every deletion).
  All accept the colon/equals spellings (`--offset:00:00:01:500`,
  `--targetfps:23.976`, `--adjustduration:-100`), including hyphen-leading
  values.
- `--settings` now also supplies `general.currentFrameRate` as the source
  rate for `--target-fps` when `--fps` is absent (profile overlay included;
  default 23.976) and its three `general.*` display/gap thresholds feed
  `--adjust-duration`. Invalid settings values are rejected like the other
  thresholds.
- Library: `subtitle_timing::change_frame_rate_whole_milliseconds`,
  `change_speed_percent`, `DisplayTimeLimits` and
  `adjust_display_time_seconds`; `apps/cli/src/transform.rs` with
  `parse_offset` (C# `OffsetParser` messages), `ConvertTransforms`,
  `ConvertTiming`; `convert_with_transforms` entry point in
  `apps/cli/src/lib.rs` (`convert_with_options` stays the no-transform
  wrapper).

#### Changed

- Validation is fail-fast before planning or writing: `--fps` without
  `--target-fps`, non-finite/non-positive `--fps`/`--target-fps`, or
  `--change-speed <= 0` exit `2` and leave existing outputs untouched.
  Documented intentional differences from C# live in
  `apps/cli/src/transform.rs`: `--fps` requires `--target-fps` and invalid
  rates are refused instead of silently accepted.
- CLI long flags go from 29 to 38 across the same 12 subcommands (D-112 and
  FP-016 updated; the remaining `seconv` surface such as replace rules,
  burn-in, OCR, translation providers and ASSA style options is still open).

#### Tests

- `subtitle-timing` 4 -> 15 unit tests (rounding, clean-join clamp,
  pre-existing overlaps, speed thresholds, duration min/gap/max/wrong-way,
  custom limits); `transform.rs` 16 unit tests; `settings.rs` +2;
  `main.rs` +1 colon-form test; `apps/cli/tests/cli.rs` +10 integration tests
  (upstream frame-rate and speed fixtures, settings/profile rate, default
  23.976, adjust-duration limits, deletions/renumbering order, blank/empty
  no-ops, batch transforms, invalid flags exit 2 without writing).
  Workspace: 3154 passed, 0 failed, 0 ignored across 72 result lines.

### Wave 25 CLI — `seconv` settings/profile overlay and encoding options — 2027-01-02

#### Added

- `convert` gains `--encoding NAME` (UTF-8 variants, `source`, integer code
  pages and `encoding_rs` labels; unknown names fail fast with a hint),
  `--input-encoding-fallback NAME` (used only when the input has no BOM and is
  not valid UTF-8) and the `--opt:value` / `--opt=value` colon spellings for
  `--settings`, `--encoding` and `--input-encoding-fallback`
  (`--inputencodingfallback` alias included). The output encoding follows C#'s
  `SaveTextFormat` policy: exact `WebVTT` forces UTF-8 BOM, exact
  `iTunes Timed Text` forces UTF-8 without BOM, `.rtf` output is ASCII (one `?`
  per unmappable character), otherwise `--encoding` wins and the default is
  UTF-8 BOM. Input BOMs are honoured; UTF-32 BOMs are rejected rather than
  mis-decoded; `--encoding source` preserves the detected input encoding.
- `convert` and `lint` gain `--settings PATH`: a JSON settings file parsed with
  C#'s lenient reader (comments and trailing commas accepted). Recognised keys
  are matched case-insensitively against the `seconv` schema (`general`,
  `tools`, `tools.llamaCppAdvanced`, `removeTextForHearingImpaired`,
  `exportImages`, `profiles`); unknown keys are collected in deterministic
  dotted paths and printed as the upstream warning instead of being ignored
  silently. `general.subtitleLineMaximumLength`, `maxNumberOfLines`,
  `subtitleMinimumDisplayMilliseconds`, `subtitleMaximumDisplayMilliseconds`
  and `minimumMillisecondsBetweenLines` drive the `lint` thresholds and are
  validated for type and range (values in unselected profiles are validated
  too, as C#'s typed deserialiser does). Empty/whitespace `--settings` values
  are skipped.
- `convert --profile NAME` overlays the named `profiles.<name>` body on the
  base thresholds; it requires `--settings` and an unknown name fails with
  `Profile '<name>' not found in settings. Available: ...` (exit `2`), matching
  `SeConvSettings.ApplyToLibSe`.
- Library: `apps/cli/src/encoding.rs` (`parse_encoding`,
  `resolve_output_form`, `decode_text_with_options`, BOM-less UTF-16LE/BE and
  UTF-8 sniffing), `apps/cli/src/settings.rs` (`load_settings`,
  `load_settings_for_profile`), `convert_with_options`, `load_with_encoding`
  and writer `serialize_with_encoding[_for_path]`; `Writer::serialize` and
  `edit_file` now apply the same `SaveTextFormat` encoding policy, keying the
  `.rtf` ASCII rule off the output path extension where one is known.

#### Tests

- `apps/cli/tests/cli.rs` adds 12 integration tests covering the default BOM,
  encoding variants, empty/unknown encoding, `source` preservation, fallback
  decoding, WebVTT/iTunes/RTF output rules, settings colon/equals forms and
  warnings, empty settings, profile-required/success/unknown cases. Unit tests
  cover encoding parsing/detection/output policy and settings schema/profile
  validation. `cargo test -p subtitle-edit-cli`: 47 integration tests pass.

### Update system — raw executable update artifacts and audit remediation — 2027-01-02

#### Security

- Fixed D-121 (updater audit F-01): signed update manifests previously listed
  portable `.tar.gz`/`.zip` archives while `apply_verified_update` overwrites
  `current_exe()` with downloaded bytes verbatim and has no extractor. A real
  signed update would have replaced the desktop executable with archive bytes
  before a pending-update marker existed. `crates/updater/src/lib.rs` now
  refuses a non-empty `archive` label or known archive URL/file suffix
  (`.tar.gz`, `.tgz`, `.tar.xz`, `.txz`, `.tar.bz2`, `.tbz2`, `.tar`, `.zip`,
  `.7z`, `.rar`, `.dmg`, `.deb`, `.rpm`) in `validate_manifest` and at the top
  of `apply_verified_update`, before any file is touched. Regression test:
  `archive_artifacts_are_rejected_before_any_file_is_touched`.
- Recorded remaining audit findings D-122..D-126 in
  `AUDIT/DEFECT_REGISTER.md`: owner-blocked feed/trust anchor and OS signing
  (F-02/F-06), recovery/health-state gaps (F-03), download/cancellation,
  package-managed detection/handoff and unenforced `mandatory`/
  `min_supported_version` (F-04/F-05/F-09), and test/workflow hardening
  (F-07/F-08).

#### Changed

- Release pipeline (`.github/workflows/release.yml`) stages and uploads raw
  per-target desktop executables (`subtitle-edit-desktop-linux-x64`,
  `subtitle-edit-desktop-windows-x64.exe`) alongside the portable archives,
  requires ELF/PE magic, byte-compares each raw binary with the matching
  portable archive member and runs the raw Linux binary's `--version`; the
  dry-run manifest lists the raw files. Portable archives remain manual
  downloads and are not update-feed artifacts.
- `scripts/release_sign.sh` signs raw desktop executables in the manifest;
  `scripts/release_signing_selftest.sh` fixtures create raw files alongside
  archives/packages. `crates/updater/examples/release_dryrun.rs` documents the
  raw contract, rejects archive paths and writes an empty `archive` label.
  Desktop update test fixtures, `docs/engineering/UPDATE_SYSTEM.md` and
  `packaging/README.md` updated.

#### Tests

- `cargo test -p updater --locked --offline`: 23 passed, 0 failed. Desktop:
  381 passed, 0 failed. `cargo clippy -p updater --all-targets --locked
  --offline -- -D warnings` exit 0. `release_dryrun` rejects an archive input
  (exit 1) and passes raw inputs (exit 0); `release_signing_selftest.sh` PASS
  (13 assertions). Hosted Release dry run pending push; no tag/release/feed
  publication.


### Wave 25 engine slices — EBU STL teletext options, ASR timing fixer/quality report, NoBreakAfterList — 2027-01-02

#### Added

- EBU STL (`crates/subtitle-formats/src/ebu.rs`, `5aaf7a5`):
  `EbuStlTeletextOptions` (`use_box`, `use_double_height`) and
  `EbuStl::to_bytes_with_options`; teletext headers (`DSC=1`/`2`) emit the
  C# start/end box (`0Bh`/`0Ah`) and double-height (`0Dh`) control codes
  when enabled, open subtitling (`DSC=0`) ignores the options as C# does.
  Rust defaults stay both `false` (C# defaults both `true`), so plain
  `to_bytes` output is unchanged; not wired to CLI/desktop yet (D-047).
- Speech-to-text timing fixer (`crates/asr-engine/src/timing_fix.rs`,
  `81745e8`): `find_percentage`, `shorten_via_wave_peaks` (C# 0.05/0.025/0.05 s
  scan steps, `-1` early exits, 600 ms minimum-duration restore),
  `sort_and_remove_overlaps` and `shorten_long_duration`; waveform input is
  `audio_engine::Waveform` with buckets per second `1000 / bucket_ms`.
- Speech-to-text quality report (`crates/asr-engine/src/quality.rs`,
  `81745e8`, `93b3abc`): `SpeechToTextQualityReport`, issue types/counts and
  log text; non-speech and repeated-text matching, duration and CalcAll CPS
  checks, strict `> 0.5 ms` overlap boundary, HTML/ASS tag stripping and
  removed-line tracking.
- Spell-check no-break-after rules (`crates/spellcheck/src/no_break_after.rs`,
  `4b0f50d`, `2784e11`, `acc3d13`): `NoBreakAfterListFile`/
  `NoBreakAfterListInfo`/`NoBreakAfterItem` and the `Utilities.CanBreak` rules
  ported — merged `<lang>_NoBreakAfterList.xml` + `_User.xml` overlay load,
  `can_break` with Portuguese region tracking, `save_user_changes`,
  `save_items` and `preserve_added_items`.

#### Changed

- Documented approximations: the no-break-after module compiles regex entries
  with the Rust `regex` subset (no lookaround/backreferences) and keeps no
  cross-call list cache (upstream caches per language); the timing fixer and
  quality report have no CLI/desktop wiring yet; EBU teletext options default
  off where C# defaults on and are not exposed in settings.
- `AUDIT/DEFECT_REGISTER.md` (D-047, D-110), `AUDIT/FINAL_UPSTREAM_PARITY_MATRIX.md`
  (FP-004, FP-020/021, FP-044, summary counts), `AUDIT/FEATURE_PARITY.md` and
  `AUDIT/COMPETITIVE_FEATURE_MATRIX.md` updated. CLI/desktop wiring,
  quality-report UI and the remaining dictionary/Voikko/UTF-16 gaps stay open.

#### Tests

- Module tests: `timing_fix` 10, `quality` 10, `no_break_after` 28,
  `ebu` +7 (`ebu.rs` 34 total); workspace totals recorded in
  `AUDIT/FINAL_TEST_EVIDENCE.md`.

### Format-parity wave — Adobe Encore, frame clocks, EBU-TT and Netflix TTML — 2027-01-01

#### Added

- Adobe Encore (`crates/subtitle-formats/src/adobe_encore.rs`): the
  `LineTabNewLine` writer ports the C# `AutoBreakLineMoreThanTwoLines` path
  for cues with more than two lines (C# 43/33 defaults, markup-tag lifting,
  `CanBreak`/`GetBreakCost` partition and `\n\t\t\t\t` continuation
  indent), leaving two-line cues as authored; all six writers strip tags with
  `HtmlUtil.RemoveHtmlTags(text, true)` semantics (`@Italic@` first, SSA tags
  and recognised HTML removed, invalid-italic repair triggered by `< `);
  readers convert `//` to a newline only when none is present, alternate
  `@Italic@` into `<i>`/`</i>` then run `FixInvalidItalicTags`, trim
  continuations and apply the C# UTF-16 200-character guard; `FixUpperTags`
  is ported as the single case-folding pass.
- Frame-rate-aware constructors: `Scenarist::new_with_frame_rate`,
  `FinalCutProXml::new_with_frame_rate`/`with_frame_rate` (all xmeml
  variants), `FcpXml::new_with_frame_rate`/`with_frame_rate` (FCPXML 1.4–1.14
  title/caption writers) and validation of `AdobeEncore::new_with_frame_rate`;
  non-positive or non-finite values fall back to 23.976, and FCPXML maps frame
  duration, time scale, NDF/DF and caption format names from the pinned C#
  `FinalCutProXml15.cs`.
- EBU-TT (`crates/subtitle-formats/src/ebu_tt.rs`): bounded `<style>` chain
  resolution (parent style before child, later span style references still win
  colours, flags OR, inline `tts:*` still wins, depth cap 3 with cycle guard)
  and colour-spelling normalization (`#RGB`, `#RRGGBB` and the eight named
  teletext colours to six-digit hex).
- Netflix Timed Text (`crates/subtitle-formats/src/netflix_tt.rs`): the
  `TimedText10` base loader cleanups (cue trim, blank-line collapse, dropping
  the default `{\an2}`) now run before the Netflix anchor pass, and the writer
  alignment-strip guard follows the C# UTF-16
  `StartsWith("{\an") && Length > 6 && text[5] == '}'` rule; the Japanese
  profile keeps its blank lines.

#### Changed

- Documented remaining approximations: Adobe Encore's short-cue split omits
  the C# `AutoBreakLinePrivate`/`TextSplit.AutoBreak` heuristics and language
  detection (so the French spacing rule does not fire), and the workspace has
  no project-wide frame-rate setting or drop-frame arithmetic (D-048, D-051).
- `README.md`, `docs/USER_GUIDE.md`, `AUDIT/DEFECT_REGISTER.md` (D-048 and
  D-051 updated, D-052/D-060/D-111 annotated, D-047 remains OPEN), parity
  matrices and audit records updated.

#### Tests

- `cargo test --locked --workspace --no-fail-fast`: **3068 passed, 0 failed,
  0 ignored** across 72 result lines (subtitle-formats **1812**; `adobe_encore`
  27, `ebu_tt` 13, `fcp_fcpxml` 83, `fcp_xmeml` 21, `netflix_tt` 21,
  `scenarist` 8).

### Spell-check parity — change-all rewrite, UseAlways list, desktop undo and CLI flags — 2027-01-01

#### Added

- Engine (`crates/spellcheck`): `<language>_UseAlways.xml` helpers
  (`use_always_list_path`, `read_use_always_list`, `write_use_always_list`,
  re-exported from `lib.rs`); `SpellCheckConfig::remember_use_always_list`
  (default `true`) with `with_remember_use_always_list` and
  `SpellChecker::{reload_use_always_list, use_always_list,
  use_always_list_add, use_always_list_remove}`; session-only change-all pairs
  (`SpellChecker::add_session_change_all_word`) that are never written to
  disk.
- Engine change-all rewrite and paragraph scanning:
  `SpellChecker::scan_paragraph`, `scan_line`, `check_word_in_text`,
  `ParagraphScan`, `ScanMatch`, `WordVerdict`, `SpellCheckCounters` and
  `SpellCheckError::ChangeAll`. Change-all pairs replace only misspelled
  words (exact-case map lookup, trailing-apostrophe suffix fallback,
  suggestions only when no replacement applies); a scan that exceeds its
  replacement budget (`tokens * 4 + 64`) returns `ChangeAll` instead of
  looping.
- Desktop: per-word spell undo stack (`SpellUndoEntry`, `SpellUndoReverse`),
  **Ignore all**, **Add to names**, a Use always list editor (**Add pair**,
  **Remove**, invalid-pair refusal), and the `spell_remember_use_always`
  preference (default on) with a **Remember use-always list** toggle.
  Change-all persists to `<language>_UseAlways.xml` when remembering is
  enabled and a folder/language are configured, otherwise keeps a
  session-only pair; undo reverses disk or session side effects and restores
  paragraph edits, findings and ignored words. The panel reloads the disk list
  merged with session pairs when opened.
- Desktop locale: 25 new English/Arabic `spell.*` message IDs (undo, ignore
  all, add name, UseAlways, remember toggle, clean/found after replacements
  and extra error variants); both catalogues now carry **895 identical
  message IDs**.
- CLI `spellcheck`: repeatable `--change-all FROM=TO` (first `=` split,
  trimmed, rejects empty sides or equal pair with exit 2 `expected FROM=TO`)
  and `--no-use-always`; applies a persisted `<language>_UseAlways.xml` list
  by default; reports automatic `replacements` per file and
  `totalReplacements` in `--json`; text output appends replacement lines when
  any occurred.

#### Changed

- Desktop spell scans now apply change-all rewrites before presenting
  remaining findings, skip rewrites whose paragraph changed while the scan
  ran, clear the spell undo stack on a new scan, and show localized clean /
  found / after-replacements status messages.
- `README.md`, `docs/USER_GUIDE.md`, `AUDIT/DEFECT_REGISTER.md` (D-108 now
  FIXED, D-110 PARTIAL, D-112 updated), parity matrices and audit records
  updated.

#### Tests

- `cargo test --locked -p spellcheck`: 43 passed.
- `cargo test --locked -p subtitle-edit-desktop --bin subtitle-edit-desktop`:
  381 passed (new `spell::tests` UseAlways/name/ignore/scan tests and 5 new
  `app::tests` undo/UseAlways/name/rewrite tests).
- `cargo test --locked -p subtitle-edit-cli`: 52 unit + 35 integration passed
  (5 new fake-backend CLI tests for persisted UseAlways, `--no-use-always`,
  session-only `--change-all`, invalid pair exit 2 and replacement output).
- Workspace gates on the final tree: fmt, `git diff --check`, check, clippy
  `-D warnings`, rustdoc `-D warnings` exit 0; `cargo test --locked
  --workspace --no-fail-fast` **3045 passed, 0 failed, 0 ignored** across 72
  result lines (`AUDIT/FINAL_TEST_EVIDENCE.md` §13).

#### Remaining

- D-110 remains `PARTIAL`: `NoBreakAfterListFile` deferred (no local
  auto-break feature consumes it), no bundled dictionary data, no Voikko or
  in-process Hunspell binding, and positions still use Unicode scalar
  indices rather than UTF-16 code units.
- D-112 remains `OPEN`: the CLI now exposes 25 long flags but is still a
  subset of `seconv`.

### Ten-menu command surface and 66-command registry — 2027-01-01

#### Added

- Expanded `apps/desktop/src/commands.rs` from 35 to **66 commands** across
  **10 menus**: File, Edit, Subtitle, Video, Audio, Tools, AI, View, Window
  and Help (`CommandCategory::ALL` order). All 35 original command IDs and
  labels are preserved; the 31 new commands map only to existing real
  `Message` handlers in `apps/desktop/src/app.rs` (no placeholder or dead
  entries).
- Arabic and English menu headings (`menu.subtitle`, `menu.video`,
  `menu.audio`, `menu.ai`, `menu.window`) and labels for all new commands in
  `crates/ui-components/src/locale.rs`; both catalogues now carry **870
  identical message IDs** (up from 834 at `aa67b99`; the 788 figure in the
  2026-12-30 records predates the release-hardening locale additions).
- Shell-aware command availability (`DesktopApp::command_available`): undo/
  redo, selected-cue apply, timing shifts, spell scan, playback/preview,
  keyframe sweep accept/dismiss, OCR, ASR/align/TTS/sync/drift run/cancel/
  apply, translation, panel dismissal and update-check commands are enabled
  only when their backing state exists and no conflicting job is running.
  Unavailable menu entries render disabled; the command palette hides them.
- Registry and shell tests for 10-category order, unique ids, EN/AR label
  coverage for every command, independent menu open/close, availability
  following shell state, new command handlers reaching existing messages,
  and palette ordering.

#### Changed

- `menu_bar()` now renders all ten categories with dropdowns; the Command
  palette button, update badge and theme toggle follow the menu row.
- Screenshot capture script recalibrated for the 10-menu bar and adds
  `desktop-shell-menu-subtitle.png` and `desktop-shell-menu-audio.png`
  captures; existing captures were retaken from the rebuilt release binary.
- `README.md` and `docs/USER_GUIDE.md` describe the ten-menu bar, 66
  commands, 870 locale IDs and availability behavior.

#### Fixed

- `Cargo.lock`: `zbus` 5.19.2 → 5.19.3 and `zbus_macros` 5.19.2 → 5.19.3,
  resolving RUSTSEC-2026-0752 (D-Bus service deadlock, published 2026-12-31).
  The same lockfile solve re-selected the already-present `windows-sys
  0.59.0` for `errno`, `mio`, `rustix`, `tempfile` and `winapi-util`;
  `deny.toml` comment updated (`ignore` remains empty).

### Project-owned release signing, cloud emulator checks and macOS package stop — 2026-12-31

#### Added

- Owner-held release signing toolchain: `scripts/release_signing_common.sh`,
  `scripts/release_sign.sh` (OpenPGP detached `SHA256SUMS.asc`, embedded
  `.deb` `debsigs origin`, `.rpm` `rpmsign`, and an Ed25519-signed update
  manifest), `scripts/release_verify.sh` (fail-closed verification against the
  pinned public policy; `--allow-unsigned` only for a tagless dry run with an
  empty policy) and `scripts/release_signing_selftest.sh` (throwaway-key
  end-to-end self-test, PASS).
- Public trust policy placeholder `packaging/keys/release-signing-policy.env`
  and owner provisioning guide `packaging/keys/README.md`; fields stay empty
  until the owner provisions keys and GitHub secrets
  (`RELEASE_GPG_PRIVATE_KEY`, optional `RELEASE_GPG_PASSPHRASE`,
  `RELEASE_MANIFEST_SIGNING_KEY_BASE64`).
- `crates/updater` `public_key_from_pkcs8` with unit test; examples
  `manifest_keygen.rs` (writes a mode-600 base64 PKCS#8 Ed25519 key, no
  overwrite) and `verify_update_manifest.rs` (standalone manifest/artifact
  verification); `release_dryrun --signing-key-file --trust-anchor --output`
  for project-key signing.
- Release workflow jobs `emulator-windows` (Wine on `ubuntu-latest`;
  `scripts/verify_windows_wine.sh` checks the portable zip and NSIS installer,
  shortcuts, registry and uninstall) and `emulator-linux` (clean pinned
  `ubuntu:26.04` `.deb` and `fedora:44` `.rpm` installs with binary, desktop
  entry and icon checks); both are required by `release`.
- The release job runs the signing self-test before signing and gates
  signing/verification on owner secrets and policy; a tag push fails closed
  when unprovisioned, while an unprovisioned tagless dry run reports
  `UNSIGNED`.

#### Changed

- macOS `.dmg` packaging is no longer built by the `Release` workflow (owner
  decision, 2026-12-31): macOS matrix entries, DMG build/upload, DMG
  validation and macOS manifest mappings were removed from the workflow and
  signing scripts/docs. macOS still compiles and tests in `ci.yml`;
  `scripts/build_macos_dmg.sh` remains but is not part of a release.
- Docs updated: `README.md`, `packaging/README.md`, `docs/USER_GUIDE.md`,
  `docs/engineering/UPDATE_SYSTEM.md` (§13).
- Fixed a `clippy::collapsible_if` in
  `crates/updater/examples/verify_update_manifest.rs`.

#### Not done (recorded gaps)

- Owner signing keys and GitHub secrets are not provisioned: the public trust
  policy is empty, no real signatures exist, and no tag or release was created
  (`D-019`, `D-033`, `D-118`).
- Hosted verification of this hardening passed: tagless Release dry run
  `52897539106` on `e03afad` was 6/6 (cloud builds, SBOM, Wine emulator,
  clean Ubuntu 26.04/Fedora 44 containers, release validation with signing
  selftest and `UNSIGNED` dry-run gate, ephemeral manifest dry run,
  `release-validation` artifact upload), with CI `52897535050` 11/11 and
  Arabic ASR `52897535011` 1/1. Wine/container checks do not verify
  interactive Windows/macOS GUI behaviour or Authenticode/notarization
  (`D-019`, `D-022`). Linux binaries require glibc 2.43 (`D-120`). The
  repository has no Android/iOS targets.

## [Unreleased]

### Defect remediation — updater trust chain, spell-check boundaries, localized errors — 2026-12-31

#### Added

- `crates/updater`: pending-update marker `<target>.pending-update` (schema 1,
  bounded 4096 bytes, target/backup/version/timestamp validation) with
  `write_pending_update[_at]`, `read_pending_update`, `clear_pending_update`,
  `begin_pending_update_launch[_at]` (`Trial`/`NeedsRollback`),
  `confirm_pending_update` (discard `<target>.previous` + clear marker),
  `rollback_pending_update` and `install_verified_update` (refuses an existing
  marker; rolls back if writing the marker fails). 21 updater tests.
- Desktop start-up recovery (`apps/desktop/src/main.rs`): a second unconfirmed
  launch rolls back and respawns the restored binary with the original
  arguments (stderr diagnostic and degraded start if spawn fails). The app
  adopts a `Trial`, polls a 30 s health window, confirms (discards backup and
  records history) and retries a failed confirmation after 60 s.
- Manifest freshness and rotation metadata (`crates/updater`): mandatory
  strict-UTC `expires_at`, max 365-day lifetime, 24 h future clock-skew
  rejection (`ManifestExpired`/`ManifestNotYetValid`), optional `key_id` and
  `next_trust_anchor` validation; a valid next anchor is surfaced as
  `VerifiedManifest.next_key_fingerprint` but never adopted automatically.
  `release_dryrun` defaults to `published_at = now`, `expires_at = now + 90
  days` and accepts `--expires-at`, `--key-id`, `--next-trust-anchor`.
- Typed/localized errors for spell-check (`SpellError`/`SpellFailure`) and the
  update center (`UpdateProblem`/`UpdateFlowError`/`UpdateResource`) mapped to
  new English+Arabic locale keys.

#### Fixed

- Spell-check **Change all** now replaces whole word tokens (`replace_all_word`)
  instead of substrings (`D-113`).
- Spell-check helper errors and update center error detail are localized in
  both English and Arabic (`D-114`, `D-115`).
- Manual update rollback clears the pending marker; successful confirmation
  discards the backup (`D-116`).

#### Not done (recorded gaps)

- No pinned production update feed/trust anchor and no automated key-rotation
  adoption or transparency log (`D-117` `PARTIAL`); a binary that never reaches
  `main` cannot self-trigger rollback (`D-116` residual); no end-to-end signed
  feed download/restart cycle on a real desktop OS.
- Upstream `UseAlways.xml`, `ChangeAllDictionary` rewrite, `NoBreakAfterList`
  and UTF-16 indices remain unimplemented (`D-110`).
- No tag or release (`D-033`); installers unsigned (`D-019`).

### Product engineering, UI/UX transformation, toolchain modernization & secure auto-updates — 2026-12-30

#### Added

- Desktop command registry (`apps/desktop/src/commands.rs`): 35 commands in
  five `CommandCategory` menus (File, Edit, View, Tools, Help), each mapped to
  an existing shell message, with English/Arabic labels and search keywords;
  4 unit tests for the registry and filtering.
- Desktop menu bar with dropdowns and a searchable command palette
  (`Ctrl/Cmd+Shift+P`, palette button, type-to-filter over label/id/keywords,
  `Arrow Up`/`Arrow Down`/`Enter`/`Escape`). Unavailable commands are disabled
  and configurable shortcuts are shown beside their labels.
- Desktop spell-check panel (`apps/desktop/src/spell.rs`, View menu and
  palette entries): background scan of cue texts over the `spellcheck` crate
  and an installed `enchant-2`/`hunspell`/`aspell` backend, suggestion list,
  single replacement, replace-all (one undo step), ignore, and
  user-dictionary add; preferences `spell_language`,
  `spell_dictionary_folder`, `spell_binary`; 5 helper tests. No dictionary
  data is bundled and no network I/O is performed.
- New `crates/updater` library crate (29th library crate): in-process updater
  engine with Ed25519-signed manifest envelopes verified over the exact
  payload bytes (`ring`), HTTPS-only URL validation, schema/version/channel/
  platform checks, SHA-256 + exact-size artifact verification, bounded reads
  (256 KiB manifest / 512 MiB artifact), safe staging with `create_new`,
  staged apply with backup and manual rollback, and package-managed path
  refusal; no network I/O in the crate; 15 unit tests.
- `crates/updater/examples/release_dryrun.rs`: signs a manifest with an
  ephemeral Ed25519 key and verifies all four desktop targets, tamper
  rejection and wrong-anchor rejection; wired into `release.yml` as a
  non-publishing dry-run step.
- Desktop **Update center** panel: manifest URL, channel, Ed25519 trust
  anchor, check/download/install progress, update badge, session history (cap
  8), **Remind later**, **Roll back**, offline-mode gating and a 6-hour
  periodic check when configured; preferences `update_manifest_url`,
  `update_channel`, `update_trust_anchor`.
- Engineering references `docs/engineering/UPDATE_SYSTEM.md` and
  `docs/engineering/INSTALLED_SKILLS.md`; mission audit records
  `AUDIT/{FINAL_PROJECT_BASELINE,PREVIOUS_PROMPTS_RECOVERY,COMPETITIVE_FEATURE_MATRIX,TOOLCHAIN_EVALUATION,PERFORMANCE_FINAL,UPDATE_SECURITY_REVIEW}.md`.

#### Changed

- `Cargo.lock`: `zbus` 5.19.0 → 5.19.2, `zbus_macros` 5.19.0 → 5.19.2,
  `zvariant` 5.15.1 → 5.15.2, `zvariant_utils` 4.2.0 → 4.2.1, resolving
  RUSTSEC-2026-0740 and RUSTSEC-2026-0741.
- `deny.toml`: removed the obsolete `RUSTSEC-2026-0724` ignore (`ignore = []`).
- `.github/workflows/release.yml`: pinned the release job toolchain to Rust
  1.100.0 and added the signed-manifest dry-run step (ephemeral key; no
  publish).
- `apps/desktop/src/a11y.rs`: new `update_center` and `spellcheck` panel
  states and dismissal targets; `theme.rs` menu/popup/modal styles;
  `preferences.rs` new persisted fields with sanitization.
- Locale catalogue now 788 message IDs per language (English + Arabic) with
  the new menu, palette, spell-check and update strings.
- README and `docs/USER_GUIDE.md` document menus, palette, spell-check panel
  and update center.

#### Not done at the 2026-12-30 mission (historical; D-113..D-117 superseded by the 2026-12-31 remediation entry above)

- No production update feed, pinned trust anchor/rotation metadata or manifest
  expiry; rollback remains manual and `discard_backup` is unused (D-116,
  D-117); no end-to-end signed-feed update on a disposable install.
- Spell-check panel replace-all uses exact substring replacement rather than
  word boundaries (D-113); helper errors are English-only (D-114); upstream
  `UseAlways.xml`, `ChangeAllDictionary` rewrite, `NoBreakAfterList` and UTF-16
  indices remain unimplemented (D-110).
- No tag or release (D-033); installers unsigned (D-019).

### Final product completion and upstream parity — 2026-12-27

#### Added

- New library crate `crates/spellcheck` (package `spellcheck`,
  `publish = false`), the 28th crate: spell-check rules (`checker.rs`),
  word/name/abbreviation/user-dictionary lists with XML-preserving rewrites
  (`dictionary.rs`, `xml.rs`), duplicate word and duplicate line helpers
  (`double.rs`), and a local external dictionary backend (`backend.rs`) that
  speaks the ispell `-a` protocol to an installed `enchant-2`, `hunspell` or
  `aspell` binary with argv-only spawning, a 30 s timeout, process-group kill,
  4 MiB stdout / 8 KiB stderr caps and at most 10 suggestions. The list XML
  parser is iterative with a 64-level nesting bound, skips DTD/entity
  declarations, never expands external entities and caps list files at 8 MiB.
  No network I/O and no bundled dictionary data; a missing tool or list is a
  typed error. 28 unit tests.
- `subtitle-edit-cli lint`: upstream `seconv lint` rules, exact C# messages
  and order, JSON report, wildcard expansion and exit codes; 13 unit + 5
  integration tests.
- `subtitle-edit-cli spellcheck`: local spell-check verb (`--language`
  required, `--dictionary-folder`, `--spell-binary`,
  `--treat-in-apostrophe-as-ing`, `--json`; exit 0 clean / 1 findings /
  2 error); 2 unit + 5 integration tests.
- `subtitle_formats::text::remove_html_tags(input, also_ssa_tags)` public
  wrapper shared by the linter.
- Seven final-mission records under `AUDIT/`: `FINAL_COMPLETION_BASELINE.md`,
  `FINAL_UPSTREAM_PARITY_MATRIX.md`, `FINAL_COMPLETION_REPORT.md`,
  `FINAL_COMPETITIVE_SCORECARD.md`, `FINAL_TEST_EVIDENCE.md`,
  `FINAL_SECURITY_REVIEW.md`, `FINAL_RELEASE_READINESS.md`.

#### Changed

- CLI now has 12 subcommands and 23 long flags (previously 10 and 20).
- Desktop test helper `wait_for` in `apps/desktop/src/media.rs` waits up to
  20 s instead of 5 s for ffmpeg child output (test-only; D-109).

#### Not done (recorded gaps)

- No desktop spell-check window, manager, per-word undo or UseAlways flow
  (D-108); no change-all rewrite, UseAlways list, `NoBreakAfterList`, bundled
  dictionaries or Voikko backend (D-110); CLI remains a subset of `seconv`
  (D-112); no tag or release (D-033), installers unsigned (D-019).

### Wave 24 — Desktop typography, panel headers and empty-state polish — 2026-12-27

#### Added

- Bundled IBM Plex fonts under `assets/fonts/` (IBM Plex Sans Regular,
  Medium, SemiBold; IBM Plex Sans Arabic Regular, Medium, SemiBold; IBM Plex
  Mono Regular, Medium) with the SIL OFL 1.1 license text in
  `assets/fonts/OFL.txt`. `apps/desktop/src/main.rs` loads them with
  `include_bytes!`, sets IBM Plex Sans as the default font, and applies the
  matching family/weight to each control instead of relying on host fonts.
- Typography and control tokens in `apps/desktop/src/theme.rs`:
  `TEXT_PANEL_TITLE`, `TEXT_SECTION`, `TEXT_BODY`, `TEXT_SMALL`, `TEXT_HINT`,
  `SPACE_XS`/`SPACE_SM`/`SPACE_MD`, `CONTROL_PAD_Y`/`CONTROL_PAD_X`,
  `INPUT_PAD_Y`/`INPUT_PAD_X`, `FOCUS_BORDER_WIDTH`, `FORM_LABEL_W`;
  `ui_font()`/`ui_medium_font()`/`ui_semibold_font()`/`mono_font()` helpers;
  a borderless `empty_state()` style (soft `surface_alt` inset, no nested
  card); and a 1.5 px focus border in the themed text-input style. Four unit
  tests cover the type scale, control padding/focus width, font families and
  the borderless empty-state style.
- Shared shell helpers in `apps/desktop/src/app.rs`: `panel_header` (panel
  title plus close/hide action), `section_title`, `empty_state` and
  `form_label` (fixed 110 px label column, small muted medium-weight label,
  reading-side alignment).

#### Changed

- All seven side panels (Media, OCR, AI, Speech, Workspace, Batch,
  Preferences) and the media loaded/sweep/tracks/preview/timeline/waveform/
  sync subviews were rebuilt on the new helpers and tokens: consistent panel
  headers with close/hide actions, semibold section headings, labelled form
  rows, soft inset empty states, and one clear primary action per state. The
  Media panel empty state now carries the single `Open media…` CTA, while the
  loaded state splits Open (secondary) from Burn (ghost); busy/done states keep
  the focused subpanel. `accent_text_style` is reserved for positive completion
  messages (burn/export paths).
- Immediate state/hover/focus transitions and RTL layout carried through the
  restyled shell: menu, recent-file, search and status bars use the shared
  tokens and `rtl_row` so Arabic UI mirrors labels, panels and action rows.
  `btn_primary` is limited to the main action of each panel state.
- `docs/design/DESIGN_SYSTEM.md` documents the bundled fonts and type scale
  (§3), the new spacing/control/focus tokens, `empty_state`/`form_label`
  rules, and the restructured side panels.
- `docs/screenshots/` was recaptured from the Wave 24 release binary; the
  screenshot README lists the new byte sizes, SHA-256 hashes and provenance.

#### Fixed

- `scripts/capture_desktop_screenshots.sh` now clicks the AI toolbar tab at
  its current centre (`AI_X=947`); the previous coordinate
  (`967`) landed on the adjacent Workspace tab after the typography/padding
  change and produced a wrong-panel screenshot.

#### Notes

- No locale keys were added or changed: English and Arabic catalogues remain
  at `675` entries each. No version tag, GitHub release, publication, signing
  or notarization was added; D-033 and D-019 remain
  `BLOCKED_EXTERNAL_AUTHORIZATION`. The Iced 0.14 shell still has no
  time-based motion or screen-reader live region, so neither is claimed.

### Wave 23 — Desktop design system, project skills, release screenshots and silent demo — 2026-12-27

#### Added

- Shared desktop design system in `apps/desktop/src/theme.rs`: `DARK` and
  `LIGHT` token sets (ZeidexSoft navy, teal and amber surfaces, text, accent,
  amber, danger and success roles), spatial/geometry constants
  (`SPACE_XS`…`SPACE_MD`, `RADIUS_SM`…`RADIUS_PILL`, `COL_NUMBER_W`,
  `COL_TIME_W`, `COL_DURATION_W`, `SIDE_PANEL_W`), style helpers for bars,
  panels, subpanels, pills, buttons, inputs, pick lists, checkboxes, callouts
  and dividers, plus `danger_text()` and unit tests asserting WCAG 2.1 AA
  contrast (`>= 4.5:1`) for text, muted, subtle, accent, warning, danger and
  on-accent pairs in both themes.
- Restyled desktop shell and all seven side panels (Media, OCR, AI, Speech,
  Workspace, Batch, Preferences) on the shared tokens and `380 px` side-panel
  width, with consistent primary/secondary/ghost/destructive button hierarchy,
  `callout_danger`/`callout_warning` callouts, `subpanel` empty/preview cards,
  and two-row AI action layout. Grid header labels were rebuilt as structured
  `#`, `Start`, `End`, `Dur`, `Text` columns with BiDi-safe metadata, using
  the new localized `grid.col_number`, `grid.col_duration` and `grid.col_text`
  keys in English and Arabic.
- Project-scoped design/UX skills under `.agents/skills/`, pinned by
  `skills-lock.json`: `ui-visual-composition`, `ux-usability-foundations`,
  `ux-writing-content-design`, `accessibility-inclusive-design` (from
  `hueyexe/frontend-agent-skills`) and `emil-design-eng` (from
  `emilkowalski/skills`). Their sources, licenses, hashes, security notes and
  intentionally skipped duplicate candidates are recorded in
  `docs/design/SKILLS_INVENTORY.md`; all are Markdown-only skills.
- Real release-build captures of the redesigned shell in `docs/screenshots/`
  (11 PNGs covering default layout, checks warning, light theme, Media, OCR,
  AI workspace, Speech, Batch, Preferences, Local AI translation and Arabic
  UI) and a silent 14-second walkthrough in `docs/media/` (GIF, MP4, WebM and
  PNG poster), generated by `scripts/capture_desktop_screenshots.sh` and
  `scripts/capture_desktop_demo.sh` with reproducible commands, byte sizes,
  SHA-256 hashes and scope limits in the two READMEs.
- `docs/design/DESIGN_SYSTEM.md` documenting the implemented tokens, spacing
  and geometry, surfaces and button hierarchy, grid/BiDi rules, side panels,
  waveform colours, wordmark rendering, and motion/accessibility constraints.

#### Changed

- Wordmark SVGs use a centered `680 × 240` viewBox; `assets/branding/render-icons.sh`
  prefers `rsvg-convert` (Pango/Cairo) with the ImageMagick fallback, and the
  exported light/dark wordmark PNGs plus `assets/branding/BRAND.md` were
  updated to match.
- README hero wordmark width reduced to `440`, adds a Demo section linking the
  poster and GIF/MP4/WebM, and links the design system and skills inventory
  docs. `docs/USER_GUIDE.md` status, window/toolbar/grid/side-panel table,
  catalogue message count (`675`) and documentation links now describe the
  redesigned shell and release captures.
- `assets/branding/wordmark-*.svg` rendering details and `docs/screenshots/README.md`
  rewritten for the release captures while preserving the historical
  1,000-row capture section verbatim.

#### Fixed

- Capture automation no longer passes `--sync` to `xdotool mousemove`, which
  stalled for about 16 seconds whenever the pointer was already at the target
  coordinates; the silent demo now records the intended ~14.2-second timeline.
  Both capture scripts clean their `/tmp/se-shots` scratch directory on exit.

#### Notes

- No version tag, GitHub release, publication, signing or notarization was
  added; D-033 remains `BLOCKED_EXTERNAL_AUTHORIZATION`. Interactive motion is
  documented as immediate state/hover/focus transitions only — the active
  Iced 0.14 feature set does not enable a transition layer, so no time-based
  animation or screen-reader live region is claimed.

### Wave 22 — Brand icon set, unsigned desktop installers, product README and screenshot CI — 2026-12-27

#### Added

- Brand identity (PR #58, commits `6adca9c`, `c8fdd07`, merged `1ec32eb`):
  deterministic raster exports (`logo-16.png` … `logo-1024.png`, `logo.ico`,
  `logo.icns`, `logo-64.rgba`, light/dark wordmark PNGs and NSIS installer
  BMPs) generated from the SVG masters by `assets/branding/render-icons.sh`
  using ImageMagick 7 and a Python standard-library `.icns` assembler
  (`assets/branding/make_icns.py`); `assets/branding/BRAND.md` documents the
  palette, files, packaging consumers and misuse rules. `make_icns.py` derives
  its fixed inputs from the script directory after SonarCloud flagged an
  argv-backed path traversal; the regenerated outputs are byte-identical and
  the PR's SonarCloud gate passed.
- Installers and packages (PR #59, commit `f87c615`, merged `296cb6b`):
  - `packaging/windows/subtitle-edit.nsi`: NSIS 3 Unicode machine-wide
    installer for `%ProgramFiles%\ZeidexSoft\Subtitle Edit` with Start Menu
    shortcuts, Add/Remove Programs registration, and optional (unchecked by
    default) desktop shortcut and file associations for 12 extensions.
  - `scripts/build_windows_installer.ps1`, `scripts/verify_windows_installer.ps1`:
    build the unsigned setup and prove install → files/shortcuts/registry →
    installed `--version`/`--help` → silent uninstall.
  - `scripts/build_macos_dmg.sh`: `Subtitle Edit.app` (both binaries,
    `AppIcon.icns`, `Info.plist` `com.zeidexsoft.subtitle-edit`, 11.0+,
    document types), ad-hoc `codesign`, UDZO `.dmg` with `/Applications`
    symlink, `hdiutil verify`, mount and run both binaries.
  - `scripts/build_linux_rpm.sh`: unsigned `.rpm` matching the `.deb` (both
    binaries, desktop entry, hicolor icons 16–512 px, docs; explicit
    `AutoReqProv: no` and `Requires`). `scripts/build_linux_deb.sh` now
    installs all eight hicolor icon sizes and `scripts/verify_linux_deb.sh`
    checks them.
  - `apps/desktop/src/main.rs`: positional `FILE` argument opens that subtitle
    (with `SUBTITLE_RUST_OPEN_FILE` fallback); `--version`/`-V` and
    `--help`/`-h` exit without opening a window; five unit tests.
  - `.github/workflows/release.yml`: builds the setup, both DMGs, `.deb` and
    `.rpm`; the release job validates names, metadata, contents, icons, setup
    members, DMG `koly` trailer and extracted CLI/desktop versions. Publishing
    remains tag-gated; no tag or release was created (D-033) and artifacts
    stay unsigned (D-019).
- README and docs (PR #60): README rebuilt as a product page (light/dark
  wordmark, status badges, current real screenshot, installers, CLI,
  architecture, measured status and limits); `docs/screenshots/` adds
  `desktop-shell-bilingual.png`, `desktop-shell-bilingual-checks.png` and
  their `fixture-bilingual.srt`; `docs/USER_GUIDE.md` reflects the installers,
  desktop CLI flags and truthful Windows/macOS limits.

#### Changed

- `.github/workflows/ci.yml` desktop job: installs `imagemagick` and
  `xdotool`, starts the shell on an explicit 1280×820 `Xvfb :99`, fails if the
  shell exits early or logs a panic, captures the initial and row-2-selected
  window with `import`, and uploads `desktop-shell-ci.png` /
  `desktop-shell-ci-selected.png` as the `desktop-shell-screenshots` artifact.

#### Verified

- Local (arm64 Linux host): `cargo test --workspace --locked` → 2888 passed,
  0 failed, 0 ignored (68 result lines); `cargo fmt --all -- --check` exit 0;
  NSIS setup compiled (`532114` bytes, `MZ`, expected `7z l` members); Linux
  `.rpm` built and inspected (`rpm -qip`/`rpm -qlp`: version, binaries,
  desktop entry, docs, icons 16–512); `.deb` built and verified with all eight
  icons; extracted release-job validation script ran to exit 0 against staged
  stub artifacts; `bash -n` on shell builders.
- Hosted CI on PR #58 and PR #59: all checks passed, including SonarCloud.
- Not yet exercised when this entry was written: the new installer jobs in the
  tagless `release.yml` dry run (no PowerShell/Windows or macOS host locally)
  and the screenshot artifact upload in the PR #60 CI run.
- Hosted verification (2026-12-27, `main@16fa6e2`, PR #60 merged): PR #54
  CI `52031217531` + Arabic `52031217524`; PR #55 CI `52033286052` + Arabic
  `52033286099`; PR #56 CI `52037404401` + Arabic `52037404335`; PR #57 CI
  `52039484386` + Arabic `52039484270`; PR #58 CI `52051615016` + Arabic
  `52051614965`; PR #59 CI `52052848918` + Arabic `52052848929`; PR #60 CI
  `52054475027` + Arabic `52054475044` — all success, with SonarCloud pass on
  #55/#57–#60. On `main@16fa6e2`: CI `52055319178` 11/11, Arabic benchmark
  `52055319208` (30 clips, normalized WER 0.4433), Security `52055404824` 5/5,
  Fuzz `52055412459`, and tagless Release dry run `52055396723` 6/6. The dry
  run built and verified the NSIS setup (8,186,272 B, `NotSigned`, silent
  install → shortcuts/registry → `--version`/`--help` → silent uninstall), both
  macOS DMGs (`hdiutil verify VALID`, mounted binaries 0.1.0), `.deb`
  (10,421,294 B) and `.rpm` (10,430,432 B); its `release-validation` artifact
  (ID 17954961942, 98,860,803 B) verified `SHA256SUMS` 38/38 OK locally. The
  desktop CI job uploaded real 1280×820 Xvfb screenshots
  (`desktop-shell-screenshots`, artifact ID 17953674029). No tag or release was
  created (D-033); installers remain unsigned (D-019).

### Wave 21 — Forced alignment, local translation adapter, unsigned Linux package and Arabic benchmark — 2026-12-26

#### Added

- `crates/forced-alignment/src/lib.rs`: rewritten language-aware alignment
  (`align`, `align_with`, `align_segments`, `paragraphs_from_segments`) with
  Arabic normalization over diacritics, alef variants and punctuation,
  confidence-based refusal and interpolation between measured anchors; 15
  crate tests including `arabic_diacritics_and_alef_variants_match_unvocalized_recognition`,
  `unrelated_recognition_is_refused_rather_than_guessed` and
  `fake_whisper_interpolates_a_missed_word_between_measured_anchors`.
- `crates/forced-alignment/tests/real_whisper_arabic.rs` plus fixture
  `tests/fixtures/arabic.wav` (99,884 bytes): real `whisper-cli` Arabic
  alignment test (passed locally against whisper.cpp v1.9.6 `ggml-base.bin`).
- `crates/local-providers/src/translation.rs`: `LlamaCompletion`, a
  process-backed `LocalTranslation` adapter for `llama-completion` with 4 KiB
  input / 64 KiB stdout / 8 KiB stderr caps, 120 s timeout, process-group
  cancellation, deterministic flags and strict error classification; 13 unit
  tests. `crates/local-providers/examples/translate_local.rs` runs one cue
  through the adapter; a local probe with `/usr/bin/llama-completion` and
  Qwen2.5-1.5B-Instruct Q4_K_M translated "Hello, my friend." to
  `مرحبا، صديقي.` (8 s including compilation).
- `crates/translation-engine/src/lib.rs`: `translate_subtitle_local_first`
  prefers the local provider, keeps blank cues, and does not fall back to the
  cloud after a local operation error; 7 new tests covering local-first
  success, blank-cue preservation, `NotAvailable` fallback, refusal to fall
  back on operation errors or blank answers, missing-provider cloud use,
  blank-only subtitles and empty/missing-target validation. No desktop
  caller in Wave 21 (the desktop AI panel's Local provider was wired later
  in PR #56, `40a6c1d`); wired into the CLI in `1892565`.
- `apps/cli/src/lib.rs` and `apps/cli/src/main.rs`: `align` and `translate`
  subcommands (`1892565`). `align` runs local whisper.cpp forced alignment
  (`--language` required, paired `--whisper-cli`/`--whisper-model` or
  environment discovery, default `<audio stem>.aligned.srt`, transcript
  wording kept, blank transcript refused before running); `translate` runs
  `translate_subtitle_local_first` with a local `llama-completion` only
  (in-place by default, `-o/--output`, `--format` requires `--output`, an
  explicit `NoCloud` provider refuses cloud fallback, missing local
  runtime/model is a usage error). 35 CLI library tests and 20 end-to-end CLI
  tests (including new fake-script and retry-serialized cases). Real local
  smoke PASSED: `align` on `arabic.wav` + transcript with whisper.cpp v1.9.6
  `whisper-cli` and `ggml-base.bin` wrote one cue (85 bytes), and `translate`
  on an SRT with `/usr/bin/llama-completion` and Qwen2.5-1.5B-Instruct
  Q4_K_M wrote one Arabic cue (58 bytes, ~7.4 s).
- `.github/workflows/arabic-benchmark.yml` and
  `scripts/verify_arabic_benchmark.py`: hosted workflow pins whisper.cpp
  v1.9.6 (`96ec4d9823e9d0211944172da35f9f29134af990`), verifies FLEURS
  `ar_eg` audio/TSV and model SHA-256 hashes, runs real Arabic/English tests
  strictly and evaluates 30 FLEURS clips with `ggml-base.bin`; the validator
  enforces 30 clips and WER/CER ceilings. Validated locally against the Wave
  19 reports and against an invalid report (exit 1); the hosted workflow
  executed and passed in runs `51992279769`, `51995257163`, `51996018626` and
  `51998569771` (30 clips, strict WER 0.5390, normalized WER 0.4433, strict
  CER 0.1721, normalized CER 0.1372, `ggml-base.bin`).
- `scripts/build_linux_deb.sh`, `scripts/verify_linux_deb.sh` and
  `packaging/linux/subtitle-edit.desktop`: unsigned Linux `.deb` containing the
  desktop and CLI binaries, icons, desktop entry, README and LICENSE;
  integrated into `.github/workflows/release.yml` build and artifact
  validation. Locally built at 57,425,608 bytes with SHA-256
  `5d23bc68d24219af6887873bdff47621e86597d1666aecd0249d428e9c5de5ad` and
  verified with `dpkg-deb`, `desktop-file-validate`, the extracted CLI
  `--version` and a 15 s Xvfb launch smoke. Hosted Release dry runs built and
  uploaded `subtitle-edit-linux-deb` (`subtitle-edit_0.1.0_amd64.deb`); the
  aggregate validation step first ran on run `51996055721` and exposed a
  pipe-SIGPIPE bug in the `.deb` content check, fixed in `cd4bfdf` (capture
  `dpkg-deb --contents` once, then grep a here-string); patched dry run
  `51998580954` completed success 6/6 including aggregate validation.
- `apps/desktop/src/a11y.rs` and `app.rs`: `dialog_return_target` and
  `focus_after_dialog` restore focus after the nine blocking `rfd` dialog call
  sites (to the saved target when still visible, otherwise the cue editor);
  two new tests. Per-platform native dialog behaviour remains unverified.
- `apps/desktop/src/media.rs` and `crates/audio-engine/src/playback.rs`: real
  ffmpeg-decode-to-player-child PCM loopback test plus process-sink
  pause/resume/sample-order tests; audible hardware output remains unverified.

#### Changed

- `crates/forced-alignment/Cargo.toml`: dev-dependencies `tempfile` and
  `test-support` for the real Whisper integration test.
- `README.md` and `CHANGELOG.md` updated for Wave 21 state; Wave 20 audit
  documents remain the historical snapshot and Wave 21 audit documents record
  the current state.
- Local workspace gate before CLI wiring: **2851 passed, 0 failed, 0 ignored
  over 68 result lines**, `cargo fmt --check`, `cargo check`, workspace clippy
  `--all-targets -D warnings`, rustdoc `-D warnings` and the real whisper.cpp
  tests clean.
- CLI wiring commit `1892565` gate: `cargo fmt --all -- --check`, workspace
  clippy `--all-targets --locked -- -D warnings`, `cargo check --workspace
  --all-targets --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked` and `cargo test --workspace --locked` PASSED — **2867
  passed, 0 failed, 0 ignored, 68 result lines** (+16 CLI tests: 35 library +
  20 end-to-end; `/tmp/opencode/wave21-cli-workspace-test.log`). Hosted
  Arabic benchmark `52005209072` at `1892565` success (30 clips, strict WER
  0.5390, normalized WER 0.4433, strict CER 0.1721, normalized CER 0.1372).
- Hosted-fix commits: `dd30c0a` repaired the first hosted CI failures and
  SonarCloud annotations (Unix `cfg` helpers, stdout-cap ordering, strict
  `ci.yml` media-ocr exclusion, stdin JSON validator, HTTPS-pinned workflow
  downloads, USER_GUIDE); `6c9bd4c` dropped the Windows-unused `File` import
  in the translation test; `cd4bfdf` fixed the release validation `.deb`
  content check SIGPIPE. Hosted CI then passed 11/11 at `cd4bfdf` (run
  `51998569786`), Security passed 5/5 at `6c9bd4c` (run `51996064890`),
  Release dry run `51998580954` at `cd4bfdf` passed 6/6 including aggregate
  validation, and the Arabic benchmark passed in all four heads
  (`51992279769`, `51995257163`, `51996018626`, `51998569771`).
- CI macOS job runner fix (PR #49, `f301717`, merged as `333714e`):
  `.github/workflows/ci.yml` now pins the `macos` job to
  `runs-on: macos-15-intel` instead of `macos-latest` (macOS arm64). On
  `main@d811e41` (PR #48 merge) the arm64 job was cancelled after 15m01s with
  zero steps under capacity constraints and the `--failed` rerun was
  cancelled again after 15m00s; job name and clippy/check/test commands are
  unchanged. `main@333714e` CI `52014124777` and Arabic benchmark
  `52014124719` both completed success.

### Post-Wave-21 maintenance — dependency bumps and paused playback fix — 2026-12-26

#### Changed

- `rustls` 0.23.48 → 0.23.49 (PR #47, head `d49abe8`, merged `38b3f0d`) and
  `keyring` 3.6.3 → 4.2.0 (PR #46, head `5069d02`, merged `305d59c`). Keyring
  4.2.0 keeps `Entry::new` and `keyring::Error` compatible through its
  default `v1` feature, so `crates/cloud-providers/src/keyring_source.rs`
  needed no change.

#### Fixed

- `crates/audio-engine/src/playback.rs` test harness: playback tests that
  spawn a script now retry while the script is `ETXTBSY` (PR #51, `8ed0487`,
  merged `49b8b1b`), removing the `Text file busy` test flake.
- `crates/media-pipeline/src/player.rs`: `wait_until` no longer treats a
  paused clock as reached — it waits while paused and treats `Stopped`/
  `EndOfStream` as cancelled — so video and audio presenters no longer
  present or write one more block after pause. The pause test now waits for
  the supervisor to cancel and join its workers before sampling
  `presented_count()` and asserts `!engine.is_running()` (PR #52, `49c410b`,
  merged `2befea7`). Error-memory row
  `465aa528-da57-47ca-b96d-b7e032968495` updated with the root cause and fix.

### Post-Wave-21 — Desktop forced alignment wiring — 2026-12-27

#### Added

- `crates/forced-alignment/src/lib.rs`: `align_with_cancel` accepts an
  optional cancellation token while `align_with` delegates with `None`; a new
  test (`a_cancelled_alignment_run_is_refused_not_guessed`) proves a cancelled
  run stops without inventing timings.
- `apps/desktop/src/speech.rs`: `speech::Alignment` (display name, summary,
  cue count, capped cues and bounded preview) and `align_transcript`, which
  uses `WhisperCli::discover()` and `forced_alignment::align_with_cancel` and
  refuses an empty reference transcript before discovery.
- `apps/desktop/src/app.rs`: the speech panel now runs local forced
  alignment against the current document text using the existing ASR
  audio/model/language fields, with independent busy/generation/cancel state,
  a bounded preview, and one-undo-step Insert cues / Replace document through
  the shared transcription/alignment cue path. Alignment is mutually
  exclusive with transcription and is cleared when the audio path changes or
  a transcription starts.
- `crates/ui-components/src/locale.rs`: English and Arabic keys for the
  alignment panel (`speech.busy`, `speech.align.*`, `error.task_alignment`)
  plus updated transcription hints.

#### Verification

- `cargo fmt --all -- --check`, clippy (`-p subtitle-edit-desktop -p
  forced-alignment -p ui-components --all-targets --locked -- -D warnings`)
  and `cargo test --workspace --locked` passed. Targeted desktop tests: 308
  passed; ui-components: 43 passed; forced-alignment tests passed including
  the new cancellation test.
- PR #54 head `9f9ba22` passed CI `52031217531` (11/11) and Arabic benchmark
  `52031217524`; merged as `a713925` at 2026-12-27T00:33:23Z.
  `main@a713925` CI `52032114105` (11/11) and Arabic benchmark
  `52032114011` passed. External SonarCloud check failed/cancelled (D-032,
  not a required gate).
- Error-memory row `5033c79f-644d-49b7-8ca3-6ab6dc621562` records the
  clippy `type_complexity` fix (`SpeechResultCues` alias).

### Post-Wave-21 — Desktop local translation wiring — 2026-12-27

#### Added

- `apps/desktop/src/preferences.rs`: `TranslationProviderKind` (`Cloud` is
  the default, `Local` runs llama-completion; `snake_case` serde) plus
  `ai_provider`, `ai_llama_binary` and `ai_llama_model` preferences. The two
  path fields are trimmed in `sanitized()`; an old preferences file without
  them loads as Cloud with empty paths, and local settings survive a
  save/load test.
- `apps/desktop/src/translate.rs`: `translate_cues_local` runs the
  local-first translation path through `translate_subtitle_local_first` with a
  `CancellableLocal` adapter and a `NoCloud` wrapper (no cloud fallback),
  refuses a cue over the provider's 4096-byte limit before a task starts, and
  maps `LocalCueTooLong`, `LocalUnavailable` and `Local` errors plus the
  cancellation message.
- `apps/desktop/src/app.rs`: the AI panel gains a Cloud/Local provider
  picker; Local shows the `llama-completion` and GGUF path fields and hides
  the cloud fields, needs no endpoint, consent or disclosure, runs on the
  blocking pool with an independent cancellation token (`ai_local_cancel`
  stopped by the shared `cancel_ai_run()`), and applies results as one undo
  step. The workspace translation stage uses the same configuration.
- `apps/desktop/src/a11y.rs` and `crates/ui-components/src/locale.rs`:
  `FocusTarget::AiLlamaBinary`/`AiLlamaModel` in the AI panel focus ring and
  11 new English/Arabic locale keys (provider labels, local fields,
  description, cue-too-long/unavailable/error messages).
- 8 new desktop tests: local settings save/load and trimming, a local run
  without endpoint or consent, per-cue order, cancellation applying nothing,
  a missing local model reporting without cloud fallback, a cue over 4096
  bytes refused before a task starts, and workspace local runs sharing the
  same configuration.

#### Verification

- `cargo fmt --all -- --check`, workspace clippy (`-D warnings`) and `cargo
  test --workspace --locked` passed: **2883 passed, 0 failed, 0 ignored, 68
  result lines** (`/tmp/opencode/wtest-local-translation.log`), desktop 316
  and ui-components 43.
- PR #56 head `0233b36` passed CI `52037404401` (11/11) and Arabic benchmark
  `52037404335`; merged as `40a6c1d` at 2026-12-27T01:29:56Z. `main@40a6c1d`
  Arabic benchmark `52038262690` passed; CI `52038262748` recorded in
  `AUDIT/INTEGRATION_STATE.md`. External SonarCloud check failed (D-032, not
  a required gate).
- Error-memory row `458d6310-80ca-48e1-abeb-511b27a31a95` records the clippy
  `needless_borrows_for_generic_args` fix in a desktop test (DB total 437).

### Wave 20 — Combined AI workspace panel and explicit keyboard focus ring — 2026-12-24

#### Added

- `apps/desktop/src/workspace.rs`: pure combined-workspace state machine with
  `Source` (Document/Speech/OCR), `Stage` (Transcribe/Recognize/Translate/
  Synthesize), `Plan::stages`/`Plan::validate`, `Sequence`, `subtitle_from_cues`,
  `synthesis_text` and `check_synthesis_text` (8 tests).
- Desktop combined AI workspace (`apps/desktop/src/app.rs`): one panel selects a
  source stage, optional translation and optional speech synthesis, runs them
  in order, replaces the document from speech/OCR cues in one undo step,
  chains only while the completing stage is active, refuses a busy standalone
  stage or empty/over-limit plan with localized errors, and cancels the active
  stage; 11 app tests cover planning, refusal, speech/OCR chaining, undo and
  cancellation.
- Explicit keyboard focus ring in `apps/desktop/src/a11y.rs`: `FocusTarget`
  with stable `focus.*` ids for every text input, `focus_ring`,
  `ordered_focus_ring` (RTL reversal), `adjacent_target`, `panel_entry_target`,
  `tab_direction` (bare Tab / Shift-Tab) and `is_editor_skip_shortcut` (bare
  F6), with 8 tests; `app.rs` binds 29 `.id(...)` input sites, moves focus into
  an opened panel's first input, follows the ring with Tab/Shift-Tab, jumps to
  the cue editor with F6 and restores editor focus when a panel owning the
  focused input closes (3 app tests plus workspace/dismissal coverage).
- 37 English and Arabic catalogue keys for the workspace panel, stages, status
  and toolbar/view actions, with placeholder parity.

#### Changed

- `apps/desktop/src/app.rs`: `workspace_panel` joins the right side (mutually
  exclusive with other panels, dismissal priority between batch and AI); menu
  bar and toolbar expose an AI workspace entry; `DismissPanel` uses
  `panel_states()` and focus restoration; `ai_finished` returns `Task<Message>`
  so translation can advance a workspace sequence.
- `AUDIT/UPDATED_ROADMAP.md` (2.3 DONE, 2.5 PARTIAL, P2.3 evidence),
  `AUDIT/CURRENT_STATE.md` and `AUDIT/ACCESSIBILITY_AUDIT.md` (Wave 20
  remediation: APP-01/03 addressed in code, APP-02/06 partial, APP-04/05
  unverified), `README.md` and this changelog updated.
- Local workspace gate at `50a15d0`: **2817 passed, 0 failed, 0 ignored over
  67 result lines** (30 new tests), fmt/check/clippy `-D warnings`/rustdoc
  `-D warnings` clean.

### Wave 19 — macOS CI consolidation, D-028 HTTPS proof, D-025 Arabic ASR measurement — 2026-12-23

#### Added

- `crates/asr-engine/examples/evaluate_arabic.rs`: reproducible Arabic
  WER/CER harness that drives `asr_engine::runtime::WhisperCli` over a FLEURS
  TSV/audio directory with strict and normalised scoring.
- `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`: manifest (dataset, harness,
  engine, model and binary hashes), comparison table and per-clip reports for
  whisper.cpp `ggml-base.bin` (normalized WER 44.3316%, strict 53.8983%) and
  `ggml-tiny.bin` (normalized WER 57.0220%, strict 64.4068%) over the first
  30 FLEURS `ar_eg` test clips; independently recomputed with Python.
- `model-manager` opt-in test
  `an_external_https_download_works_when_configured` (`5a1e738`): with
  `SUBTITLE_RUST_EXTERNAL_HTTPS_URL` set, downloads a public HTTPS fixture
  through `HttpRangeSource`/`Downloader` and resumes from the midpoint. Passed
  against a raw.githubusercontent.com README (26,666 bytes) in 0.90 s.

#### Changed

- `.github/workflows/ci.yml` (`e2e10c9`): three `macos-latest` matrix legs
  (`clippy`, `check`, `test`) consolidated into one `macos` job running the
  same commands, reducing macOS runner demand to one job per run;
  `main` branch-protection contexts updated to `macos`.
- `.github/workflows/ci.yml` consolidation verified by hosted run
  `51462583003` at `1ba9a51`: the single `macos` job passed; 10/11 jobs
  succeeded and `media-ocr` failed only on its `skipping the` log guard
  catching the opt-in D-028 test message. Final hosted run `51466631745` at
  `376580d` (code `67cb620`) passed **11/11 jobs** (0 failed, 0 cancelled),
  including `macos` and `media-ocr`; all required PR contexts are green.
- `AUDIT/DEFECT_REGISTER.md`: D-025 and D-028 marked FIXED with the evidence
  above; D-094 remains PARTIAL for a bundled runtime/model and forced
  alignment.

#### Fixed

- `model-manager` opt-in HTTPS test default message (`67cb620`) changed from
  `skipping the external HTTPS model download test: ...` to `external HTTPS
  model download test not run: ...`, so the `media-ocr` strict-run guard no
  longer treats it as a skipped required test. Offline `model-manager` tests
  pass 45; the live HTTPS/Range proof re-passes against raw.githubusercontent.com
  (1 passed, 6.02 s).

### Wave 18 — real TTS verification and audit reconciliation — 2026-12-21

#### Added

- `tts-engine` integration test `tests/synthesizer_integration.rs`: discovers
  the local synthesizer, synthesizes English and Arabic text and asserts both
  outputs are RIFF/WAVE clips with audio data. Passed locally under
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` against espeak-ng 1.52.0.
- CI `media-ocr` job installs `espeak-ng`, records its version, requires it on
  `PATH`, and includes `tts-engine` in the strict test run (only `asr-engine`
  stays excluded there because `whisper-cli` is not installable from apt).

#### Changed

- `apps/desktop/src/speech.rs`: `synthesize` delegates to a private
  `synthesize_with` discovery seam so the missing-backend test is deterministic
  whether or not piper/espeak-ng is installed on the host.
- `AUDIT/DEFECT_REGISTER.md`: D-016 FIXED (418 of 429 C# identifiers; the 11
  remaining are 8 helper/base identifiers and 3 formats C# itself leaves out of
  its registry), D-018 transcript updated with the wired playback transport,
  D-053 sort item closed (desktop Sort by start time exists), D-017 updated
  with the real TTS evidence.
- `AUDIT/IMPLEMENTATION_STATUS.md`, `AUDIT/CURRENT_STATE.md` and `README.md`
  reconciled with shipped code: TTS no longer "not started", playback no longer
  described as absent, format counts at 418/394/24/371/47 (11 remain).

### Wave 18 follow-up — deterministic CI test and hosted green — 2026-12-22

#### Changed

- `apps/desktop/src/app.rs`: `a_cancelled_blocking_task_keeps_the_generic_message`
  now uses a current-thread runtime with `max_blocking_threads(1)` and a
  channel-gated blocker so the queued task is aborted before the join returns,
  removing the macOS CI flake seen at `7aaaed2` (hosted run `50935339004`).
- Hosted CI run `50952354809` at `b740641` is 13/13 green: `media-ocr`
  installed and version-proved `espeak-ng`, the strict suite passed 2728 tests
  (0 failed, 0 ignored, including the real English/Arabic TTS test), and
  `asr-engine` passed 55 tests; the local gate at `b740641` is 2783 passed,
  0 failed, 0 ignored with fmt/check/clippy/rustdoc clean.

### Wave 18 follow-up — real whisper.cpp ASR contract repair — 2026-12-23

#### Fixed

- `asr-engine::runtime::WhisperCli` disagreed with real `whisper-cli` v1.9.6:
  the sidecar is `<audio-filename>.json` (for example `speech.wav.json`), not
  `speech.json`; word splitting needs `-sow` alongside `-ml 1`; and the JSON
  schema is `transcription[].{text, offsets:{from,to}}` in milliseconds. The
  adapter now appends `.json` to the audio path, passes `-sow`, parses the
  transcript with `serde_json` (`offsets.from`/`offsets.to` as `f64` ms),
  skips blank or offset-less entries and treats malformed JSON or other
  schemas as an empty transcript. Fake-script tests mirror the real contract
  and `fake_whisper_gets_word_split_flags_and_whisper_sidecar_name` asserts the
  flags and sidecar removal. D-104 records the defect FIXED.

#### Added

- `crates/asr-engine/tests/real_whisper_integration.rs` and the committed
  espeak-ng-generated fixture `crates/asr-engine/tests/fixtures/speech.wav`
  (125,646 bytes, SHA-256 `9beb9eff2916458ac8044fc52573902faead27f3e3e8c5a128ef68329f26e897`).
  The test discovers `whisper-cli`, requires `SUBTITLE_RUST_WHISPER_MODEL`,
  transcribes the clip, asserts word segments/timings and the words "speech"
  and "recognition", aligns cues with `align_to_subtitle` and checks sidecar
  removal. It passed locally against the built `whisper.cpp` v1.9.6 with
  `ggml-tiny.bin` and `ggml-base.bin`; it skips loudly without the binary or
  model (hosted CI cannot install `whisper-cli`) and strict mode
  (`SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1`) turns the missing prerequisite
  into a failure.

#### Changed

- Local gate at `32b75e7`: fmt/check/clippy/rustdoc exit 0 and
  `cargo test --workspace --locked` **2786 passed, 0 failed, 0 ignored** over
  67 result lines (strict media-ocr-equivalent 2728 plus `asr-engine` 58 = 57
  unit tests and 1 real-tool test that skips loudly without its environment);
  `cargo audit` exit 0 with 2 allowed warnings, `cargo deny check` exit 0,
  gitleaks no leaks over 428 commits / 12.13 MB and a ~1.02 GB worktree scan.
  Hosted CI run `51425099897` at `32b75e7` completed **13/13 jobs green** in
  attempt 2 (attempt 1's `clippy (macos-latest)` was cancelled after ~15 min
  without acquiring a macOS runner and only that job was rerun); `media-ocr`
  passed the strict suite with 2728 tests over 64 result lines and the separate
  `asr-engine` step passed 58 (57 unit + 1 integration) while publishing the
  real-whisper skip. D-025 stayed BLOCKED at that head (closed by Wave 19 `22fb52f`).

### Wave 18 follow-up — parallel-test temp names and Windows CI — 2026-12-23

#### Fixed

- `crates/subtitle-formats/src/word_document_reader.rs`: test helper
  `write_temp` named fixtures from `SystemTime` nanoseconds only; parallel
  tests on Windows could share one path, so
  `binary_doc_encrypted_or_bad_fib_returns_none` read the cp1252 text fixture
  instead of `None` in hosted run `51430781003` at `10216d6`
  (`test (windows-latest)` failed). `write_temp` now uses a process-wide
  `AtomicUsize` counter; the same counter hardening was applied to
  `tts-engine` `tmp_dir` and `named_formats_w17_b` `tmp_path`.

#### Verified

- Local gate at `d32898f`: fmt/check/clippy/rustdoc exit 0 and
  `cargo test --workspace --locked` **2786 passed, 0 failed, 0 ignored over 67
  result lines**; `cargo audit --file Cargo.lock` exit 0 with 2 allowed
  warnings, `cargo deny check` exit 0, gitleaks no leaks over 430 commits /
  12.17 MB and a 1.02 GB worktree scan.
- Hosted CI run `51435388222` at `d32898f`: run concluded failure with
  **11/13 jobs success and 2 cancelled, 0 failed**. `test (windows-latest)`
  passed including the previously failing
  `binary_doc_encrypted_or_bad_fib_returns_none`; `test (macos-latest)`
  passed in attempt 2; `check (macos-latest)` and `clippy (macos-latest)`
  were cancelled without a runner being acquired (macOS arm64 capacity
  constraints) across attempts 1–3. `media-ocr` passed with the strict suite
  and `asr-engine` 58 (57 unit + 1 integration) while publishing the
  real-whisper skip.

### Wave 17 — ARIB B-36 reader + B24 decoder — 2026-12-21

#### Added

- `subtitle-formats`: `arib_b24.rs` ports C# `AribB24Decoder.cs` /
  `AribB24Tables.cs` (ARIB STD-B24 caption decoder, JIS/Latin/Alphanumeric/
  Hiragana/Katakana/DRCS/Macro tables and `arib_to_string`).
- `subtitle-formats`: `arib_b36.rs` ports `AribB36.cs`: read-only path-reading
  `.1HD` (`.2hd`, `.1sd`, `.2sd` alternates) ARIB B-36 caption storage.
  `is_mine`/`load_subtitle` read the file path (capped), detect
  `DCAPTION`/`BCAPTION`/`MCAPTION`, parse page/caption blocks, decode ATag text
  through the B24 decoder, and repair zero end times; `to_text` returns
  `SerializeFailed` because C# `ToText` throws `NotImplementedException`.
  Registered after `Unknown 47`; `DIALOG_SUBTITLE_EXTENSIONS` gains `1HD`.

### Wave 17 — Unknown 103–108 (U7) — 2026-12-21

#### Added

- `subtitle-formats`: `unknown_subtitle_batch_u7.rs` (28 tests) ports
  `UnknownSubtitle103.cs` … `UnknownSubtitle108.cs` (Unknown 103–108). All six
  are registered at the registry tail after ARIB B-36 in C# order inside the
  batch.

#### Changed

- Capability matrix regenerated after ARIB B-36 + Unknown 103–108: **418
  registrations (394 text, 24 binary), 371 writable, 47 read-only**, covering
  **418 distinct C# identifiers of 429 (11 remain; no duplicate matrix
  identifiers)**. `capability_matrix.rs` anti-drift constants updated to
  418/394/24/371/47.

### Wave 17 — Unknown 37–47 (U1) — 2026-12-21

#### Added

- `subtitle-formats`: `unknown_subtitle_batch_u1.rs` (2276 lines, 25 tests,
  `4b2b55c`) ports `UnknownSubtitle37.cs` … `UnknownSubtitle47.cs`:
  RTF-wrapped Unknown 37/39/45, 24 fps footage/rest Unknown 41,
  `SUB[<n> N/I ...]` Unknown 42, XML Unknown 43, suffix-index Unknown 44,
  PST Unknown 46 and tab-separated Unknown 47. All 11 are writable text
  formats registered at the registry tail in C# order after `Blu-ray TextST`;
  `DIALOG_SUBTITLE_EXTENSIONS` gains `pst`.

#### Changed

- Capability matrix regenerated after Unknown 37–47: **411 registrations
  (387 text, 24 binary), 365 writable, 46 read-only**, covering **411 distinct
  C# identifiers of 429 (18 remain; no duplicate matrix identifiers)**.
  `capability_matrix.rs` anti-drift constants updated to 411/387/24/365/46.

### Wave 17 — Blu-ray TextST reader — 2026-12-21

#### Added

- `subtitle-formats`: `textst.rs` (1574 lines, 27 tests, `7976d18`) ports
  `TextST.cs`: palette and standard styles, region and user styles, the
  `0x81` style segment and `0x82` presentation segment (style parser order
  `id,Y,Cr,Cb,T`), MPEG-2 PES (`00 00 01 BF`) and M2TS `.m2ts` loaders with
  a 50 MiB capped reader. `TextSt` (`Blu-ray TextST`/`.m2ts`) is registered
  last after `CaptionsInc` and its writer is read-only in Rust
  (`SerializeFailed`) because the C# `ToText` throws
  `NotImplementedException`. `DIALOG_SUBTITLE_EXTENSIONS` gains `m2ts`.

#### Changed

- Capability matrix regenerated after Blu-ray TextST: **400 registrations
  (376 text, 24 binary), 354 writable, 46 read-only**, covering **400 distinct
  C# identifiers of 429 (29 remain; no duplicate matrix identifiers)**.
  `capability_matrix.rs` anti-drift constants updated to 400/376/24/354/46;
  `READ_ONLY` and `registry_round_trip.rs` `READ_ONLY_TEXT_FORMATS` gain
  `Blu-ray TextST`.

### Wave 17 — named formats A — 2026-12-21

#### Added

- `subtitle-formats`: `named_formats_w17_a.rs` (1949 lines, 25 tests,
  `134685f`, cherry-picked as `7c07022`) ports `AbcIViewer` (`ABC iView`/`.xml`),
  `AdobeAfterEffectsFtme` (`Adobe After Effects ft-MarkerExporter`/`.xml`),
  `Cappella` (`Cappella`/`.detx`), `CaptionAssistant` (`Caption
  Assistant`/`.cac`) and `CaptionsInc` (`Caption Inc`/`.cin`, read-only
  path-reading text format whose writer returns `SerializeFailed` as C#
  `ToText` returns `"Not supported!"`), appended at the registry tail in C#
  order. The module header records the C# divergences (23.976 default clock,
  24 ms gap, 8000 ms display cap, CPS 15.0, `\n` newlines, `LoadFailed`
  policy).

#### Changed

- Capability matrix regenerated after named formats A: **399 registrations
  (375 text, 24 binary), 354 writable, 45 read-only**, covering **399 distinct
  C# identifiers of 429 (30 remain; no duplicate matrix identifiers)**.
  `capability_matrix.rs` anti-drift constants updated to 399/375/24/354/45;
  `READ_ONLY` gains `Caption Inc`; `registry_round_trip.rs`
  `READ_ONLY_TEXT_FORMATS` gains `Caption Inc`; `DIALOG_SUBTITLE_EXTENSIONS`
  gains `cac`, `cin` and `detx`.

### Wave 17 — named batch B and CANVASs SSTG1 — 2026-12-21

#### Added

- `subtitle-formats`: `named_formats_w17_b.rs` (11 tests, `342832e`, integrated
  as `99c9967`) ports `GpacTtxt` (`GPAC TTXT`/`.ttxt`), `Dost` (`DOST`/`.dost`,
  read-only), `Drtic` (`Drtic`/`.dtc`), `Eeg708` (`EEG 708`/`.xml`),
  `Footage` (`Footage`/`.txt`) and `Fte` (`FTE`/`.fte`, read-only), appended at
  the registry tail; the module header records the C# divergences and the
  Rust `SerializeFailed` read-only policy.
- `subtitle-formats`: `jet_database.rs` (7 tests) and `canvass_sstg1.rs`
  (9 tests, `ac20bfd`, cherry-picked as `0aedd82`) add the read-only Jet 4
  database reader and the CANVASs SSTG1 binary `.sdb` reader, with fixture
  `tests/fixtures/sample_SSTG1.sdb` (405504 bytes). `CanvassSstg1` is
  registered last in `BinaryFormatRegistry::all()` (name `CANVASs SSTG1`,
  extension `sdb`); `to_bytes` returns `SerializeFailed` as C# `ToText`
  returns `"Not supported!"`.

#### Changed

- Capability matrix regenerated after named batch B and CANVASs SSTG1:
  **394 registrations (370 text, 24 binary), 350 writable, 44 read-only**,
  covering **394 distinct C# identifiers of 429 (35 remain; no duplicate
  matrix identifiers)**. `capability_matrix.rs` anti-drift constants updated to
  394/370/24/350/44; `READ_ONLY` gains `CANVASs SSTG1` and `DOST`/`FTE`;
  `registry_round_trip.rs` binary/text read-only lists updated;
  `DIALOG_SUBTITLE_EXTENSIONS` gains `dost`, `dtc`, `fte` and `sdb`.

### Wave 16 — format packs E3b, U2, U6, U5, M2, U3, U4 and Belle — 2026-12-20/21

#### Added

- `subtitle-formats`: `unknown_subtitle_batch_u3.rs` (35 tests, `3700ba8`,
  merged `bfe83af`) ports `Unknown 59`–`Unknown 69` (11 text formats, all
  writable, appended after M2), with the C# divergences recorded in the
  module header (no `AutoBreakLine` reflow, 23.976 default frame clock,
  ASCII matchers, UTF-16 code-unit suffix length, clock clamping and the
  hand-written XML reader for Unknown 67).
- `subtitle-formats`: `unknown_subtitle_batch_u4.rs` (11 tests, `1f37c73`,
  merged `37b38f5`) ports `Unknown 70`–`Unknown 80` (11 text formats, all
  writable, appended after U3), with the C# divergences recorded in the
  module header (23.976 default frame arithmetic, tag round-trip, optimal
  display end times, hand-written XML readers for 76/78, fixed-prefix
  alignment for 79 and `//` line breaks for 80).
- `subtitle-formats`: `belle_nuit.rs` (20 tests, `fe2fd3c`, merged `2726d81`)
  ports `BelleNuitSubtitler` (`Belle Nuit Subtitler`/`.stp`, writable text,
  appended last): plist-style `titlelist` cues, `/tc` timing lines, style to
  ASS alignment blocks, XML entities and italic repair; the module header
  records the writer skeleton and scanner limits.
- `subtitle-formats`: `misc_formats_m2.rs` (22 tests, `4d6a29a`) ports 11
  handlers: text `Grid 608` (`.g608`), `InqScribe 1.1` (`.inqscr`),
  `nVivo transcript` (`.txt`), `Otter AI transcription` (`.txt`), `PE2`
  (`.txt`), `Smart Titler` (`.tek`), `TED Caption 2.0` (`.ted`, read-only),
  `Titra` (`.txt`) and `Zero G` (`.zeg`); binary `TSB4` (`.sub`, read-only)
  and `Wincaps W32` (`.w32`, read-only). The module header records the C#
  divergences (ASCII-only scanners instead of regex, no
  `AutoBreakLine`/`RemoveUnneededSpaces` reflow, `Grid 608` character
  counting, InqScribe per-load frame rate, NVivo hour-width quirk, OtterAi
  negative-time formatting, PE2 trailing cue, SmartTitler font scanner,
  Ted20 8 KiB chunked reader, TSB4 code-page mapping/clamping).
- `subtitle-formats`: `heavy_formats_e3b.rs` (16 tests, `2db9e12`) ports
  `IaiSub` (binary, read-only; write refuses like the C# `NotImplementedException`),
  `OpenDvt` (`OpenDVT`/`.xml`) and `OresmeDocXDocument` (`Oresme Docx document`/`.xml`).
- `subtitle-formats`: `unknown_subtitle_batch_u2.rs` (33 tests, `f0f174e`,
  merged `702fb71`) ports `Unknown 48`–`Unknown 58` (11 text formats, all
  writable; `.txt` for 48–54/56/57, `.rtf` for 55/58), appended at the
  registry tail in C# order.
- `subtitle-formats`: `unknown_subtitle_batch_u6.rs` (32 tests, `fd9321d`,
  merged `aaca1eb`) ports `Unknown 93`–`Unknown 99` and `Unknown 101` (8 text
  formats, all writable; `.rtf` for 98/99/101), appended after U2.
- `subtitle-formats`: `unknown_subtitle_batch_u5.rs` (24 tests, `0b2a107`,
  merged into `aaca1eb`) ports `Unknown 81` and `Unknown 83`–`Unknown 92`
  (11 text formats, all writable; `.txt` for 81/84–89, `.rtf` for 83, `.ctm`
  for 90, `.xml` for 91/92), appended after U6.
- `subtitle-formats`: `sami.rs` adds `SamiYouTube` (`SAMI YouTube`/`.smi`,
  registered after `SamiModern` and `SamiAvDicPlayer`); base `Sami` rejects
  documents containing `</SYNC>` while the three subclass variants accept
  open and closed forms.
- Capability matrix regenerated after U3/U4/Belle: **387 registrations
  (364 text, 23 binary), 346 writable, 41 read-only**, covering **387
  distinct C# identifiers of 429 (42 remain; no duplicate matrix
  identifiers)**. The write additions are `Unknown 59`–`Unknown 80` (22 text
  formats) and `Belle Nuit Subtitler` (`capability_matrix.rs` anti-drift
  constants updated to 387/364/23/346/41; `DIALOG_SUBTITLE_EXTENSIONS` gains
  `stp`).
- Capability matrix regenerated after M2 (historical): **364 registrations
  (341 text, 23 binary), 323 writable, 41 read-only**, covering **364
  distinct C# identifiers of 429 (65 remain at that head; no duplicate
  matrix identifiers)**. The read-only additions were `TED Caption 2.0`,
  `TSB4` and `Wincaps W32` (constants were 364/341/23/323/41).
- Capability matrix regenerated at `2755b17` (before M2): **353
  registrations (332 text, 21 binary), 315 writable, 38 read-only**,
  covering **353 distinct C# identifiers of 429 (76 remain; no duplicate
  matrix identifiers)**. The `SAMI`,
  `Netflix IMSC 1.1 Japanese` and `Scenarist Closed Captions` identifiers
  were corrected and 35 `AUDIT/FEATURE_PARITY.md` names reconciled with the
  C# `Name`/`NameOfFormat` values. `capability_matrix.rs` anti-drift constants
  updated (353/332/21/315/38) and its resolver mirrors the desktop
  `writer_for_extension` rule; `registry_round_trip.rs` adds `IAI subtitle`
  to the read-only binary list.

#### Fixed

- Desktop Save As resolves `.stl` binary-first and every other saved
  extension from the text registry first (with `.ssa`/`.dfxp` aliases), so a
  `.sub` save reaches `SubViewer 2.0` instead of read-only `IaiSub`; the file
  dialog filter gains `ctm` (Unknown 90).
- U5 C# parity repairs: Unknown 85 trims time fields and zero-pads with `:02`,
  Unknown 87 writes `{ms:03}0`, Unknown 89 splits time/actor on the matched
  regex prefix, Unknown 92 unwraps CDATA, Unknown 83/85/86 tests corrected to
  C# frame/clock values.

#### Limits

- Wave 16 worktree dispatches on `opencode/muse-ember-1.1-free` failed with
  "Free usage limit reached"; the E3b and U2 agents ran on
  `opencode/subq-savant-1.4-free`. The remaining Wave 16 prompts and a fresh
  pack D port are pending.

### Wave 14/15 — format packs, playback transport, accessibility, sorting, AI workflow and speech panel — 2026-12-20

#### Added

- `subtitle-formats`: 167 new registrations in 21 new modules, covering 317
  distinct C# identifiers of 429 (112 remain) at `afaf8fa`:
  - Wave 13b batches: the JSON family (34 types, 100 tests), heavy formats
    A/B/B2 (40 tests), XML metadata and image formats (35 tests),
    `Unknown 1`–`36` (36 tests), transcript formats (17 tests), binary PNS
    (19 tests), CMAFT/DlDd/DigiBeta (14 tests).
  - Wave 14 line-oriented text formats (`73942a2`, `eafee1b`, `ea9088c`):
    Midway Inscriber CG-X, Oresme, QuickTime text, SON, Projection Subtitle
    List, Speechmatics, Time Codes Only 2, TitleExchange Pro, FAB Subtitler,
    Translation Memory xml, Transcriber Xml, TurboTitler, TwentyThree
    json/embed, Ulead subtitle format, Unknown 100/102.
  - Wave 15 pack A (`legacy_xml_json_formats.rs`, 35 tests): ESUB-XF,
    FLVCoreCuePoints, NkhCuePoints (documented C# FLV-shape writer quirk),
    Vocapia Split, Video Indexer Transcript, Transcriptive Json (read-only),
    Wistia json, PodcastIndexer, Gremots json, TwentyThree json embed srt,
    binary Ayato and CHK (read-only). The Whisper Raw writer now emits
    `HH:MM:SS,mmm` and reads both `.` and `,`.
  - Wave 15 pack B (`transcript_text_formats.rs`, 7 tests): YouTube
    Transcript, YouTube Transcript one line, Whisper Raw, Whisper Raw 2.
  - Wave 15 pack C (`timeline_edl_formats.rs`, 23 tests): Timeline
    ascii/footage/mvt, DaVinci Resolve Marker EDL, EDL, QubeMasterPro Import,
    MediaTransData, Image Logic Autocaption, Kanopy Html, MacSub, Karaoke CDG
    Creator text, Ultech 1.30 Caption.
  - Wave 15 pack E2 (`legacy_misc_formats_e2.rs`, 20 tests):
    FinalDraftTemplate2, VideoCdDat, SamiModern, SamiAvDicPlayer, Idx,
    Smil30.
- `media-pipeline`: playback transport (`0f515f0`, 9 tests) with sink
  pre-checks and clock re-anchor.
- `subtitle-engine`: C# `SubtitleSortCriteria` and `Document::sort` as one
  undo step (`81a4f7e`, 15 tests), localized desktop Sort by start command,
  `validation_cost` release example, and spacing-validation sort skip.
- `ai-orchestrator`: gated OCR and TTS invoker paths and combined workspace
  pipelines (`fb3e58f`, 11 tests); ASR stage and `asr_translation_pipeline`
  (`50e8c6d`).
- `desktop`: speech panel (`b616a86`, 8 tests) for local
  whisper.cpp/piper/espeak-ng with word alignment, gap-based cue splitting,
  undoable cue insert/replace and panel mutual exclusion; accessibility module
  `a11y.rs` (14 tests) with panel-state and Escape-dismissal helpers
  (`10812e2`, `4ee1fd3`).
- Format fixes: frame-rate-aware constructors for AdobeEncore/AvidCaption/
  Spruce/JacoSub (`9d09c5a`, D-048/D-051); EBU-TT metadata and Netflix
  style/text fallbacks (`5b9602c`, D-052/D-060); dialog extensions for new
  formats (`aya`, `chk`, `gst`).
- Capability matrix regenerated: **319 registrations (299 text, 20 binary),
  282 writable, 37 read-only**, covering **317 distinct C# identifiers of 429
  (112 remain; the two pre-existing duplicates remain Netflix Timed Text and
  Scenarist Closed Captions Drop Frame)**.

#### Rejected

- Wave 15 pack D (14 formats: AbcIViewer, AdobeAfterEffectsFTME, Eeg708,
  Grid608, GpacTtxt, Dost, Drtic, Fte, Footage, PE2, TSB4, Ted20, WinCaps32,
  ZeroG) was not merged: stubs, a TODO TSB4 loader returning `LoadFailed`,
  failed serializers, mis-modeled Drtic and no-op tests.

#### Limits

- Wave 14/15 integration verification at `afaf8fa` on
  `engineering/wave12-integration`: fmt, workspace clippy `-D warnings` and
  rustdoc `-D warnings` clean; `cargo test --workspace --offline` 2394 passed
  / 0 failed / 0 ignored over 65 result lines; strict media-ocr-equivalent
  2319 passed / 0 failed / 0 ignored over 61 lines with no skip;
  `subtitle-formats` 1442 tests; desktop 268; CLI 39; `cargo audit` exit 0
  with 2 allowed warnings; `cargo deny check` exit 0; gitleaks 389 commits /
  10.33 MB no leaks. Remote draft PR #43 head `c3cc6a6` passes CI
  `50628542062` 13/13; `afaf8fa` was pushed with docs at `e804fd0`; hosted CI `50671632258` 13/13, Security `50671978368` 5/5, Fuzz `50671984727` and Release `50671994762` 6/6 are green. No merge to
  `main`, no tag. Real whisper.cpp/piper/espeak-ng binaries remain absent;
  the desktop still has no play path or audio output (D-018).

### Wave 13 — SCC roll-up, transcript formats, playback frame streaming, CLI edit/repair — 2026-12-19

#### Added

- `subtitle-formats`: `aws_transcribe_json` (`AWS Transcribe`, `.json`) and
  `cc_extractor_timed_transcript` (`CCExtractor Timed Transcript`, `.ttxt`),
  registered at the registry tails, seven unit tests each. The AWS module
  parses JSON with a dependency-free parser; the CCExtractor module merges
  consecutive same-timestamp lines into one paragraph, writes `POP` and
  skips malformed lines.
- `subtitle-formats`: SCC roll-up caption loading — the CEA-608 roll-up
  commands (`9425`/`9426`/`94a7`, `9427` parity form) and carriage return
  assemble the visible rolling window (2/3/4 rows) into timed cues; a
  pragmatic subset rather than a full state machine, and the writer stays
  pop-on only (three tests; D-046 updated).
- `video-engine` / `media-pipeline`: RGBA frame streaming —
  `decode_frame_stream` and `decode_frame_stream_with` decode media through
  the installed ffmpeg to raw RGBA frames with `showinfo` presentation
  timestamps into the bounded `FrameQueue` (backpressure, cancellation,
  generation change stops the stream); nine playback tests including a real
  ffmpeg decode and the source-width cap; matching sink/stream plumbing in
  `media-pipeline`.
- `subtitle-edit-cli`: `edit` (`--casing normal|upper|lower|title`,
  `--shift-ms`, `-o/--output`, `--to`, `--force`) and `repair`
  (`-o/--output`, `--to`, `--force`, `--check`) subcommands with unit and
  integration tests. The stdlib benchmark harness covers
  info/edit/repair/convert at 100/1,000/10,000 cues with a median threshold;
  thin LTO is in the release profile and a `benchmark` CI job publishes
  metrics.
- `model-manager`: HTTPS range downloads are verified against an embedded
  test CA and a loopback rustls range server, including refusal of the
  untrusted certificate; production validation is unchanged.
- Capability matrix regenerated: **152 registrations (139 text, 13 binary),
  144 writable, 8 read-only**, covering **150 distinct C# identifiers of 429
  (279 remain; the two pre-existing duplicates are Netflix Timed Text and
  Scenarist Closed Captions Drop Frame)**.

#### Changed

- EBU STL detection rejects 1,024-byte header-only files as the C# detector
  does, while direct loading still reads them (one test updated/replaced;
  D-047 updated).
- Desktop dialog filters offer `.ttxt` for CCExtractor Timed Transcript.

#### Security

- `.gitleaks.toml` allowlists the synthetic loopback-only TLS test key
  fixture by exact path; gitleaks scans 352 commits / 8.44 MB with no leaks.

#### Limits

- Wave 13 integration verification at `6db464c` on
  `engineering/wave12-integration`: fmt, workspace clippy `-D warnings` and
  rustdoc `-D warnings` clean; `cargo test --workspace --locked` 1890 passed /
  0 failed / 0 ignored over 65 result lines; strict media-ocr-equivalent 1816
  passed / 0 failed / 0 ignored over 61 lines with no skip;
  `subtitle-formats` 1033 tests; `cargo audit` exit 0 with 2 allowed warnings;
  `cargo deny check` exit 0. Pushed as draft PR #43; hosted runs at `6db464c`:
  CI `50511684488` 13/13 green, Security `50511692724` 5/5 green (audit,
  gitleaks, sbom, deny, CodeQL), Fuzz `50511699137` green, Release `50511705361`
  green (four builds, SBOM, dry-run publish skipped). No merge to `main`, no
  tag.

### Wave 12 — 21 format modules, desktop batch/RTL, keyframe sweep, benchmarks and user guide — 2026-12-19

#### Added

- `subtitle-formats`: 56 new registrations in 21 new modules, merged from
  19 format branches; each module header records its C# reference and any
  deliberate difference:
  - `misc_p2_formats` — `AQTitle`, `BDN Xml`, `Bilibili json`, `Caraoke Xml`
    (13 tests);
  - `dvd_subtitle` — `DVDSubtitle`, `DVD Subtitle System`, `DV Subtitle`
    (17 tests);
  - `dvd_studio_pro` — the five `DVD Studio Pro` variants (`.stl`, text)
    (11 tests);
  - `swift_text` — `Swift text`, `Swift text line#`,
    `Swift text line# +dur`, `Swift Interchange File V2` (21 tests);
  - `capmaker_captionate` — `CapMaker Plus` (binary `.cap`), `Captionate`,
    `Captionate MS` (26 tests);
  - `edius_markers` — `Edius 4 Frames`, `Edius 4 Ms` and the four Edius
    Marker List 2/3 frames/ms formats (19 tests);
  - `cheetah` — `Cheetah Caption`, `Cheetah Caption Old` (binary `.cap`) and
    `Cheetah Caption ASC` (22 tests);
  - `maccaption_nci` — `MacCaption 1.0`, `NCI Caption` (binary read-only)
    and `NCI Timed Roll Up Captions` (24 tests);
  - `f4_text` — `F4 Text`, `F4 Rich Text Format`, `F4 Xml` (18 tests);
  - `elr_studio` — `ELR Studio print` and `ELRStudio Closed Caption`
    (read-only) (12 tests);
  - `rhozet_harmonic` — `Rhozet Harmonic` and `Rhozet Harmonic Image`
    (14 tests);
  - `eztitles` — `EZT XML` and `EZTitles binary` (read-only, one of the 13
    binary registrations) (21 tests);
  - `dfxp_ismt` — `DFXP Basic` and `HBO GO` (read-only `.ismt`) (12 tests);
  - `dcinema_xml` — `D-Cinema interop` and SMPTE 2007/2010/2014
    (28 tests);
  - `cavena890` — `Cavena 890` (binary `.890`) (11 tests);
  - `itunes_timed_text` — `iTunes Timed Text` (`.itt`) (7 tests);
  - `lrc_variants` — `LRC Lyrics ms` and `LRC Lyrics, no end time`
    (9 tests);
  - `softni` — `SoftNi sub` and `SoftNi colon sub` (8 tests);
  - `tmpegenc_xml` — `TMPGEnc VME` (`.xsubtitle`, 8 tests);
  - `smpte_tt2052` — `SMPTE-TT 2052` (6 tests);
  - `rtf_legacy` — `RTF 1` and `RTF 2` (10 tests).
  Total: 317 new module tests; 13 binary and 137 text registrations ship
  after the wave.
- Capability matrix regenerated: **150 registrations (137 text, 13 binary),
  142 writable, 8 read-only**, covering **148 distinct C# identifiers of 429
  (281 remain)**. The eight read-only registrations are Adobe Premiere
  PrProj Xml, ELRStudio Closed Caption, EZTitles binary, Final Cut Pro
  Image, HBO GO, NCI Caption, `spt` and `sptx`.
- `apps/desktop`: batch converter panel (`apps/desktop/src/batch.rs`,
  16 tests) — add files and an output directory, convert to one chosen
  format or keep each file's extension, refuse collisions and missing
  inputs, skip existing outputs unless overwrite is enabled, write each
  output atomically and report one outcome per file plus a total. Batch
  defaults (output directory, target, overwrite) persist in
  `preferences.json`. New default shortcuts: Batch converter `Cmd/Ctrl+B`,
  Preferences `Alt+P`, Close panel `Cmd/Ctrl+W`.
- `apps/desktop` + `ui-components`: RTL layout wiring — `direction()`
  follows the persisted UI language, grid windows and rows are ordered by
  `row_order`/`logical_index_at`, controls resolve side with
  `aligns_right`, and a bare `Escape` dismisses the topmost panel
  (`is_dismiss_key`). The English layout is unchanged. Both catalogues now
  carry **537 message IDs per language**.
- `video-engine`: bounded keyframe sweep — `sweep_keyframe_times`,
  `SweepBounds` and `MAX_SWEEP_PROPOSALS = 500` propose ascending cue
  starts from an already-listed keyframe list with optional half-open
  window, minimum separation and proposal cap; malformed times are skipped
  and unusable bounds return typed errors. The desktop exposes Propose /
  Accept / Dismiss in the media panel; accepting inserts empty-text cues as
  one undo step, a stale sweep (media changed) is refused, and no frame is
  extracted during the sweep.
- Benchmarks: `scripts/benchmark_cli.py` (stdlib-only harness) and
  `AUDIT/BENCHMARK_RESULTS.md` with measured `info` and `convert` runs at
  100/1,000/10,000 cues (5 runs each) on commit `37675b2`.
- Documentation: `docs/USER_GUIDE.md` — desktop workflow, side panels,
  preferences and on-disk files, localisation/RTL, shortcuts, CLI commands,
  supported-format counts and troubleshooting.

#### Fixed

- `crates/subtitle-formats/src/swift_text.rs`: durations are quantized to
  the declared frame clock, `SwiftText` writes `TotalSeconds`,
  `SwiftTextLineNOAndDur` and `SwiftInterchange2` keep seconds within 0–59,
  cue blocks are separated by a blank line, and `# ALIGN`/`# ROW` lines are
  written separately with paragraphs flushed and reset on load; two
  round-trip tests added (21 tests total).
- Registry-wide round-trip test (`crates/testing/tests/registry_round_trip.rs`)
  now documents format-inherent exceptions instead of weakening format
  readers/writers: `READ_ONLY_*`, `LEGACY_TEXT_MAPPING_FORMATS` (the
  `DvSubtitle` ASCII-to-Serbian-Latin chain matching the C# reader),
  `END_TIME_ONLY_FORMATS` (the F4 family stores only end times) and
  `DETECTOR_SIZE_MINIMUM_FORMATS` (Cheetah Caption's 200-byte `IsMine`
  floor, asserted against its `EA 22` header). Hard-coded "last registry
  entry" tests were relaxed to relative-order assertions because new
  formats append at the registry tail.

#### Limits

- Wave 12 integration verification is local on
  `engineering/wave12-integration` at `e22c2eb`: fmt, workspace clippy
  `-D warnings` and rustdoc `-D warnings` clean; `cargo test --workspace
  --locked` 1847 passed / 0 failed / 0 ignored over 65 result lines; strict
  media-ocr-equivalent 1773 passed / 0 failed / 0 ignored over 61 lines
  with no skip; `subtitle-formats` 1016 tests (975 unit + 2 capability
  matrix + 11 fixture parity + 28 SCC parity); `cargo audit --file
  Cargo.lock` exit 0 with the same 2 allowed warnings (`ttf-parser`
  RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253), `cargo deny check`
  exit 0, gitleaks 343 commits / 8.23 MB no leaks. The branch is local, not
  pushed; no merge to `main` and no tag.

### Wave 11 — CSV/TSV, chapter text formats and Sony DVD Architect variants — 2026-12-19

#### Added

- `subtitle-formats`: CSV family in
  `crates/subtitle-formats/src/csv_family.rs` — `Csv`, `Csv2`, `Csv3`, `Csv4`,
  `Csv5`, `Csv DaVinci`, `Csv Excel` and `Csv Nuendo` (`.csv`, 45 tests) — and
  the TSV pair `Tsv1` and `Tsv2` in `crates/subtitle-formats/src/tsv.rs`
  (`.tsv`, 16 tests), merged at `45dcf76` from `76abfc0`. Module headers
  document the deliberate differences from the C# readers and writers.
- `subtitle-formats`: chapter text formats in
  `crates/subtitle-formats/src/chapter_text_formats.rs` — `AudacityLabels`
  (`.txt`), `FfmpegMetadataChapters` (`.ffmeta`) and `OgmChapters` (`.txt`,
  25 tests), merged at `9dbcd12` from `75371c6`.
- `subtitle-formats`: the five remaining Sony DVD Architect variants
  `SonyDvdArchitectExplicitDuration`, `SonyDvdArchitectTabs`,
  `SonyDvdArchitectWithLineNumbers`, `SonyDvdArchitectLineAndDuration` and
  `SonyDvdArchitectLineDurationLength` join `SonyDvdArchitect` (`.sub`/`.txt`,
  29 tests), merged at `df5e89a` from `f5b45b0`.
- Capability matrix regenerated: 94 registrations (87 text, 7 binary), 90
  writable, 4 read-only, covering 92 distinct C# identifiers of 429 (337
  remain; the two duplicate identifiers are pre-existing — Netflix Timed Text
  and Scenarist Closed Captions Drop Frame).

#### Fixed

- Registry order now registers the CSV family and TSV formats before the
  chapter text formats, so `AudacityLabels` no longer claims integer
  tab-separated rows such as `Tsv2`'s sample; `the_registry_lists_the_shipped_formats`
  carries the new order.
- Desktop open/save dialog filter now offers `.tsv` and `.ffmeta`
  (`DIALOG_SUBTITLE_EXTENSIONS`); `the_dialogs_offer_every_extension_the_registry_answers_for`
  requires every registered extension.

#### Limits

- Wave 11 integration verification is local on `engineering/wave11-integration`
  at `45dcf76`: fmt, workspace clippy `-D warnings` and rustdoc `-D warnings`
  clean; `cargo test --workspace --locked` 1484 passed / 0 failed / 0 ignored
  over 65 result lines; strict media-ocr-equivalent 1410 passed / 0 failed / 0
  ignored over 61 lines with no skip; `cargo audit` exit 0 with 2 allowed
  warnings (`ttf-parser` RUSTSEC-2026-0192, `lru 0.16.4` RUSTSEC-2026-0253),
  `cargo deny check` exit 0, gitleaks 308 commits / 7.07 MB no leaks. The
  branch is local, not yet pushed; the separate playback slice is draft PR #42
  at `62761e4` and is not part of this integration branch.

### Wave 10 — DVB Teletext and desktop localization — 2026-12-18

#### Added

- `subtitle-formats`: DVB Teletext reader and writer in
  `crates/subtitle-formats/src/dvb_teletext/` (`hamming`, `tables`,
  `tables_data`, `teletext`, `parser`, `writer`), registered as `DvbTeletext`
  with the name `DVB Teletext` and the `.dvbttx` extension, readable and
  writable. Three fixtures cover X/26 enhancements and X/28 colour-map and
  national-option pages.
- Capability matrix regenerated: 76 registrations (69 text, 7 binary), 72
  writable, 4 read-only, covering 74 of 429 C# identifiers (355 remain).
- Desktop localization (W10-02, merged at `0b2ce33` from `7a07ba2`):
  `crates/ui-components/src/locale.rs` grows from 429 to 478 message IDs per
  language (49 new); all desktop panels and the status/error boundaries are
  wired through the localization helpers, and the language switch persists in
  preferences.

#### Fixed

- Desktop open/save dialog filter now offers `.dvbttx` (`221d2f7`); the full
  workspace test caught its absence from `DIALOG_SUBTITLE_EXTENSIONS`.

#### Limits

- Wave 10 verification is local on the integration branch after `221d2f7`:
  fmt, workspace clippy `-D warnings` and rustdoc `-D warnings` clean;
  `cargo test --workspace --locked` 1375 passed / 0 failed / 0 ignored over 65
  result lines; strict media-ocr-equivalent 1301 passed / 0 failed / 0 ignored
  over 61 lines with no skip; `cargo audit` exit 0 with 2 allowed warnings,
  `cargo deny check` exit 0, gitleaks no leaks. Draft PR #35 is open; hosted
  at `0eacbcc`, CI `50382251883` is 12/12 green, Security `50382444113` 5/5,
  Fuzz `50382457550` green, and Release dry run `50382473724` green after a
  rerun (first `aarch64-apple-darwin` attempt was cancelled before steps while
  no runner was assigned).

### Wave 9 — audio drift correction — 2026-12-18

#### Added

- `audio-engine`: two-point linear drift measurement with `detect_drift`,
  `detect_drift_cancellable`, `analyze_drift_waveform` and
  `_cancellable`. The early and late cue halves are searched independently
  for their own best shift with the shared speech mask, guard and lift rules;
  each half needs two cues and 5 s of cue time, and the linear model is
  suggested only when both halves have a clear peak, the anchor drift is at
  least 100 ms and linear coverage beats the best constant offset by at least
  2% of compared cue time. `DriftAnalysis::offset_at_ms` and
  `offsets_for_span` interpolate between anchors and clamp outside them.
- Desktop media panel: "Measure drift" and "Correct drift" apply the linear
  model in one undo step through `Document::shift_drift`, which is
  all-or-nothing for the supported range and start-before-end. Timing-change
  fingerprints refuse stale suggestions, cancellation stops the run, and a
  new document or media file clears it. Sync and drift action buttons share
  one row above every result so applying a suggestion cannot move another
  button under a double-click.

#### Fixed

- `audio-engine` blocking `PcmQueue::push` and `pop` now stop when `Cancel`
  is set. This was the root cause of the hosted `media-ocr` hang in the PCM
  decoder cancellation test (D-095).
- `video-engine` blocking `FrameQueue::push` and `pop` now stop when `Cancel`
  is set. This was the root cause of the hosted Windows and macOS `test` job
  hangs in the fake frame decoder cancellation test (D-096).

### Wave 8 integration — 2026-12-18

#### Added

- `subtitle-formats`: Timed Text IMSC 1.1 and IMSC Rosetta, plus the Timed
  Text draft registrations; matrix regenerated to 75 registrations (69 text,
  6 binary), 73 of 429 C# identifiers.
- Local speech engines: whisper.cpp-compatible ASR runtime runner with a JSON
  transcript scanner and VAD, acoustic-change diarization, and a
  piper/espeak-ng TTS adapter, each fake-tool tested only.
- Playback engine types in `audio-engine`/`video-engine` (clock, PCM/frame
  queues, generations, sink traits) with fake sinks; ffmpeg children are
  killed by process group on cancel or a stale generation.
- Desktop localization: 385-id English/Arabic catalogue with RTL helpers;
  shell, toolbar, recent/search, issues, grid, editor, status bar, window and
  dialog titles, and panel headers now resolve through it.

#### Fixed

- CI `media-ocr` now installs `tesseract-ocr-ara` and asserts both `eng` and
  `ara` are present before running: the wave-8 Arabic and mixed-script OCR
  fixtures panic under `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` when
  `ara.traineddata` is absent (hosted run 50195411667, exit 101).
- Restored three cross-platform fixes the wave-8 fork predated: `#[cfg(unix)]`
  gates for the asr test `File` import and tts `read_output`, text-busy
  retries in the fake whisper/piper tests, and the media-ocr strict run now
  excludes asr-engine/tts-engine and publishes their skips in a separate step.
- Arabic/bidi OCR cleanup, language checks and process-group deadline kill in
  `ocr-engine`.

#### Limits

- Real whisper-cli/piper/espeak-ng binaries and real audio device output are
  unverified; the desktop media panel has no playback transport yet.
- The AI, preferences, OCR and media panel bodies are still English.
- The wave-8 benchmark harness was rejected: it timed sub-millisecond CLI
  startup on 3-cue fixtures and marked rows unavailable.

### Subtitle comparison — 2026-12-17

#### Added

- `subtitle-engine::compare` ports the comparison core of the C#
  `Features/Files/Compare/` feature (`CompareAligner.cs` and the counting and
  row-classification half of `CompareViewModel.cs`). Lines anchor on unique
  text (weight 2) and unique start/end timing (weight 1) through a Fenwick-tree
  heaviest increasing chain, as patience diff; the stretches between anchors
  run a scored dynamic program (Dice over letter bigrams squared, interval
  overlap timing similarity, gap -1.0, pair weight 3.0, offset 1.5) capped at
  250,000 cells, above which time-overlap pairing takes over. `compare`
  returns the aligned rows, per-cell difference flags, row kinds
  (`same`/`changed`/`number-only`/`only-left`/`only-right`), sync-point flags,
  difference counts and the C# word statistics
  (`GetTotalAndChangedWords`/`GetChangesAdvanced`). 14 module tests cover
  identical, inserted, typo-paired and repeated-text timing-anchor documents,
  timing-only changes, visual filters, ignore-numbering/whitespace/formatting,
  time tolerance, empty sides, sync-point ordering and crossing, the
  250,000-cell fallback and word statistics.
- `subtitle-edit-cli compare LEFT RIGHT` prints one line per aligned row with
  its kind and differing cells, then the aligned/difference/text-difference
  totals and changed-word count, or `--json` for the row data and counts.
  Options: `--ignore-whitespace`, `--ignore-formatting`, `--ignore-numbering`,
  `--ignore-time-ms MS`, `--show all|differences|text`, `--letters` and
  `--json`. Three library tests and three spawned-binary tests cover the
  report, JSON, whitespace/show filters and a missing file. The exit code is 0
  when the comparison completes; differences are reported in the output.

#### Limits

- The C# compare window itself is not ported: no in-cell character
  highlighting (`TextDiffHighlighter`), no merge actions and no cue-id sync
  point picker (the engine `align`/`compare` functions accept sync-point index
  pairs, the CLI does not expose them).
- The C# `UseTimeFormatHHMMSSFF` display-equality mode is not modelled; times
  compare as milliseconds with the C# 0.1 ms tolerance. Formatting removal
  uses the workspace's `remove_ssa_tags`/`strip_html_tags`, which drops any
  `<...>` sequence where C# `HtmlUtil.RemoveHtmlTags` keeps a `<` that does not
  start a known tag. Where one side is empty the C# view returns early with
  zero differences; this port still aligns the other side and reports every
  cue as a one-file-only row.

### SCC CEA-608 styling and drop-frame parity — 2026-12-17

#### Fixed

- Scenarist Closed Captions (`.scc`) pop-on support now matches the C#
  `ScenaristClosedCaptions` markup model: the reader rebuilds foreground
  colour, italic and alignment tags from the C# style table and PAC row/PAC
  italic rules, runs the C# `FixInvalidItalicTags` cleanup, and rejects rows
  without a PAC that decode past 32 columns as raw CEA-608 data. The writer
  emits mid-row colour/italic codes, centered PACs, extended-character
  fallbacks, the C# transliterations and drops HTML/SSA tags instead of
  encoding them as text; adjacent cues now leave the C# default 24 ms
  `MinimumMillisecondsBetweenLines` gap. The drop-frame format now claims `;`
  labels and applies 29.97 drop-frame arithmetic with skipped frames `00`/`01`
  refused at non-tenth minutes, while the non-drop reader accepts `:`, `,` at
  30 fps and refuses `;`. A 28-test C#-derived parity suite (plus the 77 SCC
  unit tests) covers timing, redundancy, PAC breaks, raw-data rejection,
  styles, colours, alignment, music notes and drop-frame labels.
- Deliberate limits remain documented in `scc.rs`: roll-up captions
  (`9425`/`9426`/`9427`) are not assembled; text over four 32-column lines or
  an unencodable character is refused rather than C#-truncated or turned into
  a space; the writer clocks are fixed 30 fps/29.97 rather than configurable;
  a never-cleared last caption still gets a two-second end (D-046).

### Machine-readable format capability matrix — 2026-12-15

#### Added

- `cargo run -p subtitle-formats --example capability_matrix` prints every
  registration the two registries ship as stable JSON: name, extensions, kind
  (`text` or `binary`), whether the writer accepts a two-cue sample, the writer
  a save by extension resolves to when it is a different registration, and
  `read_only`. The rows are sorted by name and then by kind, so a registration
  added, removed or renamed is a one-row diff. Its real output is committed as
  `AUDIT/FORMAT_CAPABILITY_MATRIX.json`, measuring 67 registrations (63 text,
  4 binary), 63 writable and 4 read-only after the Matroska chapter
  registration below is included.
- `crates/subtitle-formats/tests/capability_matrix.rs` parses the committed
  JSON and rebuilds the same matrix from `FormatRegistry::all()` and
  `BinaryFormatRegistry::all()`, comparing name, extensions, kind, writability,
  writer identity, row order and every count field by field. A matrix that was
  never regenerated, a renamed registration, a changed extension, a writer that
  starts or stops answering, a re-ordered or an extra row each fail the suite.

#### Limits

- `writable` is measured on one sample subtitle — the two cues the
  cross-registry round-trip test already uses — and on an empty one, which
  agree. It is not a claim that every document a format can hold round-trips,
  and it does not measure the fidelity of what a writer emits; the
  round-trip test in `crates/testing` asserts cue survival per format. The
  matrix carries the extensions the registries themselves report, so the
  `.ssa`/`.dfxp` save aliases the applications accept are not in it, and no
  format behaviour beyond registration identity, extension, kind and that one
  write attempt is claimed.

### Matroska chapter XML — 2026-12-15

#### Added

- `subtitle_formats::matroska_chapters` reads and writes the chapter document
  `mkvmerge --chapters` accepts and `mkvextract` writes. A chapter is a point,
  not a cue: the reader gives each chapter the next chapter's start as its end
  and the last one four seconds, exactly as the C# `ChapterHelper` does. It
  reads the first `ChapterDisplay` title and ignores `ChapterTimeEnd`, UIDs and
  language metadata, as the C# reader does. The writer emits sequential atom
  UIDs, `HH:MM:SS.mmm000000` starts, escaped titles and `und`, and flattens
  nested atoms as the C# `ToText` does. `MatroskaChaptersXml` is registered
  after the existing XML writers, so `.xml` Save-As still resolves to EBU-TT-D
  while the format's own name selects the chapter writer.
- The parser is a bounded XML subset: 16 MiB, 256 nesting levels, 200,000
  elements and 100,000 chapter atoms, with matching-tag validation, XML entity
  decoding, DTDs and external entities refused, and a required `Chapters` root.
  The C# `XmlDocument` is more permissive; this is deliberate hardening, not a
  second dialect.

#### Limits

- `ChapterTimeEnd` is never authoritative; derived ends are the C# rule, not a
  reading of the document. Nested atoms are flattened on write, and the writer
  does not preserve display languages, UIDs or edition metadata beyond `und`
  and `EditionUID>1`.

### External-tool tests fail instead of skipping — 2026-12-15

#### Changed

- `test-support` adds `external_tool_unavailable()`. By default it prints the
  same `skipping the ...` line developers already see; with
  `SUBTITLE_RUST_REQUIRE_EXTERNAL_TOOLS=1` it panics with the reason. All 28
  media, OCR, video and audio skip sites use it, including capability failures
  such as a missing mpeg4 encoder. The `media-ocr` CI job sets the variable, so
  a missing ffmpeg, ffprobe or Tesseract fails the test itself rather than
  removing coverage from a green job. The existing log grep remains for the
  desktop tests.
- The real Tesseract integration test printed uppercase `SKIP`, which the log
  grep could not see. It now uses the guarded lowercase phrase.

### Wave 6 — Audio-driven global sync — 2026-12-14

#### Added

- `audio_engine::detect_sync_offset` and `_cancellable` decode a media file's
  audio through the existing bounded ffmpeg waveform path and return one
  constant shift, from -30 s to +30 s in waveform-bucket steps, that puts the
  most cue time on detected speech. The ffmpeg decoder supplies 10 ms buckets;
  a caller-built waveform uses its own width, floored at 1 ms and capped at
  5,000,000 buckets. `analyze_sync_waveform` and `_cancellable` run the
  same analysis on a waveform the caller already holds, so the desktop panel
  does not decode the file twice. Nothing is written to the subtitle: the
  result carries the offset plus coverage, baseline, margin, compared/ignored
  cue counts, detected speech duration, analysed audio duration and the
  decoder's truncation flag.
- The speech mask adapts to the file: the quiet fifth percentile is the floor,
  the loud ninety-ninth is the signal level, buckets above a threshold between
  them are active, gaps of 150 ms or less are closed and then runs shorter than
  50 ms are dropped. Scoring uses a prefix sum over active buckets and counts
  out-of-audio cue time as silence, so a shift cannot win by pushing cues past
  the end. At most 5,000 cues are compared. The analysis refuses with typed
  errors when there is no audio, no speech/silence contrast, fewer than two
  timed cues, less than five seconds of cue time or no clearly unique peak; it
  reports a document whose cues all lie outside the decoded audio separately,
  and it reports cancellation instead of returning a partial suggestion. The
  ten-percent uniqueness margin is required over the best shift more than
  500 ms away and is capped at the sum of each cue's attainable loss, so a long
  document with one short cue is not refused for a margin it cannot produce. The
  pure analysis also refuses a caller-built waveform whose bucket is finer than
  1 ms, which holds more than 5,000,000 buckets or which is too coarse to leave
  a lag outside the 500 ms guard, so the ±30 s search cannot be turned into an
  unbounded allocation.
- The desktop media panel gains "Sync from audio": it starts the analysis on
  the blocking pool over a cloned document and the media's already decoded
  waveform (or decodes it in the task when absent), disables the button while
  it runs, offers Cancel, drops a stale generation, and shows the suggested
  shift with coverage, baseline and margin. "Shift all cues" applies the
  offset through `Document::shift_all_timing`, which is one undo snapshot and
  all-or-nothing; a zero offset takes no snapshot. Every cue's start and end are
  fingerprinted
  when the analysis starts and compared both when the result arrives and when
  it is applied, so a timing edit made during the run is never overwritten.
  Opening a new document, opening a file, restoring a draft or opening another
  media file cancels the run and invalidates its result.

#### Verification

- 22 `audio-engine` sync tests, including positive, negative and zero offsets,
  uniform and silent signals, sparse periodic ambiguity, cues past the decoded
  audio, cues entirely before it, a cue straddling the end, truncation
  reporting, non-finite peaks, bucket sizes other than 10 ms, caller-built
  waveforms outside the analysis bounds, a coarse bucket with no lag outside
  the guard, a long-cue document and a 99-long-cue plus one-short-cue document
  whose fractional margin could never reach ten percent, the 5,000-cue cap with
  the strided percentile sample, pre-cancelled and mid-scoring cancellation,
  and a generated WAV decoded by ffmpeg that recovers a 1,500 ms shift. The
  desktop adds 15 app wiring tests and one offset-formatting test.

#### Limits

- This is a global-offset heuristic, not forced alignment: it does not correct
  drift, split or retime individual cues, or infer word timings. Its threshold
  can be dominated by loud music or effects, in which case it refuses rather
  than guesses only when the peak is not clear. A short loud block whose length
  matches the cue spans can outscore the real dialogue, and no coverage or
  margin guard can tell the content apart. Accuracy on real films has not been
  measured; the tests use synthetic bursts, one generated WAV and hand-checked
  long-cue and straddling fixtures.
- ffmpeg remains external and is reported by name when absent. Local ASR and
  TTS runtimes remain absent, and keyframe-driven cue discovery is unbuilt, so
  D-017 stays PARTIAL.

### Wave 5 — OCR at each cue's own time — 2026-12-14

#### Added

- `media_pipeline::ocr_embedded_subtitles` and its cancellable sibling probe a
  video once, sample a PNG at the midpoint of up to 500 eligible cues in
  document order, recognise it with the local
  Tesseract and replace only that cue's text. Cue numbers, times, styles and
  every other field are preserved; no time is inferred from the picture. The
  pass is capped at 500 cues, a 1,280-pixel sample width and 4,000 characters
  per cue; cues whose midpoint is outside the declared duration are skipped,
  empty reads clear the cue and are counted, cancellation leaves the document
  unchanged, and the document is written only after every sample succeeds.
  Typed `OcrTimelineError` values name an unreadable video, a Tesseract that
  cannot be found or fails on a frame, and a cancellation; text beyond the
  character cap is truncated at a character boundary.
- `video_engine::extract_frame_png` (plus `_with` and `_cancellable`) turns a
  timestamp into a complete PNG (signature and IEND) of at most 16 MiB, using
  the same `SUBTITLE_RUST_FFMPEG` seam as the rest of the media code. A
  truncated or non-PNG frame is a typed error.
- The desktop OCR panel gains "Read cues from video". It runs the pass off the
  UI thread over the loaded media and a cloned document, drops a result whose
  generation is stale, reports sampled/recognised/empty/skipped counts, and
  applies every changed cue text through one `Document::replace_texts` undo
  step. A cue whose text the user edits during the pass keeps the user's text;
  opening a new document, restoring a draft or opening a media file cancels the
  pass and invalidates its result. A failure or cancel leaves the document as
  it was.

#### Verification

- 17 `media-pipeline` tests, including a real ffmpeg 9.0.2 burn of two cues
  and a Tesseract 5.5.4 read-back; 2 desktop OCR wrapper tests and 6 app wiring
  tests. The workspace measures **956 passed, 0 failed, 0 ignored** over 62
  result lines, up from 934 at the `3748444` baseline; fmt, check and clippy
  `-D warnings` pass.

#### Limits

- ffmpeg, ffprobe and Tesseract are still external and reported by name when
  absent; no model or codec is bundled.
- The pass reads text that is already timed. It does not discover new cues,
  sync subtitles to speech, or sample keyframes, and local ASR/TTS runtimes
  remain absent (D-017 stays PARTIAL).

### Wave 1 — disclosure, destination and credential repairs — 2026-12-14

#### Security

- Cloud consent and the provider's data-handling disclosure are two separate
  decisions. The desktop translation path registered its entry as
  acknowledged on every run, which let a remote call through the privacy gate
  on the consent checkbox alone; the entry is now registered unacknowledged
  and marked acknowledged only from a decision the preferences store records
  with its provider identity and a policy version. A remote run without it is
  refused before a credential is resolved or a cue is sent, a changed endpoint
  or policy version asks again, and a local endpoint needs no disclosure
  (D-069).
- The offline switch applies the rule the settings and the original
  `OfflineMode.cs` document: it refuses a destination that leaves the machine
  and allows an in-process adapter or a verified loopback one. It previously
  refused every destination except in-process, so a local server was blocked
  with the default settings (D-070).
- The OS-keyring credential source is testable and complete: the store is a
  trait the OS keyring and an in-memory fake both implement, with add,
  update, retrieve, delete and availability as real operations, a missing
  entry distinguished from an unavailable store, no fallback to an
  environment variable, and the blocking read moved off the async executor.
  The duplicate `CredentialSource` impl that ignored the configured service
  name is gone. The AI panel names which source answers (D-071, D-067).

#### Fixed

- A model download whose source declares no length had no transfer ceiling.
  A stated length over the 8 GiB default is refused before a byte moves, a
  lengthless source is stopped mid-stream, a partial file past the ceiling is
  refused on resume, and the store refuses an over-ceiling model before a
  download starts (D-065).
- `FakeServer` and its request recorder shipped in the public API of
  `cloud-providers`. They move to a dev-dependency crate, `crates/test-support`,
  and the production API no longer carries them (D-066).
- ffprobe, ffmpeg and Tesseract work ran inside `Task::perform` futures,
  holding an async worker for the length of an external process. All four
  call sites now run on `spawn_blocking` (D-067).
- `Sptx` detection full-parsed every record to decide whether to claim a
  file. It reads the record head the reader scans for — at most 17 bytes —
  and a shape-passing file that fails to parse is reported as a load failure
  rather than as a format the reader declines (D-068).

#### Honesty

- Forced alignment reports `BackendUnavailable` instead of returning cue
  timings derived from a 300 ms-per-word constant. No aligner backend is
  registered in this build, so a transcript that has to be timed against the
  audio is refused rather than filled with numbers that look like alignment
  and were never measured; the line-layout helper stays available for the
  segments a backend provides (D-072).

#### Review follow-up

- The gate's loopback verification was a policy-wide boolean, so one verified
  host promoted every hostname a candidate offered. The pin now names the host
  it was made against, and a hostname is promoted only when the pin names that
  host (D-073).
- An endpoint whose scheme was not http or https was classified as an
  in-process adapter. It is now a destination nobody could follow, refused
  rather than assumed local (D-074).
- The AI panel offered the OS credential store while nothing in the
  application could store, rotate or remove a token. The panel now has a
  secure token field, Save and Remove, and a status line that names the
  account and never the token (D-075).
- `has_credential` contradicted `retrieve` for an empty secret; an
  over-ceiling download left a partial file that failed every resume; the
  disclosure could be carried by a flag no file recorded; and the disclosure
  regression test pointed at an external hostname. All four are fixed with
  tests (D-076, D-077, D-078, D-079).

### Wave 3 — container tracks, embedded subtitles, keyframes — 2026-12-14

#### Added

- The media file's tracks are visible and usable. `video_engine::tracks` lists
  every stream in a container with its index, kind, codec, language, title and
  shape, so a file carrying two audio languages and an Arabic subtitle track
  says so instead of exposing only its first video stream. A track is selected
  by kind and position, which is the index `-map` takes.
- An embedded subtitle track can be extracted beside the media file as text,
  with the codec converted when the output extension asks for a different one
  (an `mov_text` track extracted to `.srt` is transcoded to SubRip). The
  extraction never replaces the media it came from. A bitmap subtitle is
  refused rather than copied: reading it as text is OCR, and a copy of pixels
  named `.srt` would be a file the registry cannot read.
- The video's keyframe positions are listed, which is the file's own seek
  granularity; the media panel shows the count.
- The media panel shows the tracks with an Extract button for each subtitle
  track and the keyframe count beside the preview and timeline. The listing
  runs on the blocking pool like every other external process this shell
  starts, and a listing or extraction that arrives for a file no longer open
  is dropped.

### Wave 3 follow-up — media tracks on the command line — 2026-12-14

#### Added

- The CLI lists a media container's tracks (`streams`) and extracts an
  embedded subtitle track out of it as text (`extract --track N`), through
  the same engine the desktop panel uses. The codec is converted when the
  output extension asks for a different one, the output defaults to the
  input name with a `.track<index>.srt` suffix, and a track that is not a
  subtitle track is refused with its index and kind named. This makes the
  embedded-subtitle extraction the desktop gained in PR #8 usable in batch
  jobs, and it round-trips Arabic `mov_text` text to SubRip unchanged.
### Wave 3 follow-up — a superseded task kills the tool it started — 2026-12-14

#### Fixed

- A dropped or superseded desktop task stopped waiting for its child process
  but left it running: opening another media file, seeking again, starting
  another recognition or another export left ffmpeg or Tesseract working on
  output nobody would read. `core::Cancel` now carries each area's flag, every
  child-process wait loop in the video, audio-waveform and OCR engines polls
  it, and the child is killed and reaped on the way out. A flag that is
  already set refuses before a child is spawned, and an audio decode polls on
  its own thread so a quiet ffmpeg cannot hold a dead read. Each desktop task
  area holds the flag of the task it is running, so a new task cancels the one
  it supersedes; the track and keyframe listings, which start side by side when
  a file opens, carry their own flags so neither cancels the other (D-067).

### Wave 4 — integration, quality and the Final Cut Pro family — 2026-12-13

#### Added

- Final Cut Pro XML family (22 identifiers). `fcp_xmeml` reads and writes the
  xmeml v5 `generatoritem` document — frame counts in child elements, the
  `str`/`str1`/`str2`/`sourcetext`/`text` parameter fallbacks, the style value
  list — with the Test and Test2 variants; `fcp_fcpxml` carries the FCPXML
  1.2–1.14 family with the X, Name, Gap, Captions and chapter-marker shapes,
  rational media times, per-run styling and the future-version rule of 1.14.
  Final Cut Pro Image stays read-only, as its C# writer is a stub (D-063).
- OS-keyring credential storage (`KeyringCredentials`) behind the existing
  `CredentialSource` seam: a missing entry answers `CredentialMissing` and an
  unavailable store `CredentialUnavailable`, and the secret never reaches an
  error, a log or a `Debug` string (D-058). The desktop AI panel gained the
  source choice beside the consent.
- An independent security review of PR #4 with its findings integrated:
  the task adapters are no longer reachable from another crate, a remote
  endpoint that is not https is refused when its registry entry is built, and
  the settings' offline switch drives the translation gate (D-065–D-069 carry
  the remaining Low findings).

#### Fixed

- The desktop file dialogs offered fifteen extensions while the registry
  answered for twenty-two; a Premiere markers CSV, a SubUrbia JSON document,
  a YouTube timed text file, a JACOsub script, the two `spt` binaries and the
  new `.fcpxml` family could not be picked at all. One constant now feeds
  both lists, and a test walks the registry so an extension that ships
  without a filter entry fails here.
- PR #4's description cited a stale head, a stale test count and a stale
  remaining-work figure; it now records the measured ones, including the
  SonarCloud failure's diagnosis rather than a claim it was green.

### Format parity batch — 2026-12-13

#### Added

- Avid DVD (`.txt`): the `number start end` cue lines, the Sonic Scenarist
  bitmap exclusion and the `.dost` extension check.
- Avid location markers (`.txt`): the tab-separated marker list, and the C#
  `FixShortDisplayTimes` repair that gives a point marker a display time.
- Adobe Premiere Markers (`.csv`): the export header, tab-separated fields and
  drop-frame clocks.
- Adobe Premiere PrProj (`.xml`): the gzip-wrapped project XML's text clips.
  Read-only, as the C# `ToText` throws `NotImplementedException`.
- Softiture / DVD Studio Pro `spt` and `sptx` (`.spt`, `.sptx`): both binary
  records, their frame clocks at the C# default 23.976 rate and the italic
  flag. Read-only, because the C# writers never write record content (D-061).
- SubUrbia (`.json`): cues, comments and the document identifier, with the
  `<br />` line-break placeholder and the `\uXXXX` escapes the C# decoders
  accept (D-062).
- YouTube chapters (`.txt`): the description list's `[h:]mm:ss[sep]title`
  lines, including the optional hours group's backtracking and the zero entry
  the writer adds when the first cue is not at zero.
- YouTube timed text srv3 (`.ytt`): the `timedtext format="3"` document, its
  head pens, window positions and styles, and its timed `<s>` runs, with the
  quote-aware tag end the C# first-`>` search lacks.
- Netflix Timed Text (`.dfxp`) and Netflix IMSC 1.1 Japanese (`.xml`): both
  TTML profiles, their regions, spans, referential styling and ruby (D-060).

The workspace covers thirty-three format families over forty-five of the 429 C#
identifiers; 384 remain.

#### Changed

- The registry round-trip test now names the writers that refuse and the format
  that reads back one cue more than it was written, and compares a cue's
  visible text after the format's own alignment decoration is removed. An
  unlisted writer that starts refusing, or an unlisted format that changes its
  cue count, fails the assertion rather than being absorbed into it.
- Both Netflix readers are asked before the generic TTML handler, which would
  otherwise claim their namespace and drop the profile's styling, and after the
  EBU-TT readers, so a Save-As to `.xml` still writes EBU-TT-D.

#### Not delivered

- The Final Cut Pro XML family (24 identifiers) was in this batch and produced
  no module; D-063 carries it in the queue with its real size. The srv3 `.ytt`
  format did land, and the integration briefly dropped its registration while
  the module was still being written, which is D-064.

### Validation spacing and gap parity — 2026-12-13

#### Changed

- The spacing check measures a cue against the previous cue **in start-time
  order** rather than against its file-order neighbour. For a document that is
  already in order nothing changes; for a hand-edited file whose cues are out
  of order, the overlap now names the pair of cues a viewer actually sees
  instead of the pair the file order puts together.
- The short-gap repair walks the same order, so a gap the checks report is a
  gap the repair can reach.
- `ValidationRules::default().min_gap_ms` is the C# profile's 24 ms
  (`GeneralSettings.MinimumMillisecondsBetweenLines`) instead of 0. Documents
  the original editor flags as back-to-back cues are flagged here too, and the
  short-gap repair now runs without a threshold edit. A caller that wants the
  old silence sets the threshold to 0.

#### Limits

- The render cost of the checks is still unmeasured, and no fixer reorders a
  wrongly ordered document; the checks and the repairs read the sorted
  neighbour, but the document keeps the order it was read in (D-053).

The engine suite grows from 49 to 51 tests, with a case for the C# 24 ms
default and one for the sorted-order measurement; the desktop suite stays at
120, with its default-gap expectation updated.

### Validation spacing and gap parity — audit records — 2026-12-13

#### Documentation

- `AUDIT/CURRENT_STATE_REPORT.md`, `TECHNICAL_DEBT.md`, `UPDATED_ROADMAP.md`,
  `DEVELOPMENT_TOOLCHAIN.md`, `MODEL_AVAILABILITY.md`, `BENCHMARK_RESULTS.md`,
  `SECURITY_REVIEW.md` and `RELEASE_READINESS.md` are added, and
  `IMPLEMENTATION_STATUS.md`, `AGENT_TASK_REGISTRY.md`, `FEATURE_PARITY.md`,
  `DEFECT_REGISTER.md`, `CURRENT_STATE.md`, `UPDATED_ROADMAP.md` and `README.md`
  are reconciled at the head they describe. Two identifier corrections come out
  of reading the NVIDIA catalogue live: `z-ai/glm-5.3-flash` and
  `mistralai/mistral-large-4-1t-a52b` are the real spellings, and every
  unauthenticated inference call returns HTTP 401, so no hosted model is
  reported as working.

### Validation repairs — 2026-12-13

#### Added

- `subtitle-engine::repair` answers the findings the validator reports, porting
  the C# fix-common-errors rules the checks are named after: negative display
  times, overlapping display times, short display times (including the
  reading-speed case), long display times, short gaps against the configured
  minimum, empty lines at the top or bottom of a cue, doubled line breaks inside
  one, and cues whose visible text is empty.
- A repair no neighbouring cue leaves room for is reported unfixed with its
  reason, instead of forcing a change that would break another rule. The report
  names what was applied and what was not.
- The line-shape repair is this port's own: the longest line is split at the
  space nearest its middle, and a cue with more lines than the maximum keeps
  its first lines and joins the rest onto the last one. A cue whose text carries
  tags is left alone rather than losing its styling, because the repair works on
  the visible lines instead of porting the C# `AutoBreakLine`, which needs a
  language for dialog detection.
- The desktop's timing and text checks panel has a **Fix all** action. It
  repairs the document against the same rules the panel reports, recomputes the
  checks, renumbers after an empty cue is removed, and says in the status line
  how many findings were repaired and how many could not be.
  `Document::repair_issues` snapshots before it writes, so one undo restores the
  whole result, and a repair that changes nothing takes no snapshot.

#### Tests

- Twenty-one engine tests cover every ported branch: the negative-duration
  ladder and the boxed-in case, the overlap ladder including the unfixable pair,
  short and long durations, the reading-speed extension, the gap repair with and
  without a configured minimum, the long-line split and its unbreakable and
  tagged refusals, surplus-line merging, empty-line cleanup, empty-cue removal
  with its neighbour kept, comment cues untouched, Arabic text, idempotence and
  the cue numbers the report carries.
- Five desktop tests cover the panel action, a clean document, a document
  nothing can repair, the one-undo-step guarantee and the renumber.

The workspace suite grows from 653 to **678 tests** across 59 result lines; the
engine suite grows from 28 to **49 tests** and the desktop suite from 116 to
**120 tests**.

### Validation parity and router hardening — 2026-12-13

#### Added

- All eleven C# `TextLengthCalculator` strategies are ported to
  `subtitle-engine`, including the no-space, CJK, composition,
  no-space-or-punctuation and Arabic-diacritic families. The stored value is
  the C# class name, so a `preferences.json` written by either edition selects
  the same counter. The two CPS-only strategies count line length with the all
  characters rule and reading speed with their own rule, as the C# classes do.
- The desktop preferences panel persists and edits the character-count
  strategy, maximum characters per second, maximum line length, maximum lines,
  minimum and maximum duration, and minimum gap. Save refuses an out-of-range
  field with its name instead of clamping it; load repairs a malformed file.
  Live checks use the saved rules rather than fixed defaults.
- The validator is told whether the open document is ASSA/SSA. Only then does
  `ignore_assa_comment_blocks` remove a `{...}` comment; every other format
  keeps a literal brace block as visible text.

#### Fixed

- The AI router now enforces `call_timeout` on capability negotiation and on
  every provider call. A stalled negotiation or call becomes
  `FailureClass::Timeout` and cannot hang the walk.
- Retry sleeps use a bounded jitter in `[0.5, 1.5] × retry_backoff` instead of
  a fixed delay, so clients that failed together do not retry in lockstep. A
  zero base still disables the wait.

#### Tests

- Seven new engine tests pin every strategy, CJK half/full-width weights,
  composition counts, Arabic diacritics, standalone zero-width and BiDi
  controls, the ASSA-only brace comment rule and strategy-driven findings.
  Three router tests cover the jitter bounds and stalled negotiation and call
  timeouts. Desktop tests cover the persisted validation settings, strict
  panel parsing and ASSA recognition.

The workspace suite grows from 639 to **653 tests** across 59 result lines; the
desktop suite grows from 112 to **116 tests**.

### Desktop AI translation wave — 2026-12-13

#### Added

- The desktop has a real AI panel, not a placeholder. It translates the whole
  document or the selected cue through the OpenAI-compatible adapter and the
  privacy-gated invoker, one request per non-empty cue in document order.
  A loopback endpoint runs under Local Only; a remote endpoint needs the
  panel's explicit consent checkbox and the translation category opt-in.
- The endpoint, model, token variable *name*, source and target languages and
  consent flag persist in `preferences.json`. The token value is read from
  that environment variable at call time and is never stored, logged or
  written to the document.
- A run is capped at 200 non-empty cues of 20,000 characters each. A cue over
  the limit is refused rather than truncated. Nothing is applied unless every
  cue succeeds; a successful run replaces the texts as one undo step.
- Text the user edits while a run is in flight is never overwritten: each
  result is applied only when the cue still holds the text the run started
  from. Opening another document, making a new one or restoring a draft
  invalidates the run, and Cancel sets a stop flag that halts the loop before
  the next provider call. A stale generation cannot apply a late result.
- The token field may be left empty for a local server that needs no token.

#### Fixed

- The keyboard shortcut subscription captured `preferences` inside
  `Subscription::filter_map`. The iced 0.14 zero-sized-closure check turned
  that into a release-only `E0080` build failure, so CI `49144055728` and
  Release `49144093279` failed at `cd19f99` while debug tests passed. The
  bindings now travel through `Subscription::with` and the `filter_map`
  closure captures nothing.

#### Tests

- Eighteen desktop tests cover the loopback provider's request order and
  bearer header, empty-cue skipping, consent refusal before a socket opens,
  a missing token, endpoint and size validation, cancellation before the first
  request, whole-document and selected-cue application, edit-during-run
  protection, new-document invalidation, the one-undo batch, stale results and
  AI preference round-trip and repair.

The workspace suite grows from 621 to **639 tests** across 59 result lines; the
desktop suite from 94 to **112 tests**.

### Drag-and-drop, burn-in and preferences wave — 2026-12-13

#### Added

- Dropping a file on the window routes it the same way the matching dialog
  does: a subtitle opens in the editor, an image fills the OCR panel, and a
  video or audio file starts media analysis. A folder is refused with a
  reason.
- The media panel exports a hard-subtitled copy through ffmpeg's real
  `subtitles` filter. The document is written as SRT into a private temporary
  directory, the subtitle is copied under a neutral name so filter
  metacharacters in the real path cannot change the graph, and the workspace is
  removed whether the pass succeeds or fails. The source video is never
  replaced and the audio stream is copied.
- The preferences panel persists the theme, autosave interval and every
  command shortcut in `preferences.json` under the platform configuration
  directory. Save validates the whole panel before writing: each binding is
  one letter or digit with Cmd/Ctrl or Alt, no two actions may share a
  binding, and the interval is 10–3600 seconds. Load repairs unknown actions,
  invalid specs and out-of-range intervals. Restore defaults rewrites the file
  and the live theme. The shortcut subscription reads the saved set; `Cmd+Y`
  remains a redo alias.

#### Tests

- Twenty tests cover drop routing, a real dropped-document open, the export
  preconditions, a real burn that extracts a frame and counts rendered white
  text, shortcut parsing and matching, duplicate refusal, complete-panel
  validation, repair on load, JSON round-trip and corrupt-file fallback, and
  the panel save/refusal/reset paths.

The workspace suite grows from 601 to **621 tests** across 59 result lines;
the desktop suite from 76 to **94 tests**. The video-engine gains two burn
tests.

### Desktop OCR wave — 2026-12-13

#### Added

- The desktop has a real OCR panel over the installed Tesseract CLI: choose
  an image, set a language such as `eng` or `ara`, run inference as a
  background task, review the recognised text, then insert one cue per line
  at an entered start and duration, or replace the selected cue. A run in
  flight is invalidated when another image is chosen, so a stale result cannot
  appear under the new file.
- Inserting a batch is one undo step. Generated times are sanitised in
  `Document::insert_cues`; a negative or non-finite start becomes zero, an end
  before the start is raised, and the largest supported time caps the end.
- Recognised text is bounded at 500 lines, 2,000 characters per line, 4,000
  preview characters and 4,000 characters when replacing one cue. Multi-byte
  text is truncated on a character boundary.
- Thirteen tests cover reading order, sequential timing, hostile time fields,
  byte-safe truncation, the line cap, empty-language refusal, the app-level
  insert/replace/stale paths and a real Tesseract run over the committed PNG
  when the tool is installed.

The workspace suite grows from 588 to **601 tests** across 59 result lines;
the desktop suite from 63 to **76 tests**.

### Batch CLI wave — 2026-12-13

#### Added

- `subtitle-edit-cli convert` loads each input through the format registries
  (binary formats from bytes before text decoding) and writes the requested
  format. One input can name a file; a batch names a directory and each output
  takes the input stem. The plan is built before the first write, so a
  collision or a mismatched output extension fails the command without leaving
  a partial batch. Existing outputs need `--force`, and a failing file does not
  discard the good outputs beside it.
- `subtitle-edit-cli info` reports the detected format and extension, total
  and comment cue counts, first-to-last range, span and text encoding (or
  `binary` for Avid/EBU STL).
- `subtitle-edit-cli formats` now lists the binary readers as well as the text
  readers and states the split, instead of counting only the text registry.
- Writes go through a sibling temporary file and a rename, and inputs are
  capped at 64 MiB with a manual bounded read.
- Sixteen CLI tests cover name/extension/alias resolution, SRT and VTT
  round-trips, a binary Avid STL round-trip, overwrite safety, collisions,
  batch naming, extension checks, partial failure and the spawned binary.

The workspace suite grows from 572 to **588 tests** across 59 result lines.

### Media, OCR and format wave — 2026-12-13

#### Added

- `audio-engine` decodes a display waveform from a real media file by running
  the installed `ffmpeg` as a child process, resampling to 8 kHz mono f32 and
  keeping one peak per 10 ms bucket. The decode is bounded at twelve hours by
  default, drains stderr on its own thread, kills the child at the cap and
  reports a missing binary as `ToolNotFound` rather than an empty waveform.
  `Waveform::peaks_for_width` resamples to display columns by maximum, so a
  transient survives a narrow panel. Eleven tests include a generated PCM WAV
  decode and a truncation cap.
- `video-engine` probes the first video stream through `ffprobe` (dimensions,
  average frame rate, stream or container duration) and extracts a still frame
  through `ffmpeg` as raw RGBA at a requested width. Frame memory is capped at
  32 MiB and the frame is scaled down if the request would cross it. Eleven
  tests include a generated clip that is probed and decoded.
- The desktop media panel: open a video or audio file, show its dimensions,
  frame rate and duration, draw the waveform and cue starts on a canvas
  timeline, seek with a slider, and extract a still frame at the seek position
  or at the selected cue. Audio-only files get the same timeline and waveform
  without a frame. Analysis and frame extraction run as iced tasks; generation
  counters discard a result from an abandoned load or seek. A new end-to-end
  test generates a clip with picture and tone, analyses it through the panel
  module and extracts a frame. This test found and fixed a real cap defect:
  raw frames were being limited by the 256 KiB text-output cap, so a
  320x240 frame was truncated. Frame extraction now uses the 32 MiB frame
  budget, and the engine test extracts a full-size frame above 256 KiB.
- `ocr-engine` now runs a real local Tesseract through its command line. It
  validates language codes before they reach the argument list, reads image
  bytes through a 64 MiB cap, sends them over stdin (`tesseract - - tsv`),
  caps stdout at 16 MiB and stderr at 8 KiB, kills the child after 120 seconds,
  and parses TSV word rows into line-level regions with union boxes and mean
  confidence. The committed 720x180 PNG fixture is recognised by Tesseract
  5.5.4 as `SUBTITLERUST OCR`; the integration test asserts that text and
  skips cleanly when the binary or `eng.traineddata` is absent. Nineteen unit
  tests cover grouping, malformed and hostile TSV, language injection and the
  timeout path.
- Three format families: Scenarist (`.txt`, `hh:mm:ss:ff` cue lines at the C#
  default 23.976 rate, with the C# 24 ms end-time adjustment), Sony DVD
  Architect (`.sub`, `hh:mm:ss:cs` clock pairs, `|` line breaks and continuation
  lines), and the two early Timed Text drafts (`.xml`, namespaces 2006-04 and
  2006-10, `<br>`, italic spans, style references and XML entities). Detection
  is shape-based; the shared `.txt` and `.sub` extensions are ordered behind the
  specific readers. The four identifiers and three families bring the registry
  to 25 families covering 35 C# identifiers; the format crate now has 223 unit
  and 10 fixture-parity tests.

#### Limits

- There is no media playback engine, audio output, subtitle burn-in or
  keyframe extraction. The panel shows a still frame and a waveform only.
- Media decoding depends on the installed `ffmpeg`/`ffprobe` and their codecs;
  the binaries can be overridden with `SUBTITLE_RUST_FFMPEG` and
  `SUBTITLE_RUST_FFPROBE`. The waveform is display-resolution, not mastering
  audio.
- OCR assigns no times and does not read video frames; timing remains a
  separate pipeline. Only Tesseract TSV output is parsed, and languages must
  already be installed locally.
- Scenarist and Sony DVD Architect use their C# default frame/centisecond
  arithmetic rather than a project setting. The Timed Text writers use the C#
  default clock shape and read only unprefixed timing attributes.
- Local ASR, TTS and translation still do not execute; the AI panel and
  preferences/shortcut editor remain unbuilt.

The workspace suite grows from 510 to **572 tests** across 56 result lines.

### Timing and text checks — 2026-12-13

#### Added

- `subtitle-engine` validation: a document is checked against the C# rule
  profile's default thresholds — 25 characters per second, 43 characters per
  line, two lines, a one-to-eight-second display, no overlaps and no repeated
  visible text. Findings carry errors for negative durations and overlaps and
  warnings for the quality rules. Characters are Unicode grapheme clusters
  after SSA and HTML tags are removed, so Arabic letters and combining marks
  count as a viewer reads them; comment cues are skipped.
- A desktop checks panel: the toolbar shows the finding count, the panel lists
  each finding with its threshold, and selecting a finding opens its row. The
  check is recomputed for the rendered document, so an edit cannot leave a
  stale report on screen; it never changes the subtitle.

#### Limits

- Only the default `CalcAll` character-count shape is ported. The C# build also
  offers no-space, CJK, Arabic-diacritic and composition strategies, and a
  user-editable rule profile; none of them is implemented.
- The document model does not retain the format it was read from, so an ASSA
  brace comment is counted as visible text rather than skipped the way the C#
  editor skips it for an ASSA/SSA document (D-054).
- Spacing is checked against the previous cue in document order, not against
  cues sorted by start time, and there is no auto-fix. The minimum gap defaults
  to 0 rather than the C# profile's 24 ms, so back-to-back cues are not
  reported as short gaps unless a caller configures a gap. (All three points
  are superseded by the validation spacing and gap parity entry above.)
- The desktop does not expose a preferences editor for the thresholds.

The engine suite grows to 21 tests (15 for validation), the desktop suite to
51, and the workspace from 492 to 510.

### Format and desktop wave — 2026-12-13

#### Added

- Avid Caption and Avid Caption Drop Frame (`.txt`): the marker block,
  `hh:mm:ss:ff` frame times at the C# default 23.976 rate, multi-line cues and
  the writer's repair for the end frames Avid rejects (02/07/12/17/22/27). The
  drop-frame identifier changes the frame label to `;` and otherwise uses the
  same arithmetic, as the C# pair does (D-051).
- Spruce Subtitle File and Spruce Subtitle With Space (`.stl`, text): `$`
  header directives, frame times, `^I`/`^B`/`^U` style toggles, `|` line breaks,
  and `{\anX}` alignment round-tripping through `$VertAlign`/`$HorzAlign`.
- SubViewer 1.0 (`.sub`): the `[INFORMATION]` header, hundredths carry in the
  writer, and detection ahead of SubViewer 2.0's looser shapes.
- JACOsub (`.jss`): comment/command lines, frame times through the C#
  non-clamping `FramesToMilliseconds`, style-tag stripping and round trip.
- EBU-TT Part 1 (`.xml`, `.ttml`, `.dfxp`): the `documentEbuttVersion` marker,
  TTML clock/offset/frame times, spans to box/font/italic/bold/underline,
  cell-grid regions, `margin_v`, `{\anX}` mapping and a referential style
  writer. The generic TTML reader now rejects a document carrying the EBU-TT
  marker so this reader owns it. Global teletext settings, images, embedded
  fonts, animation, span timing, deep inheritance and GSI metadata projection
  remain documented limits (D-052).
- Recent files in the desktop shell: a bounded, de-duplicated list persisted
  beside the configuration directory, a one-click recent strip, a clear action,
  and pruning when a remembered file no longer exists.
- Autosave recovery: a dirty document is snapshotted in its own format once per
  five-second interval, with a JSON sidecar naming the source path and format.
  Restore and Discard actions recover or remove drafts; a successful save or a
  fresh open removes the snapshot. Snapshots are written atomically and read
  through a size cap; a non-UTF-8 source path restores as an unnamed document
  rather than losing the work.
- Command-key shortcuts for new, open, save, save-as, undo and redo, using the
  platform command modifier; unmodified keys stay available to text fields.

#### Fixed

- `Document::insert_after` inserted at `index + 1` without clamping, so making
  the first paragraph in an empty document panicked; Insert also refused when
  no row was selected. An empty document now accepts its first paragraph, a
  past-the-end index appends, and Insert creates or appends (D-049).
- The atomic-write test exposed a temporary path built with `PathBuf::push`,
  which appends a directory component; the suffix is now built on the
  `OsString` so `file.tmp` lands beside `file`.

The format crate grows from 174 to 202 unit tests; the desktop suite from 25 to
48; the workspace from 441 to 492.

### Completion wave — 2026-12-13

#### Added

- EBU-TT-D (`.xml`): a real reader/writer for the distribution profile, with
  prefixed or unprefixed TTML, clock/offset/`dur` times, nested spans,
  referential and inline italic/bold/colour, `xml:lang` inheritance and
  top/bottom regions. Detection follows the C# markers and excludes EBU-TT
  Part 1 and Netflix IMSC 1.1 Japanese.
- Avid STL (`.stl`): a binary reader/writer with the 1,024-byte header,
  128-byte TTI blocks, Windows-1252 text and C#-compatible first-block
  detection. This also adds the byte-oriented `BinarySubtitleFormat` registry
  and desktop open/save path. The port refuses a cue over 112 bytes or
  characters outside Windows-1252 instead of truncating or replacing them, and
  recognises the writer's own 1,024-byte empty header.
- Scenarist Closed Captions (`.scc`): a CEA-608 pop-on reader/writer with the
  C# loader's frame timing, doubled-code handling, PAC row breaks, the basic,
  special and extended character sets, the C# centering PAC tables, and
  C#-compatible transliteration of characters with no 608 code. Roll-up
  captions, 608 colour/italic/alignment markup and drop-frame label
  arithmetic are documented limits.
- EBU STL (`.stl`): a binary reader/writer for the broadcast GSI/TTI layout,
  with ISO 6937 (including combining accents), the ISO 8859-5/-6/-7/-8 tables,
  open-subtitle italics/underline/box tags, teletext colour/style codes, header
  preservation and frame-rate conversion. The writer refuses text the selected
  character table cannot represent instead of writing replacement marks; the
  Chinese 16-bit Unicode headers, teletext box/double-height emission and the
  fresh header's language/local-time defaults are documented limits.
- Adobe Encore (`.txt`): six line layouts behind one module — the plain
  space-separated form, the four-digit line-number forms, tab-separated forms,
  and the NTSC semicolon time code. Times are frames on the C# default 23.976
  rate with the writer's carry into the next second; `@Italic@` is restored to
  `<i>`/`</i>`, and `//` and carriage returns become line breaks where the
  layout defines them. `LineTabNewLine` keeps the author's line breaks instead
  of rebalancing through editor settings, and italic repair closes a dangling
  tag rather than running the full C# repair.
- Nine more formats: YouTube SBV, MicroDVD, MPlayer2, TMPlayer, LRC, SAMI,
  TTML 1.0, RealText and SubViewer 2.0. With EBU-TT-D, Avid STL, EBU STL, SCC
  and the six Adobe Encore layouts, the build now registers seventeen format
  families covering twenty-four C# identifiers, with round-trip and detection
  tests (174 unit and 10 parity tests in the format crate).
- Legacy encoding detection through `chardetng` and `encoding_rs`: the original
  windows-1251 fixture now keeps its Cyrillic text, and a new windows-1256
  fixture keeps its Arabic text. Valid UTF-8 and BOM-selected UTF-16 are
  unchanged.
- A detection/parser/writer fuzz target that runs every registered format on
  arbitrary decoded bytes, in addition to the existing time-code target.
- Desktop merge and whole-document timing shift, both undoable; the desktop
  suite is now 25 tests, including Save-As through every shipped extension and
  the Adobe Encore `.txt` layout.
- Hosted release dry runs for Linux x86_64, Windows x86_64, macOS arm64 and
  macOS x64, with both binaries, README, LICENSE, 28 per-package CycloneDX
  SBOMs and SHA-256 values recorded in `AUDIT/FINAL_ENGINEERING_REPORT.md`.
- CodeQL, gitleaks, cargo-audit, cargo-deny and SBOM results on GitHub-hosted
  runners, plus a fuzz smoke job that fails on a finding, bounds itself with
  libFuzzer and runs on the nightly toolchain `cargo-fuzz` requires.

#### Fixed

- The model downloader counted a buffered chunk before it reached the file,
  which could corrupt a resumed download; each chunk is flushed first.
- The desktop could not merge rows or retime the whole document.
- LRC/TMPlayer/SBV arithmetic is checked and offsets must be finite; hostile
  input cannot overflow a debug build or poison a timestamp.
- A one-cue MPlayer2 file is detected; blank trailing lines are not errors.
- The undo stack is bounded at 256 snapshots and ignores no-op edits.
- The fuzz job built with the wrong toolchain, swallowed failures and asserted
  a time-code round-trip outside its display range. It now runs on a pinned
  nightly, fails on a finding, and its first genuinely executed run passed in
  `49062981219`.
- The parser fuzz target found a panic in the ASS event splitter: it sliced at
  byte nine, which cuts through any multibyte character after the keyword.
  Payloads now start after the colon, so `Comment:` and `Picture:` no longer
  lose a character either; the centisecond parser uses a checked slice.
- The TTML writer hardcoded `xml:lang="en"`, so an Arabic or French document
  came back as English. It now writes the first cue's language, keeps each
  cue's own tag, and drops values that are not BCP-47-shaped. Untagged cues
  also inherit the root `<tt>` language on read instead of losing it.
- `cargo doc` now builds with warnings denied in the Ubuntu CI check job; the
  first run of that gate exposed and fixed an unescaped generic in a core doc
  comment.
- EBU-TT-D rejects a multibyte colour value instead of slicing through a UTF-8
  character, and keeps a real space between two spans instead of dropping it
  with the layout indentation.
- The EBU STL writer lost the hour when a rounded frame carried 59:59.999 into
  the next hour, and wrapped the last second before 99 hours to 99:00:00. It now
  carries through minutes into the hour and refuses a carry past the 99-hour
  field; a regression test covers both ends.

#### Known limits

- 398 of the 429 C# format identifiers are still unimplemented. The twenty-two
  shipped families cover thirty-one identifiers; the parity matrix counts
  identifiers, not families.
- Adobe Encore uses the C# default 23.976 frame rate and writes four fields on
  a fixed clock; a dropped/duplicated NTSC frame is not modelled beyond the
  semicolon label. `LineTabNewLine` keeps author line breaks rather than
  applying the C# editor's line-length rebalancing. Avid Caption, Spruce and
  JACOsub share the fixed-clock limit, and their drop-frame identifiers are
  labels, not drop-frame arithmetic (D-051).
- EBU-TT Part 1 is a documented subset: global teletext settings, images,
  embedded fonts, animation, `<span>` timing, deep style inheritance and GSI
  metadata projection are not interpreted; unknown cue elements are dropped
  while their text is kept (D-052).
- SCC decoding is the pop-on subset: roll-up captions are skipped, 608 colour,
  italic and alignment codes are not carried into the cue text, the timecode
  frame field is read at 30 fps, and a drop-frame separator is accepted without
  applying drop-frame arithmetic. Avid STL refuses text over 112 bytes or
  outside Windows-1252 rather than truncating it; the C# version truncates.
- EBU STL refuses text the selected character table cannot represent, does not
  implement the C# writer's Chinese 16-bit Unicode headers, does not emit
  teletext box/double-height codes, and accepts a 1,024-byte header-only file
  that the C# detector rejects. A colour tag read from a file whose header says
  open subtitling is not written back, and an en dash reads back as an em dash
  because both use the 0D0h code.
- No local ASR/TTS/translation runtime, video playback or AI panel executed at
  that head. The OCR adapter and still-frame media panel arrived in the later
  wave above.
- No installer or signed artifact exists, and tag-triggered publication has not
  run.
- Windows and macOS compile and test, but their desktop windows are not
  launched in CI.

### Added (earlier wave — counts and format list are historical)
- Cargo workspace: 26 crates + CLI + desktop stub, toolchain pinned to 1.100.0,
  workspace lints (clippy `-D warnings`), rustfmt config.
- GitHub CI: fmt/clippy/test/check across ubuntu+windows+macos; security scans
  (gitleaks, cargo-audit, cargo-deny, CodeQL, SBOM); fuzz smoke; release
  automation with provenance attestation and SHA-256 checksums. All actions
  pinned to verified SHAs.
- Security policy and tooling: `deny.toml` (GPL/LGPL/CC-BY-NC deny-by-default),
  `.gitleaks.toml`, `clippy.toml` (untrusted-input rules), `SECURITY.md`.
- `subtitle-formats`: SubRip (.srt), WebVTT (.vtt) and SubStation Alpha
  (.ass/.ssa) parsers and writers, ported from the C# implementation and
  verified against the original repository's own fixture files.
- `ai-orchestrator`: the eight provider traits from
  `AUDIT/AI_PROVIDER_ARCHITECTURE.md` §5 with contract tests, plus the privacy
  gate (destination classification, offline hard-block, loopback exemption).
- `database`, `settings`, `gpu-runtime`, `subtitle-engine`, `application`
  crate skeletons.
- `ai-orchestrator`: the gated invoker (a denial never reaches the provider),
  the router (the failure classes of the design's §10.2, with a privacy denial
  ending the walk), and an OpenAI-compatible cloud adapter - translation,
  generation and streaming - tested against a loopback server this repo starts
  itself.
- `model-manager`: the model store - SHA-256 verification streamed against the
  published vector, verified-then-rename installation, digest-conflict refusal,
  free-space/RAM/VRAM checks against caller-supplied measurements - plus the
  download path with resume, pause, cancel and truncation refused in flight,
  and the HTTP `Range` source a real download takes.
- `asr-engine`: the FAST/BALANCED/MAXIMUM ACCURACY profiles as code, carrying
  the Arabic evidence measured in this repository rather than a model card.
- Migration mappings for the original's providers: the 32 translation entries
  and the 35 STT identifiers, each fact read from the C# sources.
- Desktop application: the production shell on iced, with open/save/new,
  insert/delete/split, undo/redo, a virtualized 10,000-row grid and a text
  editor, all driving a document model that is tested without a window.

### Fixed (earlier wave)
- Workspace passes `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`, and `cargo test --workspace` (173 tests) locally and on
  all three CI operating systems.