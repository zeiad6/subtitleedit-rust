//! The router: which candidate is tried, and what a failure means for the
//! next one.
//!
//! `AUDIT/AI_PROVIDER_ARCHITECTURE.md` section 10 fixes both halves. The
//! order is task category, execution mode and category toggle, capability
//! match, health and availability, route order, then the explicit fallback
//! list - and never provider popularity or a hidden quality score. The
//! failure classes of section 10.2 decide whether the same provider is
//! retried, whether the walk moves on, and which failures can never move on
//! at all.
//!
//! The invariants that make a fallback safe are enforced here rather than
//! promised:
//!
//! - **A denial never falls back.** `PrivacyDenied` ends the walk. A refusal
//!   is not a failure to route around; it is the answer.
//! - **A cancellation ends the walk.** The user asked to stop.
//! - **A missing capability moves on only when the next candidate can serve
//!   the request**, which is why the router is handed the request's needed
//!   capabilities and re-checks each candidate against them.
//! - **A local-only mode never promotes a remote candidate into the walk**,
//!   because the gate denies it on the first candidate and the walk is over.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::invoker::{Invoker, RegistryEntry};
use crate::privacy::RequestIntent;
use crate::providers::{
    PROVIDER_CALL_TIMEOUT, ProviderError, RequestedCapabilities, SpeechRecognitionRequest,
    Transcript,
};

/// How a provider failure is classified (design doc section 10.2).
///
/// The classes are the ones the table names; the mapping from a
/// [`ProviderError`] is total and conservative, so an error nobody expected
/// behaves like the strictest class that fits it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureClass {
    /// Connect timeout, temporary DNS failure, connection reset. The same
    /// provider may be retried, bounded and jittered.
    TransportTransient,
    /// HTTP 429 with a retry-after. Retried only when the provider and the
    /// user's policy permit it.
    RateLimited,
    /// 5xx or a readiness failure. At most one bounded retry for idempotent
    /// work.
    ProviderUnavailable,
    /// A missing or invalid key. Never retried on the same provider.
    Authentication,
    /// An exhausted account quota. Never retried on the same provider.
    Quota,
    /// The provider cannot serve this request: unsupported model or
    /// modality, or an input too large.
    Capability,
    /// A malformed body, a refused output, or a truncated result. Not retried
    /// by default.
    InvalidResponse,
    /// The gate refused the candidate. **The walk ends**: a denial is not a
    /// failure to route around.
    PrivacyDenied,
    /// The user cancelled. **The walk ends.**
    UserCancelled,
    /// The provider is not ready, or its model's license does not cover this
    /// use.
    NotReady,
    /// The call outlived its bound.
    Timeout,
    /// Anything else. Treated as the strictest of the move-on classes.
    Unknown,
}

impl FailureClass {
    /// Whether the same provider may be tried again for this failure.
    pub fn retriable_on_same_provider(self) -> bool {
        matches!(
            self,
            FailureClass::TransportTransient
                | FailureClass::RateLimited
                | FailureClass::ProviderUnavailable
        )
    }

    /// Whether the walk may continue to the next candidate.
    pub fn moves_on(self) -> bool {
        !matches!(
            self,
            FailureClass::PrivacyDenied | FailureClass::UserCancelled
        )
    }
}

/// Classify a provider error.
///
/// The mapping is deliberately conservative: an unrecognised failure becomes
/// [`FailureClass::Unknown`], which moves on but is never retried, rather
/// than being optimistically read as transient.
pub fn classify(error: &ProviderError) -> FailureClass {
    match error {
        ProviderError::PrivacyDenied(_) => FailureClass::PrivacyDenied,
        ProviderError::Cancelled => FailureClass::UserCancelled,
        ProviderError::Timeout => FailureClass::Timeout,
        ProviderError::RateLimited => FailureClass::RateLimited,
        ProviderError::CredentialMissing | ProviderError::CredentialUnavailable => {
            FailureClass::Authentication
        }
        ProviderError::ProviderNotReady(_) => FailureClass::NotReady,
        ProviderError::CapabilityMismatch { .. } => FailureClass::Capability,
        ProviderError::InvalidResponse { .. } => FailureClass::InvalidResponse,
        ProviderError::LicenseRestricted { .. } => FailureClass::NotReady,
        ProviderError::Offline => FailureClass::ProviderUnavailable,
        ProviderError::Provider { status, .. } => match status {
            // The specific codes come first: 504 is a gateway timeout, a
            // transport-class failure, even though it also sits in the 5xx
            // band that otherwise means "the provider is unavailable".
            Some(408) | Some(504) => FailureClass::TransportTransient,
            Some(429) => FailureClass::RateLimited,
            Some(401) | Some(403) => FailureClass::Authentication,
            Some(402) => FailureClass::Quota,
            Some(code) if (500..600).contains(code) => FailureClass::ProviderUnavailable,
            _ => FailureClass::Unknown,
        },
    }
}

/// One candidate in the walk, and the state of the attempt so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteAttempt {
    pub provider: String,
    /// The class of the failure that ended this attempt, or `None` when it
    /// succeeded.
    pub failure: Option<FailureClass>,
}

/// What one routed call reports back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteReport {
    /// The candidates tried, in order, with how each attempt ended.
    pub attempts: Vec<RouteAttempt>,
    /// The provider that produced the result, when one did.
    pub succeeded_by: Option<String>,
}

/// The bounds of one walk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouterPolicy {
    /// How many times one provider may be retried for a retriable failure.
    pub max_same_provider_retries: u32,
    /// The base delay before a retry. The actual sleep is jittered between
    /// half and one-and-a-half times this value, so several clients failing
    /// together do not retry in lockstep.
    pub retry_backoff: Duration,
    /// How long one provider call gets before the walk gives up on it.
    pub call_timeout: Duration,
}

impl Default for RouterPolicy {
    fn default() -> Self {
        Self {
            max_same_provider_retries: 1,
            retry_backoff: Duration::from_millis(50),
            call_timeout: PROVIDER_CALL_TIMEOUT,
        }
    }
}

impl RouterPolicy {
    /// The bounded, jittered delay before retry number `attempt`.
    ///
    /// A zero base stays zero, so a test can disable waiting without losing the
    /// bound. Otherwise the delay lands in `[0.5, 1.5] * retry_backoff`. The
    /// entropy is the wall clock mixed with the attempt number; this is jitter
    /// against synchronized retries, not a security secret.
    pub fn retry_delay(&self, attempt: u32) -> Duration {
        if self.retry_backoff.is_zero() {
            return Duration::ZERO;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        let seed = now ^ (u64::from(attempt)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let jitter = splitmix64(seed) % 1001;
        let factor = 0.5 + jitter as f64 / 1000.0;
        self.retry_backoff.mul_f64(factor)
    }
}

/// A small mixing function, so adjacent clock readings do not produce
/// adjacent jitter values.
fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// The router: an ordered walk over candidates for one task.
///
/// The order comes from the caller, which is where the design's selection
/// rules live; the router's job is what happens *between* candidates - the
/// retries a class permits, the classes that end the walk, and the report
/// that says who answered.
pub struct Router {
    policy: RouterPolicy,
}

impl Router {
    pub fn new(policy: RouterPolicy) -> Self {
        Self { policy }
    }

    pub fn policy(&self) -> &RouterPolicy {
        &self.policy
    }

    /// Walk the candidates for one transcription.
    ///
    /// `order` is the caller's candidate order, already filtered by task
    /// category and mode: the router does not re-derive it, and it does not
    /// add a candidate the order does not name.
    pub async fn transcribe(
        &self,
        invoker: &Invoker,
        order: &[&RegistryEntry],
        intent: &RequestIntent,
        request: &SpeechRecognitionRequest,
        needed: &RequestedCapabilities,
    ) -> Result<(Transcript, RouteReport), ProviderError> {
        let mut attempts = Vec::new();
        let mut last_error = ProviderError::ProviderNotReady("no candidate was offered".into());

        for entry in order {
            let id = entry.profile.id.clone();

            // A candidate that cannot serve the request is skipped before the
            // gate, so a capability gap does not read as a denial. Negotiation
            // is a provider call too, so it carries the same timeout: a provider
            // that stalls here must not stall the whole walk.
            let negotiation = tokio::time::timeout(
                self.policy.call_timeout,
                entry.provider.negotiate_capabilities(needed),
            )
            .await;
            match negotiation {
                Err(_) => {
                    attempts.push(RouteAttempt {
                        provider: id.clone(),
                        failure: Some(FailureClass::Timeout),
                    });
                    continue;
                }
                Ok(Ok(capabilities)) if capabilities.satisfies(needed) => {}
                Ok(Ok(_)) => {
                    attempts.push(RouteAttempt {
                        provider: id.clone(),
                        failure: Some(FailureClass::Capability),
                    });
                    continue;
                }
                Ok(Err(error)) => {
                    let class = classify(&error);
                    attempts.push(RouteAttempt {
                        provider: id.clone(),
                        failure: Some(class),
                    });
                    if !class.moves_on() {
                        return Err(error);
                    }
                    continue;
                }
            }

            // The gate runs before anything else: the invoker's typed method
            // authorizes the candidate and only then asks for its adapter.
            // Checking the adapter first would let a capability gap preempt a
            // privacy denial, which is the wrong way round - a refusal is the
            // answer, not a reason to keep looking.
            let mut tries = 0;
            loop {
                let result = tokio::time::timeout(
                    self.policy.call_timeout,
                    invoker.transcribe(entry, intent, request.clone()),
                )
                .await
                .unwrap_or(Err(ProviderError::Timeout));

                match result {
                    Ok(transcript) => {
                        // One attempt is one call: a retried provider that
                        // finally answers records the failures it had first.
                        attempts.push(RouteAttempt {
                            provider: id.clone(),
                            failure: None,
                        });
                        let report = RouteReport {
                            attempts,
                            succeeded_by: Some(id),
                        };
                        return Ok((transcript, report));
                    }
                    Err(error) => {
                        let class = classify(&error);
                        attempts.push(RouteAttempt {
                            provider: id.clone(),
                            failure: Some(class),
                        });
                        tries += 1;
                        let may_retry = class.retriable_on_same_provider()
                            && tries <= self.policy.max_same_provider_retries;
                        if may_retry {
                            tokio::time::sleep(self.policy.retry_delay(tries)).await;
                            continue;
                        }
                        if !class.moves_on() {
                            return Err(error);
                        }
                        last_error = error;
                        break;
                    }
                }
            }
        }

        Err(last_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoker::{GatePolicy, Invoker, RegistryEntry};
    use crate::privacy::{
        DataClass, ExecutionMode, ProviderLocation, ProviderProfile, TaskCategory,
    };
    use crate::providers::{
        AIProvider, HealthCheckOptions, HealthReport, HealthState, Modality, ModelProvider,
        NegotiatedCapabilities, ProviderCapabilities, ProviderDescriptor, ProviderFuture,
        RequestedCapabilities, SpeechRecognitionProvider, SpeechRecognitionRequest, Transcript,
        TranscriptSegment,
    };
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    /// A runtime whose clock advances only when every task is waiting, so a
    /// timeout test does not spend the stalled time.
    fn block_on_paused<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .expect("a paused current-thread runtime")
            .block_on(future)
    }

    /// A provider whose transcription fails a fixed number of times, so the
    /// retry-and-move-on behaviour can be observed.
    #[derive(Clone)]
    struct FlakyProvider {
        descriptor: ProviderDescriptor,
        failures_left: Arc<AtomicUsize>,
        calls: Arc<AtomicUsize>,
        /// The error every failing call returns.
        failure: ProviderError,
        /// How long negotiation stalls before answering, when set.
        negotiation_stall: Option<Duration>,
        /// How long transcription stalls before answering, when set.
        transcription_stall: Option<Duration>,
    }

    impl FlakyProvider {
        fn new(id: &str, failure: ProviderError, failures: usize) -> Self {
            Self {
                descriptor: ProviderDescriptor {
                    id: id.to_string(),
                    display_name: id.to_string(),
                    location: ProviderLocation::LocalProcess,
                    endpoint: None,
                    capabilities: ProviderCapabilities {
                        modalities: vec![Modality::Audio, Modality::Text],
                        streaming: false,
                        tool_calling: false,
                        structured_output: false,
                        context_limit: Some(4096),
                        max_input_bytes: None,
                        languages: vec!["ar".to_string()],
                    },
                },
                failures_left: Arc::new(AtomicUsize::new(failures)),
                calls: Arc::new(AtomicUsize::new(0)),
                failure,
                negotiation_stall: None,
                transcription_stall: None,
            }
        }

        /// Make negotiation sleep this long before answering.
        fn with_negotiation_stall(mut self, delay: Duration) -> Self {
            self.negotiation_stall = Some(delay);
            self
        }

        /// Make transcription sleep this long before answering.
        fn with_transcription_stall(mut self, delay: Duration) -> Self {
            self.transcription_stall = Some(delay);
            self
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl AIProvider for FlakyProvider {
        fn id(&self) -> String {
            self.descriptor.id.clone()
        }

        fn descriptor(&self) -> &ProviderDescriptor {
            &self.descriptor
        }

        fn negotiate_capabilities(
            &self,
            requested: &RequestedCapabilities,
        ) -> ProviderFuture<Result<NegotiatedCapabilities, ProviderError>> {
            let capabilities = self.descriptor.capabilities.clone();
            let requested = requested.clone();
            let stall = self.negotiation_stall;
            Box::pin(async move {
                if let Some(delay) = stall {
                    tokio::time::sleep(delay).await;
                }
                let unavailable: Vec<String> = requested
                    .modalities
                    .iter()
                    .filter(|modality| !capabilities.modalities.contains(modality))
                    .map(|modality| format!("modality {modality:?}"))
                    .collect();
                Ok(NegotiatedCapabilities {
                    modalities: capabilities.modalities,
                    streaming: capabilities.streaming,
                    structured_output: capabilities.structured_output,
                    languages: capabilities.languages,
                    context_limit: capabilities.context_limit,
                    max_input_bytes: capabilities.max_input_bytes,
                    unavailable,
                })
            })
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

    impl ModelProvider for FlakyProvider {
        fn list_models(&self) -> ProviderFuture<Result<Vec<String>, ProviderError>> {
            Box::pin(async move { Ok(vec!["tiny".to_string()]) })
        }

        fn resolve_model(&self, id: &String) -> ProviderFuture<Result<String, ProviderError>> {
            let id = id.clone();
            Box::pin(async move { Ok(id) })
        }
    }

    impl SpeechRecognitionProvider for FlakyProvider {
        fn transcribe(
            &self,
            _request: SpeechRecognitionRequest,
        ) -> ProviderFuture<Result<Transcript, ProviderError>> {
            let calls = Arc::clone(&self.calls);
            let failures_left = Arc::clone(&self.failures_left);
            let failure = self.failure.clone();
            let stall = self.transcription_stall;
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if let Some(delay) = stall {
                    tokio::time::sleep(delay).await;
                }
                if failures_left.fetch_sub(1, Ordering::SeqCst) > 0 {
                    return Err(failure);
                }
                Ok(Transcript {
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
                })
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

    fn asr_request() -> SpeechRecognitionRequest {
        SpeechRecognitionRequest {
            audio_path: PathBuf::from("/tmp/clip.wav"),
            language: Some("ar".to_string()),
            word_timestamps: false,
            diarize: false,
            model: None,
        }
    }

    fn asr_needed() -> RequestedCapabilities {
        RequestedCapabilities {
            modalities: vec![Modality::Audio],
            streaming: false,
            structured_output: false,
            languages: vec!["ar".to_string()],
            context_needed: None,
        }
    }

    /// The registry entry for a candidate, from a clone: the entry owns its
    /// provider, and the test keeps its own to call through and to count.
    fn entry_for(provider: &FlakyProvider) -> RegistryEntry {
        let mut profile = ProviderProfile::local_process(provider.id());
        profile.approved_data_classes = vec![DataClass::Audio, DataClass::SubtitleText];
        RegistryEntry::new(profile, Box::new(provider.clone()))
            .with_speech(Box::new(provider.clone()))
            .acknowledged()
    }

    #[test]
    fn a_transient_failure_is_retried_on_the_same_provider_and_the_retry_answers() {
        block_on(async {
            // One 503, then success on the retry: the walk never reaches the
            // second candidate, and the report shows both calls.
            let first = FlakyProvider::new(
                "first",
                ProviderError::Provider {
                    provider: "first".into(),
                    status: Some(503),
                    message: "unavailable".into(),
                },
                1,
            );
            let second = FlakyProvider::new("second", ProviderError::Timeout, 0);
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(RouterPolicy::default());
            let order = [&entry_for(&first), &entry_for(&second)];

            let (transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the retry answers");

            assert_eq!(transcript.segments[0].text, "مرحبا");
            assert_eq!(first.calls(), 2, "one retry on the same provider");
            assert_eq!(second.calls(), 0, "the move-on never happened");
            assert_eq!(
                report.attempts,
                vec![
                    RouteAttempt {
                        provider: "first".into(),
                        failure: Some(FailureClass::ProviderUnavailable),
                    },
                    RouteAttempt {
                        provider: "first".into(),
                        failure: None,
                    },
                ],
                "one attempt is one call, not one provider"
            );
            assert_eq!(report.succeeded_by.as_deref(), Some("first"));
        });
    }

    #[test]
    fn an_exhausted_retry_budget_moves_the_walk_on() {
        block_on(async {
            // Two 503s against a budget of one retry: the walk moves on.
            let first = FlakyProvider::new(
                "first",
                ProviderError::Provider {
                    provider: "first".into(),
                    status: Some(503),
                    message: "unavailable".into(),
                },
                2,
            );
            let second = FlakyProvider::new("second", ProviderError::Timeout, 0);
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(RouterPolicy::default());
            let order = [&entry_for(&first), &entry_for(&second)];

            let (transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the second candidate answers");

            assert_eq!(transcript.segments[0].text, "مرحبا");
            assert_eq!(first.calls(), 2, "one attempt plus one retry");
            assert_eq!(second.calls(), 1);
            assert_eq!(report.succeeded_by.as_deref(), Some("second"));
        });
    }

    #[test]
    fn a_privacy_denial_ends_the_walk_and_never_falls_back() {
        block_on(async {
            // A remote candidate under local-only mode is denied; a healthy
            // local candidate behind it must not be tried.
            let denied = FlakyProvider::new(
                "remote",
                ProviderError::ProviderNotReady("never reached".into()),
                0,
            );
            let local = FlakyProvider::new("local", ProviderError::Timeout, 0);
            let policy = GatePolicy {
                mode: ExecutionMode::LocalOnly,
                ..GatePolicy::default()
            };
            let invoker = Invoker::new(policy);
            let router = Router::new(RouterPolicy::default());

            let denied_entry = RegistryEntry::new(
                ProviderProfile::remote("remote", "https://api.example.com/v1"),
                Box::new(denied.clone()),
            )
            .acknowledged();
            let local_entry = entry_for(&local);
            let order = [&denied_entry, &local_entry];

            let error = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .unwrap_err();

            assert_eq!(
                error,
                ProviderError::PrivacyDenied(crate::privacy::PrivacyDenial::ModeForbidsRemote {
                    mode: ExecutionMode::LocalOnly,
                    destination: "remote api.example.com".to_string(),
                })
            );
            assert_eq!(denied.calls(), 0);
            assert_eq!(local.calls(), 0, "the walk ended at the denial");
        });
    }

    #[test]
    fn a_capability_gap_skips_the_candidate_without_a_call() {
        block_on(async {
            // The first candidate declares no Arabic, so the walk skips it
            // before the gate and the second answers.
            let mut gap = FlakyProvider::new("gap", ProviderError::Timeout, 0);
            gap.descriptor.capabilities.languages = vec!["en".to_string()];
            let arabic = FlakyProvider::new("arabic", ProviderError::Timeout, 0);

            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(RouterPolicy::default());
            let order = [&entry_for(&gap), &entry_for(&arabic)];

            let (_transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the Arabic candidate answers");

            assert_eq!(gap.calls(), 0, "a capability gap is not a call");
            assert_eq!(arabic.calls(), 1);
            assert_eq!(
                report.attempts[0].failure,
                Some(FailureClass::Capability),
                "the skip is recorded as a capability failure"
            );
        });
    }

    #[test]
    fn an_authentication_failure_moves_on_without_a_retry() {
        block_on(async {
            let locked = FlakyProvider::new("locked", ProviderError::CredentialMissing, usize::MAX);
            let open = FlakyProvider::new("open", ProviderError::Timeout, 0);
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(RouterPolicy::default());
            let order = [&entry_for(&locked), &entry_for(&open)];

            let (_transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the next candidate answers");

            assert_eq!(
                locked.calls(),
                1,
                "an authentication failure is not retried"
            );
            assert_eq!(
                report.attempts[0].failure,
                Some(FailureClass::Authentication)
            );
        });
    }

    #[test]
    fn a_retry_budget_is_spent_once_then_the_walk_moves_on() {
        block_on(async {
            let always = FlakyProvider::new(
                "always",
                ProviderError::Provider {
                    provider: "always".into(),
                    status: Some(500),
                    message: "boom".into(),
                },
                99,
            );
            let next = FlakyProvider::new("next", ProviderError::Timeout, 0);
            let policy = RouterPolicy {
                max_same_provider_retries: 2,
                retry_backoff: Duration::from_millis(1),
                call_timeout: Duration::from_secs(5),
            };
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(policy);
            let order = [&entry_for(&always), &entry_for(&next)];

            router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the next candidate answers");

            // One initial attempt plus two retries.
            assert_eq!(always.calls(), 3);
        });
    }

    #[test]
    fn an_empty_walk_reports_that_nothing_was_offered() {
        block_on(async {
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(RouterPolicy::default());
            let order: [&RegistryEntry; 0] = [];

            let error = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .unwrap_err();

            let message = match &error {
                ProviderError::ProviderNotReady(message) => message.clone(),
                other => panic!("expected not-ready, got {other:?}"),
            };
            assert!(
                message.contains("no candidate"),
                "an empty order is a not-ready, not a panic: {message}"
            );
        });
    }

    #[test]
    fn every_failure_class_says_whether_the_walk_continues() {
        assert!(FailureClass::TransportTransient.moves_on());
        assert!(FailureClass::Capability.moves_on());
        assert!(FailureClass::Unknown.moves_on());
        // The two that end the walk.
        assert!(!FailureClass::PrivacyDenied.moves_on());
        assert!(!FailureClass::UserCancelled.moves_on());

        // And which are retried where they happened.
        assert!(FailureClass::TransportTransient.retriable_on_same_provider());
        assert!(!FailureClass::Capability.retriable_on_same_provider());
        assert!(!FailureClass::Authentication.retriable_on_same_provider());
    }

    #[test]
    fn a_status_code_maps_to_its_class() {
        let error = |status: u16| ProviderError::Provider {
            provider: "p".into(),
            status: Some(status),
            message: "m".into(),
        };
        assert_eq!(classify(&error(503)), FailureClass::ProviderUnavailable);
        assert_eq!(classify(&error(429)), FailureClass::RateLimited);
        assert_eq!(classify(&error(401)), FailureClass::Authentication);
        assert_eq!(classify(&error(402)), FailureClass::Quota);
        assert_eq!(classify(&error(504)), FailureClass::TransportTransient);
        assert_eq!(classify(&error(418)), FailureClass::Unknown);
    }

    #[test]
    fn a_retry_delay_is_jittered_within_the_documented_bound() {
        let policy = RouterPolicy {
            retry_backoff: Duration::from_millis(100),
            ..RouterPolicy::default()
        };
        for attempt in 0..32 {
            let delay = policy.retry_delay(attempt);
            assert!(
                delay >= Duration::from_millis(50),
                "attempt {attempt} waited {delay:?}, below half the base"
            );
            assert!(
                delay <= Duration::from_millis(150),
                "attempt {attempt} waited {delay:?}, above one-and-a-half times the base"
            );
        }

        let immediate = RouterPolicy {
            retry_backoff: Duration::ZERO,
            ..RouterPolicy::default()
        };
        assert_eq!(
            immediate.retry_delay(7),
            Duration::ZERO,
            "a zero base disables waiting without breaking the bound"
        );
    }

    #[test]
    fn a_stalled_negotiation_is_timed_out_and_the_walk_moves_on() {
        block_on_paused(async {
            let slow = FlakyProvider::new("slow", ProviderError::Timeout, 0)
                .with_negotiation_stall(Duration::from_secs(30));
            let fast = FlakyProvider::new("fast", ProviderError::Timeout, 0);
            let policy = RouterPolicy {
                retry_backoff: Duration::ZERO,
                call_timeout: Duration::from_secs(2),
                ..RouterPolicy::default()
            };
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(policy);
            let order = [&entry_for(&slow), &entry_for(&fast)];

            let (transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the second candidate answers");

            assert_eq!(transcript.segments[0].text, "مرحبا");
            assert_eq!(slow.calls(), 0, "the stalled candidate was never called");
            assert_eq!(fast.calls(), 1);
            assert_eq!(
                report.attempts,
                vec![
                    RouteAttempt {
                        provider: "slow".into(),
                        failure: Some(FailureClass::Timeout),
                    },
                    RouteAttempt {
                        provider: "fast".into(),
                        failure: None,
                    },
                ],
                "a stalled negotiation is recorded and skipped"
            );
        });
    }

    #[test]
    fn a_stalled_call_is_timed_out_and_not_retried() {
        block_on_paused(async {
            let slow = FlakyProvider::new("slow", ProviderError::Timeout, 0)
                .with_transcription_stall(Duration::from_secs(30));
            let fast = FlakyProvider::new("fast", ProviderError::Timeout, 0);
            let policy = RouterPolicy {
                retry_backoff: Duration::ZERO,
                call_timeout: Duration::from_secs(2),
                ..RouterPolicy::default()
            };
            let invoker = Invoker::new(GatePolicy::default());
            let router = Router::new(policy);
            let order = [&entry_for(&slow), &entry_for(&fast)];

            let (transcript, report) = router
                .transcribe(
                    &invoker,
                    &order,
                    &asr_intent(),
                    &asr_request(),
                    &asr_needed(),
                )
                .await
                .expect("the second candidate answers");

            assert_eq!(transcript.segments[0].text, "مرحبا");
            assert_eq!(
                slow.calls(),
                1,
                "a timeout is not retried on the same provider"
            );
            assert_eq!(fast.calls(), 1);
            assert_eq!(
                report.attempts,
                vec![
                    RouteAttempt {
                        provider: "slow".into(),
                        failure: Some(FailureClass::Timeout),
                    },
                    RouteAttempt {
                        provider: "fast".into(),
                        failure: None,
                    },
                ]
            );
        });
    }
}
