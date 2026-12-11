# Task Registry — Subtitle Edit Rust Reengineering

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED.

| # | Task | Owner (Agent) | State | Notes |
|---|---|---|---|---|
| 0.1 | Environment & model verification | MAIN | COMPLETED | git 2.53, cargo 1.100.0, gh 2.105.0; 11/11 models verified active |
| 0.2 | Clone zeiad6/subtitleedit + AUDIT extraction | MAIN | COMPLETED | shallow main; AUDIT/ + eng branches fetched |
| 1.1 | Repository audit | Agent 01 | COMPLETED | VERIFIED: counts exact vs source tree |
| 1.2 | Feature parity matrix | Agent 01 | COMPLETED | VERIFIED: 429 formats enumerated, 27/34/33 engines confirmed |
| 1.3 | Rust architecture | Agent 01 | COMPLETED | VERIFIED: 28-crate contract; reconcile with Agent 02 skeleton |
| 1.4 | Migration plan | Agent 01 | COMPLETED | VERIFIED: 4 phases + risk register |
| 2.1 | Rust workspace skeleton | Agent 02 → 02B | IN_PROGRESS | REJECTED at verification: workspace did not compile (core stray `!`), no toolchain pin, CLI package never built, 5 crates missing; 02B reassigned |
| 3.1 | Subtitle format engine | Agent 03 | NOT_STARTED | Wave 3 after 2.1; SRT first |
| 4.1 | ASR engine evaluation | Agent 04 | COMPLETED | VERIFIED vs benchmark JSON + model cards; CC-BY-NC Canary claim confirmed |
| 5.1 | AI provider abstraction design | Agent 05 | IN_PROGRESS | traits + local/cloud/hybrid modes |
| 6.1 | UI framework evaluation | Agent 06 | IN_PROGRESS | Slint vs egui vs iced with measurements |
| 7.1 | Media pipeline design | Agent 07 | COMPLETED | VERIFIED: spawn-ffmpeg strategy, OCR plan, UNVERIFIED lists honest |
| 8.1 | Translation/TTS design | Agent 08 | COMPLETED | VERIFIED: engine counts + cited bytes/lines exact |
| 9.1 | Security baseline | Agent 09 | COMPLETED | VERIFIED: TOMLs parse, seeds exist; lints snippet to apply at skeleton integration |
| 10.1 | Test harness | Agent 10 | NOT_STARTED | after 2.1 |
| 11.1 | CI/CD pipeline | Agent 11 | NOT_STARTED | after 2.1 |