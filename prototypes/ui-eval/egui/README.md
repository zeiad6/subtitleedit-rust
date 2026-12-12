# ui-eval-egui — UI framework evaluation prototype (egui)

egui **0.38.0** (via eframe, glow renderer). Latest stable at evaluation time
(2026-12-11). Pinned with `=` in `Cargo.toml`.

Build and run (see evaluation report appendix for the exact timed commands):

```sh
cargo fetch
cargo build --release
SLINT... n/a; run: ./target/release/ui-eval-egui
```

Headless measurement on this box was done under Xvfb (`xvfb-run`).

Note on features: default features minus `wgpu` plus `glow` — see Cargo.toml
comment; this environment has no GPU and very little free disk/RAM.
