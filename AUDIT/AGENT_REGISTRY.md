# Agent Registry — Subtitle Edit Rust Reengineering

Rewritten 2026-12-15 for the wave-7 engagement. The previous revision assigned
`moonshotai/kimi-k3.1-pro` to independent review and `z-ai/glm-5.3-flash` to two
specialist roles. Both families are excluded by the current mission's model
policy, so those assignments are revoked and replaced below. No Kimi or GLM
endpoint may be used for any delegated work, directly or as a fallback router.

Every model below was verified in the OpenCode catalog on 2026-12-15 and reported
`cost 0` (free endpoint) at that time. Availability is re-checked before each
assignment; a free endpoint can be withdrawn.

## Coordination

| Role | Model | Status |
|---|---|---|
| Coordinator (this session) | `opencode/deepseek-v4.1-flash-free` | active — the platform's default model for this session; the coordinator model is not chosen by the agent. Mission preference for `nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b` is recorded as not applied to this session. |

## Delegated agents

| Agent | Scope | Model | Status |
|---|---|---|---|
| 01 Subtitle formats | `crates/subtitle-formats/` in worktree `se-rust-formats`, branch `wave7/p0-formats` | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | active |
| 05 Privacy / AI orchestration | read-only audit of the privacy gate, credentials, endpoint classification | `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b` | completed (Bolt endpoint degraded) |
| R Independent reviewer | read-only adversarial review of the integration head | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | planned |

## Substitutions and blocks

- **`nvidia/nvidia/nemotron-3.5-bolt-e4b` — BLOCKED.** The endpoint answered
  `DEGRADED function cannot be invoked` on 2026-12-15. The assignment was moved
  to Nemotron 3.5 Lightning, still an NVIDIA free endpoint. No non-NVIDIA
  provider was substituted.
- **`nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b`** was not used for
  coordination because the coordinating session's model is fixed by the
  platform. It remains available for review work.

## Excluded model families

| Family | Catalog example present on 2026-12-15 | Rule |
|---|---|---|
| Kimi | `nvidia/moonshotai/kimi-k3.1-pro` | never use, including aliases, routers, or sub-agents |
| GLM | `nvidia/z-ai/glm-5.3-flash` | never use, including aliases, routers, or sub-agents |

## Notes that bind the shipped product

- NVIDIA endpoints are development and coordination facilities only. The
  application must not embed any development endpoint or shared key; runtime
  providers are configured by the user.
- Credentials never enter the repository, a prompt, a log, a fixture, or a
  document. A delegated agent that needs a credential is given the variable
  name, never the value.
