# Local AI Reality Check — Subtitle Edit Rust Reengineering

**Target machine class:** 4 vCPU, 3.7 GiB RAM, no usable GPU.

**Status:** feasibility and profile design. No model weights were downloaded for this report, no provider was called, and no proposed local runtime was benchmarked. Disk figures are model-file sizes read from the original catalogue; RAM figures are explicitly marked as planning estimates unless tied to the existing measured ASR run.

---

## 1. Host actually inspected

The audit snapshot and a later drafting check were run on this Linux VM.

| Resource | Observed value | Evidence / interpretation |
|---|---|---|
| CPU | Intel Core i7-8565U, 4 logical CPUs visible, AVX2/FMA available | `lscpu`; 2 cores × 2 threads were exposed by the VM topology. |
| GPU | **No usable hardware GPU** | `lspci` reports only VMware SVGA II. `/dev/dri` exists, but no NVIDIA GPU or CUDA runtime was detected. |
| RAM | **3.7 GiB total** | `free -h`. Available memory varies with the desktop and concurrent agents. |
| Swap | 953 MiB total | Baseline audit snapshot: about 821 MiB already used. A later check found about 949 MiB used. Swap is nearly full and is not a performance plan. |
| Disk | Audit snapshot: about **2.6 GiB free**; later check: about **2.0 GiB free** on a 98%-used 79 GiB root filesystem | `df -h .`; free space is changing during the audit and is a hard constraint. |
| OS | Kali Linux, kernel 7.2.15, x86-64 | `uname -a`. The product still needs Windows and macOS validation. |

### What was not measured

- No Rust runtime was built.
- No whisper.cpp, llama.cpp, ONNX Runtime, Candle, Ollama, LM Studio, NLLB, LibreTranslate, or Piper inference was executed.
- No model was loaded, so no local peak RSS, real-time factor, tokens/second, CPU utilization, thermal behavior, or crash behavior is claimed.
- VRAM is **not applicable** on this host. A figure of zero would mean “no GPU used,” not “the model needs zero VRAM.”

The only measured inference evidence available in the repository is the existing two-model, 30-clip ASR run described in Section 5.

---

## 2. Feasibility decision

### 2.1 Runtime viability

| Runtime | Viability on this class | Recommended integration | Licensing | Caveats |
|---|---|---|---|---|
| **whisper.cpp** | **High** for tiny/base/small and quantized turbo; large is marginal | Primary local ASR through C API/FFI; managed server is secondary | Runtime MIT; weights have separate licenses | Exact RAM/latency for each quant on this host is **UNVERIFIED**. |
| **llama.cpp** | **Medium** for 1.5B–2B quantized models; 4B+ is marginal | Primary local text/translation runtime through `llama-cpp-2`; server reuse optional | Runtime MIT; model licenses separate | KV-cache/context settings can change memory materially. No translation benchmark was run. |
| **ONNX Runtime (`ort`)** | **Medium** | General backend for compatible ASR/OCR/embedding ONNX models | MIT | Native runtime packaging and operator/model compatibility need per-platform tests. |
| **Candle** | **Experimental for this product** | Optional pure-Rust backend for architectures it supports | MIT in the checked repository license | No model in the current catalogue has a verified Candle quality result. Pure Rust does not remove model memory requirements. |
| **Ollama** | **High as a user-installed local server** | Loopback compatibility adapter; not an embedded runtime | MIT for the checked Ollama repository | Model management is outside the Rust app. The server and models must be installed separately. |
| **LM Studio** | **High as a user-installed local server** | Loopback OpenAI-compatible adapter | Application redistribution terms require separate review | It is a convenience adapter, not a distributable Rust dependency. |
| **NLLB server** | Medium, model/runtime dependent | Translation-only adapter | **Model CC-BY-NC-4.0, non-commercial** | Must not be a commercial default. Server implementation license was not established here. |
| **LibreTranslate server** | Medium | Translation-only adapter | **AGPL-3.0** | Self-hosting and distribution have copyleft obligations; not bundled by default. |
| **Piper** | **High for small voices** | Local TTS process/CLI | Runtime MIT; voice licenses vary per voice | Runtime and per-voice size/quality must be catalogued separately. |

The viability labels in this table are planning judgments based on model size and runtime characteristics. Except for the two-model ASR result in Section 5, they are not measured throughput or memory results on this host.

License sources checked directly:

- whisper.cpp: https://raw.githubusercontent.com/ggerganov/whisper.cpp/master/LICENSE
- llama.cpp: https://raw.githubusercontent.com/ggerganov/llama.cpp/master/LICENSE
- Candle: https://raw.githubusercontent.com/huggingface/candle/main/LICENSE-MIT
- ONNX Runtime: https://raw.githubusercontent.com/microsoft/onnxruntime/main/LICENSE
- Ollama: https://raw.githubusercontent.com/ollama/ollama/main/LICENSE
- Piper: https://raw.githubusercontent.com/rhasspy/piper/master/LICENSE.md
- LibreTranslate: https://raw.githubusercontent.com/LibreTranslate/LibreTranslate/main/LICENSE

### 2.2 Runtime selection decision

1. **Ship two embedded runtime integrations first:** whisper.cpp for ASR and llama.cpp for text/translation.
2. Add ONNX Runtime when a model with a reproducible ONNX artifact is needed; do not duplicate every model through Candle.
3. Treat Candle as an optional/experimental backend until one target model is benchmarked.
4. Keep Ollama and LM Studio as loopback adapters for users who already run them.
5. Keep NLLB and LibreTranslate translation-only; neither is a general chat provider.
6. Do not bundle AGPL or non-commercial model artifacts in the MIT application.

---

## 3. Storage: model-file sizes are known, total storage is the constraint

### 3.1 whisper.cpp models

The exact curated sizes below are from `src/src/libuilogic/AudioToText/WhisperCppModel.cs`, lines 96–229. They are file sizes, not measured RAM.

| Whisper model | Full-weight file | Quantized file | Planning peak RAM for CPU quant | Disk headroom |
|---|---:|---:|---:|---|
| tiny | 77.7 MB | tiny Q5_1 **32.2 MB** | **UNVERIFIED**; roughly 0.3–0.8 GiB is a planning range only | Excellent |
| base | 148 MB | base Q5_1 **59.7 MB** | **UNVERIFIED**; roughly 0.4–1.0 GiB planning range | Excellent |
| small | 488 MB | small Q5_1 **190 MB** | **UNVERIFIED**; roughly 0.7–1.3 GiB planning range | Good |
| medium | 1.53 GB | medium Q5_0 **539 MB** | **UNVERIFIED**; roughly 1.5–2.6 GiB planning range | Good |
| large-v3-turbo | 1.62 GB | turbo Q5_0 **574 MB** | **UNVERIFIED**; roughly 2–3 GiB planning range | Good, but disk is tight for multiple models |
| large-v3 | about 3.1 GB | large-v3 Q5_0 **1.08 GB** | **UNVERIFIED**; roughly 3–4.5 GiB planning range | Marginal on 3.7 GiB RAM |

The planning ranges are derived from the runtime's published memory discussion and quantized model sizes, but they were **not measured on this host**. The relevant repository discussion is `AUDIT/ASR_ENGINE_EVALUATION.md`, Section 1.3. Actual RSS depends on context, thread count, audio buffer, and whisper.cpp build flags.

A model manager must reserve temporary download space as well as final size, verify the pinned SHA-256, and atomically publish the file. The original C# implementation already has those concepts in `src/src/libuilogic/Models/ModelStore.cs` and `src/src/libuilogic/Models/ModelManifestEntry.cs`.

### 3.2 Local translation models

| Model | Quant/file in catalogue | File size | Planning peak RAM | License / default decision |
|---|---|---:|---:|---|
| Hy-MT3 1.8B | Q8_0 | **1.9 GB** | **UNVERIFIED**; roughly 2.4–3.3 GiB planning range | Apache-2.0 according to the original catalogue; plausible FAST local translator. Arabic and dialect quality are **UNVERIFIED**. |
| Index-Translate 2B | Q8_0 | **2.1 GB** | **UNVERIFIED**; roughly 2.7–3.7 GiB planning range | Apache-2.0; 150 languages claimed by the model/catalogue. Local quality and speed are **UNVERIFIED**. |
| PLaMo 3 Translate 2B | Q4_K_M | **1.8 GB** | **UNVERIFIED**; roughly 2.2–3.1 GiB planning range | PLaMo Community License: personal use; commercial use has registration/contract conditions. Not an unrestricted default. |
| MADLAD-400-3B-MT | CrispASR Q4_K | **2.04 GB** in the app catalogue; the current artifact is 2,036,588,352 bytes | **UNVERIFIED**; roughly 2.2–3.2 GiB planning range | Apache-2.0; 400+ languages. This is a separate CrispASR translation backend, not a llama.cpp catalogue entry. Its Rust-serving path and quality on this host are **UNVERIFIED**. |
| TranslateGemma 4B | Q4_K_M | **2.5 GB** | **UNVERIFIED**; roughly 3.2–4.5 GiB planning range | Model-specific Gemma terms; not an unrestricted MIT-weight default. Marginal on this host. |
| TranslateGemma 12B | Q4_K_M | **7.3 GB** | **UNVERIFIED**, clearly above this host's RAM class | Not viable on this host. |
| Index-Translate 9B | Q4_K_M | **5.8 GB** | **UNVERIFIED**, clearly above this host's RAM class | Not viable on this host. |

The llama.cpp translation catalogue is `src/src/libuilogic/LlamaCpp/LlamaCppServerManager.cs`, lines 86–305. MADLAD instead comes from `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrMadlad.cs`, lines 27–40; the current upstream artifact was also checked by its response size without downloading its body. Model-card sources include:

- Hy-MT3 1.8B GGUF: https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF
- Index-Translate 2B GGUF: https://huggingface.co/IndexTeam/Index-Translate-2B-GGUF
- MADLAD-400-3B-MT Q4_K artifact: https://huggingface.co/cstr/madlad400-3b-mt-GGUF
- MADLAD-400-3B-MT base model: https://huggingface.co/google/madlad400-3b-mt
- PLaMo 3 Translate 2B GGUF: https://huggingface.co/pfnet/plamo-3-translate-2b-GGUF

A GGUF file size is not the resident-set size. Runtime RAM also includes weights, allocator overhead, KV cache, tokenizer/chat-template state, and buffers.

### 3.3 Local OCR models

| Model | Quant | File size | Planning peak RAM | Recommendation on this host |
|---|---|---:|---:|---|
| LightOnOCR-3 0.8B | Q8_0 | **1.0 GB** | **UNVERIFIED**; roughly 1.4–2.2 GiB planning range | FAST OCR candidate; original catalogue reports it as the fast pick. |
| GLM-OCR 0.9B | Q8_0 | **1.4 GB** | **UNVERIFIED**; roughly 1.9–2.7 GiB planning range | BALANCED OCR candidate; original catalogue ranks it first on its image corpus. |
| HunyuanOCR 1.5 | Q8_0 | **1.3 GB** | **UNVERIFIED**; roughly 1.8–2.6 GiB planning range | Optional specialist; formatting caveats are documented in the source. |
| QARI-OCR 0.2.2.1 2B | Q8_0 | **2.4 GB** | **UNVERIFIED**; roughly 3.0–4.0 GiB planning range | Arabic specialist but marginal on this host. |
| LightOnOCR-3 4B | Q8_0 | **5.2 GB** | **UNVERIFIED**, above the host's RAM class | Not viable here. |

Source: `src/src/libuilogic/LlamaCpp/LlamaCppServerManager.cs`, lines 417–521. The catalogue's image-quality rankings come from its own recorded corpus; they are not a new benchmark in this report.

### 3.4 TTS and embeddings

- Piper voice sizes vary by speaker and quality. No single voice-size or RAM figure is assumed here; each voice manifest must supply its own size, digest, license, and measured footprint.
- No local embedding model is present in the original llama.cpp catalogue used for this report. Candle/ONNX embedding defaults and their memory use are **UNVERIFIED**.
- A local embedding model must still be shown as a separate downloadable artifact with its own license; embedding support does not make a model “built in.”

### 3.5 Disk admission rule

On this audit host, the filesystem is nearly full and free space is changing. The model manager should:

1. calculate final size plus temporary-download and extraction overhead;
2. refuse the download when free space is below a safety margin;
3. download to a `.part` file, verify SHA-256 and size, then atomically rename;
4. show the model, final size, temporary peak size, and available disk before the user confirms;
5. allow deletion of unused models;
6. never make the inference task depend on a network download.

---

## 4. CPU and memory policy

### 4.1 One heavy model at a time

The 3.7 GiB RAM class cannot safely hold several 2–4 GB models plus a desktop and media buffers. The runtime manager should:

- load one translation/OCR/generation model at a time by default;
- unload it before loading another heavy model;
- keep ASR and translation models separate in the profile UI rather than implying simultaneous residency;
- avoid claiming a total profile footprint by summing model-file sizes;
- preflight available RAM and refuse a model whose measured/estimated peak exceeds the safe limit.

### 4.2 Threading

The VM exposes 4 logical CPUs. The default should use at most 4 inference threads and avoid oversubscription with decode, OCR, or UI work. Exact optimal thread counts are **UNVERIFIED** and must be benchmarked with cold and warm runs.

### 4.3 Swap

The baseline swap was already mostly occupied. Swap-heavy operation is a failure mode, not a supported profile:

- do not use swap saturation as evidence that a model fits;
- expose a warning when available RAM is low;
- prefer quantized weights;
- require explicit confirmation for a profile estimated to use most of RAM;
- make the user wait for model unload rather than silently starting two runtimes.

---

## 5. Existing measured ASR evidence

`AUDIT/ASR_BENCHMARKS.md` contains one controlled CPU run on an Ubuntu 24.04 x64 GitHub Actions runner, not on this Kali audit VM: 30 FLEURS `ar_eg` clips, 341.5 seconds of audio, CrispASR v0.8.56.

| Model | Wall time | Process-per-clip RTF | Peak RSS | Normalized WER | Normalized CER |
|---|---:|---:|---:|---:|---:|
| Rumble-2-Flash Q8_0 | 81.437 s | 0.23847 | 1,208,436 KiB (about 1.15 GiB) | 14.1156% | 4.6971% |
| Qwen3-ASR 0.6B Q4_K | 94.936 s | 0.27800 | 1,207,300 KiB (about 1.15 GiB) | 19.8980% | 7.3519% |

What this supports:

- those two CPU configurations completed 30/30 clips without failure;
- both stayed near 1.15 GiB peak RSS in that run;
- Rumble had lower error and lower wall time in that exact run.

What it does **not** support:

- a universal ASR model ranking;
- full FLEURS coverage (the configuration has 428 clips, only 30 were run);
- a whisper.cpp RAM or speed result;
- a warm persistent-server benchmark (each clip initialized a process/model);
- GPU, VRAM, CUDA, TensorRT, or non-Arabic quality results.

---

## 6. Recommended FAST / BALANCED / MAX profiles

Profiles are **per task**. They are not a bundle of simultaneously loaded models.

### 6.1 Profile table

| Profile | Speech recognition | Translation | OCR | TTS | Admission on this 3.7 GiB host |
|---|---|---|---|---|---|
| **FAST** | whisper.cpp large-v3-turbo Q5_0 (574 MB); small Q5_1 (190 MB) as the constrained fallback | Hy-MT3 1.8B Q8_0 (1.9 GB), or MADLAD Q4_K (2.04 GB) after quality testing | LightOnOCR-3 0.8B Q8_0 (1.0 GB) | Piper with one user-selected voice | Best candidate, but exact turbo/Hy-MT3 RAM and speed are **UNVERIFIED**. Close other heavy applications first. |
| **BALANCED** | Rumble-2-Flash Q8_0 through the CrispASR subprocess path; measured peak RSS about 1.15 GiB in the existing 30-clip run | Index-Translate 2B Q8_0 (2.1 GB) or MADLAD Q4; choose only after a local language/quality corpus | GLM-OCR 0.9B Q8_0 (1.4 GB) | Piper | The ASR option used about 1.15 GiB peak RSS on the benchmark runner, but still needs admission on this host. The 2 GB translation models are marginal because RAM includes the KV cache. Translation quality is **UNVERIFIED**. |
| **MAX** | whisper.cpp large-v3 Q5_0 (1.08 GB), with quality measured before promotion | TranslateGemma 4B Q4_K_M (2.5 GB) or a larger licence-clean model on a larger host | LightOnOCR-3 4B Q8_0 (5.2 GB) is **not viable here** | Piper with the largest acceptable voice | Not a safe one-click profile on this host. Run one task at a time, preflight memory, and warn that large-v3/4B models may swap or be refused. |

### 6.2 Profile interpretation

- The **FAST** choice prioritizes one manageable model and short latency over maximum quality.
- The **BALANCED** STT choice is the only one with measured local evidence in this repository, but it is a 30-clip Egyptian-Arabic result through a subprocess, not a whisper.cpp result.
- **MAX** is a quality ceiling, not a guarantee that the machine can run it. The UI must disable a candidate when the preflight fails rather than falling back to swap silently.
- A model can be eligible for MAX on a different machine even if it is rejected here.
- “Arabic-first” quality needs a local Arabic benchmark. The current evidence covers only `ar_eg` for two ASR models.

### 6.3 Profile selection algorithm

```text
requested task
  -> candidates with correct modality and language support
  -> filter by license restrictions
  -> filter by installed runtime/model
  -> rank by profile, then measured footprint/quality where available
  -> preflight RAM and disk
  -> show estimated/measured footprint and warning
  -> load one model
```

No profile may silently select a cloud provider. Hybrid routing is specified in `AUDIT/AI_PROVIDER_ARCHITECTURE.md`.

---

## 7. License and model-availability risks

### 7.1 Runtime licenses

| Component | Checked license | Consequence |
|---|---|---|
| whisper.cpp | MIT | Can be integrated/redistributed with notice obligations. |
| llama.cpp | MIT | Can be integrated/redistributed with notice obligations. |
| ONNX Runtime | MIT | Can be integrated/redistributed with notice obligations. |
| Candle | MIT in the checked repository | Can be integrated/redistributed with notice obligations. |
| Ollama | MIT in the checked repository | Separate server distribution remains the user's/server project's responsibility. |
| Piper runtime | MIT | Runtime is permissive; voices are not automatically permissive. |
| LibreTranslate | AGPL-3.0 | Self-hosting is possible; bundling/modified distribution requires copyleft review. |

### 7.2 Model licenses

| Model family | License seen | Commercial default? |
|---|---|---|
| Whisper large-v3 | Apache-2.0 | Yes, subject to the weight license. |
| Whisper large-v3-turbo | MIT | Yes, subject to the weight license. |
| Qwen3-ASR 0.6B | Apache-2.0 | Yes. |
| Rumble-2-Flash | Apache-2.0 | Yes. |
| NVIDIA Parakeet TDT 0.6B v2 | CC-BY-4.0 | Yes with attribution. |
| NVIDIA Canary 1B v2 artifact used by the app | CC-BY-4.0 | Yes with attribution. |
| NLLB-200 | CC-BY-NC-4.0 | **No** for a commercial default; research/non-commercial use only. |
| MADLAD-400-3B-MT | Apache-2.0 | Yes. |
| Hy-MT3 / Index-Translate catalogue entries | Apache-2.0 in the original catalogue | Yes, but verify the exact artifact before download. |
| Aya Expanse 8B | CC-BY-NC-4.0 and gated in the original licence record | **No** for a commercial default. |
| Gemma-family weights | Gemma Terms of Use, not an OSI licence | Conditions apply; do not label them MIT. |
| PLaMo 3 Translate | PLaMo Community License | Registration/contract conditions for commercial use. |

Model-card evidence checked directly:

- NLLB-200: https://huggingface.co/facebook/nllb-200-distilled-600M/raw/main/README.md
- MADLAD-400-3B-MT: https://huggingface.co/google/madlad400-3b-mt/raw/main/README.md
- NVIDIA Parakeet TDT 0.6B v2: https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2/raw/main/README.md
- Exact Canary 1B v2 artifact used by the app: https://huggingface.co/cstr/canary-1b-v2-GGUF

The licence is bound to the exact artifact. An older `nvidia/canary-1b` card was non-commercial, while the current `cstr/canary-1b-v2-GGUF` card used by the app reports CC-BY-4.0; the registry must not substitute one for the other.

The runtime license never converts the model license into the application's license. The registry must store and display both.

### 7.3 Product rules

1. A model marked non-commercial cannot be an automatic default in a commercial build.
2. The download UI shows model license, commercial-use flag, source, size, and digest before installation.
3. The model manager refuses a manifest whose license conflicts with the build/product policy.
4. A custom user-supplied model with an unknown license is labelled **UNVERIFIED** and is not silently promoted.
5. Model redistribution is not implied by the application's MIT license.

---

## 8. Model download and offline sideload

Model acquisition is deliberately separate from inference:

- the inference route never downloads weights implicitly;
- a download shows the exact host, artifact, size, checksum, and license;
- a local-only task can still use a model already installed;
- when the network is off, users can import a model file from a local path;
- the import verifies the manifest digest and writes metadata atomically;
- a third-party GGUF without a trusted manifest can be imported as “user-managed/unverified,” not as a curated model;
- the NVIDIA development/API Catalog service is not a model or runtime backend for the shipped application.

This makes `LOCAL ONLY` meaningful after setup: inference does not need a network path.

---

## 9. Required benchmark protocol before promoting a default

For every proposed default, record:

1. exact runtime version/commit, model artifact, quant, digest, flags, thread count, context, and machine snapshot;
2. cold load time and warm inference time;
3. peak RSS and swap delta;
4. real-time factor for ASR, tokens/second for text, and images/second for OCR;
5. at least the pinned Arabic corpus, with dialect slices;
6. repeated runs and variance;
7. cold and warm results separately;
8. output quality and failure count, not latency alone;
9. disk used by runtime and model;
10. a machine-readable manifest retained under `AUDIT/results/`.

Do not compare a warm llama.cpp server against a cold process and label it a model advantage. Do not infer a rank from two clips.

---

## 10. UNVERIFIED items

1. Exact RAM, peak RSS, load time, and speed for every whisper.cpp quantization on this host.
2. Arabic and dialect quality for whisper.cpp large-v3 and large-v3-turbo on this host.
3. Translation quality, speed, and peak RSS for Hy-MT3 1.8B, Index-Translate 2B, MADLAD Q4, and TranslateGemma 4B.
4. The MADLAD Q4_K runtime path, peak RAM, speed, and quality on this host; the exact artifact and its 2,036,588,352-byte size are verified.
5. OCR speed and peak RSS for the LightOn, GLM, Hunyuan, and QARI models on this host.
6. Piper per-voice size, quality, latency, and peak RSS.
7. A local embedding default and its footprint.
8. ONNX Runtime/Candle model compatibility and native-library packaging on Windows and macOS.
9. Cross-platform CPU feature dispatch, especially AVX2/AVX-512 and Apple acceleration.
10. Current free-disk and swap conditions at user install time.
11. Whether third-party GGUF conversions preserve the quality and licensing of their source models.
12. The long-term stability and update policy of every selected runtime dependency.

---

## 11. Sources

### Repository sources

- `src/src/libuilogic/AudioToText/WhisperCppModel.cs`
- `src/src/libuilogic/LlamaCpp/LlamaCppServerManager.cs`
- `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrMadlad.cs`
- `src/src/libuilogic/Http/OfflineMode.cs`
- `src/src/libuilogic/AutoTranslate/NoLanguageLeftBehindApi.cs`
- `src/src/libuilogic/AutoTranslate/NoLanguageLeftBehindServe.cs`
- `src/src/libuilogic/AutoTranslate/LibreTranslate.cs`
- `src/src/ui/Logic/Download/TtsDownloadService.cs`
- `src/MODEL-LICENSES.md`
- `AUDIT/ASR_BENCHMARKS.md`
- `AUDIT/ASR_ENGINE_EVALUATION.md`
- `AUDIT/AI_PROVIDER_ARCHITECTURE.md`
- `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/`

### Public documentation and license files

- whisper.cpp README: https://github.com/ggml-org/whisper.cpp
- whisper.cpp license: https://raw.githubusercontent.com/ggerganov/whisper.cpp/master/LICENSE
- llama.cpp: https://github.com/ggml-org/llama.cpp
- llama.cpp license: https://raw.githubusercontent.com/ggerganov/llama.cpp/master/LICENSE
- ONNX Runtime: https://onnxruntime.ai/
- ONNX Runtime license: https://raw.githubusercontent.com/microsoft/onnxruntime/main/LICENSE
- Candle: https://github.com/huggingface/candle
- Candle license: https://raw.githubusercontent.com/huggingface/candle/main/LICENSE-MIT
- Ollama: https://github.com/ollama/ollama
- Ollama license: https://raw.githubusercontent.com/ollama/ollama/main/LICENSE
- Piper: https://github.com/rhasspy/piper
- Piper license: https://raw.githubusercontent.com/rhasspy/piper/master/LICENSE.md
- LibreTranslate: https://github.com/LibreTranslate/LibreTranslate
- LibreTranslate license: https://raw.githubusercontent.com/LibreTranslate/LibreTranslate/main/LICENSE
- NVIDIA Parakeet TDT 0.6B v2 card: https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2/raw/main/README.md
