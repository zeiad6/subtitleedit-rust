# Task Registry — Subtitle Edit Rust Reengineering

States: NOT_STARTED, IN_PROGRESS, BLOCKED, REVIEW_REQUIRED, TESTING, COMPLETED.

| # | Task | Owner (Agent) | State | Notes |
|---|---|---|---|---|
| 0.1 | Environment & model verification | MAIN | COMPLETED | git 2.53, cargo 1.100.0, gh 2.105.0; 11/11 models verified active |
| 0.2 | Clone zeiad6/subtitleedit + AUDIT extraction | MAIN | COMPLETED | shallow main; AUDIT/ + eng branches fetched |
| 1.1 | Repository audit | Agent 01 | IN_PROGRESS | AUDIT/REPOSITORY_AUDIT.md |
| 1.2 | Feature parity matrix | Agent 01 | IN_PROGRESS | AUDIT/FEATURE_PARITY.md (429 formats) |
| 1.3 | Rust architecture | Agent 01 | IN_PROGRESS | AUDIT/RUST_ARCHITECTURE.md |
| 1.4 | Migration plan | Agent 01 | IN_PROGRESS | AUDIT/MIGRATION_PLAN.md |
| 2.1 | Rust workspace skeleton | Agent 02 | IN_PROGRESS | crates/ layout per mission §06 |
| 3.1 | Subtitle format engine | Agent 03 | NOT_STARTED | Wave 3 after 2.1; SRT first |
| 4.1 | ASR engine evaluation | Agent 04 | IN_PROGRESS | AUDIT/ASR_ENGINE_EVALUATION.md |
| 5.1 | AI provider abstraction design | Agent 05 | IN_PROGRESS | traits + local/cloud/hybrid modes |
| 6.1 | UI framework evaluation | Agent 06 | IN_PROGRESS | Slint vs egui vs iced with measurements |
| 7.1 | Media pipeline design | Agent 07 | COMPLETED | VERIFIED: spawn-ffmpeg strategy, OCR plan, UNVERIFIED lists honest |
| 8.1 | Translation/TTS design | Agent 08 | IN_PROGRESS | AUDIT/TRANSLATION_TTS_DESIGN.md |
| 9.1 | Security baseline | Agent 09 | IN_PROGRESS | deny.toml, gitleaks, threat model |
| 10.1 | Test harness | Agent 10 | NOT_STARTED | after 2.1 |
| 11.1 | CI/CD pipeline | Agent 11 | NOT_STARTED | after 2.1 |