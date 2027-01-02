# Dependency Advisory Record (D-030, D-055)

This record captures the current advisory re-verification for the locked
workspace (`Cargo.lock`) and the remediation decision. It does not claim a
zero-vulnerability state: both advisories below are allowed warnings in
`cargo audit` with documented rationale, and the final hosted Security run
evidence is recorded in `AUDIT/FINAL_TEST_EVIDENCE.md` and the mission
registry.

## 1. Advisory summary

| Field | D-030 / RUSTSEC-2026-0192 | D-055 / RUSTSEC-2026-0253 |
| --- | --- | --- |
| Advisory | RUSTSEC-2026-0192 | RUSTSEC-2026-0253 |
| Crate/version | `ttf-parser 0.25.1` | `lru 0.16.4` |
| Kind | Unmaintained (no fixed release) | Unsound (panic safety in `LruCache::pop`) |
| Dependency type | Transitive (not direct) | Transitive, optional feature graph only |
| Dependency path | `subtitle-edit-desktop -> iced 0.14.0 -> iced_graphics 0.14.0 -> cosmic-text 0.15.0 -> fontdb 0.23.0 -> ttf-parser 0.25.1` (also via `iced_tiny_skia` renderer) | `cryoglyph 0.1.0 -> lru ^0.16` is the lockfile constraint; `cryoglyph` is only reached through the optional `iced_wgpu` renderer branch |
| Locked version resolution | `ttf-parser 0.25.1` is the only version permitted by `fontdb 0.23.0` (`cargo tree -i ttf-parser --locked` shows the chain) | `lru 0.16.4` is present in `Cargo.lock` but **not in the resolved feature graph**: `cargo tree -i lru --locked` prints nothing (desktop uses `iced_tiny_skia`), and a verbose desktop build contains no `lru` |
| Affected versions / fixed versions | Affected: entire crate; no fixed release exists (unmaintained). Advisory database lists no patched version | Affected: `lru` 0.16.x per advisory; fix would require `lru 0.18.2` (or a patched release), but `cryoglyph 0.1.0` requires `^0.16`; no patched `cryoglyph` release exists |
| Severity | Low (maintenance/supply-chain risk; no CVE exploit path recorded) | Low (unsoundness; panic-safety issue in cache `pop`) |
| Exploitability | Malicious/crafted fonts processed by `ttf-parser` could hit unmaintained parsing bugs; no published exploit tied to this advisory. Fonts come from system fonts and the app's bundled/selected text stack; untrusted font files are not downloaded by the updater | Not reachable in shipped/default builds because `lru` is not compiled or linked (wgpu backend not enabled). If the optional renderer were enabled, it would require triggering the panic-safety bug in `LruCache::pop` under a panic condition |
| Actual use | Text shaping/rendering for the desktop UI including Arabic/RTL via `cosmic-text`/`fontdb` | None in the default resolved graph; dormant lockfile entry only |

## 2. Remediation analysis

Remediation hierarchy (no blind overrides or incompatible graphs):

1. **Upgrade to fixed release:** not possible for either advisory - no fixed
   `ttf-parser` release exists and `cryoglyph 0.1.0` constrains `lru ^0.16`.
2. **Remove/avoid the dependency:**
   - `lru`: already avoided at build time by keeping iced on `tiny-skia`
     (do not enable `iced_wgpu`/`cryoglyph`). Revisit if a patched
     `cryoglyph` lowers/raises the bound to a fixed `lru`.
   - `ttf-parser`: cannot remove without replacing the font stack
     (`cosmic-text`/`fontdb`) or the renderer; replacing the UI text stack is
     a high-risk change outside a maintenance patch.
3. **Patch/backport:** not available upstream and not maintained.
4. **Reject via `cargo update` overrides:** rejected. Forcing
   `lru 0.18.2` fails because `cryoglyph 0.1.0` requires `^0.16`; forcing a
   version would create an invalid dependency graph or require a fake
   replacement. `[patch]` overrides of an unmaintained transitive crate are
   not appropriate without an owner-maintained fork.
5. **Accepted exception with monitoring (current disposition):** keep both
   allowed in the audit/deny policy with owner-visible review fields below;
   track upstream (`fontdb`/`cosmic-text` moving off `ttf-parser`, `cryoglyph`
   updating `lru`) and re-audit at every release and weekly scheduled Security
   workflow.

Breaking risk if forced: overriding `ttf-parser` could break `fontdb` API
compatibility and Arabic shaping; overriding `lru` could break `cryoglyph`
compile/ABI expectations even though it is not currently built.

## 3. Verification commands and results

Local (Windows, offline/vendored toolchain; final hosted results are recorded
in the registry):

- `cargo tree -i ttf-parser --locked --offline` -> chain above.
- `cargo tree -i lru --locked --offline` -> "nothing to print" (not in
  resolved graph).
- `cargo metadata --locked --offline` / `Cargo.lock` consistency checked by
  `cargo test --workspace --locked` and `cargo clippy ... --locked`.
- `cargo audit` (hosted Security workflow; local tool not installed) -> exit
  0 with the two allowed warnings recorded in prior runs (1,689 advisories
  scanned, 451 dependencies). Re-run on the final SHA; see
  `AUDIT/FINAL_TEST_EVIDENCE.md`.
- `cargo deny check` (hosted Security workflow) -> exit 0 (advisories, bans,
  licenses, sources configured in `deny.toml`). Re-run on final SHA.
- Build matrix/tests/fuzz: workspace CI (ubuntu/windows/macos), Security SBOM,
  and Fuzz workflow are run on the final SHA; no failing advisory gate is
  hidden.

## 4. Accepted-exception record (requires owner/reviewer sign-off)

The workspace currently relies on the pre-existing allowed-advisory policy.
Before a public production release, the owner should explicitly record
acceptance of these two exceptions:

| Field | RUSTSEC-2026-0192 (`ttf-parser`) | RUSTSEC-2026-0253 (`lru`) |
| --- | --- | --- |
| Owner decision | PENDING (no production release authorized) | PENDING (no production release authorized) |
| Reviewer | PENDING | PENDING |
| Review date | PENDING | PENDING |
| Rationale accepted | Unmaintained transitive font parser; no fixed release; UI-only font input | Not compiled in default renderer; lockfile-only optional wgpu branch |
| Expiry / re-review trigger | Next `fontdb`/`cosmic-text` release, advisory update, or release approval | Next `cryoglyph`/iced release, feature enablement, or release approval |
| Compensating controls | Keep iced on `tiny-skia`; no untrusted font download feature; fuzz/media tests; deny/audit gates; weekly audit | Do not enable `iced_wgpu`; alert on feature changes; deny/audit gates |

Until the owner records acceptance, D-030 remains an accepted advisory
warning (no fixed release) and D-055 remains blocked on upstream
`cryoglyph`/no resolved use; neither is claimed as fixed.
