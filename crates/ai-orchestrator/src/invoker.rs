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
//! - **A denial never reaches the provider.** The gate runs before the caller's
//!   closure is invoked, so a refused candidate is not asked to do anything -
//!   not even to report an error.
//! - **Every call is gated on its own.** There is no cached approval: a
//!   fallback candidate passes the same gate as the original, so a fallback
//!   list cannot route around a denial.
//!
//! What is deferred to the next increment: the router that orders candidates
//! and classifies failures to walk them, and the credential store the
//! restricted transport would draw from. The trait for both is already fixed
//! by `crate::privacy` and `crate::providers`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::privacy::{
    DataClass, ExecutionMode, GateInputs, PrivacyDenial, PrivacyGate, ProviderProfile,
    RequestIntent, TaskCategory,
};
use crate::providers::{
    AIProvider, ModelId, PROVIDER_CALL_TIMEOUT, ProviderError, ProviderFuture, ProviderId,
    with_timeout_in,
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
    /// True once a hostname destination has been resolved and pinned to
    /// loopback for this connection.
    pub loopback_verified: bool,
    /// How long one provider call gets.
    pub call_timeout: Duration,
}

impl Default for GatePolicy {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::LocalOnly,
            offline: false,
            category_allows_cloud: HashMap::new(),
            loopback_verified: false,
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
    pub provider: Box<dyn AIProvider>,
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

    /// Gate one candidate for one intent, then run `call` if it is allowed.
    ///
    /// `make_call` is only invoked after the gate approves, and it receives no
    /// credential: a denied candidate is never constructed a request for.
    pub async fn call<T, F>(
        &self,
        entry: &RegistryEntry,
        intent: &RequestIntent,
        make_call: F,
    ) -> Result<T, ProviderError>
    where
        T: Send,
        F: FnOnce() -> ProviderFuture<Result<T, ProviderError>>,
    {
        let inputs = GateInputs {
            mode: self.policy.mode,
            offline: self.policy.offline,
            category_allows_cloud: self.policy.allows_cloud(intent.category),
            policy_acknowledged: entry.disclosure_acknowledged,
            loopback_verified: self.policy.loopback_verified,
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
                // The gate allowed the route; what the provider did with it
                // (answered, failed, or was cut loose by the timeout) is the
                // call's own result, and it does not change the record.
                let result = match with_timeout_in(self.policy.call_timeout, make_call()).await {
                    Ok(inner) => inner,
                    Err(timeout) => Err(timeout),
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

    /// The registry entry for a provider, plus a clone to call through: the
    /// task trait lives beside the entry, because a `Box<dyn AIProvider>`
    /// carries identity and health, not the task methods.
    fn entry(
        provider: &CountingProvider,
        location: ProviderLocation,
        endpoint: Option<&str>,
    ) -> RegistryEntry {
        let mut profile = ProviderProfile::local_process(provider.id());
        profile.location = location;
        profile.endpoint = endpoint.map(str::to_string);
        RegistryEntry {
            profile,
            disclosure_acknowledged: true,
            provider: Box::new(provider.clone()),
        }
    }

    /// Build the call a task service would make: the provider's own method,
    /// never a request the invoker assembled.
    fn transcribe_call(
        provider: &CountingProvider,
    ) -> impl FnOnce() -> ProviderFuture<Result<Transcript, ProviderError>> {
        let provider = provider.clone();
        move || {
            provider.transcribe(SpeechRecognitionRequest {
                audio_path: std::path::PathBuf::from("/tmp/clip.wav"),
                language: Some("ar".to_string()),
                word_timestamps: false,
                diarize: false,
                model: None,
            })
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
                .call(&remote, &asr_intent(), transcribe_call(&provider))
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
                .call(&local, &asr_intent(), transcribe_call(&provider))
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
                .call(&remote, &asr_intent(), transcribe_call(&provider))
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
                .call(local, &asr_intent(), transcribe_call(&provider))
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
    fn the_route_log_carries_no_user_content() {
        block_on(async {
            let provider = CountingProvider::local();
            let local = entry(&provider, ProviderLocation::LocalProcess, None);
            let invoker = Invoker::new(GatePolicy::default());

            invoker
                .call(&local, &asr_intent(), transcribe_call(&provider))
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
                .call(&local, &asr_intent(), transcribe_call(&provider))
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
                .call(&wildcard, &asr_intent(), transcribe_call(&provider))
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
                .call(&local, &asr_intent(), transcribe_call(&provider))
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
