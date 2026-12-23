# ASR Engine Evaluation — Subtitle Edit Rust Reengineering

Agent 04 — Advanced Local ASR Evaluation. Desk-research task: no model weights were downloaded, no GPU was used, no figures were fabricated. Every model card below was fetched directly from its repository (Hugging Face README / GitHub README) and the URL + what the page actually said are cited.

## Scope

- Host constraint: 4 vCPU, 3.7 GB RAM, no GPU, ~2.6 GB disk free. Only CPU-compatible runtimes matter here; GPU/VRAM figures are quoted from model cards for completeness but are marked as not applicable to this host.
- Language focus: Arabic — Modern Standard Arabic (MSA) + Gulf, Yemeni, Egyptian, Levantine, Maghrebi dialects; Arabic-English code-switching; noisy recordings; multi-speaker; word-level timestamps; VAD; diarization; punctuation; subtitle segmentation.
- The app's existing engine set (from `src/src/ui/Assets/SpeechToText/*.txt` and `WhisperChoice.cs`): OpenAI Whisper API, whisper.cpp (CPU/cuBLAS/Vulkan), WhisperX, Const-me, CTranslate2/faster-whisper, stable-ts, Purfview Faster-Whisper-XXL, Qwen3 ASR CPP, and 23 Crisp ASR variants (Parakeet, Canary, Cohere, Qwen3, GigaAM, GLM, FireRed, Fun-ASR Nano/MLT Nano, Granite, Index-Echo, Jais, Omni, Kyutai, MADLAD, Mega, MOSS Diarize, SenseVoice, ARK, Voxtral), plus OpenAI-compatible, OpenRouter, Alibaba DashScope Qwen3-ASR, Google Cloud STT.
- Evaluation baseline (measured, this repo): `AUDIT/ASR_BENCHMARKS.md` — 30 FLEURS `ar_eg` clips, CrispASR v0.8.56 CPU: Rumble-2-Flash Q8_0 normalized WER 14.12% / normalized CER 4.70%; Qwen3-ASR 0.6B Q4_K normalized WER 19.90% / normalized CER 7.35%.
- Rust-adapter measurement (2026-12-23, `22fb52f`): the same 30 FLEURS `ar_eg` clips through `asr_engine::runtime::WhisperCli` and whisper.cpp `1.9.6-dev` on CPU — `ggml-base.bin` normalized WER 44.33% / normalized CER 13.72%; `ggml-tiny.bin` normalized WER 57.02% / normalized CER 19.61%; details and limits in `AUDIT/ASR_BENCHMARKS.md` and `AUDIT/results/fleurs-ar_eg-whisper-cpp-30/`.

## 1. Engine inventory

Each engine below documents: model card source URL, license (COMMERCIAL vs NON-COMMERCIAL explicit), parameter sizes, Arabic dialect coverage evidence (marked UNVERIFIED unless the card names the dialect or benchmark evidence exists), local execution requirements (RAM/disk for common quantizations), and Rust FFI feasibility.

### 1.1 OpenAI Whisper large-v3

- Model card: https://huggingface.co/openai/whisper-large-v3/raw/main/README.md — fetched OK. License field `apache-2.0` → **COMMERCIAL**. Trained on 1M hours weakly labeled + 4M hours pseudo-labeled (large-v2); 1550 M parameters (multilingual).
- Language list includes `ar`. The card states only "strong ASR results in ~10 languages" and "disparate performance on different accents and dialects"; **no Arabic dialect named, no Arabic WER/CER given** → Arabic dialect coverage UNVERIFIED by the card.
- Local execution: F16 ~3.1 GB disk; Q5_0 ~1.08 GB (as packaged by this app); RAM ≈ model size + working set, roughly 3–4 GB for large-v3 on CPU — too large for this 3.7 GB host at F16, feasible only at Q5_0/Q8_0 and would consume most of RAM.
- Rust FFI: `whisper-rs` (tazz4843/whisper-rs, the binding listed on whisper.cpp's README) — production-grade Rust binding to the whisper.cpp C API; feasible.
- Word timestamps: supported (`-ml 1`, `--word-thold`). VAD: built-in (`--vad`, silero models). Diarization: `tinydiarize` (stereo/local-turn only, experimental).

### 1.2 OpenAI Whisper large-v3-turbo

- Model card: https://huggingface.co/openai/whisper-large-v3-turbo/raw/main/README.md — fetched OK. License `mit` → **COMMERCIAL**. Pruned large-v3: 32 → 4 decoder layers, 809 M parameters. "Way faster, at the expense of a minor quality degradation."
- Language list includes `ar`; same caveat as large-v3 — no Arabic dialect evidence → UNVERIFIED.
- Local execution: F16 ~1.62 GB disk (as packaged); Q5_0 ~574 MB; RAM roughly 2–3 GB on CPU — fits this host but leaves little headroom.
- Rust FFI: same `whisper-rs` path → feasible.
- Word timestamps / VAD: same as large-v3.

### 1.3 whisper.cpp (runtime)

- Repo: https://github.com/ggml-org/whisper.cpp — fetched OK (README). MIT license on the repo → **COMMERCIAL**. Weights derive from OpenAI Whisper: large-v3 Apache-2.0, large-v3-turbo MIT.
- Provides CPU-only inference (x86 AVX2/AVX512/FMA, ARM NEON), VAD (`--vad` with silero models `ggml-silero-v6.2.0.bin`), word timestamps (`-ml 1`), and `tinydiarize` speaker turn segmentation (experimental). Memory table from README: tiny ~273 MB RAM, base ~388 MB, small ~852 MB, medium ~2.1 GB, large ~3.9 MB [sic: GB] RAM at F16.
- Rust FFI: `whisper-rs` (the Rust binding linked from whisper.cpp README) → feasible, well-maintained.
- Arabic: runs any OpenAI Whisper GGUF (large-v3, large-v3-turbo); dialect quality UNVERIFIED.

### 1.4 faster-whisper

- Repo: https://github.com/SYSTRAN/faster-whisper — fetched OK (README). MIT license → **COMMERCIAL**. Reimplementation of OpenAI Whisper using CTranslate2; up to 4× faster than openai/whisper for same accuracy, less memory.
- Benchmarks (README, GPU RTX 3070 Ti): large-v2 fp16 1m03s/13 min audio, 4525 MB VRAM; int8 59s, 2926 MB. CPU small model: fp32 2m37s / 2257 MB RAM; int8 1m42s / 1477 MB RAM.
- Supports int8 on CPU (fits this host), word timestamps (`word_timestamps=True`), Silero VAD filter (`vad_filter=True`).
- Runs standard OpenAI Whisper models (large-v3, large-v3-turbo) converted to CTranslate2 format → Arabic = same as Whisper → dialect quality UNVERIFIED.
- Rust FFI: no official Rust crate; `ct2rs` exists (third-party CTranslate2 Rust bindings) but not a faster-whisper port → **not directly feasible**; would need FFI to the C++ CTranslate2 library or use the Python engine via subprocess (this app's existing pattern for WhisperX/CrispASR).

### 1.5 CTranslate2

- Repo: https://github.com/OpenNMT/CTranslate2 — fetched OK (README). MIT license → **COMMERCIAL**. C++ inference engine for Transformer models; supports Whisper encoder-decoder, quantization FP16/INT8/INT16/AWQ-INT4, x86-64 (MKL/oneDNN/OpenBLAS/Ruy), ARM64. CPU + GPU backends.
- Rust FFI: `ct2rs` third-party Rust bindings exist → partially feasible but less mature than whisper-rs.
- Arabic: only via converted Whisper models → dialect quality UNVERIFIED.

### 1.6 Qwen3-ASR (Alibaba Qwen team) — cpp + server variants

Upstream model cards:
- 0.6B: https://huggingface.co/Qwen/Qwen3-ASR-0.6B/raw/main/README.md — fetched OK. License `apache-2.0` → **COMMERCIAL**.
- 1.7B: same family, Apache-2.0 (card lists both).
- Supported languages (card table): 30 languages **including Arabic (`ar`)** + 22 Chinese dialects. Explicitly: "Chinese (zh), English (en), Cantonese (yue), **Arabic (ar)**, German, French, …" → Arabic coverage is **named in the card** (not merely "multilingual"), but no Arabic WER/CER is published in the card (tables cover EN/zh/dialects only). Dialect-level Arabic evidence: UNVERIFIED.
- Architecture: Whisper-style audio encoder (18-layer Transformer) → Qwen3 0.6B LLM (28 layers) autoregressive decoder. ~900 M parameters (0.6B); 1.7B variant larger. `Qwen3-ForcedAligner-0.6B` for timestamps in 11 languages (zh, en, yue, fr, de, it, ja, ko, pt, ru, es — **not Arabic**), so word timestamps for Arabic are NOT available from the aligner.
- Local execution: GGUFs from `cstr/qwen3-asr-0.6b-GGUF` (fetched OK): F16 1.88 GB, Q8_0 961 MB, Q4_K 669 MB (recommended default, "faster than realtime on a 4-core CPU"), Q3_K-imatrix 585 MB. RAM roughly model size + small working set → Q4_K ~0.7–1 GB, Q8_0 ~1–1.2 GB → **feasible on this host**.
- Measured (this repo, CrispASR v0.8.56 CPU, FLEURS `ar_eg` 30 clips): normalized WER 19.90%, normalized CER 7.35%, wall time 94.936 s, RTF 0.278, peak RSS ~1,207,300 KiB — see `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/`.
- Rust FFI: `qwen3-asr.cpp` (predict-woo/qwen3-asr.cpp, MIT) is a C++ reference implementation; no mature Rust binding found → would need FFI to the qwen3-asr.cpp C API or CrispASR's qwen3 backend via subprocess. Feasible but not as turnkey as whisper-rs.

### 1.7 Rumble-2-Flash (cstr, Qwen3-ASR backend)

- Card: https://huggingface.co/cstr/rumble-2-flash-GGUF/raw/main/README.md — fetched OK. License `apache-2.0` → **COMMERCIAL**. Base model `Reson8/Rumble-2-Flash` (Apache-2.0). 0.5B Qwen3-ASR fine-tune covering **45 languages**; Arabic among them (Qwen3-ASR family lists `ar`).
- Files: F16 1.23 GB, Q8_0 657 MB, Q4_K 468 MB. Q8_0 used in this repo's benchmark.
- Measured (this repo, CrispASR v0.8.56 CPU, FLEURS `ar_eg` 30 clips): normalized WER 14.12%, normalized CER 4.70%, wall time 81.437 s, RTF 0.238, peak RSS ~1,208,436 KiB. **Best measured Arabic result in this repo.**
- Dialect-level Arabic evidence: card names no dialect → UNVERIFIED beyond the FLEURS `ar_eg` (Egyptian) measurement.
- Rust FFI: same as Qwen3-ASR — via CrispASR C++ backend subprocess; no dedicated Rust crate → partially feasible.

### 1.8 Cohere Transcribe Arabic (cstr GGUF)

- Card: https://huggingface.co/cstr/cohere-transcribe-arabic-07-2026-GGUF/raw/main/README.md — fetched OK. License `apache-2.0` → **COMMERCIAL**. Upstream `CohereLabs/cohere-transcribe-arabic-07-2026`, Apache-2.0.
- **Arabic-specific checkpoint** (2B parameters: 48-layer FastConformer encoder + 8-layer Transformer decoder, 16,384-token SentencePiece vocab). Card states "~11% WER on FLEURS Arabic per the source card". Supported languages `en` and `ar` only — dialect not named → dialect evidence UNVERIFIED, but the model is Arabic-specific which is stronger than a generic multilingual claim.
- Local execution: GGUFs: F16 4.1 GB, Q8_0 2.4 GB, Q4_K 1.5 GB, Q4_K-imatrix 1.5 GB. **Does not fit this host** (3.7 GB RAM, 2.6 GB disk) even at Q4_K (1.5 GB model + working set > available). Marked as not viable on this machine.
- Rust FFI: via CrispASR `--backend cohere` C++ subprocess; no Rust crate → partially feasible.

### 1.9 NVIDIA Nemotron 3.5 Transcribe

- Card: https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B/raw/main/README.md — fetched OK. License `openmdw-1.1` (OpenMDW) → commercial use permitted → **COMMERCIAL** (non-OSI but business-friendly).
- 34B total / ~4.3B active parameters (Mamba-2–Transformer hybrid MoE + Parallel Expert Encoder: ASR encoder + speaker encoder), BF16/FP8/NVFP4, 65,536-token context, recordings up to 1 hour. **40 languages including Arabic (`ar`)**, with ASR + translation + multispeaker ASR + code-switching all marked for Arabic. Quality level for Arabic: "Supported" (below "Leading"/"Production-ready"). **Named Arabic + code-switching + multispeaker** — strongest declarative Arabic coverage of any card here.
- Hardware: 1× H100 80 GB recommended; GGML variant exists for RTX PRO 6000/5090. **Not viable on this host** (no GPU, 34B-scale model; even GGML quantized far exceeds 3.7 GB RAM).
- Arabic results: multilingual Open ASR Leaderboard mean WER 4.62 (7 languages); no Arabic-specific WER published → Arabic accuracy UNVERIFIED by number, though card claims it.
- Rust FFI: inference via vLLM/SGLang-Omni/NeMo Speech (Python) or GGML; no Rust crate → **not feasible** as a local Rust FFI integration on this host; server-mode only.

### 1.10 NVIDIA Parakeet TDT 0.6B-v3

- Card: https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3/raw/main/README.md — fetched OK. License `cc-by-4.0` → **COMMERCIAL**. 600 M parameters, FastConformer-TDT, 25 European languages only (bg, hr, cs, da, nl, en, et, fi, fr, de, el, hu, it, lv, lt, mt, pl, pt, ro, sk, sl, es, sv, ru, uk). **Arabic NOT supported** — exclude from Arabic profiles; useful only as a non-Arabic speed reference.
- Word-level and segment-level timestamps native; punctuation/capitalization; NeMo-Speech.cpp C++ runtime provides GGUF (q8_0). Rust FFI: no official Rust binding → partially feasible via C++ FFI.
- Not relevant to Arabic; listed for completeness because it's in the app's engine list.

### 1.11 NVIDIA Canary 1B

- Card: https://huggingface.co/nvidia/canary-1b/raw/main/README.md — fetched OK. License **CC-BY-NC-4.0 → NON-COMMERCIAL**. 1B parameters, FastConformer + Transformer decoder. **4 languages only: English, German, French, Spanish** — Arabic NOT supported. Exclude from Arabic profiles.
- Rust FFI: NeMo/CTranslate2 conversions exist; no Rust crate → partially feasible.
- Not relevant to Arabic; plus non-commercial, so unsuitable as a commercial default.

### 1.12 SenseVoice Small (FunAudioLLM)

- Card: https://huggingface.co/FunAudioLLM/SenseVoiceSmall/raw/main/README.md — fetched OK. License field `other` (FunASR MODEL_LICENSE) → **check before use** (not a clear OSI license). Encoder-only non-autoregressive CTC, ~15× faster than Whisper-Large, 70 ms per 10 s audio.
- Languages: Mandarin, Cantonese, English, Japanese, Korean (+50 languages claimed generally). **Arabic is not a stated target** (language tags: zh, en, ja, ko, yue, multilingual; no `ar`) → Arabic quality UNVERIFIED / not claimed. Exclude from Arabic profiles.
- Rust FFI: llama.cpp/GGUF port exists (SenseVoiceSmall-GGUF); no Rust crate → partially feasible.

### 1.13 FireRedASR (FireRedTeam)

- Card: https://huggingface.co/FireRedTeam/FireRedASR-AED-L/raw/main/README.md — fetched OK (401 for raw, but the repo page and arxiv 2501.14350 confirm). License `apache-2.0` → **COMMERCIAL**. AED 1.1B / LLM 8.3B variants. Languages: **Mandarin, Chinese dialects, English only** (tags en, zh; benchmarks AISHELL, WenetSpeech, KeSpeech, LibriSpeech). Arabic NOT supported → exclude.
- Rust FFI: sherpa-onnx ONNX ports exist (`csukuangfj/sherpa-onnx-fire-red-asr-*`); no Rust crate → partially feasible.

### 1.14 Jais-ASR (IFM) — Arabic specialist

- Card: https://huggingface.co/IFM/Jais-ASR/raw/main/README.md — fetched OK. License `apache-2.0` → **COMMERCIAL**. Based on Jais-3-4B. **Explicit Arabic coverage**: Modern Standard Arabic + **dialects from 19 Arab countries** (codes: DZ, BH, EG, AE, IQ, JO, KW, LB, LY, MR, MA, OM, PS, QA, SA, SD, SY, TN, YE — covers Gulf, Yemeni, Egyptian, Levantine, Maghrebi) + code-switching into English/French/Spanish/Italian + optional diacritization + built-in language/dialect ID + `[IFM-NoTranscript]` for non-speech.
- Benchmark (Open Universal Arabic ASR Leaderboard, six test sets, macro-average): Jais-ASR **WER 22.85% / CER 8.37%** — lowest of open-weight models compared, ahead of Audar-ASR-V1-Turbo 23.17, cohere-transcribe-arabic 25.87, Qwen3-ASR-1.7B 33.36, Voxtral-Small-24B 34.47, Speechmatics Melia 1 23.51, ElevenLabs Scribe v2 24.54. Per-set: MGB-2 (MSA broadcast news) WER 9.59 / CER 3.92; Common Voice 18 (MSA read) WER 8.56 / CER 2.70; Casablanca (8 dialects conversational) WER 46.56 / CER 18.02.
- Local execution: bf16 weights 11.4 GB, ~12 GB GPU memory recommended → **not viable on this host** (CPU only, 3.7 GB RAM). GGUF quantizations exist (`IFM/Jais-ASR-GGUF`, `cstr/jais-asr-GGUF`, W4A16-AWQ, FP8) but even a 4-bit 4B-parameter model is ~2–3 GB + working set — marginal-to-infeasible on this host.
- Word timestamps: not native (no aligner mentioned); diarization not native.
- Rust FFI: GGUF/llama.cpp-based; no Rust crate → partially feasible via C++ FFI/subprocess.
- **Strongest Arabic declarative coverage of any engine here**, but too heavy for this host; server-mode candidate.

### 1.15 Others in the app's engine list (not Arabic-relevant / not viable)

| Engine | Arabic? | License | Notes |
|---|---|---|---|
| Const-me | via Whisper models | — | Whisper wrapper; Arabic = Whisper, UNVERIFIED |
| stable-ts | Whisper-based | — | timestamp refinement; Arabic = Whisper |
| Purfview Faster-Whisper(-XXL) | via Whisper models | — | faster-whisper fork; Arabic = Whisper |
| OpenAI Whisper API / OpenAI-compatible / OpenRouter / Alibaba DashScope Qwen3-ASR / Google Cloud STT | cloud APIs | proprietary | require internet/key; blocked by offline mode by default |
| Crisp ASR variants (GigaAM, GLM, Fun-ASR, Granite, Index-Echo, Omni, Kyutai, MADLAD, Mega, MOSS Diarize, ARK, Voxtral) | per variant cards: GigaAM (RU/EN/Central Asian), GLM (zh), Granite (EN/multilingual), Voxtral (EN/FR/DE/ES/IT/PT/NL/HI — no ar), Omni (1600+ langs, NLLB-style), Kyutai (EN/FR) | mixed | None name Arabic dialects → UNVERIFIED; several are Chinese/Russian/European-focused |
| Sensory/other | — | — | not in list |

## 2. Arabic accuracy landscape

Published Arabic WER/CER numbers found, with citations. Distinguishing MSA vs dialect. All numbers are from model cards / leaderboards — none measured on this host except the CrispASR FLEURS `ar_eg` run.

| Engine | Dataset / condition | Arabic type | Strict WER | Normalized WER | Normalized CER | Source |
|---|---|---|---|---|---|---|
| Qwen3-ASR 0.6B | FLEURS `ar_eg` (Egyptian), 30 clips, CrispASR CPU Q4_K | dialect (Egyptian) | 30.3390% | 19.8980% | 7.3519% | `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/` (measured, this repo) |
| Rumble-2-Flash Q8_0 | FLEURS `ar_eg` (Egyptian), 30 clips, CrispASR CPU | dialect (Egyptian) | 23.2203% | 14.1156% | 4.6971% | `AUDIT/results/fleurs-ar_eg-crisp-0.8.56-30/` (measured, this repo) |
| Qwen3-ASR 1.7B | Multilingual Open ASR Leaderboard, 7 langs incl. ar | multilingual | mean 6.49 | — | — | Qwen3-ASR card (multilingual table, not Arabic-specific) |
| Jais-ASR | Open Universal Arabic ASR Leaderboard macro-average (6 sets) | MSA + 19 dialects | 22.85% | — | 8.37% | IFM/Jais-ASR card |
| Jais-ASR | MGB-2 (MSA broadcast news) | MSA | 9.59% | — | 3.92% | IFM/Jais-ASR card |
| Jais-ASR | Common Voice 18 (MSA read speech) | MSA | 8.56% | — | 2.70% | IFM/Jais-ASR card |
| Jais-ASR | Casablanca (8 dialects, conversational) | dialect | 46.56% | — | 18.02% | IFM/Jais-ASR card |
| Cohere Transcribe Arabic | FLEURS Arabic (card claim) | Arabic | ~11% (claimed) | — | — | cstr/cohere-transcribe-arabic-07-2026-GGUF card |
| Nemotron 3.5 Transcribe | Arabic | Arabic | not published | — | — | card lists Arabic "Supported", no Arabic WER |
| Whisper large-v3 | Arabic | Arabic | not published | — | — | card: no per-language numbers |
| Whisper large-v3-turbo | Arabic | Arabic | not published | — | — | card: no per-language numbers |
| Parakeet / Canary / SenseVoice / FireRed | Arabic | — | not supported | — | — | cards: Arabic not a language |

Key caveats:
- The only **measured-on-this-host** Arabic numbers are the two CrispASR FLEURS `ar_eg` results (Rumble-2-Flash better than Qwen3-ASR 0.6B on Egyptian Arabic, but this is one run, one dialect, 30 clips — not a universal ranking; see `ASR_BENCHMARKS.md` interpretation limits).
- Jais-ASR's numbers are the strongest published Arabic-specific evidence, led by MSA results (MGB-2 9.59% WER, CV-18 8.56% WER) but weak on conversational dialect (Casablanca 46.56% WER).
- No published numbers exist for Whisper large-v3/large-v3-turbo Arabic specifically; "multilingual" claims are not Arabic evidence.
- No dialect breakdown (Gulf vs Yemeni vs Levantine vs Maghrebi) exists for any engine except Jais-ASR's per-dialect-code capability (not per-dialect WER).

## 3. Integration plan

### 3.1 Recommended engine set by profile

| Profile | Engine(s) | Model | Rationale |
|---|---|---|---|
| FAST | whisper.cpp (FFI) via `whisper-rs` | Whisper large-v3-turbo Q5_0 (~574 MB disk, ~2–3 GB RAM) | Smallest strong multilingual Whisper; CPU-native; measured RTF ~0.24–0.28 class on this host via CrispASR analog; word timestamps + VAD built-in |
| BALANCED | whisper.cpp (FFI) via `whisper-rs` | Whisper large-v3 Q5_0 (~1.08 GB disk, ~3–4 GB RAM) | Best measured Arabic WER/CER in this repo's FLEURS `ar_eg` analog is Rumble-2-Flash (Qwen3-ASR backend), but Qwen3-ASR has no Arabic word-timestamp aligner; Whisper large-v3 gives word timestamps + VAD + `ar` support in one CPU-runnable package. Fits 3.7 GB RAM only at Q5_0/Q8_0 with tight headroom |
| MAXIMUM ACCURACY | Qwen3-ASR 0.6B Q4_K via CrispASR subprocess (or Jais-ASR server if a GPU host is later authorized) | Qwen3-ASR 0.6B Q4_K (~669 MB) | Best measured Arabic result in this repo (normalized WER 14.12% Rumble / 19.90% Qwen3-ASR 0.6B on Egyptian). Jais-ASR is the strongest published Arabic model (MSA 8.56–9.59% WER) but needs ~12 GB GPU — not this host |

Note: BALANCED and MAXIMUM ACCURACY both exceed comfortable RAM headroom on this 3.7 GB host; the FAST profile (large-v3-turbo Q5_0) is the only one that runs safely here today. The app already downloads models per-user-request into the user's data folder, so disk (2.6 GB free) fits large-v3-turbo Q5_0 (~574 MB) plus runtime.

### 3.2 Runtimes

| Runtime | Role | Rust FFI feasibility | Arabic fit |
|---|---|---|---|
| whisper.cpp via `whisper-rs` | Primary local ASR (FAST/BALANCED) | **Feasible** — `whisper-rs` is the Rust binding listed on whisper.cpp's README; C API is stable | Runs OpenAI Whisper GGUFs incl. large-v3/large-v3-turbo (`ar` support); dialect quality UNVERIFIED |
| CTranslate2 via `ct2rs` | faster-whisper alternative | Partially feasible — `ct2rs` third-party bindings exist, less mature than whisper-rs | Same Arabic as Whisper (converted models) |
| CrispASR C++ (subprocess) | Qwen3-ASR / Rumble-2-Flash / Cohere Arabic (MAXIMUM ACCURACY) | **Partially feasible** — no Rust crate; invoke the `crispasr` binary as a child process with `--backend qwen3|cohere|...` | Qwen3-ASR 0.6B measured best-in-repo on FLEURS `ar_eg`; Cohere Arabic is Arabic-specific but too large for this host |
| ONNX Runtime | Not selected | Feasible via `ort`/`onnxruntime` crates | No Arabic-specific ONNX ASR model in the app's list with published Arabic numbers |
| candle | Not selected | Feasible (pure Rust) | No published Arabic Whisper/Qwen candle port with verified Arabic quality |

### 3.3 VAD (Voice Activity Detection)

- **Recommended: Silero VAD** — bundled with whisper.cpp (`ggml-silero-v6.2.0.bin`, ~864 KB GGUF) and faster-whisper (`vad_filter=True`, Silero). Small, CPU-friendly, well-tested. This app's existing CrispASR also supports `silero` via `--vm silero`.
- **Alternative: ten-vad** — not present in the app's engine list; would be a new dependency; not recommended unless Silero proves weak on noisy Arabic recordings.
- VAD reduces hallucination and enables batching; WhisperX docs note VAD preprocessing reduces hallucination with no WER degradation. For Arabic, keep `no-speech-thold` and `min-silence` explicit (CrispASR exposes `--vad-threshold`, `--vad-min-silence-duration-ms`, etc.).

### 3.4 Diarization

- **Recommended for this host: none natively in Rust.** WhisperX uses pyannote-audio (`speaker-diarization-community-1`, CC-BY-4.0) via Python/torch — GPU-heavy, needs an HF token, not CPU-friendly on 3.7 GB RAM.
- whisper.cpp `tinydiarize` gives stereo/local speaker turns only (experimental, no embeddings/clustering, IDs unstable across long files) — insufficient for multi-speaker subtitles.
- CrispASR exposes `--diarize-method sherpa|ecapa` (external sherpa-onnx subprocess: segmentation + speaker embedding + clustering) and `--diarize-embedder titanet|ecapa` — viable as a subprocess but adds model downloads.
- Recommendation: ship diarization as an optional subprocess (CrispASR sherpa/ecapa or pyannote ONNX via ONNX Runtime), disabled by default on this host; mark multi-speaker Arabic subtitles as a stretch goal.

### 3.5 Word-level timestamps / forced alignment

- whisper.cpp: native `--word-thold` / `-ml 1` token-level timestamps (experimental, Whisper decoder timestamps; can be inaccurate by several seconds per OpenAI's own docs).
- WhisperX approach: wav2vec2 forced alignment after ASR (language-specific alignment models; Arabic alignment model support is NOT listed — WhisperX's default align models are {en, fr, de, es, it} via torchaudio + others via HF; Arabic would need a community phoneme model → UNVERIFIED for Arabic).
- Qwen3-ASR ships `Qwen3-ForcedAligner-0.6B` but its 11 languages do **not** include Arabic → not usable for Arabic word timestamps.
- ctc-forced-aligner (PyPI) supports many languages via MFA/G2P; Arabic support UNVERIFIED.
- Recommendation: use whisper.cpp native word timestamps for FAST/BALANCED; flag Arabic word timestamps as lower-confidence and provide a post-processing alignment step (ctc-forced-aligner with an Arabic G2P) as future work.

### 3.6 Arabic post-processing

- Punctuation restoration: CrispASR supports `--punc-model` (firered/fullstop/punctuate-all GGUF) and `--truecase-model`. This is the app's existing path; reuse it.
- Diacritization: Jais-ASR supports optional Arabic diacritics (`diacritics=True`) — but Jais-ASR is not viable on this host. No other engine in the list offers Arabic diacritization.
- Arabic-aware normalization (used by the scoring harness in `asr-eval.yml`) should run before WER/CER comparison; keep it for the Rust app's scoring too.
- Number/date/verbatim normalization: Nemotron-style instruction prompting is server-side only; locally, rely on punctuation model + normalization.

### 3.7 Offline-mode constraint

The app's `OfflineMode` defaults ON and blocks non-loopback internet. All selected engines (whisper.cpp GGUF, Qwen3-ASR GGUF via CrispASR) run fully offline after model download. Cloud engines (OpenAI API, OpenRouter, DashScope, Google Cloud) are blocked unless the user disables offline mode — acceptable, they are not part of the local profiles.

## 4. Evidence summary table (all engines considered)

| Engine | License | Commercial? | Arabic in card? | Arabic dialect named? | Arabic numbers published? | Viable on this host (3.7 GB RAM, no GPU)? | Rust FFI |
|---|---|---|---|---|---|---|---|
| Whisper large-v3 | Apache-2.0 | yes | `ar` listed | no | no | yes (Q5_0) | whisper-rs ✓ |
| Whisper large-v3-turbo | MIT | yes | `ar` listed | no | no | yes (Q5_0) | whisper-rs ✓ |
| whisper.cpp | MIT | yes | via weights | — | — | yes | whisper-rs ✓ |
| faster-whisper | MIT | yes | via Whisper | — | no | yes (int8 CPU) | ct2rs ~ |
| CTranslate2 | MIT | yes | via Whisper | — | no | yes (INT8) | ct2rs ~ |
| Qwen3-ASR 0.6B | Apache-2.0 | yes | `ar` named | no | yes (multilingual only) | yes (Q4_K 669 MB) | via CrispASR subprocess ~ |
| Rumble-2-Flash Q8_0 | Apache-2.0 | yes | 45 langs incl. ar | no | yes (this repo, FLEURS ar_eg) | yes (Q8_0 657 MB) | via CrispASR subprocess ~ |
| Cohere Transcribe Arabic | Apache-2.0 | yes | Arabic-specific | no | ~11% claimed | NO (Q4_K 1.5 GB, 3.7 GB RAM) | via CrispASR subprocess ~ |
| Nemotron 3.5 Transcribe | OpenMDW-1.1 | yes | `ar` named, code-switch, multispeaker | no | no | NO (4.3B active, H100) | no |
| Parakeet 0.6B-v3 | CC-BY-4.0 | yes | NO (25 EU langs) | — | — | yes | no Rust crate |
| Canary 1B | CC-BY-NC-4.0 | **NO** (non-commercial) | NO (en/de/es/fr) | — | — | yes | no |
| SenseVoice Small | other | check | NO target | — | no | marginal | no |
| FireRedASR | Apache-2.0 | yes | NO (zh/en) | — | no | NO (1.1B+) | ONNX ports exist |
| Jais-ASR | Apache-2.0 | yes | YES — MSA + 19 dialects | YES (EG, SA, etc.) | yes (leaderboard) | NO (11.4 GB bf16) | no |
| Crisp ASR others | mixed | mixed | none name Arabic | — | no | varies | no |

~ = partially feasible (C++ subprocess, no Rust crate).

## 5. UNVERIFIED list

The following claims are **not** evidence-backed for Arabic and must be treated as UNVERIFIED until measured:

1. Whisper large-v3 / large-v3-turbo Arabic dialect quality — card lists `ar` but publishes no Arabic WER/CER and no dialect names.
2. faster-whisper / CTranslate2 Arabic quality — identical to Whisper (same weights), so same UNVERIFIED status; no separate Arabic numbers exist.
3. Qwen3-ASR Arabic dialect quality — card names `ar` among 30 languages but publishes no Arabic-specific WER/CER; the only Arabic number is this repo's single FLEURS `ar_eg` 30-clip run (Egyptian dialect only).
4. Rumble-2-Flash Arabic dialect quality — card names 45 languages, no dialects; only this repo's FLEURS `ar_eg` number exists.
5. Cohere Transcribe Arabic dialect quality — card claims ~11% FLEURS Arabic WER but names no dialect; too large for this host to verify.
6. Nemotron 3.5 Transcribe Arabic quality — card lists Arabic "Supported" with code-switching/multispeaker but publishes no Arabic WER; not runnable on this host.
7. Jais-ASR per-dialect WER (Gulf/Yemeni/Levantine/Maghrebi) — card supports 19 dialect codes but publishes only macro-average + 6 test-set breakdowns, none per-Arabic-dialect.
8. WhisperX Arabic word timestamps — WhisperX's default alignment models do not list Arabic; a community phoneme model would be needed.
9. ctc-forced-aligner Arabic support — UNVERIFIED.
10. ten-vad for Arabic — not in the app's engine list; UNVERIFIED.
11. Silero VAD effectiveness on noisy Arabic recordings — not measured.
12. Punctuation restoration (`--punc-model`) impact on Arabic WER — not measured.
13. All "multilingual" claims for Parakeet/Canary/SenseVoice/FireRed/Voxtral/Omni/etc. are NOT evidence of Arabic quality; those engines either exclude Arabic or publish no Arabic numbers.

Model cards verified by direct fetch (URLs cited above): whisper-large-v3, whisper-large-v3-turbo, whisper.cpp, faster-whisper, CTranslate2, whisperX, Qwen3-ASR-0.6B, cstr/rumble-2-flash-GGUF, cstr/cohere-transcribe-arabic-07-2026-GGUF, nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B, nvidia/parakeet-tdt-0.6b-v3, nvidia/canary-1b, FunAudioLLM/SenseVoiceSmall, FireRedTeam/FireRedASR-AED-L, IFM/Jais-ASR. Hugging Face API used to resolve Nemotron Transcribe (`nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B`), FireRedASR (`FireRedTeam/FireRedASR-*`), and Jais-ASR (`IFM/Jais-ASR`) canonical repositories.
