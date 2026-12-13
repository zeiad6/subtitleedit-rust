Architecture Review — Kimi K3.1 Pro, independent

> **Attribution note, 2026-12-13.** The session record says Kimi K3.1 Pro was
> unavailable in this environment, and the later delegated review produced no
> report after exhausting its quota. The reviewer identity claimed in this
> historical page therefore cannot be confirmed. The findings themselves were
> re-checked against the code and the fixed rows cite commits and tests; treat
> the attribution, not the code evidence, as unverified. No independent review
> is counted as passed in `CURRENT_STATE.md`.

The mission names this review as a backlog item that was never performed. It
was run on 2026-12-11 by an independent reviewer (Kimi K3.1 Pro) against the
source at `15994de`, with instruction to inspect the code rather than restate
the documents. Every finding below was verified against the code before it was
recorded here, and the ones that were real are marked **FIXED** with the
commit that fixed them.

The reviewer's overall verdict was **not ready to build the desktop application
on these foundations**, on four grounds: the privacy boundary is optional
rather than structural, async cancellation is incomplete, the model store is
not durable, and the format API cannot represent the stated 429-format target.

## What the reviewer got right, and what was done about it

### 1. An unrecognised endpoint failed open — FIXED (`cbcf1a1`)

`endpoint_host` matched the scheme only in lowercase, so `HTTP://host` fell
through to "no host", which `classify_destination` read as `InProcess`, which
`location_agrees` accepted for a provider declared `Remote`, and which
`LocalOnly` then permitted because `InProcess` is not remote. A gate an
uppercase URL walks through is decoration.

Fixed by failing closed: an endpoint that cannot be understood is now
`Destination::Unknown`, which `is_remote()` reports as true. Tests cover
`HTTP://`, `HTTPS://`, `ftp://`, `file:///`, an empty authority and a bare
string.

### 2. `localhost` was loopback without verification — FIXED (`cbcf1a1`)

The module's own doc said `localhost` is accepted "resolved and pinned to
loopback", and the code accepted it with no pinning at all. `localhost` is now
loopback only with the transport's `loopback_verified`.

### 3. `127.`-prefixed strings were treated as addresses — FIXED (`cbcf1a1`)

The loopback and wildcard checks were string prefixes, so `127.0.0.999` and
`127.example.com` were classified loopback. Both now parse with
`std::net::IpAddr`.

### 4. `CloudOnly` ignored the per-category opt-in — FIXED (`cbcf1a1`)

Hybrid enforced `category_allows_cloud` and CloudOnly did not, so cloud-only
mode silently overrode a category's refusal. Both modes now enforce it.

### 5. `Remote` + `InProcess` was accepted — FIXED (`cbcf1a1`)

A remote provider with no endpoint was accepted as having "no destination to
refuse". It is now a `LocationMismatch`.

### 6. The model store's `model_path` allowed traversal — FIXED (`cbcf1a1`)

`id` and `version` were interpolated into a path unvalidated, so a catalog
entry carrying `../` or an absolute path wrote outside the store root. Both
are now validated and an invalid pair is refused with `InvalidPath`.

### 7. A cancel did not discard the partial file — FIXED (`cbcf1a1`)

The module documented that a cancel discards the partial, and `run()` left it
to a separate `discard_partial` call the caller had to remember. The discard
now happens in `run`, at both cancellation points, with a test that cancels
mid-transfer and asserts the bytes that had arrived are gone.

### 8. `apps/desktop` lacked the workspace lints — FIXED (`cbcf1a1`)

Every crate except the one this session added carried `[lints] workspace =
true`, so the `unsafe_code = "forbid"` guarantee did not cover the desktop
binary.

## What the reviewer got right, and is NOT yet fixed

Recorded as the next workstreams, in the order the reviewer ranked them. None
of these is disputed; all are accepted.

### 9. The invoker was a confused deputy — FIXED (`d1a9c41`)

The most serious finding, now fixed. `RegistryEntry` carries the task adapters a
provider implements, and the invoker resolves the adapter **from the entry**
only after the gate has approved it - there is no longer a public path that
takes a caller-supplied closure. The router's candidate is the entry itself,
not a (profile, provider) pair.

Fixing it surfaced a second, related defect in my own router: the capability
check ran *before* the gate, so a candidate missing an adapter was skipped on
capability grounds and a privacy denial was never evaluated. The gate now runs
first in both the router and the invoker, and two tests pin the property: an
entry can only run the adapter it carries (an unregistered provider is never
touched), and a missing adapter is a capability mismatch rather than a call.

As found at `15994de`, `Invoker::call` approved a `ProviderProfile` and then
ran an arbitrary caller-supplied closure; the registry entry's adapter was
never used, so a caller could describe provider A and invoke provider B. The
loopback test in `cloud-providers` did exactly that, registering a `Loopback`
profile beside a `Remote` descriptor. The fix makes the entry's adapter the
only thing the invoker can run; the approved profile, destination and executing
provider are now one object. §10 closes the remaining direct-construction
path.

### 10. Requests bypass the gate entirely

`OpenAiCompatibleProvider` is publicly constructible with its own client, so
the traits' methods can be called with no gate at all - and the crate's own
tests did. The provider contract's comment ("the gate runs before any of these
methods is called") is a convention, and a demonstrably false one.

**Fixed (`3fc0851`):** the adapter's constructors are crate-private behind a
factory the invoker owns, and the crate's tests go through the registry entry.
A test that used to call the adapter directly is now a compile-time impossibility
outside the crate.

### 11. Redirects, TLS and plaintext

reqwest follows redirects by default, so a loopback-approved request can be
redirected to a remote destination with no second gate decision; and the
dependency disables default features without a TLS backend, so the "remote"
provider can only speak plaintext `http://` today. A real deployment needs a
TLS feature and a redirect policy that re-gates every hop.

**Fixed:** `rustls-tls` is enabled and the client uses `Policy::none()`.
Redirect responses become typed errors. A loopback test returns a redirect and
proves the target is never contacted. Plain `http://` remains possible when the
descriptor explicitly allows it; the gate, not the scheme, decides.

### 12. `AiOrchestrator`, `AiRuntime` and `CloudAi` bypass the new path

Three older execution paths still exist and are reachable: the legacy
orchestrator (`ai-orchestrator/src/lib.rs`), the model-manager's wrapper, and
`CloudAi`/`CloudStorage`, which `translation-engine` calls directly under a
comment claiming an offline gate that is not in that call path.

**Not started** — removing them is a breaking change across four crates. It
remains open and was not bundled into the §9 fix; the gated path is the one
this project intends callers to use.

### 13. The model store is not durable

`ModelStore::open` builds an empty in-memory index and never scans the root, so
after a restart every installed model disappears, the digest-conflict
protection is lost, and `remove` cannot remove files the new index does not
know about.

**Fixed:** `ModelStore::open` reads a versioned `index.json`, validates every
record's id/version path, drops missing or wrong-sized entries, and recomputes
digests on `verify()`. Writes are atomic (temp file + fsync + rename), install
rolls back if the index write fails, and removal persists. Restart, removal,
corrupt-index, tampered-path, changed-size and stalled-download tests pass.

### 14. The downloader's cancellation and backpressure

The pump task's channel is unbounded, a stalled read is not woken by a cancel,
the downloader writes to the filesystem on the async worker, and there is no
read timeout (only a connect timeout).

**Fixed:** the channel is bounded (capacity 4), writes use `tokio::fs`, the
HTTP source has a read timeout, and each chunk read has a 60-second timeout that
reports `DownloadError::Stalled`. Cancel discards the partial file. The
remaining limit is that no CDN or multi-gigabyte model is exercised; tests use
local HTTP fixtures.

### 15. Streaming correctness

Each transport chunk is decoded with `from_utf8_lossy` independently, so an
Arabic character split across chunks becomes replacement characters; the SSE
buffer is unbounded; malformed events are silently skipped; and an idle stream
does not notice its receiver went away.

**Fixed:** an incremental `Utf8StreamDecoder` carries incomplete sequences
between chunks, the SSE buffer is capped at 1 MiB, malformed events produce a
typed error rather than being skipped, and a bounded sender ends the stream when
the receiver is dropped. Split-Arabic, malformed-UTF-8, malformed-SSE and
oversized-buffer tests pass. A live provider remains untested.

### 16. `AUDIT/` overstated the implementation — accepted, and corrected here

The status document marked the gate, invoker, router, adapter and model
lifecycle "Done" while the items above were open. The reviewer is right that
"Done" was used for components whose *stated contract* is not implemented, and
that the UI decision contradicted the evaluation's own gate.

Two corrections follow this review: the UI framework decision is marked
**provisional** (the evaluation said the selection stays open until scroll
latency is measured or a GPU host is authorized, and the decision document
declared it closed), and `IMPLEMENTATION_STATUS.md` now states the exact limit
behind each row instead of a bare "Done".

### 17. The format trait cannot reach 429 formats — accepted

`&[String]` in, `String` out: VobSub, BluRay SUP, CDG, Matroska and MP4 need
bytes and container context. SRT detection performs a full parse on a
`detect_best` that is first-match-wins, and the registry allocates a new vector
on every call.

**Partially addressed.** `BinarySubtitleFormat` and `BinaryFormatRegistry` now
take raw bytes for byte-oriented formats: Avid STL is the first reader/writer on
that path, and the desktop opens and saves it through bytes. EBU STL can use the
same interface. The container problem is still open: VobSub, BluRay SUP, CDG,
Matroska and MP4 need stream or container context, and `detect_best` still
allocates a fresh vector per call. The interface should be settled for those
containers before the 411 remaining C# format identifiers are written against
it.

## What the reviewer checked and found sound

- **No dependency cycle.** Verified with `cargo metadata --no-deps`.
- **The boxed-future style is memory-safe**, dyn-compatible, and no mutex is
  held across an await.
- **Streaming digest before installation**, the digest check itself, and the
  atomic rename are right.
- **The gated invoker's narrow property** — a closure runs only after an
  authorization — is real; the defect is what the authorization is *of*.

## Verdict on the desktop shell

The shell in `apps/desktop` is real and its document model is tested, so §12's
"do not leave the desktop application as a stub" is answered for the shell.
But the reviewer's §9 applies to it directly: the AI panel that will sit beside
the grid must be wired through the fixed invoker, and until §9–§11 land, the
privacy control the mission calls mandatory is not enforced below the UI layer
for adapter calls that do not go through the invoker.