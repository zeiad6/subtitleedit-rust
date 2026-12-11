# Translation, TTS and Language Intelligence — Rust Design (Agent 08)

> Task 8.1 of the Subtitle Edit Rust reengineering. Every count and path below was measured in the
> original snapshot under `src/` (upstream `772d63c`, per `AUDIT/ARCHITECTURE.md`) on 2026-12-11.
> Claims that could not be checked in this repo or online are marked **UNVERIFIED**. Web search was
> unavailable (HTTP 402) during this audit; crate/licence facts were verified against the
> crates.io and GitHub APIs and raw `LICENSE`/`COPYING` files instead, and each such check is
> attributed. No API keys, no Rust code — design only.

---

## 1. What the original actually contains (measured)

### 1.1 Translation engines

| Metric | Measured value | Where |
|---|---|---|
| Files implementing `IAutoTranslator` directly | **27** | `src/src/libuilogic/AutoTranslate/*.cs` (`grep -l ": IAutoTranslator"` = 27 files) |
| Distinct base engine classes registered in the auto-translate UI | **28** (27 + `OpenCodeGoTranslate`, which inherits from `OpenAiCompatibleTranslate` and so implements the interface transitively) | `src/src/ui/Features/Translate/AutoTranslateViewModel.cs:159–192` |
| Rows in the UI engine list | **32** (28 base + 4 "advanced" batch variants) | same file |
| Advanced batch wrappers | **4** (`OpenAiCompatibleAdvancedTranslate`, `LmStudioAdvancedTranslate`, `OllamaAdvancedTranslate`, `LlamaCppAdvancedTranslate`), all deriving `AdvancedTranslatorBase` | `src/src/ui/Features/Translate/LlamaCppAdvanced/`, base in `src/src/libuilogic/Translate/LlamaCppAdvanced/AdvancedTranslatorBase.cs` |
| Engines wired into batch convert | 13 | `src/src/ui/Features/Tools/BatchConvert/BatchConvertViewModel.cs:556–568` |
| Engines reachable headless (seconv) | 12 names (incl. 4 advanced) | `src/src/seconv/Core/AutoTranslateRunner.cs` (`SupportedEngines`) |
| Local or self-hostable engines | 7 base engines: llama.cpp, Ollama, LM Studio, OpenAI-compatible, LibreTranslate, NLLB-serve, NLLB-api (+ CrispASR MADLAD = 8 with the local CLI) | classes listed in §2 |
| C# test files covering translation | 21 in `src/tests/libuilogic/AutoTranslate/`, 22 in `src/tests/libuilogic/Translate/` | `ls` |

The README (`src/README.md:6`) claims "27 translation engines". That matches the direct-implementer
file count but **undercounts the user-visible offering**: 28 base engines and 32 UI rows. The
reengineering parity target should be 28 base + 4 advanced.

Supporting machinery that must survive the port (all in `src/src/libuilogic/`):

| Component | File | Role |
|---|---|---|
| Merge/split of multi-line rows around translation | `Translate/MergeAndSplitHelper.cs` (74,158 B) | sentence merge/split with per-language abbreviation lists so row boundaries survive translation |
| Cue re-layout after post-processing | `Translate/TranslationCueFormatter.cs` (26,388 B) | line breaks, CJK/RTL rules, bidirectional marks (`U+200E/U+200F/U+061C`), Arabic-Indic digits, Arabic percent sign `٪`, dialogue dashes |
| Tag protection | `Translate/AssaTagStripper.cs`, `Translate/Formatting.cs` | ASSA/HTML tag stripping and restoration around engine calls; `Formatting.LanguagesAllowingLineMerging` includes `"ar"`, `"arb_Arab"` |
| Post-translation fixes | `Translate/TranslationHelper.cs` | per-language idiom replacement (`PostTranslate`) + tag repair |
| Echo/shift guards | `AutoTranslate/TranslationEchoGuard.cs`, `AutoTranslate/TranslationShiftGuard.cs` | detect engines echoing the source or drifting alignment |
| Line-break preserving contract | `AutoTranslate/ILineBreakPreservingTranslator.cs` | marker interface: engine keeps request line breaks at matching reply positions |
| Batch/context contract | `AutoTranslate/IBatchContextTranslator.cs` + `Translate/LlamaCppAdvanced/*` | numbered batches, rolling history, synopsis/glossary/style, schema-constrained JSON reply, `BatchSizeGovernor` |
| Glossary import/export | `Translate/LlamaCppAdvanced/GlossaryFile.cs` | TSV, CSV (RFC 4180), TXT (`source = translation`), TBX 2/3 read, TBX 2 write |
| Post-process dictionaries | `Translate/TranslationPostProcessDictionary.cs` + `src/tools/translation-postprocess/dictionaries/` (**55 per-language JSON files, incl. `ar.json`**) | (source, engine-draft) → replacement/suggestions rules, embedded as resources with prefix `TranslationPostProcess/` |
| Dictionary import/export | `Translate/TranslationDictionaryFile.cs` | JSON / TSV / CSV |
| URL completion | `AutoTranslate/AutoTranslateUrl.cs` | completes bare origins to real endpoints |
| Prompt shapes | `AutoTranslate/LlmTranslatePrompt.cs` | chat prompts with `<br />` line-break placeholder; completion-format templates for dedicated MT LLMs |
| Offline gate | `Http/OfflineMode.cs` | default-on offline mode guards every HTTP engine |
| Engine strategy | `AutoTranslate/TranslateStrategy.cs` | `Default` vs `TranslateEachLineSeparately` |

### 1.2 Spell check and word lists

| Item | Measured | Where |
|---|---|---|
| Spell checker core | `SpellChecker.cs` (30,375 B), `SpellCheckWordLists.cs` (20,103 B) | `src/src/libuilogic/SpellCheck/` |
| Hunspell runtime | **WeCantSpell.Hunspell 7.0.1** (managed port; licence file only, Hunspell upstream tri-licensed) | `src/src/libuilogic/LibUiLogic.csproj:18` |
| Finnish (Voikko) | runtime `dlopen` of `libvoikko` (`VoikkoSpellChecker.cs`); never a build-time dependency; probe order documented in the file header | `src/src/libuilogic/SpellCheck/VoikkoSpellChecker.cs` |
| Dictionary catalogue | `src/src/ui/Assets/HunspellDictionaries.json`: **99 entries, 1 Arabic** (`ar.aff` + `ar.dic` from `raw.githubusercontent.com/LibreOffice/dictionaries/master/ar/`) | downloaded via `GetDictionariesViewModel.LoadDictionaries()` + `ISpellCheckDictionaryDownloadService` |
| Word/name/abbreviation lists | `src/src/libse/Dictionaries/` = **5 code files** (`NameList.cs`, `AbbreviationList.cs`, `NoBreakAfterListFile.cs`, `UserDictionaryXml.cs`, `StringWithoutSpaceSplitToWords.cs`). The per-language data files are **not in Git** — they ship with/dictionaries folder and are user-installable; only test fixtures exist (`src/tests/libse/Dictionaries/names.xml`, `en_US.dic/.aff`) | `ls` |

### 1.3 Text-to-speech

| Metric | Measured value | Where |
|---|---|---|
| Classes implementing `ITtsEngine` | **34** | `grep "class .*: ITtsEngine"` over `src/src/ui` |
| Engines offered in the catalog | **31** visible = 13 fixed-voice + 18 cloning; `Qwen3TtsCpp` and `F5TtsCrispAsr` are deliberately hidden; `IndexTtsCrispAsr` kept as legacy restore | `src/src/ui/Features/Video/TextToSpeech/Engines/TtsEngineCatalog.cs` |
| Voice asset JSONs | **8** files | `src/src/ui/Assets/TextToSpeech/` (`AllTalkVoices`, `AzureVoices`, `ElevenLabsVoices`, `GoogleVoices`, `MistralVoices`, `MurfVoices`, `OpenRouterTtsModels`, `PiperVoices`) |
| Engine contract | `ITtsEngine`: `GetVoices`, `GetLanguages`, `GetModels`, `GetRegions`, `IsInstalled`, `RefreshVoices`, `Speak(text, outputFolder, voice, …) → TtsResult`, `SupportsVoiceCloning`, `SupportsPerLineVoiceCloning`, `ImportVoice` | `Engines/ITtsEngine.cs` |
| Local runtimes | Piper (own binary + ONNX), CrispASR `--server` (persistent, `/health` probe), audio.cpp (`audiocpp_server`, pinned HuggingFace commit), tts.cpp (Kokoro), llama.cpp-like pattern | `Engines/AudioCppRuntime.cs`, `Engines/CrispAsrTtsServer.cs`, `Engines/Piper.cs` |
| Download integrity | `DownloadHashManager` + `.installed.sha256` sidecars; SHA-256 + byte size checked against pinned commits | `src/src/ui/Logic/Download/DownloadHashManager.cs`, `AudioCppRuntime.cs` header |
| Output/caching | per-line clips into a run folder `se-tts-<guid>` (user-configurable base via `SeVideoTextToSpeech.GenerationFolder`), swept on window close; fallback = engine folder (`TtsOutputFolder.Resolve`) | `TtsRunFolder.cs`, `TtsOutputFolder.cs` |
| Post-processing | `TtsPostProcessor`: ProAudioChain, silence padding, sample-rate conversion | `TtsPostProcessor.cs` |
| Invocation | `TextToSpeechViewModel` calls `engine.Speak(text, _waveFolder, voice, …)` off the UI thread, per subtitle line, with retry; per-line preview path exists (`tests/UI/Features/Video/TextToSpeech/SpeakFromLine/`) | `TextToSpeechViewModel.cs:2146, 3943, 3971, 4037` |

---

## 2. Translation engine inventory → `TranslationProvider` mapping

Agent 05 (task 5.1) owns the provider abstraction; this section states what the 28 engines need so
the trait can be finalized. The mapping uses three provider kinds (cloud HTTP, local HTTP, local
process) plus capability flags. Auth kinds: none / API key / key+region / id+secret / signed.

| # | Engine (class, file) | Kind | Auth | Endpoint (measured) | Models | Arabic evidence |
|---|---|---|---|---|---|---|
| 1 | Google Translate V1 (`GoogleTranslateV1.cs`) | cloud, free web endpoint | none | `https://clients5.google.com/translate_a/t?client=dict-chrome-ex…` | n/a | Google supports `ar`; language list hardcoded, see `GoogleTranslateLanguageTests.cs`; quality UNVERIFIED |
| 2 | Google Translate V2 API (`GoogleTranslateV2.cs`) | cloud | API key | `https://translation.googleapis.com/language/translate/v2/` | n/a | Cloud Translate supports `ar` (vendor doc cited in file) |
| 3 | Microsoft Translator (`MicrosoftTranslator.cs`) | cloud | API key + region (token endpoint `https://{region}.api.cognitive.microsoft.com/sts/v1.0/issueToken`) | `https://api.cognitive.microsofttranslator.com/` | n/a | Azure Translator supports `ar` (docs cited in file) |
| 4 | DeepL (`DeepLTranslate.cs`) | cloud | API key (free/pro hosts) | `https://api-free.deepl.com/v2/…` | n/a | `"Arabic","ar"` pair present — `DeepLTranslate.cs:95`; formality per target |
| 5 | LibreTranslate (`LibreTranslate.cs`) | **self-hostable** cloud | optional key | user URL | n/a | community models cover `ar`; quality UNVERIFIED |
| 6 | MyMemory (`MyMemoryApi.cs`) | cloud (free tier) | optional key/email | `https://api.mymemory.translated.net/get` | n/a | translation memory based; `ar` supported; quality UNVERIFIED |
| 7 | ChatGPT (`ChatGptTranslate.cs`) | cloud LLM | API key | `https://api.openai.com/v1/chat/completions` | model list in `OpenAiModelList.cs` | LLM: prompt-driven; quality UNVERIFIED |
| 8 | OpenAI-compatible (`OpenAiCompatibleTranslate.cs`) | cloud **or local** | key + URL + model | user URL | user model | any OpenAI-style server, incl. local vLLM/llama-server |
| 9 | OpenCode Go (`OpenCodeGoTranslate.cs`) | cloud LLM | key | `https://opencode.ai/inference/go/openai/v1/chat/completions` | default `glm-5.3-flash` | inherits #8 |
| 10 | LM Studio (`LmStudioTranslate.cs`) | **local** | optional key | `http://localhost:1234/...` (base completed) | server's loaded model | LLM |
| 11 | Ollama (`OllamaTranslate.cs`) | **local** | none | localhost REST | server models | LLM |
| 12 | llama.cpp (`LlamaCppTranslate.cs`) | **local** | optional Bearer | `http://localhost:8080/v1/chat/completions` (`DefaultUrl`) | user `.gguf` via llama-server | LLM; seconv can auto-start the server (`AutoTranslateRunner.cs` header) |
| 13 | Anthropic (`AnthropicTranslate.cs`) | cloud LLM | API key | `https://api.anthropic.com/v1/messages` | claude family | LLM |
| 14 | Groq (`GroqTranslate.cs`) | cloud LLM | API key | `https://api.groq.com/openai/v1/chat/completions` | console model list | LLM |
| 15 | OpenRouter (`OpenRouterTranslate.cs`) | cloud LLM | API key | openrouter endpoint | many | LLM |
| 16 | ApiRoute (`ApiRouteTranslate.cs`) | cloud LLM | API key | `https://global.api-route.com/v1/chat/completions` | — | LLM |
| 17 | Opper (`OpperTranslate.cs`) | cloud LLM | API key | `https://api.opper.ai/v3/compat/chat/completions` | — | LLM |
| 18 | Lara (`LaraTranslate.cs`) | cloud MT | access-key id + signing secret (MD5 content signature) | lara translate API | — | MT vendor (Translated); `ar` supported UNVERIFIED |
| 19 | Perplexity (`PerplexityTranslate.cs`) | cloud LLM | API key | `https://api.perplexity.ai/v1/responses` | docs cited | LLM |
| 20 | Gemini (`GeminiTranslate.cs`) | cloud LLM | API key | `https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` | gemini family | LLM |
| 21 | NVIDIA NIM (`NvidiaTranslate.cs`) | cloud LLM (self-hostable NIM) | API key | `https://integrate.api.nvidia.com/v1/chat/completions` | build.nvidia.com models | LLM |
| 22 | Mistral (`MistralTranslate.cs`) | cloud LLM | API key | `https://api.mistral.ai/v1/chat/completions` | docs cited | LLM |
| 23 | DeepSeek (`DeepSeekTranslate.cs`) | cloud LLM | API key | `https://api.deepseek.com/chat/completions` | deepseek models | LLM |
| 24 | Papago (`PapagoTranslate.cs`) | cloud MT | client id + secret (`X-Naver-Client-Id/Secret`) | `https://openapi.naver.com/v1/papago/` | — | `ar` support UNVERIFIED (Papago added Arabic for ko→ar; not in code) |
| 25 | NLLB-serve (`NoLanguageLeftBehindServe.cs`) | **self-hosted** | none | user URL | NLLB-200 | NLLB-200 covers `arb_Arab`/dialects; weights **CC-BY-NC-4.0** (verified, `AUDIT/DEPENDENCY_AUDIT.md` §3); forced single-line mode (`DoAutoTranslate.cs:37–41`) |
| 26 | NLLB-api (`NoLanguageLeftBehindApi.cs`) | **self-hostable**/public | none | user URL | NLLB-200 | same as #25 |
| 27 | Baidu (`BaiduTranslate.cs`) | cloud MT | appid\|secret, MD5 sign | `https://fanyi-api.baidu.com` | — | `ar` listed UNVERIFIED |
| 28 | CrispASR MADLAD (`CrispAsrMadladTranslate.cs`) | **local process** (CLI) | none | `crispasr` binary + MADLAD-400 model | `madlad400-3b-mt` (**Apache-2.0**, verified in `AUDIT/DEPENDENCY_AUDIT.md` §3) | MADLAD-400 natively covers `arb_Arab` (language table in `CrispAsrMadladLanguages.cs`, 21,733 B); one CLI process per line, `--translate-max-tokens 1024`, CPU fallback after GPU failure (tested: `CrispAsrMadladCpuFallbackTests.cs`) |

Advanced wrappers (4) reuse the same endpoints as #8/#10/#11/#12 but run the batch/context loop
(`IBatchContextTranslator`): numbered cues, rolling history, synopsis + glossary + style,
schema-constrained JSON reply, adaptive batch size. **This loop is the highest-value piece of the
original for Arabic** — dialect-sensitive, glossary-constrained translation — and must be ported
as a first-class provider capability, not an engine detail.

### 2.1 Required `TranslationProvider` surface (input to task 5.1)

Derived strictly from what the 28 engines above actually do:

- **Identity/metadata**: stable id, display name, homepage, provider kind (`CloudHttp`,
  `LocalHttp`, `LocalProcess`), offline-eligible flag.
- **Auth**: `None | ApiKey | KeyWithRegion | IdSecret | SignedAccess` — never read from repo config;
  user settings only (ties into task 9.1 secret hygiene).
- **Language capability**: `supported_source/target() -> Vec<LanguagePair>` (some engines hardcode
  lists, some fetch at runtime — the trait needs both static and dynamic sources).
- **Limits**: `max_characters` (measured: 1000 for local LLM/MADLAD, 1500 for Google/ChatGPT), rate
  and retry policy.
- **Modes**: `translate(text, from, to)` for single cues; optional `BatchContext` mode (the
  advanced loop) with glossary/synopsis/formality/keep-line-breaks/JSON-schema options — engines
  without it fall back to the merge/split path, exactly like `DoAutoTranslate.cs` does.
- **Line-break contract**: `preserves_line_breaks: bool` (the `ILineBreakPreservingTranslator`
  marker becomes a trait flag).
- **Runtime hooks**: `initialize/shutdown` (server start for llama.cpp, token warm-up for Azure),
  plus the echo/shift guards applied by the orchestrator, not by each engine.
- **Offline gate**: provider registry refuses cloud kinds when offline mode is on (port of
  `Http/OfflineMode.cs`, default-on).

Default engine set for the Rust app: Google V1 (no key), DeepL, LibreTranslate, llama.cpp,
Ollama, LM Studio, OpenAI-compatible, NLLB-serve, CrispASR MADLAD, plus the four advanced
variants — mirroring the original's batch-convert list, with MADLAD as the offline Arabic default
(Apache-2.0, unlike NLLB's CC-BY-NC).

---

## 3. Arabic NLP pipeline design (Rust-native)

### 3.1 Crate layout

| New crate | Contents (all pure Rust unless noted) | Ports from |
|---|---|---|
| `se-lang-core` | language pairs, script detection runs, `whatlang` (MIT) wrapper, line-merge policy (`Formatting.LanguagesAllowingLineMerging`) | `Translate/Formatting.cs` |
| `se-arabic` | normalization, digit/percent maps, punctuation maps, Arabic affix tables, code-switch segmentation | new (rules tabled below); no equivalent exists in the C# tree beyond what `TranslationCueFormatter` does at layout time |
| `se-cue-format` | cue re-layout: wrap, RTL marks, CJK rules, tag strip/restore | `TranslationCueFormatter.cs`, `AssaTagStripper.cs`, `MergeAndSplitHelper.cs` |
| `se-dictionaries` | post-process dictionaries (55 embedded JSONs), glossary IO (TSV/CSV/TXT/TBX), Hunspell catalogue (99 entries), name/abbreviation/no-break-after lists, user word-list XML | `TranslationPostProcessDictionary.cs`, `GlossaryFile.cs`, `TranslationDictionaryFile.cs`, `libse/Dictionaries/*.cs`, `HunspellDictionaries.json` |
| `se-spellcheck` | spell checking; pure-Rust Hunspell reader + optional libvoikko FFI (see §6) | `SpellCheck/` |
| `se-translate` | `TranslationProvider` impls, engine registry, orchestrator (merge/split, guards, post-process), proofreader | `AutoTranslate/`, `Translate/` |
| `se-tts` | `TtsProvider` impls, catalog, run folder, post-processor orchestration | `Features/Video/TextToSpeech/` |

### 3.2 Normalization (`se-arabic`)

Two distinct outputs, never conflated (a bug class the C# tree avoids by doing normalization only
at match time):

1. **Matching form** (destructive, for dictionary lookup, dedup, spell-check):
   - strip diacritics `U+064B–U+0652`, superscript alef `U+0670`, small high marks;
   - remove tatweel/kashida `U+0640`;
   - optional (config flags, mirroring CAMeL Tools' Dediac/Normalize semantics — design choice,
     **UNVERIFIED** against CAMeL here): unify alef forms `أ إ آ ٱ → ا`, ya `ى → ي`,
     ta-marbuta `ة → ه`, hamza seat normalization for search keys only.
   - unify Arabic-Indic digits `U+0660–U+0669` and Eastern Arabic-Indic `U+06F0–U+06F9` to ASCII
     for matching (keep the original form in display).
   - punctuation folding: `؟ → ?`, `، → ,`, `؛ → ;`, `٪ → %` for matching keys.
2. **Display form** (non-destructive): only bidirectional marks and layout are touched, plus the
   original's tag repair (`TranslationHelper.FixTags`-style) — never letters or diacritics.

All flags are a bitmask on a `NormalizeOptions` struct so tests can pin each rule separately.
Idempotence (`n(n(x)) == n(x)`) is an acceptance test.

### 3.3 Segmentation and line-breaking for subtitles (`se-cue-format`)

Port of the original's measured behaviour, extended for Arabic:

- Wrap on spaces only — Arabic words are never hyphenated or broken internally.
- Length accounting must use the composition-character-excluding calculator (the original has
  `CalcIncludeCompositionCharacters.cs` for exactly this: diacritics must not count toward line
  length). Target length from the subtitle format profile, RTL-aware.
- Bidirectional control, ported from `TranslationCueFormatter.cs` (26,388 B of battle-tested
  rules — port verbatim, with its regex tables as golden tests):
  - insert `U+061C` (Arabic letter mark) / `U+200F` / `U+200E` where measured: speaker labels
    adjacent to RTL text, numbers with `٪`, dates, slash runs (`SlashRunCandidates`,
    `SlashNumbers` regexes in that file);
  - keep Latin tokens, URLs, file paths LTR inside RTL lines;
  - Arabic-Indic digits stay RTL-adjacent to the Arabic percent sign (measured branch at
    `TranslationCueFormatter.cs:196–208`);
  - dialogue dashes `-–—` and bracket/quote mirroring per the file's tables.
- Mixed Arabic-English (code-switching): segment each cue into Unicode script runs first; Latin
  runs are wrapped as one token (never split mid-URL/email); `whatlang` (MIT) identifies language
  per run for translation calls and TTS language selection. Preferred marks: RLM/ALM (the
  original's choice) because FSI/PDI support in subtitle renderers is inconsistent (**UNVERIFIED**
  claim, kept conservative to match upstream behaviour).
- Merge/split (`MergeAndSplitHelper.cs`) ports with its per-language abbreviation lists; Arabic
  abbreviation list is a new data file (the original ships none for Arabic) — seeded
  conservatively and marked as data, not logic.

### 3.4 Punctuation restoration

Two layers behind one `PunctuationRestorer` seam:

1. **Deterministic rules (default, offline, testable)**: sentence-final `؟` after question words
   (hal, limadha, …), Arabic comma `،` insertion at clause boundaries flagged by conjunctions,
   tatweel cleanup, whitespace-before-punctuation fixes, `..` → `…` optional. Arabic has no
   capitalization, so the Latin-centric rules in `TranslationHelper.PostTranslate` do not apply;
   its idiom-replacement pattern is kept and given an `ar` table (new data file).
2. **LLM pass (optional, online or local LLM)**: a proofreading prompt through the same
   `LlmProvider` trait the advanced translators use (llama.cpp / Ollama / LM Studio / any
   OpenAI-compatible endpoint, or a cloud LLM). Output is schema-constrained JSON (the
   `AdvancedTranslatorBase` mechanism, reused) returning per-cue revised text; the orchestrator
   verifies cue count and timing invariants and rejects drift (echo/shift guards apply here too).

### 3.5 Terminology dictionaries and migration of `Dictionaries/` assets

- **Post-process dictionaries**: `src/tools/translation-postprocess/dictionaries/*.json` (55
  languages, `ar.json` included) migrate verbatim into `se-dictionaries` as embedded JSON with the
  same schema (`Entry { source_language, source, draft, rule { replacement, suggestions, note } }`).
  Lookup key is `(normalize(source), normalize(draft))` — in Rust the key uses the `se-arabic`
  matching form for Arabic, fixing an upstream gap where matching is case-fold only.
- **User glossaries**: keep the original's four import formats (TSV, CSV, TXT, TBX-2/3 read,
  TBX-2 write) — measured in `GlossaryFile.cs`. Arabic terms are normalized on insert; lookup
  adds **affix-aware expansion** (prefixes `ال و ف ب ك ل`, suffixes `ات ين ون ها هم ک…`): a glossary
  term `حكومة` should match `والحكومة`. This expansion is new design (not in upstream); it is a
  pure function with a table test, and can be disabled.
- **Hunspell catalog**: `HunspellDictionaries.json` (99 entries) ships in `se-dictionaries`; the
  Arabic entry keeps the LibreOffice URLs (measured: `.../LibreOffice/dictionaries/master/ar/ar.aff|ar.dic`).
- **Word/name lists**: the five `libse/Dictionaries` modules port as code; per-language data files
  are runtime-downloaded/user files exactly as upstream (nothing in Git except test fixtures).
- **User word lists**: `UserDictionaryXml.cs` semantics (added/removed, removed wins, phrases vs
  single words) port unchanged.

### 3.6 Proofreading / grammar checking design

- `Proofreader` trait with two impls: `RuleProofreader` (deterministic Arabic rules, runs offline)
  and `LlmProofreader` (any runtime implementing the LLM provider trait — llama-server, Ollama,
  LM Studio, OpenAI-compatible, or cloud). The LLM prompt is the advanced-loop prompt with
  proofreading instructions; model choice is the user's configured provider.
- Arabic rule set v1 (each a unit-testable function): hamza carriers (أ/إ/آ/ء placement),
  ta-marbuta `ة` vs `ه`, alef maqsura `ى` vs `ي`, common misspellings list, duplicated
  diacritics, stray tatweel, punctuation spacing, digit-consistency (Arabic-Indic vs ASCII within
  one cue).
- Output model: suggestions with spans and severities, applied only on user action in the UI;
  headless mode (`seconv`) reports but never rewrites unless a flag is passed. This mirrors the
  original's review-first UX in the translate window.

---

## 4. TTS design

### 4.1 Engine inventory and Arabic voice evidence

Cloud engines: EdgeTts (spawns the `edge-tts` Python CLI), AzureSpeech, GoogleSpeech,
ElevenLabs, MistralSpeech, Murf, OpenAiCompatibleSpeech, OpenAiRealtimeSpeech (in the engines
folder; not among the 34 direct implementers — **UNVERIFIED** role), AllTalk (self-hosted server).
Local engines: Piper, Kokoro (tts.cpp), Supertonic (CrispASR), Voxtral (audio.cpp), Zonos
(CrispASR), and the 18 cloning engines across CrispASR / audio.cpp runtimes (catalog order and
measured WER/similarity/UTMOS/RTF numbers are recorded in `TtsEngineCatalog.cs:83–187` and should
be treated as the reference benchmark table).

Arabic voice availability, measured in this repo:

| Engine | Arabic evidence | Source (measured) |
|---|---|---|
| Piper | **3 voices**: `ar_JO-kareem-low`, `ar_JO-kareem-medium`, `ar_JO-clartts-medium` (of 189) | `src/src/ui/Assets/TextToSpeech/PiperVoices.json` |
| Azure | **32 voices across 16 locales** `ar-AE…ar-YE` (of 487) | `AzureVoices.json` |
| Google Cloud | **39 voices** `ar-XA` (Standard A–D, Wavenet A–D, 31 Chirp3-HD) of 1,442 | `GoogleVoices.json` |
| ElevenLabs | `"Arabic","ar"` in three language lists (multilingual models) | `Engines/ElevenLabs.cs:118,201,297` |
| Supertonic (local) | `"Arabic","ar"` among 31 languages | `Engines/SupertonicLanguages.cs:26` |
| FireRedTTS3 (local, cloning) | Arabic among 24 languages | `Engines/FireRedTts3Languages.cs:8,30` |
| Voxtral 4B (local) | Arabic among 9 languages; model **CC BY-NC 4.0** → licence gate | `TtsEngineCatalog.cs:43–46` |
| OmniVoice (local, cloning) | regional Arabic dialects (`arq`, `aao`, `abv`, `shu`, `adf`, `avl`, …) in a 646-entry table; no macro `ar` | `Engines/OmniVoiceLanguages.cs:17,40–179` |
| MOSS-TTS (local, cloning) | regional Arabics only, no macro `ar` | `Engines/MossTtsLanguages.cs:33,74–78` |
| EdgeTts | voice list fetched at runtime from the CLI; Arabic neural voices expected but **not in repo — UNVERIFIED here** | `Engines/EdgeTts.cs` (parses `--list-voices` output) |
| Hunspell-side (n/a) | — | — |

Murf, Mistral, AllTalk, OpenRouter TTS asset JSONs contain no Arabic keys (measured 0 matches;
Mistral's shipped list has no `ar`).

### 4.2 Invocation for subtitle preview and dubbing (port faithfully)

1. User picks engine + voice; per-line `Speak(text, run_folder, voice, language, region, model)`
   runs off the UI thread with retry (`TextToSpeechViewModel.cs:2146ff`).
2. Per-line clips are written as files (`TtsResult { file_name, text, error, error_message }`)
   into the run folder `se-tts-<guid>` (never loose temp files; swept on close; user-configurable
   base folder). Per-line preview ("speak from line") reuses the same call.
3. `TtsPostProcessor` applies ProAudioChain / silence padding / sample-rate conversion.
4. The line clips are assembled against cue timings (silence threshold, time-stretch) and the
   result replaces/adds an audio track (AddAudioTrack tests) or is previewed per line.
5. Engine servers: CrispASR `--server` on a loopback port with `/health` polling, one static
   instance per engine, reused when the baked-in config matches; audio.cpp engines each run their
   own `audiocpp_server` process/port; Piper runs the pinned piper binary per call; binaries and
   models are downloaded with SHA-256 + byte-size verification against pinned commits
   (`DownloadHashManager`, `AudioCppRuntime.ModelRepoBaseUrl`).

For the Rust port: `se-tts` keeps this exact shape — `TtsProvider` trait mirroring `ITtsEngine`,
run-folder ownership, post-processor steps as pure functions over WAV files, server managers as
supervised child processes with health probes. Non-commercial models (Voxtral, Higgs Audio
research licence, Fish research licence, Breeze research/NC, NLLB) keep the first-run licence
gate: the manifest flags them and the default set must not include them for a commercial build
(rule already stated in `AUDIT/DEPENDENCY_AUDIT.md` §3 and `MODEL-LICENSES.md`).

### 4.3 Formats and caching

- Per-line and final clips: **WAV** is the engine-side currency (all measured engines write wav
  clips; `TtsResult.file_name`). WAV read/write in Rust: `hound` (Apache-2.0, verified).
- Transcode to mp3/aac/other and final mux: via the **spawn-ffmpeg strategy** already decided by
  Agent 07 (task 7.1) — no in-process encoders, consistent with the original's
  `FfmpegDownloadService`/experimental-encoder split. Exact transcode matrix of the original's
  encoding settings dialog is **UNVERIFIED** in this audit (not read in depth).
- Voice/model caches live per engine under the app data dir (`Se.AudioCppFolder`,
  `GetSetPiperFolder()`, voices under `TextToSpeech/<Engine>/`), with `.installed.sha256`
  sidecars for update detection — port unchanged. The Rust `ModelStore` (design already proven in
  the original's `src/libuilogic/Models/`, 19 tests) should be the single download path for all
  TTS models, replacing per-engine downloaders (the original's own known gap,
  `IMPLEMENTATION_PLAN.md` §3.2).
- Arabic TTS text preparation: strip-or-keep diacritics is per-voice configurable (Piper Arabic
  models are trained on undiacritized text — **UNVERIFIED**; kareem model card not readable
  offline); numbers/dates/currency expand to Arabic words before synthesis for engines without
  normalization (new `se-arabic::number_words` module); cloud engines receive plain text.

---

## 5. FFI / native libraries vs pure Rust, with licences

Verified via crates.io/GitHub APIs and raw licence files (web search unavailable, 2026-12-11).

| Concern | Choice | Native? | Licence (verified source) | Notes |
|---|---|---|---|---|
| Translation cloud engines | `reqwest` + `serde_json` | no | Apache-2.0 / MIT (well-known crate licences) | all 20 cloud engines are plain HTTP |
| Local LLM translate | spawn `llama-server` / `ollama` / LM Studio as processes, HTTP to loopback | child process | llama.cpp **MIT**, Ollama MIT (GitHub API) | matches original; no Rust FFI |
| Local MT (MADLAD) | spawn `crispasr` CLI | child process | MADLAD-400 weights Apache-2.0 (`DEPENDENCY_AUDIT` §3) | per-line process, CPU fallback |
| NLLB | HTTP to user-hosted server | none | NLLB-200 weights **CC-BY-NC-4.0** | non-commercial flag required |
| Hunspell dictionaries | pure-Rust aff/dic reader, new | no | dictionary data: upstream Hunspell dictionaries are LGPL-2.1+/MPL/GPL tri-licensed (GitHub `hunspell/hunspell` reports LGPL-2.1) | no mature pure-Rust Hunspell implementation exists (crates.io search measured: only FFI `hunspell-sys`/`hunspell-rs`); porting the reader subset is the plan — fallback FFI to system `libhunspell` (LGPL-2.1, dynamic link, notice + replaceability) |
| Finnish Voikko | `dlopen` libvoikko at runtime, never bundled by default | yes (runtime) | **libvoikko as a whole is GPL-2.0** (verified: `voikko/corevoikko` `libvoikko/COPYING`) | optional plugin; if bundled (macOS/Flatpak) the distribution carries the GPL obligation — same posture as the original |
| Text shaping (RTL preview correctness) | `rustybuzz` | no | **MIT** (crates.io API, v0.20.1) | HarfBuzz shaping port; Arabic ligatures/joining for any canvas rendering |
| Bidirectional algorithm | `unicode-bidi` | no | **MIT OR Apache-2.0** (crates.io, 0.3.18) | paired with the ported mark-insertion rules |
| Unicode normalization | `unicode-normalization` | no | MIT OR Apache-2.0 (Unicode-licensed std-adjacent) | NFC/NFD for matching keys |
| Language ID | `whatlang` | no | **MIT** (crates.io, 0.18.0) | code-switching run language detection |
| WAV I/O | `hound` | no | **Apache-2.0** (crates.io, 3.5.1) | per-line clips |
| Resampling | `rubato` | no | **MIT OR Apache-2.0** (crates.io, 5.1.1) | post-processor sample-rate step |
| Decode (if previews need compressed audio) | `symphonia` | no | **MPL-2.0** (crates.io, 0.6.1; file-level weak copyleft — acceptable, notice required) | mp3/aac decode without ffmpeg in unit tests |
| Piper TTS | spawn pinned piper binary; ONNX via its bundled runtime | child process | piper **MIT** (GitHub API); voices `rhasspy/piper-voices` **MIT** (`DEPENDENCY_AUDIT` §3); piper phonemization uses espeak-ng (**GPL-3.0**, **UNVERIFIED** per release — check the binary bundle) | treat the downloaded binary as a separate program, licence-gate its download |
| CrispASR / audio.cpp | spawn `crispasr --server` / `audiocpp_server` | child process | runtimes: CrispASR GPL-3.0 **UNVERIFIED** (repo README not fetched); audio.cpp MIT **UNVERIFIED**; per-model licences in `MODEL-LICENSES.md` | same pattern as original: separate processes, downloaded, hash-pinned |
| ONNX (only if an engine is ever embedded) | `ort` (onnxruntime bindings) | yes | onnxruntime **MIT** (GitHub API) | avoided while engines run as processes |
| EdgeTts | native Rust reimplementation of its websocket protocol, or spawn CLI | no/child | `edge-tts` (rany2) is **LGPL-3.0** (verified from repo LICENSE; `srt.py` MIT) | spawning the CLI is licence-safe; do not copy its code into the MIT codebase; a clean-room protocol client avoids the question entirely (no keys, uses the public Edge endpoint) |

Licensing bottom line for the Rust workspace: keep the process boundary for every AI runtime (as
the original does); the only native-code integrations to consider are system libhunspell (LGPL,
optional) and libvoikko (GPL-2.0, optional, off by default). Everything Arabic is pure Rust.

---

## 6. Acceptance criteria and test plan (for later implementation waves)

### 6.1 `se-translate` (providers + orchestrator)

- **Parity gate**: for each of the 28 base engines, a registered provider with the same name,
  default endpoint, auth kind and `max_characters` as measured in §2 (table becomes a test
  fixture). 32-row UI list = 28 + 4 advanced.
- Golden request/response tests ported from the 43 C# test files
  (`src/tests/libuilogic/AutoTranslate/` — 21, incl. `TranslationEchoGuardTests`,
  `TranslationShiftGuardTests`, `CrispAsrMadladCpuFallbackTests`, `LlamaCppTranslateEchoTests`;
  `src/tests/libuilogic/Translate/` — 22, incl. `AdvancedTranslator*` (6 files),
  `MergeAndSplitHelperTests`, `TranslationPostProcessDictionaryTests`, `GlossaryFileTests`,
  `TranslationDictionaryFileTests`, `AssaTagStripperTests`, `TranslationWrapperStripTests`).
- Offline gate: cloud providers refuse with a typed error when offline mode is on (default on);
  local providers unaffected.
- Endpoint-completion tests ported from `AutoTranslateUrlTests.cs` (bare origin, host:port,
  prefix-path cases).
- Guards: property tests that an echo (output ≈ input) or an alignment shift raises and the
  orchestrator falls back to single-line mode, mirroring `DoAutoTranslate.cs` behaviour.
- No secret ever appears in logs or persisted config without the user's settings store (task 9.1
  scans for this).

### 6.2 `se-arabic` + `se-cue-format`

- Normalization: idempotence; each rule pinned by a table test (alef, ya, ta-marbuta, tatweel,
  diacritics, digits, punctuation); display form provably non-destructive.
- Wrap/RTL: golden tests generated from the C# `TranslationCueFormatter` behaviour — at minimum:
  speaker label + RTL, Arabic-Indic number with `٪`, slash runs, dialogue dashes, mixed
  Arabic/Latin cue, long-cue wrap respecting composition-character-free length.
- Line-break preservation: engine reply with `<br />` markers reconstructs per-row text
  (`LlmTranslatePrompt` semantics).
- Merge/split: abbreviation-aware tests ported from `MergeAndSplitHelperTests.cs`.
- Code-switching: script-run segmentation property tests (no Latin token ever split).

### 6.3 `se-dictionaries` + `se-spellcheck`

- All 55 post-process JSONs parse; `ar.json` rule applies to a normalized (source, draft) pair;
  user-folder override precedence (user wins, removed wins) ported with tests.
- Glossary IO round-trips TSV/CSV/TXT/TBX (ported `GlossaryFileTests.cs`), plus Arabic
  affix-expansion table tests.
- Hunspell reader loads `en_US.dic/.aff` and a small Arabic `.dic` fixture; suggestions ranked
  deterministically; Voikko FFI tested only when the library is present (skip otherwise, as the
  original does with a probe order).
- Catalog: `HunspellDictionaries.json` (99 entries, 1 Arabic) embeds and resolves download URLs.

### 6.4 `se-tts`

- Engine contract tests against mock HTTP servers (voice/language/model listing, auth headers,
  error mapping into `TtsResult.error_message`).
- Run-folder lifecycle: `se-tts-<guid>` created under the configured base (or fallback), swept on
  close, deletion never escapes the prefix (ported `TtsRunFolderTests.cs` semantics).
- Post-processor: silence padding, resample (`rubato`), ProAudioChain pass-through tests with
  generated WAVs (`hound`).
- Voice assets: embedded PiperVoices/AzureVoices/GoogleVoices parse and expose the Arabic subsets
  counted in §4.1 as fixtures (3 / 32 / 39).
- Licence gate: non-commercial models refuse to synthesize until first-run acceptance, tested
  with a stub manifest.
- Server managers: mock `--server` process with `/health` probe, reuse-vs-restart decision matrix,
  kill-on-drop.

### 6.5 Arabic quality benchmark (inherited blocker, kept honest)

Per `AUDIT/IMPLEMENTATION_PLAN.md` §3.1, "3 best translation models by measured Arabic quality"
remains **not done** and cannot be done on this host (no GPU, ~2–3 GB free RAM). The Rust plan
keeps the promised harness: a fixed ≥300-segment set (MSA + Egyptian + Gulf + Levantine),
chrF++ and COMET scoring, engines NLLB-600M / MADLAD-3B / one 8B instruct in both directions,
results published as `AUDIT/TRANSLATION_QUALITY.md`, winners become defaults. Until that runs, no
"best Arabic model" claim may appear anywhere. TTS-side equivalent: UTMOS + WER scoring of the
Arabic voices (Piper kareem/clartts, Azure, Voxtral) with an Arabic ASR — **UNVERIFIED** model
availability, same honesty rule.

---

## 7. Open questions for the coordinator

1. **Provider trait ownership** (task 5.1): §2.1 is Agent 08's required surface; reconcile with
   Agent 05's design before wave 3 wiring.
2. **Hunspell in Rust**: port a subset reader (weeks) vs FFI to system libhunspell (LGPL,
   distribution notes) vs both (FFI first, port later). Recommendation: both, FFI first.
3. **EdgeTts**: spawn the LGPL CLI (simplest, matches original) vs clean-room websocket client
   (pure Rust, no LGPL). Recommendation: clean-room client behind the same `TtsProvider`.
4. **Arabic TTS diacritics**: kareem/clartts model-card behaviour UNVERIFIED — verify on first
   real download before shipping a "strip diacritics" default.
5. **Word-list assets**: upstream ships per-language name/abbreviation lists at install time, not
   in Git; confirm with Agent 03 whether `se-formats` or `se-dictionaries` owns their storage
   layout.
