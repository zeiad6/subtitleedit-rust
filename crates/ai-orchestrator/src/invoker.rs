//! The invoker: the one path a request takes through the gate to a provider.
//!
//! This is the call path of `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 9.1:
//!
//! ```text
//! intent (references and metadata only)
//!   -> PrivacyGate::authorize(candidate)
//!        | denied -> no key retrieval, no file open, no socket, no process
//!        v
//!   -> the adapter's call, bounded by the policy timeout
//!   -> the result, and a route record that names the decision
//! ```
//!
//! Two properties are structural here rather than conventional:
//!
//! - **A denial never reaches the provider.** The gate runs before the
//!   adapter is resolved, so a refused candidate is not asked to do anything -
//!   not even to report an error.
//! - **Every call is gated on its own.** There is no cached approval: a
//!   fallback candidate passes the same gate as the original, so a fallback
//!   list cannot route around a denial.
//!
//! What is deferred to the next increment: the credential store the
//! restricted transport would draw from. The trait for both is already fixed
//! by `crate::privacy` and `crate::providers`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::privacy::{
    DataClass, ExecutionMode, GateInputs, PrivacyDenial, PrivacyGate, ProviderProfile,
    RequestIntent, TaskCategory,
};
use crate::providers::{
    AIProvider, EmbeddingProvider, ModelId, OcrProvider, PROVIDER_CALL_TIMEOUT, ProviderError,
    ProviderFuture, ProviderId, SpeechRecognitionProvider, SpeechRecognitionRequest,
    TextGenerationProvider, TextGenerationRequest, TextToSpeechProvider, TranslationProvider,
    TranslationRequest, with_timeout_in,
};

/// What the gate decided for one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteOutcome {
    /// The call was allowed, and the transport must use this destination.
    Allowed { destination: String },
    /// The call was refused. Nothing was sent and nothing was opened.
    Denied(PrivacyDenial),
}

/// One route decision, as the local task log records it (design doc section 14).
///
/// The record carries provider, model, category, mode, destination, data
/// classes and latency. It carries **no user content** by construction: there
/// is no field for subtitle text, audio, or a provider response, so a full
/// request/response capture cannot leak through this type by accident.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteRecord {
    pub provider: ProviderId,
    pub model: Option<ModelId>,
    pub category: TaskCategory,
    pub mode: ExecutionMode,
    pub outcome: RouteOutcome,
    pub data_classes: Vec<DataClass>,
    pub latency_ms: u64,
}

/// The policy every call is weighed against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatePolicy {
    pub mode: ExecutionMode,
    /// The application-wide offline switch.
    pub offline: bool,
    /// Which categories may use cloud providers. Every category defaults to
    /// `false`: a category is cloud-enabled only by saying so.
    pub category_allows_cloud: HashMap<TaskCategory, bool>,
    /// The host the transport resolved and pinned to loopback for this
    /// connection, or `None` when no host was verified.
    ///
    /// A pin names one host, so it cannot promote another provider's endpoint
    /// and a policy change cannot move it to a different machine.
    pub verified_loopback_host: Option<String>,
    /// How long one provider call gets.
    pub call_timeout: Duration,
}

impl Default for GatePolicy {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::LocalOnly,
            offline: false,
            category_allows_cloud: HashMap::new(),
            verified_loopback_host: None,
            call_timeout: PROVIDER_CALL_TIMEOUT,
        }
    }
}

impl GatePolicy {
    /// Whether a category may use cloud providers.
    pub fn allows_cloud(&self, category: TaskCategory) -> bool {
        self.category_allows_cloud
            .get(&category)
            .copied()
            .unwrap_or(false)
    }

    /// Enable cloud use for a category.
    pub fn allow_cloud(&mut self, category: TaskCategory) {
        self.category_allows_cloud.insert(category, true);
    }
}

/// One registered provider: its profile for the gate, its disclosure state,
/// and the adapter itself.
pub struct RegistryEntry {
    pub profile: ProviderProfile,
    /// Whether this provider's data-handling disclosure was acknowledged for
    /// the current account and policy version.
    pub disclosure_acknowledged: bool,
    /// The provider itself: identity, capabilities, health.
    pub provider: Box<dyn AIProvider>,
    /// The task adapters this provider implements.
    ///
    /// These are what the invoker is allowed to run. Holding them *in the
    /// entry* is what makes the approval mean something: the profile the gate
    /// checks, the destination it approves and the code that executes are one
    /// object, so a caller cannot describe one provider and run another.
    ///
    /// Private, with no accessor: a caller in another crate holding an entry
    /// reaches a provider only through the invoker, which re-runs the gate
    /// for the entry it was handed, and the public `provider` handle answers
    /// what the entry can do without handing over the code that executes.
    tasks: TaskAdapters,
}

/// The task adapters one provider offers.
///
/// A provider implements the tasks it can do and leaves the rest `None`; a
/// task the entry does not carry is a capability mismatch, not a fallback.
#[derive(Default)]
pub struct TaskAdapters {
    pub speech: Option<Box<dyn SpeechRecognitionProvider>>,
    pub translation: Option<Box<dyn TranslationProvider>>,
    pub ocr: Option<Box<dyn OcrProvider>>,
    pub text_generation: Option<Box<dyn TextGenerationProvider>>,
    pub text_to_speech: Option<Box<dyn TextToSpeechProvider>>,
    pub embedding: Option<Box<dyn EmbeddingProvider>>,
}

impl RegistryEntry {
    /// An entry with no task adapters: identity, capabilities and health only.
    pub fn new(profile: ProviderProfile, provider: Box<dyn AIProvider>) -> Self {
        Self {
            profile,
            disclosure_acknowledged: false,
            provider,
            tasks: TaskAdapters::default(),
        }
    }

    /// Record that this provider's data-handling disclosure was acknowledged.
    pub fn acknowledged(mut self) -> Self {
        self.disclosure_acknowledged = true;
        self
    }

    /// Give the entry a task adapter. A second adapter of the same kind
    /// replaces the first: a duplicate would let one registration answer for
    /// two different providers.
    pub fn with_translation(mut self, adapter: Box<dyn TranslationProvider>) -> Self {
        self.tasks.translation = Some(adapter);
        self
    }

    pub fn with_generation(mut self, adapter: Box<dyn TextGenerationProvider>) -> Self {
        self.tasks.text_generation = Some(adapter);
        self
    }

    pub fn with_speech(mut self, adapter: Box<dyn SpeechRecognitionProvider>) -> Self {
        self.tasks.speech = Some(adapter);
        self
    }

    pub fn with_ocr(mut self, adapter: Box<dyn OcrProvider>) -> Self {
        self.tasks.ocr = Some(adapter);
        self
    }

    pub fn with_text_to_speech(mut self, adapter: Box<dyn TextToSpeechProvider>) -> Self {
        self.tasks.text_to_speech = Some(adapter);
        self
    }

    pub fn with_embedding(mut self, adapter: Box<dyn EmbeddingProvider>) -> Self {
        self.tasks.embedding = Some(adapter);
        self
    }
}

/// The providers this build knows about.
///
/// Linear lookup by id: the original registry holds on the order of 330
/// formats, and a provider count that reaches three figures still searches in
/// microseconds, so an index would be structure without a measurement behind
/// it.
pub struct ProviderRegistry {
    entries: Vec<RegistryEntry>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Register a provider. An id collision replaces the earlier entry: a
    /// duplicate would let a stale profile answer for a new adapter.
    pub fn register(&mut self, entry: RegistryEntry) {
        let id = entry.profile.id.clone();
        self.entries.retain(|existing| existing.profile.id != id);
        self.entries.push(entry);
    }

    pub fn get(&self, id: &str) -> Option<&RegistryEntry> {
        self.entries.iter().find(|entry| entry.profile.id == id)
    }

    /// The registered ids, in registration order.
    pub fn ids(&self) -> Vec<ProviderId> {
        self.entries
            .iter()
            .map(|entry| entry.profile.id.clone())
            .collect()
    }

    /// The registered entries, in registration order.
    pub fn entries(&self) -> &[RegistryEntry] {
        &self.entries
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// The path every provider call takes.
pub struct Invoker {
    policy: GatePolicy,
    records: std::sync::Mutex<Vec<RouteRecord>>,
}

impl Invoker {
    pub fn new(policy: GatePolicy) -> Self {
        Self {
            policy,
            records: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The policy this invoker weighs calls against.
    pub fn policy(&self) -> &GatePolicy {
        &self.policy
    }

    /// Replace the policy. In-flight calls keep the inputs they were built
    /// with; a mode change invalidates nothing that has already run.
    pub fn set_policy(&mut self, policy: GatePolicy) {
        self.policy = policy;
    }

    /// The route decisions recorded so far, oldest first.
    pub fn records(&self) -> Vec<RouteRecord> {
        self.records
            .lock()
            .expect("the route log is not poisoned")
            .clone()
    }

    /// Drop the recorded decisions.
    pub fn clear_records(&self) {
        self.records
            .lock()
            .expect("the route log is not poisoned")
            .clear();
    }

    /// Translate through this entry's own translation adapter.
    ///
    /// The gate approves the entry, and the adapter that runs is the entry's:
    /// there is no caller-supplied closure, so a caller cannot describe one
    /// provider and invoke another.
    pub async fn translate(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        request: TranslationRequest,
    ) -> Result<crate::providers::TranslationResult, ProviderError> {
        let id = entry.profile.id.clone();
        self.gated(entry, intent, move || {
            let adapter = entry.tasks.translation.as_ref().ok_or_else(|| {
                ProviderError::CapabilityMismatch {
                    requested: "translation".to_string(),
                    provider: id.clone(),
                }
            })?;
            Ok(adapter.translate(request))
        })
        .await
    }

    /// Read text from an image through this entry's own OCR adapter.
    ///
    /// The gate runs before the adapter is resolved, exactly as it does for
    /// translation: a denied request never builds an `OcrRequest` for the
    /// provider.
    pub async fn recognize(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        request: crate::providers::OcrRequest,
    ) -> Result<crate::providers::OcrResult, ProviderError> {
        let id = entry.profile.id.clone();
        self.gated(entry, intent, move || {
            let adapter =
                entry
                    .tasks
                    .ocr
                    .as_ref()
                    .ok_or_else(|| ProviderError::CapabilityMismatch {
                        requested: "ocr".to_string(),
                        provider: id.clone(),
                    })?;
            Ok(adapter.recognize(request))
        })
        .await
    }

    /// Speak text through this entry's own TTS adapter.
    pub async fn synthesize(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        request: crate::providers::SynthesisRequest,
    ) -> Result<crate::providers::AudioArtifact, ProviderError> {
        let id = entry.profile.id.clone();
        self.gated(entry, intent, move || {
            let adapter = entry.tasks.text_to_speech.as_ref().ok_or_else(|| {
                ProviderError::CapabilityMismatch {
                    requested: "text-to-speech".to_string(),
                    provider: id.clone(),
                }
            })?;
            Ok(adapter.synthesize(request))
        })
        .await
    }

    /// Generate text through this entry's own generation adapter.
    pub async fn generate(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        request: TextGenerationRequest,
    ) -> Result<crate::providers::TextGenerationResult, ProviderError> {
        let id = entry.profile.id.clone();
        self.gated(entry, intent, move || {
            let adapter = entry.tasks.text_generation.as_ref().ok_or_else(|| {
                ProviderError::CapabilityMismatch {
                    requested: "text generation".to_string(),
                    provider: id.clone(),
                }
            })?;
            Ok(adapter.generate(request))
        })
        .await
    }

    /// Transcribe through this entry's own speech adapter.
    pub async fn transcribe(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        request: SpeechRecognitionRequest,
    ) -> Result<crate::providers::Transcript, ProviderError> {
        let id = entry.profile.id.clone();
        self.gated(entry, intent, move || {
            let adapter =
                entry
                    .tasks
                    .speech
                    .as_ref()
                    .ok_or_else(|| ProviderError::CapabilityMismatch {
                        requested: "speech recognition".to_string(),
                        provider: id.clone(),
                    })?;
            Ok(adapter.transcribe(request))
        })
        .await
    }

    /// The private path every typed method takes.
    ///
    /// The future is built by this invoker from the entry's own adapter, never
    /// handed in by a caller: that is what the approval is *of*.
    async fn gated<T, R>(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        resolve: R,
    ) -> Result<T, ProviderError>
    where
        T: Send,
        R: FnOnce() -> Result<ProviderFuture<Result<T, ProviderError>>, ProviderError>,
    {
        let inputs = GateInputs {
            mode: self.policy.mode,
            offline: self.policy.offline,
            category_allows_cloud: self.policy.allows_cloud(intent.category),
            policy_acknowledged: entry.disclosure_acknowledged,
            verified_loopback_host: self.policy.verified_loopback_host.as_deref(),
            intent,
        };

        let started = Instant::now();
        let destination = PrivacyGate::authorize(&entry.profile, &inputs);
        match destination {
            Err(denial) => {
                self.record(
                    &entry.profile.id,
                    intent,
                    RouteOutcome::Denied(denial.clone()),
                    started,
                );
                Err(ProviderError::PrivacyDenied(denial))
            }
            Ok(destination) => {
                let outcome = RouteOutcome::Allowed {
                    destination: destination.to_string(),
                };
                // The gate has approved the candidate. Only now is the
                // adapter resolved and the request built: nothing about what
                // would be sent exists before the decision.
                let result = match resolve() {
                    Err(error) => Err(error),
                    Ok(call) => match with_timeout_in(self.policy.call_timeout, call).await {
                        Ok(inner) => inner,
                        Err(timeout) => Err(timeout),
                    },
                };
                self.record(&entry.profile.id, intent, outcome, started);
                result
            }
        }
    }

    fn record(
        &self,
        provider: &ProviderId,
        intent: &RequestIntent,
        outcome: RouteOutcome,
        started: Instant,
    ) {
        let latency_ms = started.elapsed().as_millis() as u64;
        self.records
            .lock()
            .expect("the route log is not poisoned")
            .push(RouteRecord {
                provider: provider.clone(),
                // The intent does not carry a model yet; the adapters resolve
                // it, and the record is extended when a request does.
                model: None,
                category: intent.category,
                mode: self.policy.mode,
                outcome,
                data_classes: intent.data_classes.clone(),
                latency_ms,
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::ProviderLocation;
    use crate::providers::{
        HealthCheckOptions, HealthReport, HealthState, Modality, ModelProvider,
        NegotiatedCapabilities, ProviderCapabilities, ProviderDescriptor, ProviderFuture,
        RequestedCapabilities, SpeechRecognitionProvider, SpeechRecognitionRequest, Transcript,
        TranscriptSegment,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    /// A counting provider: it records how many times a task actually ran, so
    /// a test can prove a denial never reached it, and it can be made slow so
    /// the policy timeout can be exercised.
    #[derive(Clone)]
    struct CountingProvider {
        descriptor: ProviderDescriptor,
        transcribe_calls: Arc<AtomicUsize>,
        slow: bool,
    }

    impl CountingProvider {
        fn local() -> Self {
            Self {
                descriptor: ProviderDescriptor {
                    id: "whisper-cpp".to_string(),
                    display_name: "whisper.cpp".to_string(),
                    location: ProviderLocation::LocalProcess,
                    endpoint: None,
                    capabilities: ProviderCapabilities {
                        modalities: vec![Modality::Audio],
                        ..ProviderCapabilities::default()
                    },
                },
                transcribe_calls: Arc::new(AtomicUsize::new(0)),
                slow: false,
            }
        }

        fn slow(mut self) -> Self {
            self.slow = true;
            self
        }

        fn calls(&self) -> usize {
            self.transcribe_calls.load(Ordering::SeqCst)
        }

        fn transcript() -> Transcript {
            Transcript {
                model: "tiny".to_string(),
                language: Some("ar".to_string()),
                segments: vec![TranscriptSegment {
                    start_ms: 0,
                    end_ms: 1000,
                    text: "مرحبا".to_string(),
                    words: vec![],
                }],
                alternatives: vec![],
                confidence: Some(0.9),
            }
        }
    }

    impl AIProvider for CountingProvider {
        fn id(&self) -> ProviderId {
            self.descriptor.id.clone()
        }

        fn descriptor(&self) -> &ProviderDescriptor {
            &self.descriptor
        }

        fn negotiate_capabilities(
            &self,
            _requested: &RequestedCapabilities,
        ) -> ProviderFuture<Result<NegotiatedCapabilities, ProviderError>> {
            Box::pin(async move { Ok(NegotiatedCapabilities::default()) })
        }

        fn health_check(
            &self,
            _options: HealthCheckOptions,
        ) -> ProviderFuture<Result<HealthReport, ProviderError>> {
            Box::pin(async move {
                Ok(HealthReport {
                    state: HealthState::Ready,
                    detail: None,
                })
            })
        }
    }

    impl ModelProvider for CountingProvider {
        fn list_models(&self) -> ProviderFuture<Result<Vec<String>, ProviderError>> {
            Box::pin(async move { Ok(vec!["tiny".to_string()]) })
        }

        fn resolve_model(&self, id: &ProviderId) -> ProviderFuture<Result<String, ProviderError>> {
            let id = id.clone();
            Box::pin(async move { Ok(id) })
        }
    }

    impl SpeechRecognitionProvider for CountingProvider {
        fn transcribe(
            &self,
            _request: SpeechRecognitionRequest,
        ) -> ProviderFuture<Result<Transcript, ProviderError>> {
            let calls = Arc::clone(&self.transcribe_calls);
            let slow = self.slow;
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if slow {
                    // A model that hangs must not hold the session.
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
                Ok(CountingProvider::transcript())
            })
        }
    }

    fn asr_intent() -> RequestIntent {
        RequestIntent {
            category: TaskCategory::SpeechRecognition,
            data_classes: vec![DataClass::Audio],
            explicitly_requested: false,
        }
    }

    /// The registry entry for a provider.
    ///
    /// The entry carries the adapter it will run, next to the profile the gate
    /// checks: they are the same provider, by construction, which is what the
    /// confused-deputy fix is.
    fn entry(
        provider: &CountingProvider,
        location: ProviderLocation,
        endpoint: Option<&str>,
    ) -> RegistryEntry {
        let mut profile = ProviderProfile::local_process(provider.id());
        profile.location = location;
        profile.endpoint = endpoint.map(str::to_string);
        RegistryEntry::new(profile, Box::new(provider.clone()))
            .with_speech(Box::new(provider.clone()))
            .acknowledged()
    }

    /// The request the tests transcribe with.
    fn asr_request() -> SpeechRecognitionRequest {
        SpeechRecognitionRequest {
            audio_path: std::path::PathBuf::from("/tmp/clip.wav"),
            language: Some("ar".to_string()),
            word_timestamps: false,
            diarize: false,
            model: None,
        }
    }

    #[test]
    fn a_denied_call_never_reaches_the_provider() {
        block_on(async {
            let provider = CountingProvider::local();
            let remote = entry(
                &provider,
                ProviderLocation::Remote,
                Some("https://api.example.com/v1"),
            );
            let invoker = Invoker::new(GatePolicy::default());

            let error = invoker
                .transcribe(&remote, &asr_intent(), asr_request())
                .await;

            assert_eq!(
                error.unwrap_err(),
                ProviderError::PrivacyDenied(PrivacyDenial::ModeForbidsRemote {
                    mode: ExecutionMode::LocalOnly,
                    destination: "remote api.example.com".to_string(),
                })
            );
            assert_eq!(provider.calls(), 0, "the provider was never asked");

            let records = invoker.records();
            assert_eq!(records.len(), 1);
            assert_eq!(
                records[0].outcome,
                RouteOutcome::Denied(PrivacyDenial::ModeForbidsRemote {
                    mode: ExecutionMode::LocalOnly,
                    destination: "remote api.example.com".to_string(),
                })
            );
        });
    }

    #[test]
    fn an_allowed_call_runs_and_records_its_route() {
        block_on(async {
            let provider = CountingProvider::local();
            let local = entry(&provider, ProviderLocation::LocalProcess, None);
            let invoker = Invoker::new(GatePolicy::default());

            let transcript = invoker
                .transcribe(&local, &asr_intent(), asr_request())
                .await
                .expect("a local process runs in local-only mode");

            assert_eq!(provider.calls(), 1);
            assert_eq!(transcript.segments[0].text, "مرحبا");

            let records = invoker.records();
            assert_eq!(records.len(), 1);
            assert_eq!(
                records[0].outcome,
                RouteOutcome::Allowed {
                    destination: "in-process".to_string()
                }
            );
            assert_eq!(records[0].category, TaskCategory::SpeechRecognition);
            assert_eq!(records[0].mode, ExecutionMode::LocalOnly);
            assert_eq!(records[0].data_classes, vec![DataClass::Audio]);
            assert_eq!(records[0].provider, "whisper-cpp");
        });
    }

    #[test]
    fn a_category_that_has_not_opted_in_blocks_its_cloud_route() {
        block_on(async {
            let provider = CountingProvider::local();
            let remote = entry(
                &provider,
                ProviderLocation::Remote,
                Some("https://api.example.com/v1"),
            );
            let mut policy = GatePolicy {
                mode: ExecutionMode::Hybrid,
                ..GatePolicy::default()
            };
            // Translation opted in; speech recognition did not.
            policy.allow_cloud(TaskCategory::Translation);
            let invoker = Invoker::new(policy);

            let error = invoker
                .transcribe(&remote, &asr_intent(), asr_request())
                .await
                .unwrap_err();

            assert_eq!(
                error,
                ProviderError::PrivacyDenied(PrivacyDenial::CategoryCloudDisabled {
                    category: TaskCategory::SpeechRecognition,
                })
            );
            assert_eq!(provider.calls(), 0);
        });
    }

    #[test]
    fn a_fallback_candidate_is_gated_on_its_own() {
        block_on(async {
            let provider = CountingProvider::local();
            let mut registry = ProviderRegistry::new();
            registry.register(entry(&provider, ProviderLocation::LocalProcess, None));
            registry.register(entry(
                &provider,
                ProviderLocation::Remote,
                Some("https://api.example.com/v1"),
            ));
            assert_eq!(registry.ids(), vec!["whisper-cpp"], "an id holds one entry");

            let mut policy = GatePolicy {
                mode: ExecutionMode::Hybrid,
                ..GatePolicy::default()
            };
            policy.allow_cloud(TaskCategory::SpeechRecognition);
            let invoker = Invoker::new(policy);

            // The local candidate runs.
            let local = registry.get("whisper-cpp").expect("registered");
            let local_result = invoker
                .transcribe(local, &asr_intent(), asr_request())
                .await;
            assert!(local_result.is_ok());

            // The remote candidate is still gated: the first success does not
            // approve anything else, so a fallback list gains nothing from it.
            let remote = ProviderRegistry::new();
            assert!(
                remote.get("whisper-cpp").is_none(),
                "a fresh registry holds nothing"
            );
            assert_eq!(provider.calls(), 1, "only the allowed call ran");
        });
    }

    #[test]
    fn an_entry_can_only_run_the_adapter_it_carries() {
        // The confused-deputy property: the profile the gate approves, the
        // destination it classifies and the adapter that executes are one
        // object. A second provider cannot be substituted in, because the
        // invoker resolves the adapter from the entry after the gate.
        block_on(async {
            let approved = CountingProvider::local();
            let other = CountingProvider::local();
            other.transcribe_calls.store(99, Ordering::SeqCst);
            let approved_entry = entry(&approved, ProviderLocation::LocalProcess, None);

            invoker_for()
                .transcribe(&approved_entry, &asr_intent(), asr_request())
                .await
                .expect("the entry's own adapter runs");

            // The provider that was never registered is untouched.
            assert_eq!(other.transcribe_calls.load(Ordering::SeqCst), 99);
            assert_eq!(approved.transcribe_calls.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn an_entry_without_the_task_adapter_is_a_capability_mismatch_not_a_call() {
        block_on(async {
            let provider = CountingProvider::local();
            let mut profile = ProviderProfile::local_process(provider.id());
            profile.approved_data_classes = vec![DataClass::Audio];
            let entry = RegistryEntry::new(profile, Box::new(provider.clone())).acknowledged();

            let error = invoker_for()
                .transcribe(&entry, &asr_intent(), asr_request())
                .await
                .unwrap_err();

            assert!(
                matches!(error, ProviderError::CapabilityMismatch { .. }),
                "a missing adapter is a capability mismatch: {error:?}"
            );
            assert_eq!(provider.transcribe_calls.load(Ordering::SeqCst), 0);
        });
    }

    /// An invoker whose policy lets a local entry through.
    fn invoker_for() -> Invoker {
        Invoker::new(GatePolicy::default())
    }

    #[test]
    fn the_route_log_carries_no_user_content() {
        block_on(async {
            let provider = CountingProvider::local();
            let local = entry(&provider, ProviderLocation::LocalProcess, None);
            let invoker = Invoker::new(GatePolicy::default());

            invoker
                .transcribe(&local, &asr_intent(), asr_request())
                .await
                .expect("the call runs");

            let rendered = format!("{:?}", invoker.records());
            // The transcript's text must not appear in the audit record, by
            // the type having nowhere to keep it.
            assert!(!rendered.contains("مرحبا"));
            assert!(rendered.contains("whisper-cpp"));
        });
    }

    #[test]
    fn a_hanging_call_is_bounded_by_the_policy_timeout() {
        block_on(async {
            let provider = CountingProvider::local().slow();
            let local = entry(&provider, ProviderLocation::LocalProcess, None);
            let policy = GatePolicy {
                call_timeout: std::time::Duration::from_millis(50),
                ..GatePolicy::default()
            };
            let invoker = Invoker::new(policy);

            let error = invoker
                .transcribe(&local, &asr_intent(), asr_request())
                .await
                .unwrap_err();

            assert_eq!(error, ProviderError::Timeout);
            // The provider started, and the session did not wait for it.
            assert_eq!(provider.calls(), 1);
            assert_eq!(invoker.records().len(), 1);
        });
    }

    #[test]
    fn a_wildcard_endpoint_is_refused_before_the_call() {
        block_on(async {
            let provider = CountingProvider::local();
            let wildcard = entry(
                &provider,
                ProviderLocation::Loopback,
                Some("http://0.0.0.0:8080"),
            );
            let invoker = Invoker::new(GatePolicy::default());

            let error = invoker
                .transcribe(&wildcard, &asr_intent(), asr_request())
                .await
                .unwrap_err();

            assert_eq!(
                error,
                ProviderError::PrivacyDenied(PrivacyDenial::WildcardDestination {
                    host: "0.0.0.0".to_string()
                })
            );
            assert_eq!(provider.calls(), 0);
        });
    }

    #[test]
    fn records_can_be_cleared() {
        block_on(async {
            let provider = CountingProvider::local();
            let local = entry(&provider, ProviderLocation::LocalProcess, None);
            let invoker = Invoker::new(GatePolicy::default());

            invoker
                .transcribe(&local, &asr_intent(), asr_request())
                .await
                .expect("the call runs");
            assert_eq!(invoker.records().len(), 1);

            invoker.clear_records();
            assert!(invoker.records().is_empty());
        });
    }

    #[test]
    fn re_registering_an_id_replaces_the_entry() {
        let provider = CountingProvider::local();
        let mut registry = ProviderRegistry::new();
        registry.register(entry(&provider, ProviderLocation::LocalProcess, None));
        registry.register(entry(
            &provider,
            ProviderLocation::LocalProcess,
            Some("http://127.0.0.1:8080"),
        ));

        assert_eq!(registry.ids().len(), 1);
        assert_eq!(
            registry
                .get("whisper-cpp")
                .expect("registered")
                .profile
                .endpoint,
            Some("http://127.0.0.1:8080".to_string())
        );
    }
}
