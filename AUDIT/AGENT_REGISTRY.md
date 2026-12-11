# Agent Registry — Subtitle Edit Rust Reengineering

Verified via OpenCode model catalog on 2026-12-11. All candidates confirmed **active**.

## Main coordinator (integration authority)

| Role | Model ID | Status |
|---|---|---|
| MAIN | `nvidia/stepfun-ai/step-5-preview` | active (this session) |

## Architecture reviewer (independent review only)

| Role | Model ID | Status |
|---|---|---|
| REVIEWER | `nvidia/moonshotai/kimi-k3.1-pro` | active |

## Specialist agents

| Agent | Mission-preferred model | Verified OpenCode ID | Status |
|---|---|---|---|
| 01 Repository Audit | nemotron-3.5-super-vl-120b-a12b | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | active |
| 02 Rust Core & Performance | nemotron-3.5-lightning-30b-a3b | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | active |
| 03 Subtitle Formats | step-5-preview (coordinator-led) | `nvidia/stepfun-ai/step-5-preview` | active |
| 04 Local ASR & Audio AI | nemotron-3.5-super-vl-120b-a12b | `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` | active |
| 05 AI Orchestration | minimax-m3.1-flash | `nvidia/minimaxai/minimax-m3.1-flash` | active |
| 06 Desktop UI/UX | minimax-m3.1-flash | `nvidia/z-ai/glm-5.3-flash` | active — SUBSTITUTED 2026-12-11: original `nvidia/minimaxai/minimax-m3.1-flash` returned HTTP 429 (rate limited); task reassigned per mission §03 |
| 07 Video/OCR/Media | nemotron-3.5-lightning-30b-a3b | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | active |
| 08 Translation/TTS/Language | glm-5.3-flash | `nvidia/z-ai/glm-5.3-flash` | active |
| 09 Security & Supply Chain | mistral-large-4 | `nvidia/mistralai/mistral-large-4-1t-a52b` | active |
| 10 Testing/QA | glm-5.3-flash | `nvidia/z-ai/glm-5.3-flash` | active |
| 11 CI/CD/Docs/Release | nemotron-3.5-bolt-e4b | `nvidia/nvidia/nemotron-3.5-bolt-e4b` | active |

Notes:

- `mistralai/mistral-large-4` resolves to `nvidia/mistralai/mistral-large-4-1t-a52b` (Mistral Large 4) in the catalog.
- NVIDIA endpoints are used for development/coordination only. The shipped product must not embed any NVIDIA development endpoint or shared key; runtime providers are user-configured.
- If a specialist model becomes unavailable, the MAIN agent reassigns the task and records the substitution here.