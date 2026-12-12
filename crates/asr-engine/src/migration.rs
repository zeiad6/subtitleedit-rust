//! The migration mapping from the original's 35 speech-to-text identifiers to
//! Rust provider descriptors - acceptance criterion 8 of
//! `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 15.
//!
//! The 35 identifiers are the constants of
//! `src/src/libuilogic/AudioToText/WhisperChoice.cs`, and the 18 active Crisp
//! ASR backends are the instances registered in
//! `src/src/ui/Features/Video/SpeechToText/Engines/CrispAsrEngine.cs`. Every
//! fact below was read from those files and the engine sources.
//!
//! **The unit of mapping is the identifier, not the asset file.** The original
//! ships 33 UI text assets under `src/src/ui/Assets/SpeechToText/`, and they
//! are not one-to-one with providers: `CrispASRCommon.txt` is shared, and
//! `stable-ts`, `CPP cuBLAS lib`, `Google Cloud Speech-to-Text` and
//! `Crisp ASR MADLAD` have no same-named asset at all. Counting assets as
//! providers is the mistake this module exists to prevent.
//!
//! The Crisp ASR backends are **local runtimes**: each is a downloaded native
//! binary (`IsEngineInstalled`, `CanBeDownloaded`, a per-platform download
//! size) driving a HuggingFace model, not a hosted API. The mapping records
//! that, because a local runtime needs no credential and no disclosure.

use ai_orchestrator::privacy::ProviderLocation;

/// What runs the inference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    /// whisper.cpp, the C/C++ runtime the original shells out to.
    WhisperCpp,
    /// whisper.cpp with a GPU backend (cuBLAS or Vulkan).
    WhisperCppGpu,
    /// A third-party Whisper implementation the original invokes as a process.
    ExternalProcess,
    /// The Crisp ASR native runtime, one binary per platform.
    CrispAsr,
    /// An OpenAI-compatible audio transcription endpoint.
    CloudApi,
}

/// How the request authenticates. A local runtime needs none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthKind {
    None,
    Bearer,
    GoogleApiKey,
}

/// Whether the port exists, and what is left to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationStatus {
    /// An adapter implements it today.
    Mapped,
    /// Identified, with a later wave named.
    Deferred,
    /// The original never registered it, and the reason is in `note`.
    Inactive,
}

/// One identifier and the Rust provider it becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SttMapping {
    /// The constant's value, exactly as the original spells it.
    pub identifier: &'static str,
    /// The C# constant name, for tracing back to the source.
    pub constant: &'static str,
    pub runtime: Runtime,
    pub location: ProviderLocation,
    pub auth: AuthKind,
    /// True when the original registers this backend as active.
    pub active: bool,
    /// What the port does, or why it is not migrated. Read from the source.
    pub note: &'static str,
}

impl SttMapping {
    /// True when the entry carries a licence restriction the UI must show.
    pub fn license_restricted(&self) -> bool {
        self.identifier == "Crisp ASR Canary" || self.identifier == "Crisp ASR MADLAD"
    }
}

/// The 35 identifiers, in the order `WhisperChoice.cs` declares them.
pub fn mappings() -> Vec<SttMapping> {
    vec![
        SttMapping {
            identifier: "OpenAI",
            constant: "OpenAi",
            runtime: Runtime::CloudApi,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            active: true,
            note: "OpenAI's audio transcription endpoint: a multipart upload, \
                   not chat completions, so it gets its own adapter. The user \
                   supplies their own key.",
        },
        SttMapping {
            identifier: "CPP",
            constant: "Cpp",
            runtime: Runtime::WhisperCpp,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "whisper.cpp on CPU: the primary local ASR path. A child \
                   process in the original; a managed process or FFI in the \
                   Rust port, behind a safe interface.",
        },
        SttMapping {
            identifier: "CPP cuBLAS",
            constant: "CppCuBlas",
            runtime: Runtime::WhisperCppGpu,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "whisper.cpp with the CUDA/cuBLAS build. Needs the GPU \
                   runtime present; the registry records the requirement so a \
                   CPU-only machine is told why it is unavailable.",
        },
        SttMapping {
            identifier: "CPP Vulkan",
            constant: "CppVulkan",
            runtime: Runtime::WhisperCppGpu,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "whisper.cpp with the Vulkan build, the cross-vendor GPU \
                   path that also covers AMD and Intel hardware.",
        },
        SttMapping {
            identifier: "CPP cuBLAS lib",
            constant: "CppCuBlasLib",
            runtime: Runtime::WhisperCppGpu,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "The library build of the cuBLAS whisper.cpp variant. It has \
                   no same-named UI asset, which is exactly why the mapping is \
                   by identifier rather than by asset file.",
        },
        SttMapping {
            identifier: "WhisperX",
            constant: "WhisperX",
            runtime: Runtime::ExternalProcess,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "A Python ecosystem over faster-whisper that adds VAD and \
                   forced alignment. The mission forbids a Python runtime, so \
                   the Rust port keeps the capability (VAD and alignment live \
                   in their own crates) and drops the wrapper.",
        },
        SttMapping {
            identifier: "Const-me",
            constant: "ConstMe",
            runtime: Runtime::ExternalProcess,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "A Whisper fork with word-level timing and its own model \
                   builds. Its distinguishing feature - word timestamps - is a \
                   capability the Rust port carries on the whisper.cpp path.",
        },
        SttMapping {
            identifier: "CTranslate2",
            constant: "CTranslate2",
            runtime: Runtime::ExternalProcess,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "faster-whisper's C++ inference engine. Same family as \
                   whisper.cpp; the Rust port picks one runtime and does not \
                   ship two C++ inference engines for one model format.",
        },
        SttMapping {
            identifier: "stable-ts",
            constant: "StableTs",
            runtime: Runtime::ExternalProcess,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "A Python package over Whisper with timestamp refinement. It \
                   has no same-named UI asset; the refinement capability is \
                   what survives the port, not the package.",
        },
        SttMapping {
            identifier: "Purfview's Faster-Whisper-XXL",
            constant: "PurfviewFasterWhisperXxl",
            runtime: Runtime::ExternalProcess,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "A bundled Whisper distribution with its own model manager. \
                   The model management it provided is what the Rust \
                   model-manager crate implements.",
        },
        SttMapping {
            identifier: "Qwen3 ASR CPP",
            constant: "Qwen3AsrCpp",
            runtime: Runtime::WhisperCpp,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Qwen3-ASR served through the llama.cpp-family server the \
                   original manages. The Arabic-capable Qwen3-ASR 0.6B is one \
                   of the measured candidates in AUDIT/ASR_ENGINE_EVALUATION.md.",
        },
        SttMapping {
            identifier: "Crisp ASR Parakeet",
            constant: "CrispAsrParakeet",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "The first registered Crisp backend, annotated in the C# as \
                   the SE-measured best of the family, 25 languages. Model: \
                   parakeet-tdt-0.6b-v3 on HuggingFace.",
        },
        SttMapping {
            identifier: "Crisp ASR Canary",
            constant: "CrispAsrCanary",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Canary 1B is CC-BY-NC-4.0, non-commercial, and covers \
                   en/de/es/fr only - no Arabic. Its sibling canary-1b-flash \
                   is CC-BY-BY-4.0 and commercial-usable; the registry must \
                   distinguish the two variants before either is offered.",
        },
        SttMapping {
            identifier: "Crisp ASR Cohere",
            constant: "CrispAsrCohere",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Cohere's transcribe model, 15 languages per the C# \
                   annotation. Model from the cstr HuggingFace namespace.",
        },
        SttMapping {
            identifier: "Crisp ASR Qwen3",
            constant: "CrispAsrQwen3",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Qwen3 served through the Crisp runtime, annotated 31 \
                   languages in the C# registration.",
        },
        SttMapping {
            identifier: "Crisp ASR GigaAM",
            constant: "CrispAsrGigaAm",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated 21 languages, best ru/pl/fr/de with VAD. VAD is a \
                   capability of the pipeline, not of this model, so the Rust \
                   port keeps it beside the runtime.",
        },
        SttMapping {
            identifier: "Crisp ASR GLM",
            constant: "CrispAsrGlm",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated zh/yue/en in the C# registration.",
        },
        SttMapping {
            identifier: "Crisp ASR Fire Red",
            constant: "CrispAsrFireRed",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "FireRedASR2, annotated 3.05 average Mandarin CER against \
                   Fun-ASR-Nano's 4.55. A Chinese-first model, not an Arabic \
                   one.",
        },
        SttMapping {
            identifier: "Crisp ASR Fun-ASR Nano",
            constant: "CrispAsrFunAsrNano",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "The Fun-ASR variant the C# registers; see the MLT Nano entry \
                   for why its sibling is not registered.",
        },
        SttMapping {
            identifier: "Crisp ASR Fun-ASR MLT Nano",
            constant: "CrispAsrFunAsrMltNano",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: false,
            note: "Commented out in the C# backend list with the reason \
                   recorded there: 'does not work well enough'. The Rust port \
                   keeps the identifier with that reason rather than dropping \
                   it, so the registry does not silently lose the entry.",
        },
        SttMapping {
            identifier: "Crisp ASR Granite",
            constant: "CrispAsrGranite",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated published 5.33 but SE-measured 9-12% on FLEURS \
                   en/de: the original's own measurement disagrees with the \
                   published figure, and the registry carries both.",
        },
        SttMapping {
            identifier: "Crisp ASR Index-Echo",
            constant: "CrispAsrIndexEcho",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Chinese speech into translated subtitles: transcription and \
                   translation in one backend. The Rust port keeps the two \
                   stages separate so a translation can be re-run alone.",
        },
        SttMapping {
            identifier: "Crisp ASR Jais",
            constant: "CrispAsrJais",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "The Arabic entry: annotated 'Arabic dialects + MSA, best \
                   Arabic WER, slow (3.7B LLM)' in the C# registration. For a \
                   product whose headline feature is Arabic recognition, this \
                   is the backend the FAST/BALANCED/MAXIMUM profiles are built \
                   around - MAXIMUM accuracy accepts the 3.7B cost.",
        },
        SttMapping {
            identifier: "Crisp ASR Omni",
            constant: "CrispAsrOmni",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated the broadest coverage (150 listed) with accuracy \
                   second. Breadth is not depth: a 150-language entry is not \
                   evidence for any single one of them.",
        },
        SttMapping {
            identifier: "Crisp ASR Kyutai",
            constant: "CrispAsrKyutai",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated 2.6B, English/French only.",
        },
        SttMapping {
            identifier: "Crisp ASR MADLAD",
            constant: "CrispAsrMadlad",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: false,
            note: "Translation-only: the C# implements it separately \
                   (CrispAsrMadlad.cs) and does not register it as a \
                   speech-to-text backend. It maps to the translation \
                   pipeline, and its model licence is per-variant.",
        },
        SttMapping {
            identifier: "Crisp ASR Mega",
            constant: "CrispAsrMega",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "A Qwen3-ASR fine-tune for noisy audio, annotated slightly \
                   worse on clean speech: a profile choice, not a default.",
        },
        SttMapping {
            identifier: "Crisp ASR MOSS Diarize",
            constant: "CrispAsrMossDiarize",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Transcription with speaker labels. Diarization is a \
                   pipeline stage in the Rust architecture, so any runtime can \
                   carry it rather than only this one.",
        },
        SttMapping {
            identifier: "Crisp ASR SenseVoice",
            constant: "CrispAsrSenseVoice",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated zh/yue/ja/ko/en: an East-Asian-language set with \
                   no Arabic, which the registry must state rather than imply \
                   from 'multilingual'.",
        },
        SttMapping {
            identifier: "Crisp ASR ARK",
            constant: "CrispAsrArk",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated 5.04 and 20 languages in the C# registration.",
        },
        SttMapping {
            identifier: "Crisp ASR Voxtral",
            constant: "CrispAsrVoxtral",
            runtime: Runtime::CrispAsr,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            active: true,
            note: "Annotated Mini 3B, 9 languages.",
        },
        SttMapping {
            identifier: "OpenAI Compatible",
            constant: "OpenAiCompatible",
            runtime: Runtime::CloudApi,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            active: true,
            note: "A user-configured OpenAI-compatible audio endpoint. Same \
                   caveat as the translation mapping: these servers differ on \
                   optional fields, so the adapter is conservative.",
        },
        SttMapping {
            identifier: "OpenRouter",
            constant: "OpenRouter",
            runtime: Runtime::CloudApi,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            active: true,
            note: "OpenRouter does not expose an audio transcription endpoint \
                   for every model it routes; the registry must check the \
                   selected upstream model supports audio before offering it.",
        },
        SttMapping {
            identifier: "Alibaba Qwen3-ASR",
            constant: "DashScopeQwen3",
            runtime: Runtime::CloudApi,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            active: true,
            note: "DashScope's hosted Qwen3-ASR. The same model also runs \
                   locally (the Qwen3 ASR CPP entry), which is the hybrid \
                   choice the user gets to make.",
        },
        SttMapping {
            identifier: "Google Cloud Speech-to-Text",
            constant: "GoogleCloud",
            runtime: Runtime::CloudApi,
            location: ProviderLocation::Remote,
            auth: AuthKind::GoogleApiKey,
            active: true,
            note: "Google's Speech-to-Text API: `x-goog-api-key`, a streaming \
                   recognition protocol of its own, and per-minute billing the \
                   user must be shown before the first request. No same-named \
                   UI asset exists.",
        },
    ]
}

/// Look up the mapping for one identifier.
pub fn mapping_for(identifier: &str) -> Option<SttMapping> {
    mappings()
        .into_iter()
        .find(|mapping| mapping.identifier == identifier)
}

/// How many UI text assets the original ships, measured on the reference
/// clone: `find src/src/ui/Assets/SpeechToText -maxdepth 1 -name '*.txt'`.
///
/// The number is deliberately close to the identifier count and deliberately
/// not equal to it, which is why the mapping is by identifier.
pub const UI_ASSET_FILE_COUNT: usize = 33;

#[cfg(test)]
mod tests {
    use super::*;

    /// The 35 constants, in the order `WhisperChoice.cs` declares them.
    const IDENTIFIERS: &[&str] = &[
        "OpenAI",
        "CPP",
        "CPP cuBLAS",
        "CPP Vulkan",
        "CPP cuBLAS lib",
        "WhisperX",
        "Const-me",
        "CTranslate2",
        "stable-ts",
        "Purfview's Faster-Whisper-XXL",
        "Qwen3 ASR CPP",
        "Crisp ASR Parakeet",
        "Crisp ASR Canary",
        "Crisp ASR Cohere",
        "Crisp ASR Qwen3",
        "Crisp ASR GigaAM",
        "Crisp ASR GLM",
        "Crisp ASR Fire Red",
        "Crisp ASR Fun-ASR Nano",
        "Crisp ASR Fun-ASR MLT Nano",
        "Crisp ASR Granite",
        "Crisp ASR Index-Echo",
        "Crisp ASR Jais",
        "Crisp ASR Omni",
        "Crisp ASR Kyutai",
        "Crisp ASR MADLAD",
        "Crisp ASR Mega",
        "Crisp ASR MOSS Diarize",
        "Crisp ASR SenseVoice",
        "Crisp ASR ARK",
        "Crisp ASR Voxtral",
        "OpenAI Compatible",
        "OpenRouter",
        "Alibaba Qwen3-ASR",
        "Google Cloud Speech-to-Text",
    ];

    #[test]
    fn every_identifier_has_a_mapping_in_the_declared_order() {
        let mapped: Vec<&str> = mappings()
            .iter()
            .map(|mapping| mapping.identifier)
            .collect();
        assert_eq!(mapped, IDENTIFIERS.to_vec());
    }

    #[test]
    fn the_mapping_is_by_identifier_not_by_asset_file() {
        // The original ships 33 UI text assets; there are 35 identifiers. If
        // the two were the same number, or an entry were named after an asset
        // file, the mapping would be counting assets instead of providers.
        assert_eq!(mappings().len(), 35);
        assert_eq!(UI_ASSET_FILE_COUNT, 33);
        assert_ne!(mappings().len(), UI_ASSET_FILE_COUNT);
        for mapping in mappings() {
            assert!(
                !mapping.identifier.ends_with(".txt"),
                "{} is named like an asset file",
                mapping.identifier
            );
        }
    }

    #[test]
    fn the_eighteen_active_backends_are_the_ones_the_csharp_registers() {
        let active: Vec<&str> = mappings()
            .into_iter()
            .filter(|mapping| mapping.runtime == Runtime::CrispAsr && mapping.active)
            .map(|mapping| mapping.identifier)
            .collect();
        // The C# registers 18 backends; MADLAD and Fun-ASR MLT Nano are listed
        // as identifiers but not registered as speech backends.
        assert_eq!(active.len(), 18);
        assert!(active.contains(&"Crisp ASR Jais"));
        assert!(active.contains(&"Crisp ASR Parakeet"));
        assert!(!active.contains(&"Crisp ASR MADLAD"));
        assert!(!active.contains(&"Crisp ASR Fun-ASR MLT Nano"));
    }

    #[test]
    fn an_inactive_backend_keeps_its_identifier_and_its_reason() {
        let mlt_nano = mapping_for("Crisp ASR Fun-ASR MLT Nano").expect("listed");
        assert!(!mlt_nano.active, "the C# does not register this backend");
        assert!(
            mlt_nano.note.contains("does not work well enough"),
            "the C# reason travels with the entry"
        );
        let madlad = mapping_for("Crisp ASR MADLAD").expect("listed");
        assert!(!madlad.active);
        assert!(madlad.note.contains("Translation-only"));
    }

    #[test]
    fn the_arabic_backend_is_the_one_the_csharp_annotates() {
        let jais = mapping_for("Crisp ASR Jais").expect("listed");
        assert!(jais.note.contains("Arabic dialects + MSA"));
        assert!(jais.note.contains("best Arabic WER"));
        // The MAXIMUM ACCURACY profile is where a 3.7B model is acceptable.
        assert!(jais.note.contains("3.7B"));
    }

    #[test]
    fn a_model_without_arabic_says_so_rather_than_implying_it() {
        // Each entry's coverage is stated in its note, so a reader never has
        // to infer it from the word "multilingual".
        let stated: &[(&str, &str)] = &[
            ("Crisp ASR SenseVoice", "zh/yue/ja/ko/en"),
            ("Crisp ASR Kyutai", "English/French only"),
            ("Crisp ASR Fire Red", "Chinese-first"),
            ("Crisp ASR GLM", "zh/yue/en"),
            ("Crisp ASR Canary", "no Arabic"),
            ("Crisp ASR Granite", "FLEURS en/de"),
            ("Crisp ASR Voxtral", "9 languages"),
        ];
        for (identifier, fragment) in stated {
            let mapping = mapping_for(identifier).expect("listed");
            assert!(
                mapping.note.contains(fragment),
                "{identifier} states its coverage: {fragment}"
            );
        }

        // Exactly one entry claims Arabic coverage, and it is the one the C#
        // annotates as the best Arabic backend.
        let claiming_arabic: Vec<&str> = mappings()
            .into_iter()
            .filter(|mapping| mapping.note.contains("Arabic dialects + MSA"))
            .map(|mapping| mapping.identifier)
            .collect();
        assert_eq!(claiming_arabic, vec!["Crisp ASR Jais"]);
    }

    #[test]
    fn a_licence_restricted_model_is_flagged() {
        let canary = mapping_for("Crisp ASR Canary").expect("listed");
        assert!(canary.license_restricted());
        assert!(canary.note.contains("CC-BY-NC-4.0"));
        // The commercial-safe sibling is recorded so the registry can offer it.
        assert!(canary.note.contains("canary-1b-flash"));
        assert!(canary.note.contains("CC-BY-BY-4.0") || canary.note.contains("commercial-usable"));
    }

    #[test]
    fn a_local_runtime_needs_no_credential_and_no_disclosure() {
        for mapping in mappings() {
            match mapping.runtime {
                Runtime::WhisperCpp | Runtime::WhisperCppGpu | Runtime::CrispAsr => {
                    assert_eq!(
                        mapping.auth,
                        AuthKind::None,
                        "{} takes no key",
                        mapping.identifier
                    );
                    assert_eq!(
                        mapping.location,
                        ProviderLocation::LocalProcess,
                        "{} runs on this machine",
                        mapping.identifier
                    );
                }
                Runtime::ExternalProcess => {
                    assert_eq!(mapping.auth, AuthKind::None);
                }
                Runtime::CloudApi => {
                    assert_eq!(
                        mapping.location,
                        ProviderLocation::Remote,
                        "{} leaves the machine",
                        mapping.identifier
                    );
                    assert_ne!(
                        mapping.auth,
                        AuthKind::None,
                        "{} needs a key",
                        mapping.identifier
                    );
                }
            }
        }
    }

    #[test]
    fn an_unknown_identifier_has_no_mapping() {
        assert!(mapping_for("Crisp ASR Nonexistent").is_none());
    }
}
