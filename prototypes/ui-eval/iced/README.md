# ui-eval-iced — UI framework evaluation prototype (iced)

iced **0.14.0** (latest stable at evaluation time, 2026-12-11). Pinned with `=`
in `Cargo.toml`.

The 10,000-row list is hand-virtualized (spacer + visible window + spacer
driven by `scrollable::Viewport`), because iced 0.14 ships no virtualized list
widget. See `src/main.rs` comments and the evaluation report.

Note on features: default features minus `wgpu` — see `Cargo.toml` comment;
this environment has no GPU and very little free disk/RAM.
