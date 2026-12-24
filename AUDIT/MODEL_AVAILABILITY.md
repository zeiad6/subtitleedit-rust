# Model Availability — measured 2026-12-13

The coordinator (Step 5 Preview) verified the NVIDIA hosted catalogue itself
rather than relying on the mission brief's model list. Every identifier below
was checked against the live endpoint; nothing is assumed.

## How it was measured

```sh
curl -s https://integrate.api.nvidia.com/v1/models     # 200 OK, 33 models
curl -s -o /dev/null -w '%{http_code}' https://integrate.api.nvidia.com/v1/chat/completions \
  -H 'Content-Type: application/json' \
  -d '{"model":"stepfun-ai/step-5-preview","messages":[{"role":"user","content":"hi"}],"max_tokens":1}'
# HTTP 401 Unauthorized access
```

The catalogue listing is public. **Inference is not**: without an API key every
call returns HTTP 401, and this environment holds no `NVIDIA_API_KEY`.
Therefore no hosted model has been *executed* from this environment; what is
verified below is identifier existence, and nothing more.

## The live catalogue, all 33 identifiers

```
bigcode/starcoder2-15b                          nvidia/nemotron-3.5-bolt-e4b
fastino/gliner2-pii                             nvidia/nemotron-3.5-content-safety
google/gemma-3-12b-it                           nvidia/nemotron-3.5-embed-1b
google/gemma-3-4b-it                            nvidia/nemotron-3.5-embed-8b
minimaxai/minimax-m3.1-flash                    nvidia/nemotron-3.5-lightning-30b-a3b
mistralai/mistral-large-4-1t-a52b               nvidia/nemotron-3.5-super-vl-120b-a12b
moonshotai/kimi-k3.1-pro                        nvidia/nemotron-3-ultra-550b-a55b
nvidia/ai-synthetic-video-detector             nvidia/nv-embedqa-mistral-7b-v2
nvidia/cosmos-reason2-8b                        nvidia/nvclip
nvidia/embed-qa-4                               nvidia/riva-translate-4b-instruct-v2
nvidia/ising-calibration-1.5-31b                perplexity-ai/pplx-decider-v1.3
nvidia/llama-3.1-nemoguard-8b-topic-control     poolside/laguna-xs-2.1
nvidia/llama-3.1-nemotron-safety-guard-8b-v3    snowflake/arctic-embed-l
nvidia/llama-3.2-nemoretriever-1b-vlm-embed-v1  stepfun-ai/step-5-preview
nvidia/llama-3.2-nv-embedqa-1b-v1               thinkingmachines/inkling-2-mini
nvidia/nemotron-3-nano-omni-30b-a3b-reasoning   thinkingmachines/inkling-2-small
                                               z-ai/glm-5.3-flash
```

## Brief candidates, checked one by one

| Candidate as written in the brief | Verified identifier | Status |
|---|---|---|
| Step 5 Preview (primary coordinator) | `stepfun-ai/step-5-preview` | **VERIFIED in catalogue** |
| `minimaxai/minimax-m3.1-flash` | `minimaxai/minimax-m3.1-flash` | **VERIFIED** |
| `nvidia/nemotron-3.5-super-vl-120b-a12b` | `nvidia/nemotron-3.5-super-vl-120b-a12b` | **VERIFIED** |
| `nvidia/nemotron-3.5-lightning-30b-a3b` | `nvidia/nemotron-3.5-lightning-30b-a3b` | **VERIFIED** |
| `z-ai/glm-5-3-flash` | **`z-ai/glm-5.3-flash`** — the brief's spelling is wrong | **CORRECTED** |
| `poolside/laguna-xs-2.1` | `poolside/laguna-xs-2.1` | **VERIFIED** |
| Mistral Large 4 | **`mistralai/mistral-large-4-1t-a52b`** — the brief's spelling is wrong | **CORRECTED** |
| `nvidia/riva-translate-4b-instruct-v2` | `nvidia/riva-translate-4b-instruct-v2` | **VERIFIED** |
| `nvidia/ising-calibration-1.5-31b` | `nvidia/ising-calibration-1.5-31b` | **VERIFIED** |
| `nvidia/nemotron-3-ultra-550b-a55b` | `nvidia/nemotron-3-ultra-550b-a55b` | **VERIFIED** |
| `nvidia/nemotron-3.5-content-safety` | `nvidia/nemotron-3.5-content-safety` | **VERIFIED** |
| Nemotron Safety Guard 8B v3.1 | **`nvidia/llama-3.1-nemotron-safety-guard-8b-v3`** | **CORRECTED identifier** |
| PaliGemma | **ABSENT from the catalogue** | **NOT AVAILABLE hosted** |
| Nemotron 3 Nano Omni | `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning` | **VERIFIED** |
| `nvidia/nemotron-3.5-bolt-e4b` | `nvidia/nemotron-3.5-bolt-e4b` | **VERIFIED** |
| `thinkingmachines/inkling-2-small` | `thinkingmachines/inkling-2-small` | **VERIFIED** |
| `thinkingmachines/inkling-2-mini` | `thinkingmachines/inkling-2-mini` | **VERIFIED** |
| Kimi K3.1 Pro (earlier waves recorded it unavailable) | `moonshotai/kimi-k3.1-pro` | **NOW AVAILABLE in the catalogue** |

## What could not be verified, and why

| Claim | Status | Reason |
|---|---|---|
| Context length, modalities, function calling, licence of each model | **UNVERIFIED** | the catalogue listing carries only `id`, `object`, `created`, `owned_by`; the per-model metadata endpoint was not interrogated |
| Free hosted endpoint vs paid partner endpoint | **UNVERIFIED** | pricing is not in the listing; no key to probe |
| Downloadable weights | **UNVERIFIED** | no weights were downloaded; a catalogue listing is not proof of a free download |
| Tool-calling support of `stepfun-ai/step-5-preview` | **UNVERIFIED** | a 401 replaces any inference attempt |
| Any inference result | **BLOCKED** | HTTP 401 on every unauthenticated call |

No key was requested, generated or stored for this audit. The rule stands: a
key belongs to the operator through `NVIDIA_API_KEY` or a secret manager, never
in source, logs, fixtures or commits.

## Routing that follows from the measurements

The routing table in the brief is adopted, with the corrections above and the
honest limit that no route has been *executed* from this environment:

| Task | Model | Basis |
|---|---|---|
| Coordination and integration | `stepfun-ai/step-5-preview` | verified identifier |
| Complex implementation | `minimaxai/minimax-m3.1-flash` | verified identifier |
| Parallel implementation | `nvidia/nemotron-3.5-lightning-30b-a3b` | verified identifier |
| Independent review | `moonshotai/kimi-k3.1-pro` | now present in the catalogue, where earlier waves recorded it unavailable; still **UNVERIFIED** because no key exists to run it |
| Visual review | `nvidia/nemotron-3.5-super-vl-120b-a12b` | verified identifier |
| Translation evaluation | `nvidia/riva-translate-4b-instruct-v2` | verified identifier |
| Safety evaluation | `nvidia/nemotron-3.5-content-safety` | verified identifier |
| Debugging and independent review | `z-ai/glm-5.3-flash` | verified identifier, spelling corrected |
| Long-running engineering | `poolside/laguna-xs-2.1` | verified identifier |
| Audio/video experiments | `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning` | verified identifier |
| Lightweight tasks | `nvidia/nemotron-3.5-bolt-e4b` | verified identifier |
| PaliGemma OCR experiment | — | **NOT PURSUED**: absent from the catalogue; local Tesseract already runs (W5b) |

## Wave 4 measurement — 2026-12-13 (later the same day)

The OpenCode runtime's own catalogue was read directly (`tools.opencode.models`):
**94 models** under several providers, and the NVIDIA provider carries every
identifier above with status `active`. Inference is proven reachable *through
this harness*: the coordinator runs on `nvidia/stepfun-ai/step-5-preview`, and
the five wave-4 agents run on `nvidia/minimaxai/minimax-m3.1-flash`,
`nvidia/z-ai/glm-5.3-flash` and `nvidia/nvidia/nemotron-3.5-lightning-30b-a3b`
with their outputs returning. That is execution evidence for the models used,
delivered by the harness's own routing — it is **not** an operator-supplied
`NVIDIA_API_KEY`, and the direct `integrate.api.nvidia.com` 401 result above
still stands for any code path that talks to that endpoint itself. Two separate
facts, recorded separately:

| Claim | Status |
|---|---|
| Catalog identifiers exist | VERIFIED (twice: curl listing + runtime catalogue) |
| Inference works through the OpenCode harness | VERIFIED — the wave-4 agents produced committed work on these models |
| Direct NVIDIA API inference with a key | UNVERIFIED — no operator key in this environment |
| Free vs paid endpoint terms | UNVERIFIED — not probed; no paid usage was authorized or made |

No key was requested, generated or stored.

## Wave 5 measurement — 2026-12-14

The OpenCode runtime catalogue was read again with the models tool. All
**17 NVIDIA identifiers named in the mission brief are present, `active` and
listed with `cost: 0`** through this harness:

```
nvidia/stepfun-ai/step-5-preview
nvidia/nvidia/nemotron-3-ultra-550b-a55b
nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b
nvidia/nvidia/nemotron-3.5-lightning-30b-a3b
nvidia/nvidia/nemotron-3.5-bolt-e4b
nvidia/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning
nvidia/nvidia/nemotron-3.5-content-safety
nvidia/nvidia/llama-3.1-nemotron-safety-guard-8b-v3
nvidia/nvidia/riva-translate-4b-instruct-v2
nvidia/nvidia/ising-calibration-1.5-31b
nvidia/minimaxai/minimax-m3.1-flash
nvidia/moonshotai/kimi-k3.1-pro
nvidia/z-ai/glm-5.3-flash
nvidia/mistralai/mistral-large-4-1t-a52b
nvidia/poolside/laguna-xs-2.1
nvidia/thinkingmachines/inkling-2-small
nvidia/thinkingmachines/inkling-2-mini
```

Use and availability evidence this wave:

| Use | Model | Result |
|---|---|---|
| Coordinator / orchestration | `nvidia/stepfun-ai/step-5-preview` | verified active and free through this harness; the wave's implementation and integration were performed serially by MAIN, and the model was then asked for the independent final review recorded in `AUDIT/AGENT_REPORTS.md` |
| Independent security re-review | `nvidia/nvidia/nemotron-3-ultra-550b-a55b` | genuine child session `ses_d899d8171ffeVvURlqFSSKiUpA` returned a CLEAN report over the named boundaries; recorded in `AUDIT/SECURITY_REVIEW.md` |
| Wave-4 specialists | MiniMax, GLM, Nemotron Lightning | produced committed work; unchanged record above |

The runtime catalogue's `cost: 0` is a fact about this harness's billing, not a
promise about NVIDIA's public endpoint. The direct `integrate.api.nvidia.com`
result remains HTTP 401 without an operator key, and no code path in this
repository talks to a hosted NVIDIA endpoint. No key was requested or stored.

## Wave 15 measurement — 2026-12-20

Re-probed through this harness with a tiny `opencode run` turn that asked for
`PONG` and checked the exit code (`/tmp/opencode/vantyx-model-probes.log`):

| Identifier | Probe result | Standing under the Wave 15 governance rule |
|---|---|---|
| `opencode/deepseek-v4.1-flash-free` | `PONG`, exit 0 | **primary coordinator** |
| `nvidia/stepfun-ai/step-5-preview` | `PONG`, exit 0 | allowed free worker |
| `nvidia/nvidia/nemotron-3.5-bolt-e4b` | `PONG`, exit 0 | allowed free worker |
| `opencode/muse-ember-1.1-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/subq-savant-1.4-free` | `PONG`, exit 0 | allowed free worker |
| `nvidia/moonshotai/kimi-k3.1-pro` | `PONG`, exit 0 | **FORBIDDEN** — Moonshot/Kimi provider is out of scope regardless of availability |

A second probe set (`/tmp/opencode/modeltest2_results.txt`) recorded exit 0 for
`opencode/subq-savant-1.4-free`, `opencode/iceman-free`,
`nvidia/nvidia/nemotron-3.5-super-vl-120b-a12b`,
`nvidia/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning`,
`opencode/nemotron-3.5-super-vl-free`, `opencode/muse-ember-1.1-free`,
`nvidia/poolside/laguna-xs-2.1`, `nvidia/thinkingmachines/inkling-2-mini` and
`nvidia/thinkingmachines/inkling-2-small`; it timed out (exit 124) for
`nvidia/nvidia/nemotron-3.5-bolt-e4b`,
`nvidia/minimaxai/minimax-m3.1-flash` and `nvidia/qwen/qwen4-35b-a3b` in that
run. An exit 0 there records harness reachability, not a verified answer; the
`PONG` table above is the stronger evidence.

Wave 15 governance rule enforced by the coordinator: no Kimi/Moonshot, no
GLM/Zhipu, and no paid inference or paid provider keys. Only identifiers with
a recorded successful probe and no paid access are dispatched, and their
actual output is still reviewed and tested before commit. The historical
sections above keep their own wave's record and do not authorize later use of
a provider the current rule forbids.

## Wave 16 re-probe — 2026-12-20 (after the free usage limit)

A second `PONG` probe run (`/tmp/opencode/free-probes-2026-12-20b.log`) with a
90-second timeout per model recorded:

| Identifier | Probe result | Standing |
|---|---|---|
| `opencode/muse-ember-1.1-free` | `PONG`, exit 0 | allowed free worker, but a delegated format subagent on this model failed with "Free usage limit reached" |
| `opencode/subq-savant-1.4-free` | `PONG`, exit 0 | allowed free worker |
| `nvidia/stepfun-ai/step-5-preview` | timed out (exit 124, no output) | not dispatched |
| `nvidia/nvidia/nemotron-3.5-bolt-e4b` | timed out (exit 124, no output) | not dispatched |

The probe confirms harness reachability only; the delegated sessions are
recorded with their actual outcome in `AUDIT/AGENT_EXECUTION_LOG.md`.

## Wave 16 wider free probe — 2026-12-20c

A wider `PONG` probe (`/tmp/opencode/free-probes-2026-12-20c.log`, 75-second
timeout per model) tested the remaining free identifiers so the Wave 16
format prompts could be spread across distinct models:

| Identifier | Probe result | Standing |
|---|---|---|
| `opencode/flint-v1.1-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/hy4-flash-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/iceman-free` | `PONG`, exit 0 after two overloaded retries | allowed but slow; not dispatched |
| `opencode/mimo-v2.6-flash-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/nemotron-3.5-lightning-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/nemotron-3.5-super-vl-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/muse-ember-1.1-free` | `PONG`, exit 0 | allowed free worker |
| `opencode/subq-savant-1.4-free` | `PONG`, exit 0 | allowed free worker |
| `openrouter/qwen/qwen3.8-27b:free` | error, unavailable for free (paid slug only) | not dispatched |
| `openrouter/google/gemma-4-31b-it:free` | error, no endpoint matching guardrail/data policy | not dispatched |
| `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free` | error (no endpoint) | not dispatched |
| `openrouter/inclusionai/ling-3.0-flash-fin:free` | error (no endpoint) | not dispatched |

No Kimi/Moonshot, GLM/Zhipu or paid provider was probed or dispatched. The
first U1 dispatch on `opencode/hy4-flash-free` and the first U3 dispatch on
`opencode/mimo-v2.6-flash-free` both failed immediately with "Free usage limit
reached" despite the `PONG` probe; U1 was retried on `opencode/iceman-free` and
U3 on `opencode/muse-ember-1.1-free`, while U6 completed on muse-ember. The
probe is reachability evidence only, not a quota guarantee. Wave 16 dispatches
(sessions recorded in `AUDIT/AGENT_EXECUTION_LOG.md`):

| Prompt | Worktree | Model |
|---|---|---|
| E3a | `/tmp/opencode/w16-formats-e3a` | `opencode/flint-v1.1-free` |
| U1 | `/tmp/opencode/w16-formats-u1` | `opencode/hy4-flash-free` |
| U3 | `/tmp/opencode/w16-formats-u3` | `opencode/mimo-v2.6-flash-free` |
| U4 | `/tmp/opencode/w16-formats-u4` | `opencode/nemotron-3.5-lightning-free` |
| U5 | `/tmp/opencode/w16-formats-u5` | `opencode/nemotron-3.5-super-vl-free` |
| U6 | `/tmp/opencode/w16-formats-u6` | `opencode/muse-ember-1.1-free` |
| U7 | `/tmp/opencode/w16-formats-u7` | `opencode/subq-savant-1.4-free` |

## Consequence for this repository

The AI provider surface stays exactly where it was: the traits, gate, invoker,
router, model store and one OpenAI-compatible adapter are implemented and
tested against a loopback server, and **no hosted provider is claimed to work**.
Wiring a hosted NVIDIA adapter is task 4.2 in `AUDIT/UPDATED_ROADMAP.md` and is
blocked on a key, not on code.