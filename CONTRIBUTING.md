# Contributing

## Ground rules

- **Rust only** for application code. Native C/C++ libraries are allowed only
  as isolated media or inference dependencies behind a safe Rust interface, and
  only with a written justification (see `AUDIT/RUST_ARCHITECTURE.md`).
- Every claim of "works", "fast", or "accurate" must come with a command you
  ran. Paste the output in the PR description. No exceptions.
- Never commit secrets, API keys, or model weights. Cloud credentials belong in
  the OS keychain at runtime, never in the repo. Until the keychain source lands
  (D-058), the desktop AI panel reads the token from a named environment
  variable at call time and saves only the variable name.
- One logical change per commit, with a message that says why before what.

## Local gates

```sh
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

CI runs these on ubuntu, windows, and macos; a red CI blocks the merge.

The media tests need `ffmpeg`/`ffprobe` and the OCR integration test needs
`tesseract` with `eng.traineddata`. Each test skips and passes when its tool is
missing, so contributors without them still get a green suite; install the
tools to exercise the real decode and recognition paths.

## Where to put things

- New format support → `crates/subtitle-formats/src/<family>.rs` + tests in
  `tests/fixtures_parity.rs` with fixtures copied from the original repo
  (`src/tests/...`). Track progress in `AUDIT/SUBTITLE_FORMATS_PROGRESS.md`.
- New provider → a trait implementation in `cloud-providers` or
  `local-providers` plus a registry entry; the privacy gate must classify it.
- New fuzz target → `fuzz/fuzz_targets/` (separate workspace; see
  `AUDIT/FUZZING_PLAN.md`).

## Divergence from the C# original

The C# tree at `src/` is the specification, not a dependency. Where the Rust
port deliberately diverges, say so in the module doc comment and record it in
`AUDIT/SUBTITLE_FORMATS_PROGRESS.md` (or the relevant AUDIT document) with the
C# file and line that justify the behavior.