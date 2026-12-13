# Security Review — 2026-12-13 at `1786c8a`

Coordinator's consolidated view. The detailed per-finding record is
`AUDIT/SECURITY_AUDIT.md`, `AUDIT/SECURITY_BASELINE.md` and
`AUDIT/DEFECT_REGISTER.md`; this page states what is verified at this head and
what is not, so no reader has to add up the other pages.

## Verified by a command run at this head

| Check | Result | Evidence |
|---|---|---|
| `cargo audit --file Cargo.lock` over 447 packages | PASS with 2 allowed warnings | carried from the previous wave's recorded run at `78794eb`; no vulnerability, see the two rows below |
| `cargo deny check` | PASS | advisories, bans, licences, sources ok |
| No `unsafe` in the workspace | PASS | `unsafe_code = "forbid"` compiles across 28 members |
| Local secret scan of this tree | PASS | `gitleaks git --log-opts=HEAD` and a `git archive HEAD` export scan report 0 findings |
| Docs build with warnings denied | PASS | `RUSTDOCFLAGS="-D warnings" cargo doc` exit 0 |

## Known advisories, both allowed and reasoned

| Advisory | Reachability | Disposition |
|---|---|---|
| `ttf-parser 0.25.1` RUSTSEC-2026-0192, unmaintained | reaches the rasterised icon path only | allowed; no fixed release exists |
| `lru 0.16.4` RUSTSEC-2026-0253, unsound `LruCache::pop` | only through the optional `iced_wgpu`/`cryoglyph` branch, which this workspace does not enable or compile; `cargo tree -i lru` prints nothing | allowed; D-055 records that no patched `cryoglyph` supports `lru >= 0.18` |

Both remain reported in `AUDIT/CURRENT_STATE.md`; neither is suppressed
silently.

## The upstream credential

A Google Lens API key is present in the **upstream C# repository's history and
the ignored local `src/` checkout**, not in this repository's tracked history.
Measured: this repository's `HEAD` history scan is clean; a scan of every local
ref finds 21 matches, all in commits reachable only from `upstream/*` refs; a
working-directory scan finds 15 inside the ignored checkout. The action that
closes it belongs to the credential's owner. It is not closed here, and it is
not described as closed.

## Privacy posture — the policy that governs the AI surface

`LOCAL USER DATA MUST NEVER LEAVE THE DEVICE WITHOUT EXPLICIT USER AUTHORIZATION.`
Default is offline. What is implemented:

- A privacy gate every provider call passes through, with local/cloud/hybrid
  modes.
- A gated invoker that binds the approval to the registry entry, so an adapter
  cannot be constructed directly to bypass the gate (`3fc0851`).
- Transport: TLS through rustls, redirects refused, an 8 MiB response cap, a
  4 MiB request cap, a 1 MiB SSE cap, incremental UTF-8 decoding.
- The desktop translation panel requires an explicit consent checkbox before a
  remote endpoint is used; a loopback endpoint runs under Local Only.
- The model downloader is bounded, resumable, has a stall timeout and flushes
  each chunk before reporting it (D-031).

What is **not** verified: behaviour against a real remote endpoint. All
transport tests are loopback, because no key may be used and no paid endpoint
may be called without authorisation. `AUDIT/MODEL_AVAILABILITY.md` records the
401 result.

## Not implemented

| Item | Status |
|---|---|
| OS-native keyring secret storage | NOT IMPLEMENTED (D-058); a token is read from a named environment variable at call time |
| Plugin signature or sandbox verification at load | PARTIAL; `plugin-system` exists with extraction limits, but no signature is verified |
| Installer and update signing | NOT IMPLEMENTED |
| Supply-chain attestation of published artifacts | NOT IMPLEMENTED |

## Independent review

Two delegated read-only reviews returned no report: one exhausted its model
quota, one hit the provider's free usage limit. `moonshotai/kimi-k3.1-pro` is
now present in the live NVIDIA catalogue (`AUDIT/MODEL_AVAILABILITY.md`), so a
third attempt is the next action for this row. **No independent review of this
codebase is claimed.**

## Action list

1. Re-run an independent review with a model that has quota (now possible per
   the catalogue check).
2. Wire OS keyring storage (D-058).
3. Verify plugin signatures before extraction.
4. Add a protected hosted job with a throwaway key for live transport tests.
5. Keep both advisories reported until upstream fixes land.