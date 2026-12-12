//! The migration mapping from the original's translation providers to Rust
//! provider descriptors - acceptance criterion 7 of
//! `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 15.
//!
//! The 32 entries are the ones `AutoTranslateViewModel.cs` exposes in its UI
//! (lines 158-192), and every fact below was read from the C# sources in
//! `src/src/libuilogic/AutoTranslate/`: the auth header each translator sends,
//! the endpoint it posts to, and what its implementation actually is. An entry
//! is not dropped because it is hard to migrate, and none is claimed to be
//! ported when it is not: `status` says which.
//!
//! Two rules from the mission shape the mapping:
//!
//! - **A hosted NVIDIA development endpoint is not a runtime provider.**
//!   `NvidiaTranslate` maps to the enterprise/self-hosted NIM wave.
//! - **A non-commercial model is never a default.** The NLLB entries carry
//!   CC-BY-NC-4.0 and are marked, so the registry can surface it before use.

use ai_orchestrator::privacy::ProviderLocation;

/// The adapter a C# entry becomes. Where several C# classes share a wire
/// protocol, they share an adapter: the differences were in their prompt
/// handling, which moves into the task engine, not the transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    /// The common `/chat/completions` shape, one adapter per family where the
    /// protocol genuinely differs.
    OpenAiCompatible,
    Anthropic,
    Gemini,
    OpenRouter,
    /// A dedicated translation API, not chat completions.
    DeepL,
    MicrosoftTranslator,
    GoogleTranslateV2,
    MyMemory,
    Papago,
    Baidu,
    /// Self-hosted translation servers.
    LibreTranslate,
    NoLanguageLeftBehindServe,
    /// An ASR model used for translation only (the C# `CrispAsrMadlad`).
    CrispAsrMadlad,
    /// Local runtimes: inference happens on this machine.
    LlamaCpp,
    Ollama,
    LmStudio,
}

/// How the request authenticates, as the C# translator sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthKind {
    /// No key.
    None,
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// `x-api-key`, the Anthropic header.
    ApiKeyHeader,
    /// `x-goog-api-key`, the Gemini header.
    GoogleApiKey,
    /// `Ocp-Apim-Subscription-Key`, the Microsoft Translator header.
    MicrosoftSubscriptionKey,
    /// A signed request: appid, salt and an MD5 signature (Baidu).
    Signed { app_id: bool },
    /// A key in the query string (MyMemory, Papago's client credentials).
    QueryParameter,
}

/// Whether the port exists, and what is left to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationStatus {
    /// An adapter implements it today.
    Mapped,
    /// The wire protocol is identified; the adapter is a later wave.
    Deferred,
    /// The original is deprecated or superseded, and the mapping records what
    /// replaces it.
    Superseded,
    /// Not migrated, with the reason in `note`.
    NotMigrated,
}

/// One C# UI entry and the Rust provider it becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderMapping {
    /// The C# identifier exactly as the UI lists it.
    pub csharp_entry: &'static str,
    /// The adapter the Rust port uses.
    pub adapter: Adapter,
    /// Where inference happens. A local server is `Loopback`, a runtime on this
    /// machine is `LocalProcess`, a service is `Remote`.
    pub location: ProviderLocation,
    /// How the request authenticates.
    pub auth: AuthKind,
    /// The endpoint the adapter is configured with, when the C# source fixes
    /// one. An empty string means the user configures it.
    pub endpoint: &'static str,
    pub status: MigrationStatus,
    /// What the port does differently, or why it is not migrated. Read from the
    /// C# source and the design doc, never invented.
    pub note: &'static str,
}

impl ProviderMapping {
    /// The provider id this entry registers under in the Rust registry.
    pub fn provider_id(&self) -> String {
        self.csharp_entry.to_string()
    }

    /// True when the mapping carries a licence restriction the UI must show
    /// before use.
    pub fn license_restricted(&self) -> bool {
        matches!(
            self.adapter,
            Adapter::NoLanguageLeftBehindServe | Adapter::CrispAsrMadlad
        )
    }
}

/// The 32 entries, in the order the original UI lists them.
pub fn mappings() -> Vec<ProviderMapping> {
    vec![
        ProviderMapping {
            csharp_entry: "GoogleTranslateV1",
            adapter: Adapter::GoogleTranslateV2,
            location: ProviderLocation::Remote,
            auth: AuthKind::QueryParameter,
            endpoint: "https://translation.googleapis.com/language/translate/v2/",
            status: MigrationStatus::Superseded,
            note: "Google deprecated the v1 endpoint; the C# class keeps it for \
                   old keys. The Rust port speaks v2 only, and the v1 entry maps \
                   to the same adapter rather than being dropped.",
        },
        ProviderMapping {
            csharp_entry: "GoogleTranslateV2",
            adapter: Adapter::GoogleTranslateV2,
            location: ProviderLocation::Remote,
            auth: AuthKind::QueryParameter,
            endpoint: "https://translation.googleapis.com/language/translate/v2/",
            status: MigrationStatus::Deferred,
            note: "A dedicated translation API, not chat completions: the request \
                   is a query-string key plus `q`/`source`/`target`, and the \
                   response is `data.translations[].translatedText`. Wave 2.",
        },
        ProviderMapping {
            csharp_entry: "MicrosoftTranslator",
            adapter: Adapter::MicrosoftTranslator,
            location: ProviderLocation::Remote,
            auth: AuthKind::MicrosoftSubscriptionKey,
            endpoint: "https://api.cognitive.microsofttranslator.com/",
            status: MigrationStatus::Deferred,
            note: "Two-step: an `Ocp-Apim-Subscription-Key` token exchange at \
                   `/sts/v1.0/issueToken` before the translate call. The key \
                   never reaches the translate request itself.",
        },
        ProviderMapping {
            csharp_entry: "DeepLTranslate",
            adapter: Adapter::DeepL,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://api-free.deepl.com/v2/translate",
            status: MigrationStatus::Deferred,
            note: "A dedicated translation API with its own `/v2/languages` \
                   metadata calls. The C# reads the free and pro hosts from \
                   settings; the Rust port keeps both configurable.",
        },
        ProviderMapping {
            csharp_entry: "LibreTranslate",
            adapter: Adapter::LibreTranslate,
            location: ProviderLocation::Remote,
            auth: AuthKind::QueryParameter,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "Self-hosted, and AGPL-3.0: distribution obligations need \
                   review before it ships. A hosted instance is a remote \
                   provider; a loopback one is classified as such by the gate.",
        },
        ProviderMapping {
            csharp_entry: "MyMemoryApi",
            adapter: Adapter::MyMemory,
            location: ProviderLocation::Remote,
            auth: AuthKind::QueryParameter,
            endpoint: "https://api.mymemory.translated.net/get",
            status: MigrationStatus::Deferred,
            note: "A GET with the key in the query string and a per-day \
                   character quota the C# reports. Not chat completions.",
        },
        ProviderMapping {
            csharp_entry: "ChatGptTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://api.openai.com/v1/chat/completions",
            status: MigrationStatus::Mapped,
            note: "The first adapter (`cloud_providers::openai_compatible`) \
                   implements this shape. The C# prompt-building differences \
                   between the ChatGPT entries move into the task engine.",
        },
        ProviderMapping {
            csharp_entry: "OpenAiCompatibleTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "A user-configured endpoint; the adapter is deliberately \
                   conservative about optional fields, because these servers \
                   differ on `model`, JSON mode and extensions.",
        },
        ProviderMapping {
            csharp_entry: "OpenCodeGoTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://opencode.ai/inference/go/openai/v1/chat/completions",
            status: MigrationStatus::Mapped,
            note: "An OpenAI-compatible endpoint like any other: the adapter \
                   does not need a special case for it. The user supplies their \
                   own key.",
        },
        ProviderMapping {
            csharp_entry: "OpenAiCompatibleAdvancedTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "The 'advanced' C# entries are batch and line-break-aware \
                   prompt handling over the same protocol; that behaviour is \
                   the task engine's, so it maps to the same adapter.",
        },
        ProviderMapping {
            csharp_entry: "LmStudioTranslate",
            adapter: Adapter::LmStudio,
            location: ProviderLocation::Loopback,
            auth: AuthKind::None,
            endpoint: "http://localhost:1234/v1",
            status: MigrationStatus::Deferred,
            note: "LM Studio's local server is OpenAI-compatible on loopback; \
                   `localhost` is accepted only pinned to loopback by the \
                   transport, and the model list is the server's own.",
        },
        ProviderMapping {
            csharp_entry: "LmStudioAdvancedTranslate",
            adapter: Adapter::LmStudio,
            location: ProviderLocation::Loopback,
            auth: AuthKind::None,
            endpoint: "http://localhost:1234/v1",
            status: MigrationStatus::Deferred,
            note: "Same server, same adapter: the advanced prompt handling is \
                   shared with the other advanced entries.",
        },
        ProviderMapping {
            csharp_entry: "OllamaTranslate",
            adapter: Adapter::Ollama,
            location: ProviderLocation::Loopback,
            auth: AuthKind::None,
            endpoint: "http://localhost:11434",
            status: MigrationStatus::Deferred,
            note: "Ollama's API is not OpenAI's: its generate/chat response \
                   carries a `thinking` field and different error shapes, so it \
                   gets its own adapter rather than the compatible one.",
        },
        ProviderMapping {
            csharp_entry: "OllamaAdvancedTranslate",
            adapter: Adapter::Ollama,
            location: ProviderLocation::Loopback,
            auth: AuthKind::None,
            endpoint: "http://localhost:11434",
            status: MigrationStatus::Deferred,
            note: "Same server and adapter as the Ollama entry.",
        },
        ProviderMapping {
            csharp_entry: "LlamaCppTranslate",
            adapter: Adapter::LlamaCpp,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "llama.cpp runs in this process or as a managed child; the C# \
                   ships a server manager. Model templates and reasoning \
                   suppression are model-specific and stay in the adapter.",
        },
        ProviderMapping {
            csharp_entry: "LlamaCppAdvancedTranslate",
            adapter: Adapter::LlamaCpp,
            location: ProviderLocation::LocalProcess,
            auth: AuthKind::None,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "Same runtime and adapter as the LlamaCpp entry.",
        },
        ProviderMapping {
            csharp_entry: "AnthropicTranslate",
            adapter: Adapter::Anthropic,
            location: ProviderLocation::Remote,
            auth: AuthKind::ApiKeyHeader,
            endpoint: "https://api.anthropic.com/v1/messages",
            status: MigrationStatus::Deferred,
            note: "Not OpenAI-compatible: `x-api-key` plus a version header, a \
                   `messages[]` body with the system prompt separated, a \
                   required `max_tokens`, and a `content[]` block list in the \
                   response. A string parser cannot be reused here.",
        },
        ProviderMapping {
            csharp_entry: "GroqTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://api.groq.com/openai/v1/chat/completions",
            status: MigrationStatus::Mapped,
            note: "Groq's inference API is OpenAI-compatible, so the first \
                   adapter covers it.",
        },
        ProviderMapping {
            csharp_entry: "OpenRouterTranslate",
            adapter: Adapter::OpenRouter,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://openrouter.ai/api/v1/chat/completions",
            status: MigrationStatus::Deferred,
            note: "OpenRouter is OpenAI-like but adds provider and routing \
                   preferences, and the selected upstream provider decides the \
                   downstream retention and training policy.",
        },
        ProviderMapping {
            csharp_entry: "ApiRouteTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "A router over OpenAI-compatible endpoints; the user \
                   configures it, and the adapter's conservative field set is \
                   what makes a router usable.",
        },
        ProviderMapping {
            csharp_entry: "OpperTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "An OpenAI-compatible endpoint; the C# class is a thin \
                   client over it.",
        },
        ProviderMapping {
            csharp_entry: "LaraTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "An OpenAI-compatible endpoint; the C# class is a thin \
                   client over it.",
        },
        ProviderMapping {
            csharp_entry: "PerplexityTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Mapped,
            note: "An OpenAI-compatible chat endpoint.",
        },
        ProviderMapping {
            csharp_entry: "GeminiTranslate",
            adapter: Adapter::Gemini,
            location: ProviderLocation::Remote,
            auth: AuthKind::GoogleApiKey,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "Not OpenAI-compatible: `x-goog-api-key`, the model in the \
                   URL, `contents[]`/`parts[]` bodies, and `candidates[]` in \
                   the response. Its embeddings are a different endpoint again.",
        },
        ProviderMapping {
            csharp_entry: "NvidiaTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "NIM is the enterprise/self-hosted wave with its own \
                   management API (`/v1/health/ready`, `/v1/metadata`, \
                   `/v1/license`). A hosted development endpoint from \
                   build.nvidia.com is a coordination aid and must never be a \
                   runtime backend in the shipped product.",
        },
        ProviderMapping {
            csharp_entry: "MistralTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://api.mistral.ai/v1/chat/completions",
            status: MigrationStatus::Mapped,
            note: "Mistral's inference API is OpenAI-compatible.",
        },
        ProviderMapping {
            csharp_entry: "DeepSeekTranslate",
            adapter: Adapter::OpenAiCompatible,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "https://api.deepseek.com/chat/completions",
            status: MigrationStatus::Mapped,
            note: "DeepSeek's inference API is OpenAI-compatible.",
        },
        ProviderMapping {
            csharp_entry: "PapagoTranslate",
            adapter: Adapter::Papago,
            location: ProviderLocation::Remote,
            auth: AuthKind::QueryParameter,
            endpoint: "https://openapi.naver.com/v1/papago/n2mt",
            status: MigrationStatus::Deferred,
            note: "Naver's client credentials travel as request headers, and \
                   the response shape is Papago's own. Not chat completions.",
        },
        ProviderMapping {
            csharp_entry: "NoLanguageLeftBehindServe",
            adapter: Adapter::NoLanguageLeftBehindServe,
            location: ProviderLocation::Remote,
            auth: AuthKind::None,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "A self-hosted NLLB server. The NLLB-200 model is \
                   CC-BY-NC-4.0, so it must not be a commercial default and \
                   the registry shows the licence before use.",
        },
        ProviderMapping {
            csharp_entry: "NoLanguageLeftBehindApi",
            adapter: Adapter::NoLanguageLeftBehindServe,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "A hosted NLLB API is a remote provider, not this local \
                   adapter, and needs the normal cloud disclosure. The same \
                   CC-BY-NC-4.0 restriction applies to the model.",
        },
        ProviderMapping {
            csharp_entry: "BaiduTranslate",
            adapter: Adapter::Baidu,
            location: ProviderLocation::Remote,
            auth: AuthKind::Signed { app_id: true },
            endpoint: "https://fanyi-api.baidu.com/api/trans/vip/translate",
            status: MigrationStatus::Deferred,
            note: "A signed request: appid, salt and an MD5 of appid+q+salt+key \
                   computed per call. The signature is the adapter's job, and \
                   the key never appears in the URL.",
        },
        ProviderMapping {
            csharp_entry: "CrispAsrMadladTranslate",
            adapter: Adapter::CrispAsrMadlad,
            location: ProviderLocation::Remote,
            auth: AuthKind::Bearer,
            endpoint: "",
            status: MigrationStatus::Deferred,
            note: "Translation-only, through an ASR model (MADLAD): the C# \
                   implements it separately from the speech backends and does \
                   not register it as one. The model licence is per-variant and \
                   must be checked before use.",
        },
    ]
}

/// Look up the mapping for one C# entry name.
pub fn mapping_for(csharp_entry: &str) -> Option<ProviderMapping> {
    mappings()
        .into_iter()
        .find(|mapping| mapping.csharp_entry == csharp_entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 32 entries the original UI lists, in its order. Read from
    /// `AutoTranslateViewModel.cs` lines 158-192.
    const CSHARP_ENTRIES: &[&str] = &[
        "GoogleTranslateV1",
        "GoogleTranslateV2",
        "MicrosoftTranslator",
        "DeepLTranslate",
        "LibreTranslate",
        "MyMemoryApi",
        "ChatGptTranslate",
        "OpenAiCompatibleTranslate",
        "OpenCodeGoTranslate",
        "OpenAiCompatibleAdvancedTranslate",
        "LmStudioTranslate",
        "LmStudioAdvancedTranslate",
        "OllamaTranslate",
        "OllamaAdvancedTranslate",
        "LlamaCppTranslate",
        "LlamaCppAdvancedTranslate",
        "AnthropicTranslate",
        "GroqTranslate",
        "OpenRouterTranslate",
        "ApiRouteTranslate",
        "OpperTranslate",
        "LaraTranslate",
        "PerplexityTranslate",
        "GeminiTranslate",
        "NvidiaTranslate",
        "MistralTranslate",
        "DeepSeekTranslate",
        "PapagoTranslate",
        "NoLanguageLeftBehindServe",
        "NoLanguageLeftBehindApi",
        "BaiduTranslate",
        "CrispAsrMadladTranslate",
    ];

    #[test]
    fn every_csharp_entry_has_a_mapping_in_the_original_order() {
        let mappings = mappings();
        let mapped: Vec<&str> = mappings
            .iter()
            .map(|mapping| mapping.csharp_entry)
            .collect();
        assert_eq!(mapped, CSHARP_ENTRIES.to_vec());
    }

    #[test]
    fn every_mapping_says_what_the_port_does_and_why() {
        for mapping in mappings() {
            assert!(
                !mapping.note.is_empty(),
                "{} has no note",
                mapping.csharp_entry
            );
            assert!(
                mapping.note.len() > 20,
                "{}: the note is too short to be evidence",
                mapping.csharp_entry
            );
        }
    }

    #[test]
    fn the_mapped_adapters_are_the_ones_that_exist() {
        let mapped: Vec<&str> = mappings()
            .into_iter()
            .filter(|mapping| mapping.status == MigrationStatus::Mapped)
            .map(|mapping| mapping.csharp_entry)
            .collect();
        // Every mapped entry is an OpenAI-compatible protocol, because that is
        // the only adapter with an implementation today.
        for mapping in mappings() {
            if mapping.status == MigrationStatus::Mapped {
                assert_eq!(
                    mapping.adapter,
                    Adapter::OpenAiCompatible,
                    "{} claims to be mapped but is not OpenAI-compatible",
                    mapping.csharp_entry
                );
            }
        }
        assert!(
            mapped.contains(&"ChatGptTranslate"),
            "the flagship entry is mapped"
        );
    }

    #[test]
    fn a_hosted_development_endpoint_is_not_a_runtime_provider() {
        let nvidia = mapping_for("NvidiaTranslate").expect("listed");
        assert_eq!(nvidia.status, MigrationStatus::Deferred);
        assert!(
            nvidia.note.contains("never be a runtime backend"),
            "the mission's rule is recorded: {}",
            nvidia.note
        );
        assert!(
            nvidia.endpoint.is_empty(),
            "no build.nvidia.com endpoint is baked in"
        );
    }

    #[test]
    fn a_non_commercial_model_is_flagged_for_the_registry() {
        let nllb = mapping_for("NoLanguageLeftBehindServe").expect("listed");
        assert!(
            nllb.license_restricted(),
            "the NLLB model is CC-BY-NC-4.0 and must be shown before use"
        );
        assert!(nllb.note.contains("CC-BY-NC-4.0"));

        let madlad = mapping_for("CrispAsrMadladTranslate").expect("listed");
        assert!(madlad.license_restricted());
        // The commercial-safe sibling of Canary is not this entry; the note
        // records that the licence is per-variant.
        assert!(madlad.note.contains("per-variant"));
    }

    #[test]
    fn a_local_server_is_registered_as_loopback_not_remote() {
        for entry in ["LmStudioTranslate", "OllamaTranslate"] {
            let mapping = mapping_for(entry).expect("listed");
            assert_eq!(
                mapping.location,
                ProviderLocation::Loopback,
                "{entry} runs on this machine"
            );
        }
        for entry in ["LlamaCppTranslate", "LlamaCppAdvancedTranslate"] {
            let mapping = mapping_for(entry).expect("listed");
            assert_eq!(
                mapping.location,
                ProviderLocation::LocalProcess,
                "{entry} runs in this process"
            );
        }
    }

    #[test]
    fn the_advanced_entries_share_their_base_adapter() {
        for (advanced, base) in [
            (
                "OpenAiCompatibleAdvancedTranslate",
                "OpenAiCompatibleTranslate",
            ),
            ("LmStudioAdvancedTranslate", "LmStudioTranslate"),
            ("OllamaAdvancedTranslate", "OllamaTranslate"),
            ("LlamaCppAdvancedTranslate", "LlamaCppTranslate"),
        ] {
            let advanced = mapping_for(advanced).expect("listed");
            let base = mapping_for(base).expect("listed");
            assert_eq!(advanced.adapter, base.adapter);
            assert_eq!(advanced.location, base.location);
        }
    }

    #[test]
    fn an_unknown_entry_has_no_mapping() {
        assert!(mapping_for("NotARealTranslator").is_none());
    }
}
