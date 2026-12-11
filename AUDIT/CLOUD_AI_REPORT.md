# Cloud AI Adapter Plan — Subtitle Edit Rust Reengineering

**Status:** adapter and disclosure design. No authenticated provider request, billable request, inference call, or provider model listing was made for this report. Public documentation and unauthenticated metadata were checked.

**Scope:** the first cloud-provider wave, authentication, capability negotiation, configuration-time pricing verification, first-use disclosure, routing/fallback, and offline behavior. The common provider boundary and privacy gate are defined in `AUDIT/AI_PROVIDER_ARCHITECTURE.md`.

---

## 1. Decisions

1. **First wave:** OpenAI, Anthropic, Google Gemini, OpenRouter, and a conservative generic OpenAI-compatible adapter.
2. **NVIDIA NIM is separate:** it is a self-hosted/enterprise adapter with license and management metadata. NVIDIA-hosted API Catalog/development endpoints are coordination aids only, never shipped runtime backends.
3. **No key ships with the application.** Every provider is user-configured and its credential is stored in the OS keyring through the Rust `keyring` crate.
4. **Prices are never hardcoded.** The application verifies a current official source at configuration time, records source and timestamp, and displays “not verified” when it cannot verify a price.
5. **A disclosure precedes the first request to a provider.** It identifies the destination, model, data classes, provider policy, retention/training statement, and price status.
6. **Health checks contain no user data.** They use metadata/readiness endpoints and never send a subtitle, media excerpt, prior response, or a billable inference probe by default.
7. **Consent is provider-, endpoint-, account-, and policy-specific.** A fallback to another provider requires that provider's own disclosure and consent.

---

## 2. First-wave provider order

The order is an implementation order, not a quality or price ranking.

| Priority | Adapter | Why it is in wave 1 | Modality scope proposed |
|---:|---|---|---|
| 1 | **OpenAI** | Reference API, dedicated STT and embeddings, and a clear policy surface | text generation, translation, transcription, embeddings; OCR/vision where the selected model supports it |
| 2 | **Anthropic** | Distinct Messages API, important long-context/text use, and explicit commercial terms | text generation and translation; image input if the selected model supports it |
| 3 | **Google Gemini** | Distinct API shape plus an important paid/unpaid data-handling distinction | text generation/translation, multimodal input, embeddings |
| 4 | **OpenRouter** | Broad model catalog and route selection, with a distinct upstream-provider policy surface | text generation/translation; other modalities only when the selected upstream advertises them |
| 5 | **Generic OpenAI-compatible** | Covers user-controlled and self-managed OpenAI-like endpoints without pretending they are identical to OpenAI | text generation/translation first; extensions remain opt-in |
| Separate | **NVIDIA NIM** | Enterprise/self-hosted deployment, OpenAI-compatible inference, and explicit license/readiness metadata | self-hosted text generation/translation/embeddings where the deployed model supports them |

The remaining engines in the original 32-entry translation UI list can be added as dedicated adapters or mapped to a conservative compatible adapter, but none is silently treated as OpenAI merely because it uses a similar JSON shape.

---

## 3. Provider and authentication matrix

| Provider / adapter | Authentication | Base endpoint family | Credential type in keyring | Authentication health signal |
|---|---|---|---|---|
| OpenAI | `Authorization: Bearer <key>` | `https://api.openai.com/v1` | API key | Authenticated model-list request; never an inference probe by default. |
| Anthropic | `x-api-key: <key>` plus `anthropic-version` | `https://api.anthropic.com/v1` | API key | Model-list request if supported by the account/API; otherwise configuration-level validation. |
| Gemini | `x-goog-api-key: <key>` | `https://generativelanguage.googleapis.com/v1beta` | API key | Model-list request. The account must also be classified paid/unpaid for disclosure. |
| OpenRouter | `Authorization: Bearer <key>` | `https://openrouter.ai/api/v1` | API key | Authenticated model-list request. |
| Generic OpenAI-compatible | None, bearer, named header, or custom scheme | User-configured HTTPS endpoint | API key/token if required | Optional `GET /models`; if unsupported, capability state is `unknown`. |
| Self-hosted NVIDIA NIM | User-configured bearer/API key; may be none inside a trusted private deployment | User-configured NIM endpoint | API key if required | `/v1/health/ready`, `/v1/metadata`, and `/v1/license`. |

### Authentication rules

- No API key is embedded in source, default settings, examples, fixtures, logs, or documentation.
- The provider file contains only a keyring reference such as `provider/openai/default`.
- The keyring entry is created by an explicit masked input in the UI. There is no plaintext fallback.
- A user may configure a separate credential per provider, endpoint, and account label. The account label is for disclosure (“Production”, “Personal”, “Vendor A”), not a secret.
- The UI sends the key only to the provider it belongs to. A changed endpoint invalidates the prior acknowledgement and requires a destination review.
- A key is never placed in a URL, query string, export, crash report, or provider error body.
- If a provider requires an OAuth flow, the browser/token exchange is a separate adapter; the token is stored in keyring and refreshed without persisting the refresh token elsewhere.

---

## 4. Why the first-wave providers need dedicated adapters

| Concern | OpenAI | Anthropic | Gemini | OpenRouter | Generic compatible | NIM (self-hosted) |
|---|---|---|---|---|---|---|
| Auth | Bearer | API-key header + version | API-key header | Bearer | Configurable | Deployment-specific |
| Generation request | Chat/Responses body | `messages[]`, separate system content, required `max_tokens` | `contents[]` / `parts[]`, model in URL | Chat-compatible body plus routing preferences | Chat-compatible subset | OpenAI-compatible body |
| Text extraction | Choice/message or response output | `content[]` typed blocks | `candidates[]` → content parts | Choice content plus provider metadata | Usually `choices[].message.content` | Choice content |
| STT | Dedicated audio endpoint | Not first-wave | Model-specific audio/generation support | Upstream dependent | Endpoint dependent | Deployment/model dependent |
| Embeddings | Dedicated endpoint | Not first-wave | Dedicated endpoint | Upstream/model dependent | Endpoint dependent | Deployment/model dependent |
| Structured output | Model/schema dependent | Tool/schema features differ | Schema features differ | Upstream/model dependent | Must be negotiated | Model/deployment dependent |
| Pricing metadata | Official OpenAI pricing | Official Anthropic pricing | Official Gemini pricing, tier-dependent | Selected model/upstream route | Provider's own source | Operator contract; NIM license is separate |
| Key policy risk | Plan/settings dependent | Commercial plan/contract dependent | **Paid versus unpaid matters** | **Upstream provider varies** | Unknown unless documented | Operator controls deployment |

The C# tree confirms these differences. Anthropic sends `x-api-key` and parses `stop_reason` plus a first `text` field (`src/src/libuilogic/AutoTranslate/AnthropicTranslate.cs`, lines 47–123). Gemini places the model in the URL and parses a first `text` field (`src/src/libuilogic/AutoTranslate/GeminiTranslate.cs`, lines 55–138). OpenRouter uses bearer auth and a first `content` field (`src/src/libuilogic/AutoTranslate/OpenRouterTranslate.cs`, lines 87–158). The generic adapter already needs compatibility work for optional model IDs and `chat_template_kwargs.enable_thinking` (`src/src/libuilogic/AutoTranslate/OpenAiCompatibleTranslate.cs`, lines 49–137).

### 4.1 OpenAI adapter notes

- Use the OpenAI API reference as the source of truth for request fields: https://platform.openai.com/docs/api-reference/chat
- Keep chat completions for the straightforward translation path, while the generation adapter can also support the Responses API where its features are required.
- Use the dedicated audio-transcription endpoint for STT. Current OpenAI documentation recommends `gpt-transcribe` for recorded speech and notes that several older specialized transcription models are deprecated; the adapter must not hardcode a deprecated model as the only option: https://platform.openai.com/docs/guides/speech-to-text
- The Responses/chat response parser must handle text plus provider-defined structured parts, not blindly decode the first JSON string.
- Model discovery and aliases are configuration-time data; “latest” aliases must not be turned into a hardcoded model constant.

### 4.2 Anthropic adapter notes

- API reference: https://docs.anthropic.com/en/api/messages
- Send `anthropic-version` explicitly and retain it as adapter metadata.
- Treat `content` as a list of typed blocks. A text block, tool block, refusal, and empty content are different outcomes.
- Map `stop_reason` explicitly. In particular, `max_tokens` is a truncated result and must not be recorded as a complete translation.
- Anthropic is a text/vision provider in this wave; it is not a generic transcription, embedding, or TTS provider.

### 4.3 Gemini adapter notes

- Text-generation reference: https://ai.google.dev/gemini-api/docs/text-generation
- Embeddings reference: https://ai.google.dev/gemini-api/docs/embeddings
- The model is part of the request path, not merely a body field. Canonicalize it before request construction.
- Parse candidates and parts, then distinguish a prompt block from a finish reason or an empty candidate.
- The paid/unpaid account classification is a required disclosure input, not an optional label.

### 4.4 OpenRouter adapter notes

- Quickstart: https://openrouter.ai/docs/quickstart
- FAQ: https://openrouter.ai/docs/faq
- Privacy policy: https://openrouter.ai/privacy
- OpenRouter may route a request to an upstream model provider. The effective provider/route, privacy preference, and data-collection setting must be visible before consent and rechecked if routing changes.
- A single OpenRouter endpoint does not imply one uniform upstream retention or training policy.

### 4.5 Generic OpenAI-compatible adapter notes

- Default to the smallest common request/response subset.
- Treat `model`, JSON mode, tools, reasoning fields, and vendor extensions as negotiated capabilities.
- A compatible-looking error body is not evidence that a capability works. Unsupported fields are omitted, not repeatedly retried with user payloads.
- Require HTTPS for a remote endpoint. A literal loopback HTTP endpoint is local and follows the loopback policy in `AUDIT/AI_PROVIDER_ARCHITECTURE.md`.
- A user-defined endpoint has an **unverified** policy unless the user supplies a documentation URL that the application verifies.

### 4.6 NVIDIA NIM adapter notes

- NIM overview: https://developer.nvidia.com/nim
- NIM API reference: https://docs.nvidia.com/nim/large-language-models/latest/reference/api-reference
- NIM exposes OpenAI-compatible inference plus management endpoints such as `/v1/health/ready`, `/v1/metadata`, and `/v1/license`.
- Separate three things in the UI: NIM runtime/container license, model-weight license, and the operator's service terms.
- A NIM license endpoint result does not grant the application rights to redistribute the model or container.
- **The hosted NVIDIA development/API Catalog service is not a configured default, fallback, health target, or runtime backend in the shipped product.** It may be used by developers during coordination, never as a hidden product dependency.

---

## 5. Capability negotiation

### 5.1 Negotiation sources

Use this order:

1. built-in adapter capability declaration;
2. user-configured model descriptors;
3. provider model/metadata endpoint;
4. an explicitly approved, fixed-string contract probe for capabilities that cannot be learned otherwise.

No source in this sequence may use user content.

### 5.2 Conservative defaults

If a provider does not document a capability, the result is `false` or `unknown`, not `true`. For example:

- `streaming=false` until the selected model/adapter pair advertises it;
- `tool_calling=false` until schema/tool support is known;
- `structured_output=false` until the provider documents the selected mode;
- context limit `unknown`, not an invented value;
- rate limit `unknown`, not an invented requests-per-minute value.

### 5.3 Cache and invalidation

Negotiated metadata is cached with:

- provider ID and canonical endpoint;
- account/credential label;
- selected model ID;
- adapter version;
- retrieval timestamp;
- source URL or endpoint;
- response digest when available.

The cache is invalidated by a model change, endpoint change, key/account change, adapter upgrade, or explicit refresh. A stale cache cannot satisfy the first-use disclosure because the effective provider/policy version may have changed.

### 5.4 Health checks

| Provider | Preferred metadata check | Prohibited default probe |
|---|---|---|
| OpenAI | Model-list endpoint | Any transcript, prompt, image, or audio payload |
| Anthropic | Model-list endpoint if available | Any prompt or media payload |
| Gemini | Model-list endpoint | Any prompt, image, audio, or embedding sample |
| OpenRouter | Model-list endpoint | Any prompt or media payload |
| Generic compatible | Optional `GET /models` | Any user or billable inference sample |
| NIM | `/v1/health/ready`, `/v1/metadata`, `/v1/license` | Any inference payload |

A fixed-string contract probe is a separate, explicitly labelled action because it may be billable and creates a provider-side record.

---

## 6. Pricing verification and display

### 6.1 No hardcoded prices

No provider price is embedded in source or this report. The registry stores a **pricing metadata source**, not a permanent price. At configuration time, the application may fetch an official source and store a dated cache entry.

A price record has this shape:

```text
provider_id
model_id
upstream_provider_id (OpenRouter/NIM only)
billing_unit             # input token, output token, request, audio minute, image, page, ...
currency
amount
source_url
source_kind              # official page, official API, operator contract
retrieved_at
source_digest
valid_until (if supplied)
status                    # verified | stale | unknown | conflicting
```

### 6.2 Verification algorithm

1. Resolve the pricing source from the built-in provider policy or a user-supplied official source.
2. Fetch it only as an explicit configuration/refresh action and only through the privacy-gated client.
3. Record the URL, retrieval time, and optional digest. Do not silently follow an unverified redirect.
4. Normalize units without changing the provider's currency; preserve the raw source value.
5. Bind the price to the exact model ID and, where applicable, the upstream provider/route.
6. If sources conflict, show **conflicting** and link both; do not pick the cheapest number.
7. If the source cannot be parsed or verified, show **not verified**. Never infer a price from a similarly named model.
8. Before a billable call, show the latest known price and its age. An expired/unknown entry is not presented as a guaranteed estimate.
9. OpenRouter's price is for the selected model/route; it is not a universal OpenRouter price and does not automatically equal the upstream provider's direct price.
10. Gemini's display must identify paid versus unpaid account context because the applicable service terms/pricing differ.

### 6.3 Official source catalogue

| Provider | Preferred source | Notes |
|---|---|---|
| OpenAI | https://openai.com/api/pricing/ | Bind to exact model and billing unit; recheck deprecations. |
| Anthropic | https://www.anthropic.com/pricing | Bind input/output units to the selected model. |
| Gemini | https://ai.google.dev/gemini-api/docs/pricing | Show paid/unpaid tier context. |
| OpenRouter | https://openrouter.ai/models and provider metadata exposed by OpenRouter | Bind to model and upstream route. |
| Generic compatible | User-supplied official pricing URL/API | Label “user-provided source” until verified. |
| NIM | Operator contract/deployment metadata plus NIM license metadata | NIM license is not an inference-price source. |

Source URLs are configuration-time data and can change. A failed fetch must never block an otherwise configured provider; it changes only the price display to **not verified**.

### 6.4 Exact price display wording

When a current value is available:

```text
Estimated cost: {amount} {currency} per {billing_unit}
Model: {model_id}
Provider/route: {provider_or_upstream}
Source: {source_url}
Verified: {timestamp}
```

When it is not available:

```text
Cost estimate: Not verified
The current price for this model and billing unit could not be verified. The provider may still charge for this request.
Source checked: {source_url or "No verified source supplied"}
Last checked: {timestamp or "Never"}
```

When stale:

```text
Cost estimate: Stale — {last_known_amount} {currency} per {billing_unit}
Verified: {old_timestamp}
Refresh the price before relying on this amount. The provider may charge a different amount.
```

The UI must not show a currency amount without its source, model, unit, and verification time.

---

## 7. First-use data-transfer disclosure

### 7.1 When the disclosure appears

There are two separate disclosures.

A **metadata-only check disclosure** appears before the first authenticated metadata request to a provider. It names the destination and account, states that no user content is included, and does **not** grant permission to send a task payload.

A **task-data disclosure** appears before the first user-data request for a given:

- provider ID and adapter;
- canonical endpoint origin;
- credential/account label;
- effective upstream route, if selectable;
- model and task category;
- disclosure/policy version.

Adding a new model, changing the endpoint, changing an OpenRouter upstream route, or refreshing a changed policy requires review again. Acknowledgement for provider A never carries over to provider B.

Unauthenticated public documentation and pricing pages do not send a credential or task payload, but the UI still states when a configuration refresh will contact a network endpoint. Any authenticated request, including a health check, waits for the metadata-only disclosure. Approval of that check does not replace the task-data disclosure.

### 7.2 Exact dialog layout

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Send task data to {provider}?                                       │
├──────────────────────────────────────────────────────────────────────┤
│ The next operation will send data from this device to {provider}.    │
│ The data listed below will leave this device and will be handled     │
│ under the provider's terms, not under Subtitle Edit's privacy        │
│ promise. Subtitle Edit cannot delete or control data already handled │
│ by the provider.                                                     │
│                                                                      │
│ Destination       {canonical_endpoint}                              │
│ Provider          {provider_display_name}                           │
│ Model             {model_id_or_unknown}                             │
│ Operation         {task_category_and_plain_description}             │
│ Data sent         {subtitle_text | audio_file | image_file | ...}    │
│ Credential        {account_label} (the key is sent to the provider)  │
│ Retention         {verified_retention_statement_or_unknown}        │
│ Model improvement {verified_training_statement_or_unknown}          │
│ Cost estimate     {verified_price_or_not_verified}                  │
│ Policy            {policy_url} (reviewed {date_or_unknown})         │
│                                                                      │
│ {provider-specific wording from Section 7.4}                         │
│                                                                      │
│ [ ] I understand that the data listed above will leave this device. │
│                                                                      │
│                                       [Cancel]  [Allow and continue]  │
└──────────────────────────────────────────────────────────────────────┘
```

Buttons:

- **Cancel** — no key retrieval, no file open, no request.
- **Allow and continue** — record the scoped acknowledgement and authorize exactly the described request.

The checkbox is mandatory. “Allow and continue” without a checked acknowledgement does nothing. The provider-specific wording is shown above the acknowledgement before either button becomes actionable.

### 7.3 Metadata-only provider check

Before an authenticated model/metadata, readiness, account, or price request, the UI uses a separate disclosure:

```text
┌──────────────────────────────────────────────────────────────────────┐
│ Check provider information?                                         │
├──────────────────────────────────────────────────────────────────────┤
│ Connect to {provider}?                                              │
│                                                                      │
│ Destination       {canonical_endpoint}                              │
│ Account           {account_label}                                   │
│ Request           {model_metadata | readiness | account | price}    │
│ Credential        the API key is sent to {provider}                 │
│                                                                      │
│ This check sends your API key to {provider} and requests metadata.  │
│ It does not send subtitle text, audio, images, documents, or a      │
│ previous result. The provider may log request metadata. No inference │
│ is run by this check.                                               │
│                                                                      │
│ A separate price refresh may contact {pricing_source}. It sends no  │
│ task content.                                                       │
│                                                                      │
│                                      [Cancel]  [Check provider]      │
└──────────────────────────────────────────────────────────────────────┘
```

“Check provider” performs only the listed metadata operation. It cannot silently expand into a capability probe or inference request. The task-data disclosure remains required afterward.

### 7.4 Provider-specific wording

#### OpenAI

```text
OpenAI states that it does not train its models on API Platform data by
default. Retention and zero-data-retention controls depend on your API
plan and settings. Review the current OpenAI privacy and API data controls
before continuing.
```

Sources:

- https://openai.com/enterprise-privacy/
- https://openai.com/policies/how-your-data-is-used-to-improve-model-performance/

#### Anthropic

```text
Anthropic states that it does not train models on Customer Content from
commercial services by default. Retention and any trust-and-safety handling
depend on your commercial plan or contract. Review the current terms and
retention information before continuing.
```

Sources:

- https://www.anthropic.com/legal/commercial-terms
- https://privacy.claude.com/en/articles/7996868-is-my-data-used-for-model-training
- https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data

The UI must not turn a consumer-product promise into an API commitment. If the applicable Anthropic account/contract is unknown, retention is shown as **not verified**.

#### Gemini — account classification is mandatory

At credential setup, the UI asks:

```text
Is this Gemini API key from a paid Gemini API account?

[ ] Yes — paid service
[ ] No — unpaid service
[ ] I do not know
```

“I do not know” blocks the first user-data call until the user obtains the answer.

For a **paid** key:

```text
Google states that prompts and responses submitted through paid Gemini API
services are not used to improve Google products. Data may be retained
temporarily for abuse and safety monitoring under the applicable terms.
Review the current Gemini API terms before continuing.
```

For an **unpaid** key:

```text
WARNING: This Gemini API key is marked unpaid. Under Google's unpaid-service
terms, submitted content may be used to improve Google products and may be
reviewed by human reviewers. Do not continue with confidential, personal,
or licensed material unless that use is acceptable to you.
```

Sources:

- https://ai.google.dev/gemini-api/terms
- https://ai.google.dev/gemini-api/docs/pricing

#### OpenRouter

```text
OpenRouter states that prompts and completions are not logged by default.
Requests may be routed to third-party model providers, whose retention,
training, and data-collection policies vary. Review the selected route and
upstream provider before continuing.
```

Sources:

- https://openrouter.ai/docs/faq
- https://openrouter.ai/privacy

The selected upstream provider and any “no logging/training” routing preference are shown as fields in the disclosure, not hidden in advanced settings.

#### Generic OpenAI-compatible endpoint

```text
The provider's data-handling policy has not been verified. The endpoint
operator will receive the data listed above under terms that Subtitle Edit
cannot verify or enforce. Review the operator's documentation before
continuing.
```

If the user supplied a policy URL, the URL and last verification date are shown. A user-supplied statement is not promoted to a verified provider policy.

#### Self-hosted NVIDIA NIM

```text
This request will be sent to the self-hosted NVIDIA NIM endpoint below.
The endpoint operator receives the data under that deployment's logging,
retention, and telemetry configuration. NVIDIA-hosted development services
are not used. Verify the operator's configuration before continuing.
```

The NIM license and model license are separate rows and do not replace this operator disclosure.

---

## 8. Health checks and first-use ordering

Recommended first-use sequence:

1. User enters the endpoint and key.
2. The key is written to keyring.
3. The application verifies configuration shape and local TLS rules.
4. The user triggers **Check provider information**. If this needs an authenticated request, the metadata-only disclosure is shown first.
5. The adapter retrieves model/metadata, readiness, policy version, and pricing metadata.
6. The UI presents capabilities, account tier, effective route, retention/training status, and price status.
7. The user reviews the data-transfer disclosure for the task/model.
8. The first user-data request proceeds.

If a provider has no metadata endpoint, the application can still configure it, but capabilities and policy remain **unknown** until documented. It must not fabricate a successful health result.

---

## 9. Routing, retry, and fallback

Cloud routing follows the central policy in `AUDIT/AI_PROVIDER_ARCHITECTURE.md`.

### 9.1 Retry rules

- Retry only transient transport failures, documented rate limits, and selected provider 5xx responses.
- Respect `Retry-After` when supplied.
- Bound total attempts and elapsed time; do not retry a 4xx request unchanged.
- Never retry a request after a privacy denial or missing consent.
- Do not automatically retry an unsupported field with the same user payload; negotiate the capability first.
- Do not retry a truncated generation as if it were complete.
- Use an idempotency key only where the provider documents support.

### 9.2 Fallback rules

- A fallback provider needs its own key, health result, price display, disclosure, and acknowledgement.
- The previous provider's consent does not cover a fallback provider.
- The fallback must support the same task, language direction, modality, and output contract.
- If OpenRouter changes the selected upstream route, show the route again; a route-policy change can require renewed acknowledgement.
- An authentication or quota failure may move to an explicitly configured fallback. A privacy denial may not.
- The final report identifies the provider/model that produced each result.

### 9.3 Sensitive-content routing

A user may mark a document as sensitive. The routing rule is then:

```text
sensitive + LOCAL ONLY       -> local providers only
sensitive + CLOUD ONLY       -> blocked unless the user explicitly allows
                                that provider/account for sensitive data
sensitive + HYBRID           -> local first; cloud only when explicitly enabled
                                for that category and approved by the gate
```

The product does not attempt to classify legal sensitivity automatically. The warning and route are explicit.

---

## 10. Response, logging, and retention controls in the Rust app

- Apply request and response size limits before reading a provider body.
- Parse JSON with a bounded parser; do not extract fields with unbounded substring searches.
- Redact authorization headers, cookies, query-string secrets, and provider error bodies that echo prompt content.
- Keep the provider request ID for support without retaining the request body.
- A provider response is stored in the task workspace only if the user saves the result.
- Diagnostic request/response capture is off by default and is itself subject to the privacy gate.
- Application logs record provider/model, task, status, latency, and usage counts, not subtitle text or media.
- Cloud results are not cached across projects by default because subtitle text may contain personal or licensed content.

---

## 11. Implementation phases

### Phase A — shared cloud foundation

- provider descriptor and registry schema from `AUDIT/AI_PROVIDER_ARCHITECTURE.md`;
- keyring credential store and redaction;
- restricted HTTP client with redirect/DNS checks;
- capability, health, pricing, and disclosure models;
- fake-server test harness.

### Phase B — direct first-party adapters

1. OpenAI: generation/translation, transcription, embeddings, model discovery.
2. Anthropic: Messages request, typed content blocks, stop reasons, policy disclosure.

### Phase C — protocol-distinct adapters

3. Gemini: URL-model requests, parts/candidates parsing, paid/unpaid classification, embeddings.
4. OpenRouter: routing preferences, upstream policy display, model/price metadata.

### Phase D — user/enterprise endpoints

5. Generic OpenAI-compatible: conservative common subset, explicit extension negotiation.
6. NIM: readiness, metadata, license, and OpenAI-compatible inference against a user-configured deployment.

### Phase E — legacy inventory migration

Map each of the 32 original translation entries and 35 STT identifiers to a dedicated adapter, generic adapter, local adapter, or explicit “not migrated” state. Do not claim parity until each mapping has a contract test.

---

## 12. Acceptance criteria

1. The application contains no provider API key, development token, or shared credential.
2. No NVIDIA-hosted development/API Catalog endpoint appears in default configuration, fallback routes, health checks, or telemetry.
3. Every cloud request passes the central privacy gate before key retrieval and before opening a user file.
4. A captured fake-provider request proves that subtitle/audio/image content is absent from a health check.
5. Provider JSON/TOML contains only a keyring reference; exported diagnostics contain no secret.
6. OpenAI, Anthropic, Gemini, OpenRouter, generic, and NIM fake-server tests validate auth, request schema, response extraction, error classes, and cancellation.
7. Gemini cannot make a first user-data request until paid/unpaid status is confirmed.
8. OpenRouter displays the effective upstream provider/route and its policy warning.
9. The price display contains a model, unit, source, and timestamp, or explicitly says **Not verified**.
10. Changing provider, endpoint, account, model, route, or policy version invalidates prior acknowledgement.
11. A fallback to another provider requires that provider's own consent.
12. A remote redirect is reclassified and blocked when it leaves the approved origin/policy.
13. `LOCAL ONLY` and offline mode cannot reach any remote provider through an adapter, health check, pricing refresh, or redirect.
14. The first wave has documented behavior for auth failures, quotas, rate limits, truncated output, blocked content, and invalid responses.

---

## 13. UNVERIFIED items

1. Exact current model IDs, context limits, regional availability, and lifecycle dates for every provider.
2. Every provider/account tier's exact retention duration and regional exception.
3. Whether an OpenAI-compatible endpoint implements a required metadata route.
4. OpenRouter's effective upstream provider for a request after all routing/fallback rules, unless the route is pinned.
5. Gemini's exact price/terms interaction for every paid and unpaid account configuration.
6. Anthropic retention behavior for every commercial tier and contract.
7. Whether NIM deployments collect telemetry by default in a particular operator configuration.
8. Provider-specific idempotency support.
9. The current validity and exact wording of every linked policy page; the application must verify at runtime.
10. The final mapping of all 32 original translation entries and 35 STT identifiers to wave-1 adapters.
11. Cost impact of a task until per-model pricing is verified.
12. Whether a provider permits a particular commercial, educational, or redistributable use under the user's account terms.

---

## 14. Sources

### Repository sources

- `src/src/libuilogic/AutoTranslate/IAutoTranslator.cs`
- `src/src/libuilogic/AutoTranslate/AnthropicTranslate.cs`
- `src/src/libuilogic/AutoTranslate/ChatGptTranslate.cs`
- `src/src/libuilogic/AutoTranslate/GeminiTranslate.cs`
- `src/src/libuilogic/AutoTranslate/OpenRouterTranslate.cs`
- `src/src/libuilogic/AutoTranslate/OpenAiCompatibleTranslate.cs`
- `src/src/libuilogic/AutoTranslate/NvidiaTranslate.cs`
- `src/src/libuilogic/Http/OfflineMode.cs`
- `src/src/ui/Features/Translate/AutoTranslateViewModel.cs`
- `AUDIT/AI_PROVIDER_ARCHITECTURE.md`
- `AUDIT/FEATURE_MATRIX.md`

### Public documentation

- OpenAI chat API: https://platform.openai.com/docs/api-reference/chat
- OpenAI transcription: https://platform.openai.com/docs/guides/speech-to-text
- OpenAI enterprise privacy: https://openai.com/enterprise-privacy/
- OpenAI API data controls: https://openai.com/policies/how-your-data-is-used-to-improve-model-performance/
- OpenAI pricing: https://openai.com/api/pricing/
- Anthropic Messages API: https://docs.anthropic.com/en/api/messages
- Anthropic commercial terms: https://www.anthropic.com/legal/commercial-terms
- Anthropic data handling/retention: https://privacy.claude.com/en/articles/7996868-is-my-data-used-for-model-training
- Anthropic retention detail: https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data
- Anthropic pricing: https://www.anthropic.com/pricing
- Gemini text generation: https://ai.google.dev/gemini-api/docs/text-generation
- Gemini embeddings: https://ai.google.dev/gemini-api/docs/embeddings
- Gemini terms: https://ai.google.dev/gemini-api/terms
- Gemini pricing: https://ai.google.dev/gemini-api/docs/pricing
- OpenRouter quickstart: https://openrouter.ai/docs/quickstart
- OpenRouter FAQ: https://openrouter.ai/docs/faq
- OpenRouter privacy: https://openrouter.ai/privacy
- OpenRouter models/pricing: https://openrouter.ai/models
- NVIDIA NIM overview: https://developer.nvidia.com/nim
- NVIDIA NIM API reference: https://docs.nvidia.com/nim/large-language-models/latest/reference/api-reference
- Rust keyring crate: https://docs.rs/keyring/latest/keyring/
