# AI Provider Architecture — Subtitle Edit Rust Reengineering

**Status:** this is the provider boundary and privacy contract. The gate,
invoker, router, model store, downloader and the OpenAI-compatible adapter are
implemented; the desktop AI panel exercises the translation path through the
invoker. Credential storage is the one deviation: the desktop panel currently
reads the token from a named environment variable and stores only the name
(D-058), not the OS keyring this design specifies.

**Evidence labels:** **VERIFIED** means the item was counted or read in this repository or in a cited public document. **PROPOSED** is a design decision for the Rust port. **UNVERIFIED** means a runtime, quality, capacity, or policy claim still needs a reproducible test.

---

## 1. Executive decisions

1. **One request path, one privacy gate.** UI and task engines call `ProviderInvoker`; they do not call an HTTP client or a local process directly. The `PrivacyGate` runs before credentials are retrieved and before an adapter opens a subtitle, audio, or image file for a request.
2. **Three modes are explicit.** `LOCAL ONLY`, `CLOUD ONLY`, and `HYBRID` are application modes, not labels inferred from an endpoint. `LOCAL ONLY` has no external network path on an AI task path.
3. **Hybrid is local-first and opt-in per task.** Cloud use is off by default for each task category. A cloud fallback is possible only when that category has been enabled and the privacy gate approves the candidate.
4. **Credentials live in the OS credential store.** The design stores a `credential_ref`, never a key, and allows no plaintext fallback. Current desktop state: the AI panel accepts an environment variable *name*, reads its value at call time and persists only the name; the OS keyring source is not implemented yet (D-058), so this rule is not yet met by the panel.
5. **A generic OpenAI-compatible client is not a universal client.** Anthropic, Gemini, OpenRouter, NVIDIA NIM, and local server protocols require dedicated request/response handling even when parts of their API resemble OpenAI.
6. **Health checks are metadata-only.** They never inspect, hash, sample, or upload a user subtitle, audio file, image, or prior provider response.
7. **Model downloads are a separate user-initiated action.** Selecting a local model does not silently contact a model host. `LOCAL ONLY` inference remains offline; a model download is a separate network action with its own disclosure, or the user can sideload a verified model.
8. **No shared key and no development endpoint ships.** NVIDIA API Catalog/development endpoints are coordination aids only, never runtime providers in the product.

---

## 2. Measured inventory of the original implementation

The original C# tree is the functional specification. Counts below were measured from source; earlier README and audit numbers are not used.

### 2.1 Reproduction commands

```sh
find src/src/ui/Assets/SpeechToText -maxdepth 1 -type f -name '*.txt' | wc -l
grep -Ec '^\s*public const string ' src/src/libuilogic/AudioToText/WhisperChoice.cs
grep -Ec '^\s*new CrispAsr[A-Za-z0-9_]+\(\),' \
  src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrEngine.cs
sed -n '158,192p' src/src/ui/Features/Translate/AutoTranslateViewModel.cs \
  | grep -Ec '^\s*new [A-Za-z0-9_]+\(\),'
```

| Inventory | Measured count | Source and interpretation |
|---|---:|---|
| STT asset files | **33** | `src/src/ui/Assets/SpeechToText/*.txt`; these are UI assets, not a one-to-one provider registry. `CrispASRCommon.txt` is shared. |
| STT identifiers | **35** | `src/src/libuilogic/AudioToText/WhisperChoice.cs`; the canonical named engine choices. |
| Crisp ASR identifiers | **20** | Constants beginning `CrispAsr` in `WhisperChoice.cs`. |
| Active Crisp ASR backends | **18** | Instantiations in `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrEngine.cs`. `Fun-ASR MLT Nano` is commented out in that list; `Crisp ASR MADLAD` has a separate translation-only implementation in `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrMadlad.cs` and is intentionally not registered as a speech-to-text backend. |
| Translation entries exposed by the UI | **32** | `src/src/ui/Features/Translate/AutoTranslateViewModel.cs`, lines 158–192. |

The task brief's “30 STT” number and `AUDIT/FEATURE_MATRIX.md`'s “27 translation classes” / “23 Crisp ASR variants” are stale for this snapshot.

### 2.2 The 33 STT asset files

```text
AlibabaQwen3Asr.txt
CrispASRARK.txt
CrispASRCanary.txt
CrispASRCohere.txt
CrispASRCommon.txt
CrispASRFireRed.txt
CrispASRFun-ASRMLTNano.txt
CrispASRFun-ASRNano.txt
CrispASRGigaAM.txt
CrispASRGLM.txt
CrispASRGranite.txt
CrispASRIndex-Echo.txt
CrispASRJais.txt
CrispASRKyutai.txt
CrispASRMega.txt
CrispASRMOSSDiarize.txt
CrispASROmni.txt
CrispASRParakeet.txt
CrispASRQwen3.txt
CrispASRSenseVoice.txt
CrispASRVoxtral.txt
OpenAICompatibleServer.txt
OpenRouter.txt
PurfviewFasterWhisper.txt
PurfviewFasterWhisperXXL.txt
Qwen3ASRCPP.txt
WhisperConst-me.txt
WhisperCPP.txt
WhisperCPPcuBLAS.txt
WhisperCPPVulkan.txt
WhisperCTranslate2.txt
WhisperOpenAI.txt
WhisperX.txt
```

The assets do not contain one file for every `WhisperChoice` identifier. For example, `stable-ts`, `CPP cuBLAS lib`, `Google Cloud Speech-to-Text`, and `Crisp ASR MADLAD` are identifiers without a same-named asset, while `CrispASRCommon.txt` is shared. The Rust registry must therefore be based on provider/model descriptors, not copied asset filenames.

### 2.3 The 35 `WhisperChoice` identifiers

```text
OpenAI
CPP
CPP cuBLAS
CPP Vulkan
CPP cuBLAS lib
WhisperX
Const-me
CTranslate2
stable-ts
Purfview's Faster-Whisper-XXL
Qwen3 ASR CPP
Crisp ASR Parakeet
Crisp ASR Canary
Crisp ASR Cohere
Crisp ASR Qwen3
Crisp ASR GigaAM
Crisp ASR GLM
Crisp ASR Fire Red
Crisp ASR Fun-ASR Nano
Crisp ASR Fun-ASR MLT Nano
Crisp ASR Granite
Crisp ASR Index-Echo
Crisp ASR Jais
Crisp ASR Omni
Crisp ASR Kyutai
Crisp ASR MADLAD
Crisp ASR Mega
Crisp ASR MOSS Diarize
Crisp ASR SenseVoice
Crisp ASR ARK
Crisp ASR Voxtral
OpenAI Compatible
OpenRouter
Alibaba Qwen3-ASR
Google Cloud Speech-to-Text
```

### 2.4 The 18 active Crisp ASR backends

```text
Parakeet, ARK, Qwen3, Cohere, Kyutai, Canary, Voxtral, Granite,
Fire Red, Fun-ASR Nano, SenseVoice, GLM, GigaAM, Jais, Mega,
Omni, MOSS Diarize, Index-Echo
```

Source: `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrEngine.cs`, lines 25–49. The source's ordering is its own curated quality ordering, based on published results and some Subtitle Edit measurements; it is not a universal model ranking.

### 2.5 The 32 translation entries exposed by the UI

```text
GoogleTranslateV1, GoogleTranslateV2, MicrosoftTranslator, DeepLTranslate,
LibreTranslate, MyMemoryApi, ChatGptTranslate, OpenAiCompatibleTranslate,
OpenCodeGoTranslate, OpenAiCompatibleAdvancedTranslate, LmStudioTranslate,
LmStudioAdvancedTranslate, OllamaTranslate, OllamaAdvancedTranslate,
LlamaCppTranslate, LlamaCppAdvancedTranslate, AnthropicTranslate,
GroqTranslate, OpenRouterTranslate, ApiRouteTranslate, OpperTranslate,
LaraTranslate, PerplexityTranslate, GeminiTranslate, NvidiaTranslate,
MistralTranslate, DeepSeekTranslate, PapagoTranslate,
NoLanguageLeftBehindServe, NoLanguageLeftBehindApi, BaiduTranslate,
CrispAsrMadladTranslate
```

Source: `src/src/ui/Features/Translate/AutoTranslateViewModel.cs`, lines 158–192. The 32 UI entries are the migration inventory. They include advanced/batch implementations and adapters that inherit or live outside `src/src/libuilogic/AutoTranslate`, so counting only direct `IAutoTranslator` declarations under that directory undercounts the product surface.

The original translation interface is deliberately narrow: `IAutoTranslator.Initialize`, source/target language lists, and `Translate(...)` in `src/src/libuilogic/AutoTranslate/IAutoTranslator.cs`. The Rust traits below preserve that task boundary while adding modality, capability, privacy, and model metadata.

---

## 3. Layering and dependency rule

```text
desktop / CLI
      |
      v
ai-orchestrator
  |-- Router + ProviderInvoker
  |-- PrivacyGate
  |-- CredentialStore (keyring)
  |-- HealthRegistry
  +-- ModelStore reference (metadata only)
      |
      v
asr-engine | translation-engine | ocr-engine | tts-engine | embedding/generation
      ^                                      ^
      |                                      |
local-providers <---- task traits ----> cloud-providers
```

**Implemented desktop path (2026-12-13):** the iced AI panel builds the
OpenAI-compatible registry entry, hands it to `ProviderInvoker::translate`, and
passes an `EnvCredentials` source. A loopback endpoint is classified local and
runs under `LocalOnly`; a remote one requires `Hybrid` plus the translation
opt-in and the panel's consent flag. `CredentialStore (keyring)` is still a
design box, not a wired source (D-058).

**PROPOSED dependency rule:** task crates define request/response contracts. Provider crates implement those contracts. `ai-orchestrator` owns routing and policy. A provider adapter cannot read global settings, retrieve a key directly, or bypass `ProviderInvoker`.

This extends the crate boundary already proposed in `AUDIT/RUST_ARCHITECTURE.md`, lines 49–75.

---

## 4. Common domain types

The following are Rust-like pseudocode, not an implementation.

```rust
enum TaskCategory {
    SpeechRecognition,
    Translation,
    Ocr,
    TextGeneration,
    TextToSpeech,
    Embedding,
}

enum ExecutionMode { LocalOnly, CloudOnly, Hybrid }

enum ProviderLocation { LocalProcess, Loopback, Remote }

enum DataClass {
    SubtitleText,
    Audio,
    Image,
    DerivedText,
    ProviderMetadata,
}

enum AuthType {
    None,
    Bearer,
    ApiKeyHeader { header: String },
    OAuth2ClientCredentials { token_endpoint: String },
    Custom { scheme: String, credential_ref: String },
}

struct ProviderCapabilities {
    modalities: Vec<Modality>,
    streaming: bool,
    tool_calling: bool,
    structured_output: bool,
    context_limit: Option<u64>,
    max_input_bytes: Option<u64>,
    languages: Vec<String>,
    rate_limits: Option<RateLimitPolicy>,
}

struct RequestIntent {
    category: TaskCategory,
    preferred_provider: Option<ProviderId>,
    model: Option<ModelId>,
    data_classes: Vec<DataClass>,
    source_refs: Vec<LocalInputRef>, // paths, not open file handles or bytes
    output_ref: Option<LocalOutputRef>,
    requires_consent: bool,
}
```

**Rule:** request construction starts with references and metadata. An adapter may materialize bytes only after the gate has approved the intent.

---

## 5. Required trait set

The eight required traits are shown below. They are conceptual contracts; concrete Rust ergonomics (for example, `async_trait` versus native async traits) are deferred to implementation.

### 5.1 `AIProvider`

```rust
trait AIProvider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn descriptor(&self) -> &ProviderDescriptor;

    async fn negotiate_capabilities(
        &self,
        requested: &RequestedCapabilities,
    ) -> Result<NegotiatedCapabilities, ProviderError>;

    async fn health_check(
        &self,
        options: HealthCheckOptions,
    ) -> Result<HealthReport, ProviderError>;
}
```

`negotiate_capabilities` may use static adapter metadata and provider metadata endpoints. It must not use a subtitle, audio, image, or previous result as a probe payload.

### 5.2 `ModelProvider`

```rust
trait ModelProvider: AIProvider {
    async fn list_models(&self) -> Result<Vec<ModelDescriptor>, ProviderError>;
    async fn resolve_model(&self, id: &ModelId) -> Result<ModelDescriptor, ProviderError>;
}
```

### 5.3 `SpeechRecognitionProvider`

```rust
trait SpeechRecognitionProvider: ModelProvider {
    async fn transcribe(
        &self,
        request: SpeechRecognitionRequest,
    ) -> Result<Transcript, ProviderError>;
}
```

`SpeechRecognitionRequest` carries an audio path reference, language hints, timestamp/diarization options, and output format. File access occurs in the adapter, after the gate.

### 5.4 `TranslationProvider`

```rust
trait TranslationProvider: ModelProvider {
    async fn supported_languages(&self) -> Result<LanguagePairSet, ProviderError>;
    async fn translate(
        &self,
        request: TranslationRequest,
    ) -> Result<TranslationResult, ProviderError>;
}
```

### 5.5 `OCRProvider`

```rust
trait OCRProvider: ModelProvider {
    async fn recognize(
        &self,
        request: OcrRequest,
    ) -> Result<OcrResult, ProviderError>;
}
```

### 5.6 `TextGenerationProvider`

```rust
trait TextGenerationProvider: ModelProvider {
    async fn generate(
        &self,
        request: TextGenerationRequest,
    ) -> Result<TextGenerationResult, ProviderError>;

    fn generate_stream(
        &self,
        request: TextGenerationRequest,
    ) -> BoxStream<'static, Result<GenerationEvent, ProviderError>>;
}
```

### 5.7 `TextToSpeechProvider`

```rust
trait TextToSpeechProvider: ModelProvider {
    async fn list_voices(&self) -> Result<Vec<VoiceDescriptor>, ProviderError>;
    async fn synthesize(
        &self,
        request: SynthesisRequest,
    ) -> Result<AudioArtifact, ProviderError>;
}
```

### 5.8 `EmbeddingProvider`

```rust
trait EmbeddingProvider: ModelProvider {
    async fn embed(
        &self,
        request: EmbeddingRequest,
    ) -> Result<EmbeddingBatch, ProviderError>;
}
```

Embeddings are remote data disclosure even when the source is text. `LOCAL ONLY` therefore blocks a remote embedding provider just as it blocks remote inference.

### 5.9 Capability negotiation rules

- Static capabilities come from the adapter and user configuration.
- Remote capabilities may refine static values only through documented metadata endpoints.
- A failed negotiation returns conservative capabilities; it does not trigger an inference probe with user data.
- A capability is “supported” only when the selected model and adapter both support it.
- Streaming, tools, structured output, context, and rate limits are model-specific where the provider says they are.
- Aliases such as `latest` are resolved to a concrete model ID before pricing and disclosure are shown when the provider permits that resolution.

---

## 6. Provider registry and descriptor

### 6.1 Registry fields

| Field | Meaning and rules |
|---|---|
| `id` | Stable, unique local identifier. Never an API key or user name. |
| `display_name` | Localized display label. |
| `adapter` | Built-in adapter identifier, for example `openai`, `anthropic`, `gemini`, `openrouter`, `openai-compatible`, `whisper-cpp`, `llama-cpp`, `ort`, `ollama`, `nim`. |
| `location` | `LocalProcess`, `Loopback`, or `Remote`. Used by the privacy gate; cannot be overridden per request. |
| `endpoint` | Canonical base/request URL, or absent for an in-process/FFI adapter. |
| `auth_type` | `None`, bearer, named API-key header, OAuth client credentials, or custom scheme. |
| `credential_ref` | Opaque keyring account reference. No secret value is stored in the provider file. |
| `model_ids` | Configured model IDs or aliases. |
| `input_modalities` / `output_modalities` | Text, audio, image, embedding, and generated-audio values. |
| `streaming` | Whether the adapter can stream this model's output. |
| `tool_calling` | Whether tools are supported for the selected model. |
| `structured_output` | Whether schema-constrained output is supported. |
| `context_limit` | Tokens or provider-defined context units. `unknown` is valid. |
| `max_input_bytes` | Optional request/file limit. |
| `rate_limits` | Provider-declared or observed limits plus their source and observation time. `unknown` is valid. |
| `pricing_metadata_source` | Official pricing URL or documented metadata endpoint. Prices are not embedded in the registry. |
| `data_handling_policy` | Training default, retention summary, policy URL/version, applicable account tier, and last verification time. |
| `availability` | Runtime state: ready, missing runtime/model, disabled, unreachable, incompatible, or unknown. |
| `license_restrictions` | Runtime and model license, commercial-use flag, redistribution restrictions, source URL, and acknowledgement state. |
| `headers` | Optional non-secret headers required by a user-defined compatible endpoint. Secret header values are prohibited. |
| `timeout` / `retry_policy` | Bounded timeout and retry class. Retry never bypasses the gate. |
| `enabled` | User-controlled enable/disable state. Disabled providers are not candidates. |

A registry entry without a verified data-handling policy is still usable in `CLOUD ONLY` or an enabled hybrid category, but the UI must label the policy **“Not verified — provider documentation not supplied.”** It must not claim that data is private.

### 6.2 User-defined provider configuration

The same logical schema is accepted as JSON or TOML. The provider file is non-secret. Unknown fields are rejected or preserved according to a versioned schema; unknown schema versions fail closed.

#### TOML example

```toml
schema_version = 1

[[providers]]
id = "work-vllm"
display_name = "Work inference server"
adapter = "openai-compatible"
location = "remote"
endpoint = "https://inference.example.invalid/v1"
enabled = true
auth = { type = "bearer", credential_ref = "provider/work-vllm/default" }
headers = { "X-Organization" = "subtitle-edit" }
model_ids = ["translation-model"]
input_modalities = ["text"]
output_modalities = ["text"]
streaming = false
tool_calling = false
structured_output = false
context_limit = 32768
max_input_bytes = 1048576
rate_limits = { state = "unknown" }
pricing_metadata_source = "https://inference.example.invalid/pricing.json"
data_handling_policy = {
  state = "unknown",
  documentation_url = "https://inference.example.invalid/privacy"
}
availability = { state = "unknown" }
license_restrictions = { state = "unknown" }
timeout_ms = 120000

[[providers.models]]
id = "translation-model"
input_modalities = ["text"]
output_modalities = ["text"]
streaming = false
tool_calling = false
structured_output = false
context_limit = 32768
```

#### JSON equivalent

```json
{
  "schema_version": 1,
  "providers": [
    {
      "id": "work-vllm",
      "display_name": "Work inference server",
      "adapter": "openai-compatible",
      "location": "remote",
      "endpoint": "https://inference.example.invalid/v1",
      "enabled": true,
      "auth": {
        "type": "bearer",
        "credential_ref": "provider/work-vllm/default"
      },
      "headers": {
        "X-Organization": "subtitle-edit"
      },
      "model_ids": ["translation-model"],
      "input_modalities": ["text"],
      "output_modalities": ["text"],
      "streaming": false,
      "tool_calling": false,
      "structured_output": false,
      "context_limit": 32768,
      "max_input_bytes": 1048576,
      "rate_limits": { "state": "unknown" },
      "pricing_metadata_source": "https://inference.example.invalid/pricing.json",
      "data_handling_policy": {
        "state": "unknown",
        "documentation_url": "https://inference.example.invalid/privacy"
      },
      "availability": { "state": "unknown" },
      "license_restrictions": { "state": "unknown" },
      "timeout_ms": 120000,
      "models": [
        {
          "id": "translation-model",
          "input_modalities": ["text"],
          "output_modalities": ["text"],
          "streaming": false,
          "tool_calling": false,
          "structured_output": false,
          "context_limit": 32768
        }
      ]
    }
  ]
}
```

**Validation rules:**

- IDs match a restricted character set and cannot collide with built-ins.
- A remote endpoint uses HTTPS. HTTP is accepted only for a verified loopback endpoint and is rejected for a remote provider.
- `credential_ref` is required when `auth.type` is not `none`.
- A secret-looking field, API key, bearer token, private key, or cookie is rejected.
- The adapter constrains allowed locations: a remote generic endpoint must be `remote`; a local-server adapter may be `loopback`; a direct-runtime adapter is `local_process`. A remote origin cannot be registered as `loopback`.
- The configured endpoint is classified independently of the `location` field, and the two must agree.
- Model and provider license restrictions are displayed before installation/use.
- Configuration cannot enable a cloud provider implicitly by merely existing on disk.

---

## 7. Adapter catalogue

### 7.1 Local adapters

| Adapter | Protocol / integration | Modalities | Fit and constraints |
|---|---|---|---|
| `whisper-cpp` | whisper.cpp C API/FFI, or a managed `whisper.cpp` server process | audio → text/segments | Primary local ASR. FFI avoids a network listener; server mode is useful for model reuse. |
| `llama-cpp` | `llama-cpp-2` FFI or managed `llama-server` | text → text; model-specific embeddings/vision | Primary local text/translation runtime. Model templates, reasoning suppression, and context settings are model-specific. |
| `ollama` | Ollama HTTP API on a verified loopback endpoint | text/image → text; embeddings by model | User-installed local convenience adapter. Not an embedded runtime. |
| `lm-studio` | LM Studio's OpenAI-compatible local server | text/image → text; embeddings by model | Same privacy classification as any loopback server; model compatibility is server-defined. |
| `ort` | ONNX Runtime through `ort`/native runtime | model-defined | General local execution backend for compatible ASR/OCR/embedding models. Model and operator support must be validated. |
| `candle` | Candle native Rust runtime | model-defined | Pure-Rust option for supported model architectures. No model in the current catalogue has a verified Candle quality result. |
| `nllb-server` | Local NLLB HTTP server | text → text | Translation-only. The NLLB-200 model is non-commercial (`CC-BY-NC-4.0`) and must not be a commercial default. A hosted NLLB API is a remote provider, not this local adapter, and needs the normal cloud disclosure. |
| `libretranslate` | LibreTranslate HTTP API | text → text | Self-hosted translation adapter. Runtime is AGPL-3.0; distribution obligations require review. |
| `piper` | Piper process/CLI | text → audio | Local TTS. The Piper runtime is MIT; every voice has a separate license. |

### 7.2 Cloud and enterprise adapters

| Adapter | First-wave status | Primary protocol | Notes |
|---|---|---|---|
| `openai` | Wave 1 | OpenAI chat/responses, audio transcription, embeddings | Dedicated adapter; Bearer authentication and OpenAI-specific response/error handling. |
| `anthropic` | Wave 1 | Anthropic Messages API | `x-api-key` + `anthropic-version`; response content is a block list. |
| `gemini` | Wave 1 | Gemini `generateContent` and embeddings | `x-goog-api-key`; account tier changes the data-handling disclosure. |
| `openrouter` | Wave 1 | OpenRouter chat completions | Bearer authentication, route/provider preferences, and third-party model-provider policies. |
| `openai-compatible` | Wave 1 | User endpoint, commonly `/v1/chat/completions` | Conservative capability negotiation; endpoint-specific extensions are opt-in. |
| `nim` | Separate enterprise/self-hosted wave | OpenAI-compatible inference + NIM management API | Must expose `/v1/health/ready`, `/v1/metadata`, and `/v1/license`. Hosted development endpoints are not a runtime backend. |

### 7.3 Why dedicated adapters are required

| Provider family | Authentication | Request shape | Response extraction | Error/control behavior that differs |
|---|---|---|---|---|
| OpenAI | Bearer key | Chat/messages, audio multipart, model list | Choice/message content, transcription text | Structured-output and audio endpoint semantics; documented model deprecations matter. |
| Anthropic | `x-api-key` + version header | `messages[]`, system separated, `max_tokens` required | `content[]` blocks with text types | Stop reason and block type must be handled; a string parser cannot be reused from OpenAI. |
| Gemini | `x-goog-api-key` | `contents[]` / `parts[]`, model in URL | `candidates[]` → content parts | Block/finish reasons differ; embeddings have a different endpoint and response. |
| OpenRouter | Bearer key | OpenAI-like chat plus optional provider/routing preferences | OpenAI-like choice plus provider metadata | The selected upstream provider determines downstream retention/training policy. |
| Generic OpenAI-compatible | Optional/custom | Usually chat; model may be optional | Usually `choices[].message.content` | Servers differ on `model`, reasoning fields, JSON mode, and extensions such as `chat_template_kwargs`. |
| NVIDIA NIM | User-configured key for the deployment | OpenAI-compatible inference | OpenAI-like inference plus management metadata | Model/container license and readiness are separate from API compatibility. |
| Ollama | Usually none on loopback | Ollama-specific generate/chat | Ollama-specific response and `thinking` fields | Not interchangeable with OpenAI's response and extension behavior. |
| LM Studio | Usually none on loopback | OpenAI-compatible local API | OpenAI-like response | Server/model list and loaded-model state are local concerns. |
| LibreTranslate/NLLB server | Optional | Translation-specific JSON | Translation-specific fields | Not chat-completion APIs; use a dedicated translation adapter. |
| Piper | None | Text plus voice/model options | Audio file/stream | Output is audio, not text. |

The C# adapters show why one client is unsafe: Anthropic uses `x-api-key` and parses `stop_reason`/`text` (`src/src/libuilogic/AutoTranslate/AnthropicTranslate.cs`, lines 47–123); Gemini puts the model in the URL and parses a first `text` field (`GeminiTranslate.cs`, lines 55–138); OpenRouter parses a first `content` field (`OpenRouterTranslate.cs`, lines 87–158); and the generic adapter has compatibility workarounds for optional model IDs and `chat_template_kwargs.enable_thinking` (`OpenAiCompatibleTranslate.cs`, lines 49–137).

---

## 8. Execution-mode state machine

### 8.1 States

```text
                         configure local provider
              +------------------------------------------+
              |                                          v
[Unconfigured] -> [LocalReady] <---- local health OK ---+
       |               |
       |               | configure + approve cloud provider
       |               v
       +--------> [CloudReady]
                       |
                       | choose HYBRID + enable category
                       v
                  [HybridReady]

Any mode -- offline / network disabled / no permitted cloud route --> [BlockedOffline]
Any mode -- selected provider unavailable ------------------------> [Degraded]
```

Mode changes invalidate a route plan. A route plan is cached only for the current mode, task category, provider configuration version, and policy-consent version.

### 8.2 Mode semantics

| Mode | Allowed AI providers | Cloud rule | Local rule |
|---|---|---|---|
| `LOCAL ONLY` | Direct local process/FFI and verified loopback providers | Every remote provider is blocked | No external network is permitted on an AI task path. Local subprocesses and verified loopback remain usable. |
| `CLOUD ONLY` | Remote providers | A cloud provider and key must be configured and approved. | Local AI providers are not fallback candidates for AI tasks. Non-AI local media work is unaffected. |
| `HYBRID` | Local providers first; remote providers only where enabled for that category | Cloud use is off by default per category. An enabled cloud route still passes the gate and disclosure check. | Local failure does not silently cause cloud use. Cloud failure may fall back only to an explicitly configured, gate-approved local candidate. |

### 8.3 Category routing configuration

```toml
[execution]
mode = "hybrid"

[execution.categories.speech_recognition]
order = ["local", "cloud"]
allow_cloud = false
fallback = []

[execution.categories.translation]
order = ["local", "cloud"]
allow_cloud = true
fallback = []

[execution.categories.ocr]
order = ["local"]
allow_cloud = false
fallback = []

[execution.categories.text_generation]
order = ["local"]
allow_cloud = false
fallback = []

[execution.categories.text_to_speech]
order = ["local"]
allow_cloud = false
fallback = []

[execution.categories.embedding]
order = ["local"]
allow_cloud = false
fallback = []
```

- `order` is the normal preference order.
- `allow_cloud=false` forbids a cloud candidate even if one appears in `order`.
- `fallback` is an explicit list used only after a classified failure; it is not an implicit “anything else” search.
- Every category defaults to `allow_cloud=false`.
- The UI must show the effective route and destination before the first user-data call.

---

## 9. Privacy gate

### 9.1 Call path

```text
UI creates RequestIntent (paths/references only)
  -> Router resolves provider/model metadata
  -> PrivacyGate.authorize(intent, provider, route)
       | denied -> no key retrieval, no file open, no socket/process launch
       v
  -> CredentialStore retrieves only the referenced credential
  -> ProviderInvoker asks the adapter to materialize the request
  -> Restricted transport/process launcher performs the call
  -> response validation
  -> result written locally
```

The gate is **before** all of the following:

- credential retrieval from keyring;
- opening or reading subtitle, audio, image, or document files for a request;
- constructing a multipart upload;
- starting a network client request;
- starting a local provider process that could receive the request.

A request path may exist in the in-memory intent, but its bytes are not materialized before approval.

### 9.2 Gate inputs

The gate evaluates:

1. global offline/network-enabled state;
2. execution mode;
3. task-category cloud opt-in;
4. provider `location` and canonical endpoint;
5. the current destination, plus every redirect destination when a redirect is returned;
6. data classes and whether the provider is approved for them;
7. first-use disclosure acknowledgement for the provider/account/policy version;
8. provider/model availability and license restrictions;
9. route-plan validity;
10. explicit user override for that task, if the product offers one.

A denial is a typed result naming the reason and destination. It is not implemented as a timeout.

### 9.3 What is blocked in `LOCAL ONLY`

- remote inference of any modality;
- remote embeddings;
- remote transcription;
- remote OCR or vision requests;
- remote generation and TTS;
- a remote endpoint that redirects to another host;
- a custom hostname merely assumed to resolve to loopback;
- telemetry disguised as health or pricing metadata;
- automatic model/runtime downloads.

### 9.4 What is allowed in `LOCAL ONLY`

- direct local FFI or child-process inference;
- a provider explicitly classified as `Loopback` and verified as loopback;
- reading and writing local subtitle/media files;
- local model verification against a pinned SHA-256 digest;
- importing an offline model from a user-selected path;
- local health checks;
- a separately confirmed model download (not part of the inference task path).

**Loopback definition:** the Rust transport accepts only literal loopback destinations (`127.0.0.0/8`, `::1`) or `localhost` resolved and pinned to loopback. It rejects wildcard destinations (`0.0.0.0`, `[::]`) as client destinations. Every redirect is reclassified. A custom hostname that resolves to loopback requires explicit verification and is not trusted merely because it contains “localhost.”

This is stricter than the current C# implementation. `src/src/libuilogic/Http/OfflineMode.cs`, lines 63–72, treats custom hostnames as remote, but lines 71–72 exempt wildcard addresses. Its redirect is followed inside `HttpClientHandler` after the pre-send check (lines 95–98), so a remote redirect hop is not re-gated. The Rust design must fix both issues.

### 9.5 Defense in depth

- Provider adapters receive a restricted client that cannot bypass the egress classifier.
- Redirects are disabled or followed manually, one hop at a time, with the gate applied to every hop.
- DNS results are pinned for the connection to prevent a later DNS answer from changing the destination.
- A local child process should run with an OS sandbox that denies network access where the platform supports it. Cross-platform enforcement of that sandbox is **UNVERIFIED**.
- A local HTTP server is not trusted merely because its port is high or its path says “local”; its configured origin must pass the loopback check.

---

## 10. Routing and fallback

### 10.1 Router

The router selects candidates using, in order:

1. task category;
2. execution mode and category toggle;
3. model capability match;
4. provider health and availability;
5. route order;
6. explicit fallback list.

It never selects by provider popularity or by a hidden quality score.

### 10.2 Failure classes

| Class | Examples | Same-provider retry | Move to next candidate |
|---|---|---|---|
| `TransportTransient` | connect timeout, temporary DNS failure, connection reset | Yes, bounded and jittered | Yes, if the next candidate is permitted. |
| `RateLimited` | HTTP 429 with retry-after | Only when the provider and user policy permit | Yes; do not fan out aggressively. |
| `ProviderUnavailable` | 5xx, readiness failure | At most one bounded retry for idempotent work | Yes. |
| `Authentication` | missing/invalid key | No | Yes only if another credential/provider is explicitly configured. |
| `Quota` | exhausted account quota | No | Yes only if another explicitly configured candidate is approved. |
| `Capability` | unsupported model, modality, too-large input | No | Yes if the next candidate supports the request. |
| `InvalidResponse` | malformed body, refused output, truncated result | No by default | Yes for a bounded candidate list. |
| `PrivacyDenied` | mode, consent, endpoint, policy mismatch | Never | Never; a denial cannot be bypassed by fallback. |
| `UserCancelled` | cancellation | No | No. |

### 10.3 Fallback invariants

- A fallback candidate must pass the same gate as the original candidate.
- A fallback cannot change data class, modality, language support, or output contract unexpectedly.
- Non-idempotent operations are not retried unless the provider documents idempotency or the request has an idempotency key.
- Partial results are marked as such; a failed batch is never presented as a complete translation/transcript.
- The UI reports which provider produced each result when the route changed.
- Fallback does not infer consent for a provider not named in the approved route.

---

## 11. Health checks

### 11.1 Local health

A local health report may check:

- runtime binary or library presence and version;
- model path existence, expected size, and pinned digest;
- model/runtime license metadata;
- child-process liveness and captured startup errors;
- for a loopback server, a documented readiness endpoint;
- loaded model name and context size.

It must not open or inspect user media. A model-file hash is allowed because it reads the model artifact, not a user file.

### 11.2 Remote health

A remote health report may use:

- an unauthenticated or authenticated model/metadata list;
- a provider readiness endpoint;
- account/plan metadata;
- a documented license endpoint.

NIM's documented management endpoints are `/v1/health/ready`, `/v1/metadata`, and `/v1/license`; its inference API is OpenAI-compatible. See `https://docs.nvidia.com/nim/large-language-models/latest/reference/api-reference`.

A health check must not:

- send a subtitle or excerpt;
- send an audio/image file;
- send a previous prompt as a probe;
- silently incur an inference charge;
- write a health response into the user's document.

An optional contract probe may use a fixed, non-user string only after separate consent and must be labelled as billable inference.

### 11.3 Health state

Health is cached with a timestamp and configuration version. It is advisory: a stale or unknown result does not authorize a request. The gate still checks mode, credentials, and disclosure.

---

## 12. Credential storage

### 12.1 Storage model

Use the Rust [`keyring`](https://docs.rs/keyring/latest/keyring/) crate and the operating system's credential service.

Proposed namespace:

```text
service: subtitle-edit-rust
account: provider/<provider-id>/<credential-id>
```

A provider configuration stores only `provider/<provider-id>/<credential-id>`. The keyring backend is selected by the platform; the application does not implement a secret file format.

### 12.2 Rules

- No API key, refresh token, client secret, private key, or session cookie is written to settings, provider JSON/TOML, logs, crash reports, exports, or telemetry.
- There is no plaintext fallback if keyring is unavailable. Cloud configuration then fails with `CredentialUnavailable`.
- The UI accepts a secret only in a masked input and sends it directly to the credential store.
- Secret values are not returned to general settings code; adapters receive a short-lived secret handle/guard.
- Secret fields are redacted from errors. Header names may be shown; header values may not.
- Rotation replaces the keyring entry and invalidates cached authentication state.
- Deleting a provider offers deletion of its keyring entries separately from deleting non-secret configuration.
- Importing a legacy C# plaintext key is an explicit, one-time migration action. It writes to keyring and removes the plaintext source only after successful storage; migration is not automatic.

**UNVERIFIED:** behavior of every target OS credential backend, including locked keychains/headless Linux sessions and keyring prompts, requires platform integration tests.

---

## 13. Offline behavior

The product's offline switch remains fail-closed. The original implementation defaults offline on and blocks non-loopback requests in `src/src/libuilogic/Http/OfflineMode.cs`, lines 27–89.

| Situation | Result |
|---|---|
| `LOCAL ONLY`, local provider | Works. |
| `LOCAL ONLY`, remote provider | Denied by mode and offline gate; no request and no credential retrieval. |
| `CLOUD ONLY`, offline | Provider is unavailable; a clear offline error is shown. |
| `HYBRID`, local first, offline | Local route works. A remote route is blocked. |
| `HYBRID`, cloud explicitly selected, offline | Denied. The router may use an explicitly configured local fallback. |
| Model download while offline | Denied. |
| Offline model import from a local path | Allowed, subject to digest and license checks. |

Offline mode and execution mode are related but not identical. `LOCAL ONLY` is always network-free on task paths; the offline switch can further disable even explicit local-server or download actions according to product policy.

---

## 14. Errors, logging, and auditability

Use a typed error taxonomy: `PrivacyDenied`, `CredentialMissing`, `CredentialUnavailable`, `ProviderNotReady`, `CapabilityMismatch`, `RateLimited`, `ProviderError`, `InvalidResponse`, `Timeout`, `Cancelled`, `LicenseRestricted`, and `Offline`.

A provider error may retain a sanitized status code, provider request ID, and error category. It must not retain raw authorization headers, request bodies, subtitle text, audio, image data, or full provider error bodies that could echo user content.

A local in-app task log records:

- provider and model IDs;
- route mode and category;
- whether the gate allowed or denied the call;
- data classes sent;
- latency and token/audio/image counts where available;
- fallback decisions and provider request IDs.

It records no user content by default. Full request/response capture is a separate diagnostic feature, disabled by default and subject to the same privacy gate.

---

## 15. Acceptance criteria for the implementation wave

1. A provider cannot retrieve a key without a preceding `PrivacyGate::Allow` decision.
2. A denied request does not open the referenced input file and does not create a socket.
3. `LOCAL ONLY` blocks every non-loopback destination, including redirects.
4. Wildcard addresses and unverified custom hostnames are not accepted as loopback destinations.
5. Direct local process execution works with networking unavailable.
6. Every one of the eight traits has a contract test for cancellation, timeout, invalid response, and missing capability.
7. The 32 translation UI entries have a migration mapping to one or more Rust provider descriptors.
8. The 35 STT identifiers have a migration mapping; the 33 asset files are not mistaken for 33 providers.
9. A remote health check captures a request and proves that no user file or user text was included.
10. Every cloud adapter has a fake-server test for auth headers, request schema, response extraction, error classes, and streaming where advertised.
11. Credentials are absent from the provider JSON/TOML, logs, and exported diagnostics.
12. A fallback never bypasses a category toggle, consent record, license restriction, or mode.
13. A remote provider cannot be registered as `Loopback` merely by changing user configuration; location is constrained by adapter and endpoint validation.
14. Model download and inference use separate permission paths.

---

## 16. UNVERIFIED items

The following are not established by this design wave:

1. Peak RAM, latency, and model-specific context usage for every proposed local profile.
2. Quality and dialect coverage of every local model named in the original catalogue.
3. Cross-platform availability and unattended behavior of every `keyring` backend.
4. Whether an OS sandbox can reliably deny networking to a local child process on Windows, macOS, and Linux.
5. Provider-specific retention durations for every account tier and region.
6. The legal effect of redistributing or linking each optional local runtime and model.
7. Current production endpoint availability and exact model IDs; these are configuration-time data.
8. Whether every OpenAI-compatible server accepts the same subset of fields; the conservative adapter assumes it does not.
9. Whether remote providers accept idempotency keys consistently; this must be discovered per adapter.
10. The exact future product policy for automatic health checks in `CLOUD ONLY`.

---

## 17. Sources

### Repository sources

- `src/src/libuilogic/AudioToText/WhisperChoice.cs`
- `src/src/ui/Assets/SpeechToText/`
- `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrEngine.cs`
- `src/src/ui/Features/Translate/AutoTranslateViewModel.cs`
- `src/src/libuilogic/AutoTranslate/IAutoTranslator.cs`
- `src/src/libuilogic/AutoTranslate/AnthropicTranslate.cs`
- `src/src/libuilogic/AutoTranslate/GeminiTranslate.cs`
- `src/src/libuilogic/AutoTranslate/OpenRouterTranslate.cs`
- `src/src/libuilogic/AutoTranslate/OpenAiCompatibleTranslate.cs`
- `src/src/libuilogic/Http/OfflineMode.cs`
- `src/src/libuilogic/LlamaCpp/LlamaCppServerManager.cs`
- `src/src/libuilogic/AudioToText/WhisperCppModel.cs`
- `AUDIT/RUST_ARCHITECTURE.md`
- `AUDIT/ASR_BENCHMARKS.md`

### Public documentation

- Rust keyring crate: https://docs.rs/keyring/latest/keyring/
- NVIDIA NIM API reference: https://docs.nvidia.com/nim/large-language-models/latest/reference/api-reference
- NVIDIA NIM overview: https://developer.nvidia.com/nim
- OpenAI API reference: https://platform.openai.com/docs/api-reference/chat
- Anthropic Messages API: https://docs.anthropic.com/en/api/messages
- Gemini text generation: https://ai.google.dev/gemini-api/docs/text-generation
- OpenRouter quickstart: https://openrouter.ai/docs/quickstart
