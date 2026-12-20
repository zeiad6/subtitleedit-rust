//! Headless combined AI workflows.
//!
//! Composes the existing single-stage adapters into ordered pipelines
//! (ASR → translation, OCR → translation, translation → TTS) while keeping every stage on the
//! same gate path as a single call: each stage builds its own `RequestIntent`
//! and runs through the [`Invoker`], so a privacy denial happens before the
//! adapter is resolved and before any request object reaches the provider.
//!
//! # Semantics
//!
//! - Stages run sequentially. An artifact produced by a successful stage is
//!   kept in [`WorkflowResult::stages`] even when a later stage fails.
//! - A stage that fails or is denied stops the pipeline: downstream stages
//!   are not attempted and [`WorkflowResult::stopped_early`] is `true`.
//! - Text inputs to a stage are bounded by [`MAX_WORKFLOW_TEXT_BYTES`]; an
//!   oversized input is refused before the provider is called.
//! - Cancellation is cooperative: dropping the returned future cancels the
//!   in-flight provider call (and skips every later stage); each stage also
//!   inherits the invoker's `call_timeout`.
//!
//! No provider is called until the privacy gate has approved both the profile
//! and the data classes the stage would send.

use std::path::PathBuf;

use crate::invoker::{Invoker, RegistryEntry};
use crate::privacy::{DataClass, PrivacyDenial, RequestIntent, TaskCategory};
use crate::providers::{
    AudioArtifact, OcrRequest, OcrResult, ProviderError, SpeechRecognitionRequest,
    SynthesisRequest, Transcript, TranslationRequest, TranslationResult,
};

/// Largest text input a downstream stage (translation or TTS) accepts.
///
/// The bound is deliberately simple and conservative: a subtitle document
/// handed to one workflow stage is text, not media, and a stage that receives
/// more than this is refused locally rather than sent to a provider.
pub const MAX_WORKFLOW_TEXT_BYTES: usize = 1024 * 1024;

/// One stage of a combined workflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkflowStage {
    /// Transcribe audio into a transcript.
    Asr {
        audio_path: PathBuf,
        language: Option<String>,
    },
    /// Read text from an image.
    Ocr {
        image_path: PathBuf,
        language: Option<String>,
    },
    /// Translate text into a target language.
    Translation {
        text: String,
        target: String,
        source: Option<String>,
    },
    /// Speak text into an audio artifact.
    Tts { text: String, voice: Option<String> },
}

/// What a successful stage produced.
///
/// `Transcript` carries an optional `f32` confidence, so the artifact and the
/// result types below compare with `PartialEq` only.
#[derive(Clone, Debug, PartialEq)]
pub enum StageArtifact {
    Asr(Transcript),
    Ocr(OcrResult),
    Translation(TranslationResult),
    Tts(AudioArtifact),
}

/// Why a stage failed before or during its provider call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageError {
    /// The provider path returned an error (including a timeout).
    Provider(ProviderError),
    /// The stage input exceeded [`MAX_WORKFLOW_TEXT_BYTES`]; the provider was
    /// not called.
    InputTooLarge { bytes: usize, limit: usize },
}

impl std::fmt::Display for StageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider(error) => write!(formatter, "{error}"),
            Self::InputTooLarge { bytes, limit } => {
                write!(
                    formatter,
                    "stage input is {bytes} bytes, over the {limit}-byte limit"
                )
            }
        }
    }
}

impl From<ProviderError> for StageError {
    fn from(error: ProviderError) -> Self {
        Self::Provider(error)
    }
}

/// The outcome of one attempted stage.
///
/// A privacy denial is kept distinct from a provider failure, because the
/// adapter never ran for a denial and the caller may show a different message.
#[derive(Clone, Debug, PartialEq)]
pub enum StageResult {
    Succeeded {
        stage: WorkflowStage,
        artifact: StageArtifact,
    },
    Denied {
        stage: WorkflowStage,
        denial: PrivacyDenial,
    },
    Failed {
        stage: WorkflowStage,
        error: StageError,
    },
}

impl StageResult {
    /// The stage this result belongs to.
    pub fn stage(&self) -> &WorkflowStage {
        match self {
            Self::Succeeded { stage, .. }
            | Self::Denied { stage, .. }
            | Self::Failed { stage, .. } => stage,
        }
    }

    /// The artifact when the stage succeeded.
    pub fn artifact(&self) -> Option<&StageArtifact> {
        match self {
            Self::Succeeded { artifact, .. } => Some(artifact),
            Self::Denied { .. } | Self::Failed { .. } => None,
        }
    }

    /// Whether the stage succeeded.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Succeeded { .. })
    }
}

/// The outcome of a combined workflow.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkflowResult {
    /// Attempted stages, in pipeline order. Units that were never reached are
    /// not represented here; [`Self::stopped_early`] says whether a downstream
    /// stage was skipped.
    pub stages: Vec<StageResult>,
    /// `true` when an earlier stage did not succeed and a later stage was
    /// therefore not attempted.
    pub stopped_early: bool,
}

fn asr_intent() -> RequestIntent {
    RequestIntent {
        category: TaskCategory::SpeechRecognition,
        data_classes: vec![DataClass::Audio],
        explicitly_requested: false,
    }
}

fn ocr_intent() -> RequestIntent {
    RequestIntent {
        category: TaskCategory::Ocr,
        data_classes: vec![DataClass::Image],
        explicitly_requested: false,
    }
}

fn translation_intent() -> RequestIntent {
    // The text may be the user's subtitle text or text derived from OCR.
    RequestIntent {
        category: TaskCategory::Translation,
        data_classes: vec![DataClass::SubtitleText, DataClass::DerivedText],
        explicitly_requested: false,
    }
}

fn tts_intent() -> RequestIntent {
    RequestIntent {
        category: TaskCategory::TextToSpeech,
        data_classes: vec![DataClass::DerivedText],
        explicitly_requested: false,
    }
}

fn check_text_bound(text: &str) -> Result<(), StageError> {
    if text.len() > MAX_WORKFLOW_TEXT_BYTES {
        Err(StageError::InputTooLarge {
            bytes: text.len(),
            limit: MAX_WORKFLOW_TEXT_BYTES,
        })
    } else {
        Ok(())
    }
}

async fn run_asr(
    invoker: &Invoker,
    entry: &RegistryEntry,
    audio_path: PathBuf,
    language: Option<String>,
) -> StageResult {
    let stage = WorkflowStage::Asr {
        audio_path: audio_path.clone(),
        language: language.clone(),
    };
    let request = SpeechRecognitionRequest {
        audio_path,
        language,
        word_timestamps: true,
        diarize: false,
        model: None,
    };
    match invoker.transcribe(entry, &asr_intent(), request).await {
        Ok(transcript) => StageResult::Succeeded {
            stage,
            artifact: StageArtifact::Asr(transcript),
        },
        Err(ProviderError::PrivacyDenied(denial)) => StageResult::Denied { stage, denial },
        Err(error) => StageResult::Failed {
            stage,
            error: error.into(),
        },
    }
}

/// Join the transcript segments into one text block for a downstream stage.
///
/// Segment text is trimmed, empty segments are skipped, and the kept segments
/// are joined with a single space, in transcript order.
fn transcript_text(transcript: &Transcript) -> String {
    transcript
        .segments
        .iter()
        .map(|segment| segment.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

async fn run_ocr(
    invoker: &Invoker,
    entry: &RegistryEntry,
    image_path: PathBuf,
    language: Option<String>,
) -> StageResult {
    let stage = WorkflowStage::Ocr {
        image_path: image_path.clone(),
        language: language.clone(),
    };
    let request = OcrRequest {
        image_path,
        language,
        model: None,
    };
    match invoker.recognize(entry, &ocr_intent(), request).await {
        Ok(result) => StageResult::Succeeded {
            stage,
            artifact: StageArtifact::Ocr(result),
        },
        Err(ProviderError::PrivacyDenied(denial)) => StageResult::Denied { stage, denial },
        Err(error) => StageResult::Failed {
            stage,
            error: error.into(),
        },
    }
}

async fn run_translation(
    invoker: &Invoker,
    entry: &RegistryEntry,
    text: String,
    target: String,
    source: Option<String>,
) -> StageResult {
    let stage = WorkflowStage::Translation {
        text: text.clone(),
        target: target.clone(),
        source: source.clone(),
    };
    if let Err(error) = check_text_bound(&text) {
        return StageResult::Failed { stage, error };
    }
    let request = TranslationRequest {
        text,
        source,
        target,
        model: None,
    };
    match invoker
        .translate(entry, &translation_intent(), request)
        .await
    {
        Ok(result) => StageResult::Succeeded {
            stage,
            artifact: StageArtifact::Translation(result),
        },
        Err(ProviderError::PrivacyDenied(denial)) => StageResult::Denied { stage, denial },
        Err(error) => StageResult::Failed {
            stage,
            error: error.into(),
        },
    }
}

async fn run_tts(
    invoker: &Invoker,
    entry: &RegistryEntry,
    text: String,
    voice: Option<String>,
) -> StageResult {
    let stage = WorkflowStage::Tts {
        text: text.clone(),
        voice: voice.clone(),
    };
    if let Err(error) = check_text_bound(&text) {
        return StageResult::Failed { stage, error };
    }
    let request = SynthesisRequest {
        text,
        voice,
        model: None,
    };
    match invoker.synthesize(entry, &tts_intent(), request).await {
        Ok(artifact) => StageResult::Succeeded {
            stage,
            artifact: StageArtifact::Tts(artifact),
        },
        Err(ProviderError::PrivacyDenied(denial)) => StageResult::Denied { stage, denial },
        Err(error) => StageResult::Failed {
            stage,
            error: error.into(),
        },
    }
}

/// Run ASR followed by translation of the transcript text.
///
/// The translation stage receives the transcript segments joined by single
/// spaces; when ASR is denied or fails, translation is not attempted and
/// `stopped_early` is `true`.
pub async fn asr_translation_pipeline(
    invoker: &Invoker,
    entry: &RegistryEntry,
    audio_path: PathBuf,
    asr_language: Option<String>,
    target: String,
    source: Option<String>,
) -> WorkflowResult {
    let asr = run_asr(invoker, entry, audio_path, asr_language).await;
    let text = match &asr {
        StageResult::Succeeded {
            artifact: StageArtifact::Asr(transcript),
            ..
        } => transcript_text(transcript),
        _ => {
            return WorkflowResult {
                stages: vec![asr],
                stopped_early: true,
            };
        }
    };
    if let Err(error) = check_text_bound(&text) {
        return WorkflowResult {
            stages: vec![
                asr,
                StageResult::Failed {
                    stage: WorkflowStage::Translation {
                        text: text.clone(),
                        target: target.clone(),
                        source: source.clone(),
                    },
                    error,
                },
            ],
            stopped_early: true,
        };
    }

    let translation = run_translation(invoker, entry, text, target, source).await;
    WorkflowResult {
        stages: vec![asr, translation],
        stopped_early: false,
    }
}

/// Run OCR followed by translation of the recognized text.
///
/// The translation stage receives exactly the OCR text; when OCR is denied or
/// fails, translation is not attempted and `stopped_early` is `true`.
pub async fn ocr_translation_pipeline(
    invoker: &Invoker,
    entry: &RegistryEntry,
    image_path: PathBuf,
    ocr_language: Option<String>,
    target: String,
    source: Option<String>,
) -> WorkflowResult {
    let ocr = run_ocr(invoker, entry, image_path, ocr_language).await;
    let text = match &ocr {
        StageResult::Succeeded {
            artifact: StageArtifact::Ocr(result),
            ..
        } => result.text.clone(),
        _ => {
            return WorkflowResult {
                stages: vec![ocr],
                stopped_early: true,
            };
        }
    };

    let translation = run_translation(invoker, entry, text, target, source).await;
    WorkflowResult {
        stages: vec![ocr, translation],
        stopped_early: false,
    }
}

/// Run translation followed by TTS of the translated text.
///
/// The TTS stage receives exactly the translated text; when translation is
/// denied or fails, TTS is not attempted and `stopped_early` is `true`.
pub async fn translation_tts_pipeline(
    invoker: &Invoker,
    entry: &RegistryEntry,
    text: String,
    target: String,
    source: Option<String>,
    voice: Option<String>,
) -> WorkflowResult {
    let translation = run_translation(invoker, entry, text, target, source).await;
    let translated = match &translation {
        StageResult::Succeeded {
            artifact: StageArtifact::Translation(result),
            ..
        } => result.text.clone(),
        _ => {
            return WorkflowResult {
                stages: vec![translation],
                stopped_early: true,
            };
        }
    };

    let tts = run_tts(invoker, entry, translated, voice).await;
    WorkflowResult {
        stages: vec![translation, tts],
        stopped_early: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoker::GatePolicy;
    use crate::privacy::ProviderProfile;
    use crate::providers::{
        AIProvider, HealthCheckOptions, HealthReport, HealthState, LanguagePair, ModelId,
        ModelProvider, NegotiatedCapabilities, OcrProvider, ProviderCapabilities,
        ProviderDescriptor, ProviderFuture, RequestedCapabilities, SpeechRecognitionProvider,
        TextToSpeechProvider, TranscriptSegment, TranslationProvider, VoiceDescriptor,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a current-thread runtime")
            .block_on(future)
    }

    #[derive(Clone)]
    struct RecordingFake {
        descriptor: ProviderDescriptor,
        asr_segments: Vec<TranscriptSegment>,
        ocr_text: String,
        translated_text: String,
        tts_path: PathBuf,
        asr_delay: Duration,
        ocr_delay: Duration,
        translate_delay: Duration,
        asr_fails: bool,
        ocr_fails: bool,
        asr_calls: Arc<AtomicUsize>,
        ocr_calls: Arc<AtomicUsize>,
        translate_calls: Arc<AtomicUsize>,
        tts_calls: Arc<AtomicUsize>,
        translated_inputs: Arc<Mutex<Vec<String>>>,
        tts_inputs: Arc<Mutex<Vec<String>>>,
    }

    impl RecordingFake {
        fn new() -> Self {
            Self {
                descriptor: ProviderDescriptor {
                    id: "workflow-fake".to_string(),
                    display_name: "Workflow Fake".to_string(),
                    location: crate::privacy::ProviderLocation::LocalProcess,
                    endpoint: None,
                    capabilities: ProviderCapabilities {
                        modalities: vec![
                            crate::providers::Modality::Audio,
                            crate::providers::Modality::Image,
                            crate::providers::Modality::Text,
                            crate::providers::Modality::GeneratedAudio,
                        ],
                        ..ProviderCapabilities::default()
                    },
                },
                asr_segments: vec![
                    TranscriptSegment {
                        start_ms: 0,
                        end_ms: 1000,
                        text: " first line ".to_string(),
                        words: vec![],
                    },
                    TranscriptSegment {
                        start_ms: 1000,
                        end_ms: 1500,
                        text: "   ".to_string(),
                        words: vec![],
                    },
                    TranscriptSegment {
                        start_ms: 1500,
                        end_ms: 2500,
                        text: "second line".to_string(),
                        words: vec![],
                    },
                ],
                ocr_text: "مرحبا".to_string(),
                translated_text: "hello".to_string(),
                tts_path: PathBuf::from("/tmp/workflow-fake.wav"),
                asr_delay: Duration::ZERO,
                ocr_delay: Duration::ZERO,
                translate_delay: Duration::ZERO,
                asr_fails: false,
                ocr_fails: false,
                asr_calls: Arc::default(),
                ocr_calls: Arc::default(),
                translate_calls: Arc::default(),
                tts_calls: Arc::default(),
                translated_inputs: Arc::default(),
                tts_inputs: Arc::default(),
            }
        }

        fn translated_inputs(&self) -> Vec<String> {
            self.translated_inputs.lock().expect("lock").clone()
        }

        fn tts_inputs(&self) -> Vec<String> {
            self.tts_inputs.lock().expect("lock").clone()
        }
    }

    impl AIProvider for RecordingFake {
        fn id(&self) -> crate::providers::ProviderId {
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

    impl ModelProvider for RecordingFake {
        fn list_models(&self) -> ProviderFuture<Result<Vec<ModelId>, ProviderError>> {
            Box::pin(async move { Ok(vec!["fake-model".to_string()]) })
        }

        fn resolve_model(&self, id: &ModelId) -> ProviderFuture<Result<ModelId, ProviderError>> {
            let id = id.clone();
            Box::pin(async move { Ok(id) })
        }
    }

    impl SpeechRecognitionProvider for RecordingFake {
        fn transcribe(
            &self,
            request: SpeechRecognitionRequest,
        ) -> ProviderFuture<Result<Transcript, ProviderError>> {
            let calls = Arc::clone(&self.asr_calls);
            let delay = self.asr_delay;
            let fails = self.asr_fails;
            let segments = self.asr_segments.clone();
            let language = request.language;
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                if fails {
                    return Err(ProviderError::Provider {
                        provider: "workflow-fake".to_string(),
                        status: Some(500),
                        message: "asr failed".to_string(),
                    });
                }
                Ok(Transcript {
                    model: "fake-model".to_string(),
                    language,
                    segments,
                    alternatives: vec![],
                    confidence: Some(0.9),
                })
            })
        }
    }

    impl OcrProvider for RecordingFake {
        fn recognize(
            &self,
            _request: OcrRequest,
        ) -> ProviderFuture<Result<OcrResult, ProviderError>> {
            let calls = Arc::clone(&self.ocr_calls);
            let delay = self.ocr_delay;
            let fails = self.ocr_fails;
            let text = self.ocr_text.clone();
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                if fails {
                    return Err(ProviderError::Provider {
                        provider: "workflow-fake".to_string(),
                        status: Some(500),
                        message: "ocr failed".to_string(),
                    });
                }
                Ok(OcrResult {
                    text,
                    model: "fake-model".to_string(),
                    regions: vec![],
                })
            })
        }
    }

    impl TranslationProvider for RecordingFake {
        fn supported_languages(&self) -> ProviderFuture<Result<Vec<LanguagePair>, ProviderError>> {
            Box::pin(async move {
                Ok(vec![LanguagePair {
                    source: "ar".to_string(),
                    target: "en".to_string(),
                }])
            })
        }

        fn translate(
            &self,
            request: TranslationRequest,
        ) -> ProviderFuture<Result<TranslationResult, ProviderError>> {
            let calls = Arc::clone(&self.translate_calls);
            let delay = self.translate_delay;
            let text = self.translated_text.clone();
            let inputs = Arc::clone(&self.translated_inputs);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                inputs.lock().expect("lock").push(request.text);
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                Ok(TranslationResult {
                    text,
                    model: "fake-model".to_string(),
                    detected_source: Some("ar".to_string()),
                })
            })
        }
    }

    impl TextToSpeechProvider for RecordingFake {
        fn list_voices(&self) -> ProviderFuture<Result<Vec<VoiceDescriptor>, ProviderError>> {
            Box::pin(async move {
                Ok(vec![VoiceDescriptor {
                    id: "fake-voice".to_string(),
                    display_name: "Fake Voice".to_string(),
                    language: "en".to_string(),
                }])
            })
        }

        fn synthesize(
            &self,
            request: SynthesisRequest,
        ) -> ProviderFuture<Result<AudioArtifact, ProviderError>> {
            let calls = Arc::clone(&self.tts_calls);
            let path = self.tts_path.clone();
            let inputs = Arc::clone(&self.tts_inputs);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                inputs.lock().expect("lock").push(request.text);
                Ok(AudioArtifact {
                    path,
                    mime_type: "audio/wav".to_string(),
                    duration_ms: Some(1000),
                })
            })
        }
    }

    fn local_entry(fake: &RecordingFake) -> RegistryEntry {
        RegistryEntry::new(
            ProviderProfile::local_process("workflow-local"),
            Box::new(fake.clone()),
        )
        .with_speech(Box::new(fake.clone()))
        .with_ocr(Box::new(fake.clone()))
        .with_translation(Box::new(fake.clone()))
        .with_text_to_speech(Box::new(fake.clone()))
        .acknowledged()
    }

    #[test]
    fn ocr_translation_feeds_ocr_text_into_translation() {
        block_on(async {
            let fake = RecordingFake::new();
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = ocr_translation_pipeline(
                &invoker,
                &entry,
                PathBuf::from("/tmp/frame.png"),
                Some("ar".to_string()),
                "en".to_string(),
                None,
            )
            .await;

            assert!(!result.stopped_early);
            assert_eq!(result.stages.len(), 2);
            assert!(result.stages.iter().all(StageResult::is_success));
            assert_eq!(
                result.stages[0].artifact(),
                Some(&StageArtifact::Ocr(OcrResult {
                    text: "مرحبا".to_string(),
                    model: "fake-model".to_string(),
                    regions: vec![],
                }))
            );
            assert!(matches!(
                result.stages[1].artifact(),
                Some(StageArtifact::Translation(TranslationResult { text, .. })) if text == "hello"
            ));
            assert_eq!(fake.translated_inputs(), vec!["مرحبا".to_string()]);
            assert_eq!(fake.ocr_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.tts_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn translation_tts_feeds_translated_text_into_speech() {
        block_on(async {
            let fake = RecordingFake::new();
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = translation_tts_pipeline(
                &invoker,
                &entry,
                "مرحبا".to_string(),
                "en".to_string(),
                None,
                Some("fake-voice".to_string()),
            )
            .await;

            assert!(!result.stopped_early);
            assert_eq!(result.stages.len(), 2);
            assert!(result.stages.iter().all(StageResult::is_success));
            assert_eq!(fake.translated_inputs(), vec!["مرحبا".to_string()]);
            assert_eq!(fake.tts_inputs(), vec!["hello".to_string()]);
            assert!(matches!(
                result.stages[1].artifact(),
                Some(StageArtifact::Tts(AudioArtifact { path, .. })) if path == &PathBuf::from("/tmp/workflow-fake.wav")
            ));
            assert_eq!(fake.ocr_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn ocr_failure_stops_before_translation() {
        block_on(async {
            let mut fake = RecordingFake::new();
            fake.ocr_fails = true;
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = ocr_translation_pipeline(
                &invoker,
                &entry,
                PathBuf::from("/tmp/frame.png"),
                None,
                "en".to_string(),
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(
                &result.stages[0],
                StageResult::Failed {
                    error: StageError::Provider(ProviderError::Provider { .. }),
                    ..
                }
            ));
            assert_eq!(fake.ocr_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn privacy_denial_on_remote_translation_never_reaches_adapter() {
        block_on(async {
            let fake = RecordingFake::new();
            let remote = RegistryEntry::new(
                ProviderProfile::remote("workflow-remote", "https://api.example.com/v1"),
                Box::new(fake.clone()),
            )
            .with_speech(Box::new(fake.clone()))
            .with_ocr(Box::new(fake.clone()))
            .with_translation(Box::new(fake.clone()))
            .with_text_to_speech(Box::new(fake.clone()))
            .acknowledged();
            let invoker = Invoker::new(GatePolicy::default());

            let result = translation_tts_pipeline(
                &invoker,
                &remote,
                "مرحبا".to_string(),
                "en".to_string(),
                None,
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(&result.stages[0], StageResult::Denied { .. }));
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
            assert_eq!(fake.tts_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn oversized_text_is_rejected_before_the_provider_is_called() {
        block_on(async {
            let fake = RecordingFake::new();
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());
            let oversized = "x".repeat(MAX_WORKFLOW_TEXT_BYTES + 1);

            let result = translation_tts_pipeline(
                &invoker,
                &entry,
                oversized.clone(),
                "en".to_string(),
                None,
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(
                &result.stages[0],
                StageResult::Failed {
                    error: StageError::InputTooLarge { bytes, limit },
                    ..
                } if *bytes == oversized.len() && *limit == MAX_WORKFLOW_TEXT_BYTES
            ));
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn slow_stage_is_bounded_by_the_policy_call_timeout() {
        block_on(async {
            let mut fake = RecordingFake::new();
            fake.translate_delay = Duration::from_millis(200);
            let entry = local_entry(&fake);
            let policy = GatePolicy {
                call_timeout: Duration::from_millis(20),
                ..GatePolicy::default()
            };
            let invoker = Invoker::new(policy);

            let result = translation_tts_pipeline(
                &invoker,
                &entry,
                "مرحبا".to_string(),
                "en".to_string(),
                None,
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(
                &result.stages[0],
                StageResult::Failed {
                    error: StageError::Provider(ProviderError::Timeout),
                    ..
                }
            ));
            assert_eq!(fake.tts_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn dropping_the_pipeline_future_cancels_before_the_downstream_stage() {
        block_on(async {
            let mut fake = RecordingFake::new();
            fake.ocr_delay = Duration::from_millis(200);
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let cancelled = tokio::time::timeout(
                Duration::from_millis(20),
                ocr_translation_pipeline(
                    &invoker,
                    &entry,
                    PathBuf::from("/tmp/frame.png"),
                    None,
                    "en".to_string(),
                    None,
                ),
            )
            .await;

            assert!(
                cancelled.is_err(),
                "the pipeline future should be dropped by timeout"
            );
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
            assert_eq!(fake.tts_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn asr_translation_feeds_transcript_text_into_translation() {
        block_on(async {
            let fake = RecordingFake::new();
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = asr_translation_pipeline(
                &invoker,
                &entry,
                PathBuf::from("/tmp/speech.wav"),
                Some("ar".to_string()),
                "en".to_string(),
                None,
            )
            .await;

            assert!(!result.stopped_early);
            assert_eq!(result.stages.len(), 2);
            assert!(result.stages.iter().all(StageResult::is_success));
            assert!(matches!(
                &result.stages[0].artifact(),
                Some(StageArtifact::Asr(transcript))
                    if transcript.segments.len() == 3
                        && transcript.language.as_deref() == Some("ar")
            ));
            // Segment text is trimmed, blank segments are skipped, and the
            // kept segments are joined with one space.
            assert_eq!(
                fake.translated_inputs(),
                vec!["first line second line".to_string()]
            );
            assert_eq!(fake.asr_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.ocr_calls.load(Ordering::SeqCst), 0);
            assert_eq!(fake.tts_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn asr_failure_stops_before_translation() {
        block_on(async {
            let mut fake = RecordingFake::new();
            fake.asr_fails = true;
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = asr_translation_pipeline(
                &invoker,
                &entry,
                PathBuf::from("/tmp/speech.wav"),
                None,
                "en".to_string(),
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(
                &result.stages[0],
                StageResult::Failed {
                    error: StageError::Provider(ProviderError::Provider { .. }),
                    ..
                }
            ));
            assert_eq!(fake.asr_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn privacy_denial_on_remote_asr_never_reaches_adapter() {
        block_on(async {
            let fake = RecordingFake::new();
            let remote = RegistryEntry::new(
                ProviderProfile::remote("workflow-remote", "https://api.example.com/v1"),
                Box::new(fake.clone()),
            )
            .with_speech(Box::new(fake.clone()))
            .with_translation(Box::new(fake.clone()))
            .acknowledged();
            let invoker = Invoker::new(GatePolicy::default());

            let result = asr_translation_pipeline(
                &invoker,
                &remote,
                PathBuf::from("/tmp/speech.wav"),
                None,
                "en".to_string(),
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 1);
            assert!(matches!(&result.stages[0], StageResult::Denied { .. }));
            assert_eq!(fake.asr_calls.load(Ordering::SeqCst), 0);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn oversized_transcript_is_rejected_before_translation() {
        block_on(async {
            let mut fake = RecordingFake::new();
            fake.asr_segments = vec![TranscriptSegment {
                start_ms: 0,
                end_ms: 1000,
                text: "x".repeat(MAX_WORKFLOW_TEXT_BYTES + 1),
                words: vec![],
            }];
            let entry = local_entry(&fake);
            let invoker = Invoker::new(GatePolicy::default());

            let result = asr_translation_pipeline(
                &invoker,
                &entry,
                PathBuf::from("/tmp/speech.wav"),
                None,
                "en".to_string(),
                None,
            )
            .await;

            assert!(result.stopped_early);
            assert_eq!(result.stages.len(), 2);
            assert!(result.stages[0].is_success());
            assert!(matches!(
                &result.stages[1],
                StageResult::Failed {
                    error: StageError::InputTooLarge { bytes, limit },
                    ..
                } if *bytes == MAX_WORKFLOW_TEXT_BYTES + 1 && *limit == MAX_WORKFLOW_TEXT_BYTES
            ));
            assert_eq!(fake.asr_calls.load(Ordering::SeqCst), 1);
            assert_eq!(fake.translate_calls.load(Ordering::SeqCst), 0);
        });
    }
}
