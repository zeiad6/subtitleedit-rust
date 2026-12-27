# Wave 24 — Desktop Typography, Panel Headers and Empty-State Polish

- Date: 2026-12-27 (UTC)
- Repository: `zeiad6/subtitleedit-rust`, checkout
  `/root/Downloads/subtitleedit-rust`
- Base: `main` = `origin/main` =
  `798a5ecb5e4092ed7b1d8b77509e41a771e9a3ef` (Wave 23 closeout merge, PR #64)
- Wave 24 branch: `feat/design-polish-wave24` (uncommitted at the time of this
  record; final commit and hosted runs are recorded below once pushed)
- Scope: desktop design/UX polish on the Wave 23 design system — bundled
  typography, shared panel helpers, all seven side panels and media subviews
  restructured, release screenshots recaptured, documentation updated.

Status vocabulary: `RESOLVED_VERIFIED`, `IMPLEMENTED_UNVERIFIED`,
`PARTIALLY_RESOLVED`, `BLOCKED_EXTERNAL_AUTHORIZATION`,
`BLOCKED_EXTERNAL_RESOURCE`, `BLOCKED_TECHNICAL`, `NOT_REPRODUCED`,
`NEEDS_REVIEW`.
Test / CI vocabulary: `PASSED`, `FAILED`, `CANCELLED`, `SKIPPED`, `NOT_RUN`.

## 1. Headline status

| Task | Status | Evidence / limit |
| --- | --- | --- |
| Embed and apply IBM Plex typography | `RESOLVED_VERIFIED` | Eight TTFs + `OFL.txt` under `assets/fonts/`; loaded via `iced::Application::font` and `.default_font(theme::ui_font())` in `apps/desktop/src/main.rs`; family/weight helpers in `theme.rs`; verified rendering in the recaptured release-build screenshots (Latin, Arabic and mono timecodes). |
| Design tokens and shared helpers | `RESOLVED_VERIFIED` | `theme.rs` type scale, spacing/control padding, `FOCUS_BORDER_WIDTH`, `FORM_LABEL_W`, `ui_*`/`mono_font`, `empty_state` style and 4 new unit tests; `app.rs` `panel_header`, `section_title`, `empty_state`, `form_label` used across panels. |
| All seven side panels and media subviews polished | `RESOLVED_VERIFIED` (Linux Xvfb + source/tests) | `media_panel` (empty state single `Open media…` CTA, loaded Open/Burn hierarchy, busy subpanel), `ocr_panel`, `ai_panel`, `speech_panel`, `workspace_panel`, `batch_panel`, `preferences_panel`, media loaded/sweep/tracks/preview/timeline/waveform/sync views, and the shell bars; RTL preserved via `rtl_row`. Interactive Windows/macOS GUI remains unmeasured (D-022, W23-L4). |
| Release screenshots refreshed | `RESOLVED_VERIFIED` | 11 unedited 1280×820 8-bit RGB PNGs captured from the Wave 24 release binary on Xvfb `:96`; bytes and SHA-256 in `docs/screenshots/README.md`; historical `desktop-shell-1000-rows.png` unchanged. `AI_X=947` coordinate fix logged in error memory. |
| Documentation | `RESOLVED_VERIFIED` | `docs/design/DESIGN_SYSTEM.md` (bundled fonts/type scale, spacing/control/focus rows, `empty_state`/`form_label`, panel structure), `docs/USER_GUIDE.md` (Wave 24 status, font note), `docs/screenshots/README.md`, `CHANGELOG.md` Wave 24 entry. |
| Local gates | `PASSED` / see §3 | `cargo fmt --all -- --check`, `git diff --check`, locale parity 675/675, desktop tests, clippy `-D warnings`, workspace tests — exact results in §3. |
| Independent review | `RESOLVED_VERIFIED` — `APPROVE` | Free-model read-only reviewer (`opencode/nemotron-3.5-super-vl-free`, child session `ses_d484c1ea8ffewGeDo7Jpcmkqlt`) verified fmt, diff check, desktop tests, clippy, 675/675 locale parity, all PNG sizes/hashes, bundled fonts, tokens/helpers, panel refactors with no dropped bindings, and a clean secrets scan. No Critical/Major findings; one Minor (pre-existing untracked `@agent-templates`/`SubtitleEdit`, intentionally preserved outside the diff). Record: [`AUDIT/WAVE24_INDEPENDENT_REVIEW.md`](WAVE24_INDEPENDENT_REVIEW.md). |
| Hosted CI (final PR head `587a0c3`) | `PASSED` | PR #65 (https://github.com/zeiad6/subtitleedit-rust/pull/65). On final HEAD `587a0c3671833851d5d426f01f6a0f362718c62e`: CI [52124008355](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52124008355) **PASSED** (11/11, 0 failed, 0 cancelled), Arabic benchmark [52124008352](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52124008352) **PASSED**. On security-fix HEAD `46df5cea46229d537ed92c2acb0c9ccbce7c5722` (test-only flake fix is the only delta to 587a0c3): Security [52121037440](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52121037440) **PASSED**, Fuzz [52121044273](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52121044273) **PASSED**, tagless Release dry run [52121050890](https://github.com/zeiad6/subtitleedit-rust/actions/runs/52121050890) **PASSED**. Earlier cfcc99a failures: Security 52118454601 failed on new RUSTSEC-2026-0724 (zbus, no semver-compatible stable keyring-stack fix) — resolved by scoped ignore in `deny.toml`/`.cargo/audit.toml`; Release 52118466654 failed due cancelled `aarch64-apple-darwin` runner job (infra); CI 52121017782 failed on unrelated forced-alignment ETXTBSY flake — fixed by `test_support::retry_while_text_busy` (`587a0c3`). |
| Tags, releases, signing/notarization | `BLOCKED_EXTERNAL_AUTHORIZATION` | D-033 and D-019; no tag or release created; installers remain unsigned. |
| Screen-reader live regions and time-based motion | `BLOCKED_TECHNICAL` | Active iced 0.14 feature set has neither layer; no claim made (APP-05, W23-L1, W23-L2). |

## 2. What changed

### 2.1 Bundled fonts (`assets/fonts/`, `apps/desktop/src/main.rs`)

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `IBMPlexSans-Regular.ttf` | 192,980 | `729908583fdfe9c29398238e922e3b5a086fce703456405e60d62e503b0ec537` |
| `IBMPlexSans-Medium.ttf` | 194,600 | `4cb2fecd40446639d1c241f898388590f71ab578fbc789bf41543e6b25fb6d4b` |
| `IBMPlexSans-SemiBold.ttf` | 194,760 | `d663dc6fe873c1e9eb6a1d420c45a80c6b997954456b3c342bb99d0e59fa2c5a` |
| `IBMPlexSansArabic-Regular.ttf` | 236,992 | `8a7ed55d5805483eea4d26a1183f125ba6de1f0713b946939cb15d7e9cd06407` |
| `IBMPlexSansArabic-Medium.ttf` | 243,492 | `69b66621b4b0bab36153ca0d63150f25aa5e72f3adc410af57eacf61d91ceffa` |
| `IBMPlexSansArabic-SemiBold.ttf` | 246,008 | `8bcbaa8c8a80cd2889a7f82b117a9f1935207fb57c09689878583ed267677bd7` |
| `IBMPlexMono-Regular.ttf` | 136,292 | `a3c50f7c0e063998cfaeae56c6169ece9e0feaffaef425aa038f85d037fb4b9b` |
| `IBMPlexMono-Medium.ttf` | 137,536 | `6f390a008f2f3b530b6bd4b2b410261f550b3cd366dc4a8bbc13527011437e81` |
| `OFL.txt` (SIL OFL 1.1, RFN "Plex") | 5,172 | `dd3ee16708c1476bd26472c2be1c6f5c32a633de977217f049b6c42e4d84cbfa` |

`main.rs` registers the eight faces through `.font(&include_bytes!(...))` and
sets `.default_font(theme::ui_font())`; `theme.rs` exposes `ui_font()`,
`ui_medium_font()`, `ui_semibold_font()` and `mono_font()`.

### 2.2 Tokens and helpers (`apps/desktop/src/theme.rs`)

- Type scale: `TEXT_PANEL_TITLE` 15, `TEXT_SECTION` 12, `TEXT_BODY` 12,
  `TEXT_SMALL` 11, `TEXT_HINT` 11.
- Spacing/control: `SPACE_XS` 4, `SPACE_SM` 6, `SPACE_MD` 10,
  `CONTROL_PAD_Y`/`INPUT_PAD_Y` 5, `CONTROL_PAD_X` 10, `INPUT_PAD_X` 8,
  `FOCUS_BORDER_WIDTH` 1.5, `FORM_LABEL_W` 110.
- `empty_state()`: borderless soft inset (`surface_alt`, `RADIUS_MD`,
  width Fill) used to avoid nested cards.
- Focused input style uses `FOCUS_BORDER_WIDTH` so keyboard focus is visible.
- New tests: `the_type_scale_keeps_a_readable_hierarchy`,
  `control_padding_lines_up_with_input_padding`,
  `font_helpers_target_the_bundled_plex_families`,
  `empty_state_is_a_borderless_inset`.

### 2.3 Shell and panels (`apps/desktop/src/app.rs`)

- Shared helpers: `panel_header` (panel title + close/hide action with
  matching font/padding), `section_title` (semibold 12 px heading),
  `empty_state` (borderless inset wrapper), `form_label` (110 px label column,
  small muted medium weight, reading-side alignment).
- Menu bar, recent-file strip, search/replace bar and status bar tokenized and
  built with `rtl_row`; button padding uses `CONTROL_PAD_Y`/`CONTROL_PAD_X` and
  `INPUT_PAD_X`.
- Media panel: header + conditional body; empty state holds the single
  primary `Open media…` CTA; loaded state separates Open (secondary) from Burn
  (ghost); error state still shows the callout with "choose another"; busy
  state keeps the focused subpanel.
- OCR, AI translation, Speech, Workspace, Batch and Preferences panels use
  `panel_header`, `section_title`, `form_label`, soft inset empty states and
  one primary action per state. `accent_text_style` remains reserved for
  positive completion messages (burn/export paths).
- Preferences, AI and Speech controls apply IBM Plex Sans/Mono by widget; the
  grid editor and time inputs keep monospace timecodes.

### 2.4 Capture script, screenshots and docs

- `scripts/capture_desktop_screenshots.sh`: `AI_X` changed `967 → 947` because
  the new toolbar padding/typography shifted the AI tab centre; the old value
  opened the Workspace tab.
- All 11 screenshots regenerated from the release build (see §4).
- `docs/design/DESIGN_SYSTEM.md`: new §3 "Typography & bundled fonts";
  spacing table adds control/input padding, focus border and form label width;
  §4 documents `empty_state`, field/focus rules and `accent_text_style`; §6
  documents the new panel structure.
- `docs/USER_GUIDE.md`: Wave 24 status paragraph and font requirement note.
- `docs/screenshots/README.md`: new byte sizes, SHA-256 hashes and provenance
  paragraph; historical 1,000-row section preserved verbatim.

## 3. Verification evidence

Local gates ran under
`flock -w 7200 /tmp/opencode/w13-cargo.lock env CARGO_TARGET_DIR=/tmp/opencode/w13-integration-target CARGO_BUILD_JOBS=2`:

| Gate | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | `PASSED` (exit 0, `FMT_OK`) |
| Whitespace | `git diff --check` | `PASSED` (clean) |
| Desktop tests | `cargo test -p subtitle-edit-desktop --locked` | `PASSED` — 328 passed, 0 failed, 0 ignored (14.34 s) |
| Desktop clippy | `cargo clippy -p subtitle-edit-desktop --locked --all-targets -- -D warnings` | `PASSED` (exit 0, finished dev in 21.92 s) |
| Release build | `cargo build --release -p subtitle-edit-desktop --locked` | `PASSED` — first build from which the 11 screenshots were captured finished in 7m 42s; rebuilt from the final post-inline-`const` source in 6m 09s (`release` profile, exit 0). `strings` on the final binary shows the embedded IBM Plex family names (16 `IBM Plex` occurrences). |
| Workspace tests | `cargo test --workspace --locked` | `PASSED` — 68 result lines, 2,895 passed, 0 failed, 0 ignored |
| Locale parity | scripted count of `crates/ui-components/src/locale.rs` | `PASSED` — 675 / 675 inserts, identical 675-key sets |
| Doc links | scripted relative-link check on 6 changed Markdown files | `PASSED` — 39 links checked, 0 missing |
| Secrets | `gitleaks` 8.30.1: `git diff \| gitleaks stdin` and `gitleaks dir .` | `PASSED` — diff scan 220.79 KB and directory scan 1.31 GB, no leaks found |

Before the inline-`const` test fix, the first clippy run reported seven
`clippy::assertions_on_constants` errors in `theme.rs` tests; they were fixed
as described in §5 and clippy then passed. Both the initial and final
workspace test runs measured 2,895 passed, 0 failed, 0 ignored across 68
result lines (desktop 328); the final source after the inline-`const` edit is
recorded in the row above.

### 3.1 Locale parity

No locale keys changed. A scripted check of
`crates/ui-components/src/locale.rs` counts 675 `cat.insert(` entries in
`english_catalogue()` and 675 in `arabic_catalogue()`, with identical key
sets (675 unique IDs each, 0 keys only in English or only in Arabic).

## 4. Release screenshots (captured 2026-12-27 from the Wave 24 release binary)

All 11 PNGs are unedited `import` captures at 1280×820, 8-bit/color RGB,
non-interlaced, produced by `scripts/capture_desktop_screenshots.sh` against
the release build (`finished release in 7m 42s`). Each captured file was
opened and visually checked for the intended panel/state, Arabic shaping,
focus/hover state and absence of clipping.

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `desktop-shell-bilingual.png` | 110,329 | `77d7b77a3216c36a203f3ba3fc082e961866225d589fd2ede76dfdfbf9acd87e` |
| `desktop-shell-bilingual-checks.png` | 126,045 | `1a429954f8db89c26e13fd69eb989eb1f5b27f9c363f1e1daf67929903b4da5d` |
| `desktop-shell-bilingual-light.png` | 109,784 | `7e5abd7b726b078bec70a3ead64c803ca8c2cde9e2dab845dbb152f14747065a` |
| `desktop-shell-media.png` | 109,537 | `fe1eb7f1311dec65eb45ff30ca53e9142b18d2b26326c5e3eb724bca7d7661ed` |
| `desktop-shell-ocr.png` | 121,935 | `848373dc71d28b2c220781bef1f9fc491b1393d38187155204e762c4dc9a4293` |
| `desktop-shell-workspace.png` | 121,208 | `a2d3a42cea6821ece71d2a5661301621887ff73e8a3284771be7909f4603cf28` |
| `desktop-shell-speech.png` | 152,500 | `a1b8a960e3b84187ca00c8f7904d0398d323d353497050bd987cd577f82643a4` |
| `desktop-shell-batch.png` | 118,688 | `a220e9a9b43c7a0a8fd227caf3daeb17d029f79b6bd5a663070e1e314670ed21` |
| `desktop-shell-preferences.png` | 142,150 | `30610c53973c561032d7e6e433bd56f3123f784e83ba2f0c8d71fd5ca313d939` |
| `desktop-shell-ai-local.png` | 149,198 | `724b0781a77d5483132583523fd142bc77a89d2e29661f226ea43c4976bb4e8e` |
| `desktop-shell-arabic-ui.png` | 104,716 | `6b0347020cfaff0c01e33b7a0962f2a1d794d9814d1d99a5b6b6dce3ac821098` |

Not regenerated: `desktop-shell-1000-rows.png` (87,466 B,
`bb63850a1873fcc436c65971dc982eac6152430260e281ee01d8e55f6030a899`), the
historical pre-redesign capture.

## 5. New error-memory entries

Error database `~/.local/share/opencode/errors.db` grew from 446 to 449 rows;
all three new entries were SELECT-verified:

| ID | Type | Signature / root cause | Fix / prevention |
| --- | --- | --- | --- |
| `32e83c9a-a410-43a3-94f8-e4e187b7ecd2` | `compilation` | `error[E0308]` in Iced `.padding([a, b])` when an integer literal is mixed with an `f32` theme token, e.g. `[3, theme::INPUT_PAD_X]`. Iced's `Padding` impl needs a homogeneous `[u16; 2]` or `[f32; 2]`; the bare literal defaulted to the integer variant. | Write both elements as `f32` (`[3.0, theme::INPUT_PAD_X]`, `[theme::SPACE_XS, 12.0]`); never mix `[3, f32_token]`. |
| `93adabba-c679-4aa7-a30f-2862070b4af1` | `test` | `scripts/capture_desktop_screenshots.sh` clicked stale `AI_X=967` and captured the Workspace panel instead of AI translation. Toolbar button centres shifted after bundling IBM Plex and changing horizontal padding. | Updated `AI_X=947`; prevention: after any font/typography/padding change, recapture and inspect every PNG's active panel/header before accepting the screenshots. |
| `2f73b50f-8cd9-488d-8cf3-eeeb1accdc04` | `lint` | `cargo clippy -p subtitle-edit-desktop --all-targets -- -D warnings` failed with seven `clippy::assertions_on_constants` errors in the new `theme.rs` unit tests (asserting on `const` float tokens); `cargo check` and `cargo test` do not flag them. | Wrap constant assertions in inline `const { assert!(...); }` blocks (as clippy suggests) and rerun clippy with `--all-targets`. |

## 6. Limitations and non-claims

- Captures are Linux X11/Xvfb software rendering (`:96`, 1280×820). Windows
  and macOS GUI rendering, DPI scaling and native font fallback differences
  were not measured (D-022, W23-L4).
- No screen-reader output, live-region announcement, or time-based animation
  is claimed; iced 0.14 in this tree has neither layer (APP-05, W23-L1/L2).
- Screenshots show real empty/default states only: no media loaded, no OCR,
  speech, AI, batch or burn job run; only the Checks panel carries a finding
  (the fixture's real line-length warning).
- Focused-input borders visible in some captures come from the existing
  initial-focus behavior, not a new focus traversal feature.
- The bundled fonts were verified in the Linux release build under Xvfb; no
  binary-size, startup-time or scroll-latency benchmark was added (D-023).
- No release tag, GitHub Release, publication, signing or notarization was
  done (D-033, D-019); no force-push, history rewrite or secrets committed.

## 7. Owner-gated blockers carried forward

- **D-033** release tag/publication — `BLOCKED_EXTERNAL_AUTHORIZATION`.
- **D-019** signing/notarization — `BLOCKED_EXTERNAL_AUTHORIZATION`.
- **D-015** upstream credential rotation — `BLOCKED_EXTERNAL_RESOURCE`.
- **D-017/D-094** bundled ASR/TTS/alignment/translation runtime — `PARTIALLY_RESOLVED`.
- **D-030/D-055** upstream dependency fixes — `BLOCKED_EXTERNAL_RESOURCE`.
- **D-018** hardware audio audibility — `BLOCKED_EXTERNAL_RESOURCE`.
- **D-022/W23-L4** interactive Windows/macOS GUI — unverified.
- **D-023/D-024** scroll latency / Slint / GPU / paid inference — unverified.
- **D-105** macOS Finder document open — `OPEN`.
- **D-032** SonarCloud external check — `PARTIAL` (not required).

## 8. Decision

Wave 24 desktop typography and panel polish is implemented and verified on
Linux with local gates and real release-build screenshots; an independent
free-model review returned `APPROVE` with no Critical/Major findings
(`AUDIT/WAVE24_INDEPENDENT_REVIEW.md`). Hosted results on the final branch
commit are recorded in §3 and the continuity handoff. Post-merge hosted
verification on `main@e661374` is recorded in
[`AUDIT/WAVE24_MAIN_CI_VERIFICATION.md`](WAVE24_MAIN_CI_VERIFICATION.md).
Release publication and signing remain owner-gated.
