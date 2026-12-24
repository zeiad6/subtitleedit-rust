//! Combined AI workspace: one panel sequences speech transcription, image
//! OCR, translation and speech synthesis over the open document.
//!
//! The state machine here is pure so the stage order and the text checks can
//! be tested without a window. The desktop shell owns the background tasks and
//! calls [`Sequence`] only after a stage's own validator accepted its inputs.

use crate::speech;

/// Where a workspace run gets its cues from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The document as it is now.
    Document,
    /// Speech transcription over an audio or video file.
    Speech,
    /// OCR over a subtitle image.
    Ocr,
}

impl Source {
    /// The catalogue key naming this source.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Document => "workspace.source.document",
            Self::Speech => "workspace.source.speech",
            Self::Ocr => "workspace.source.ocr",
        }
    }
}

/// One stage of a workspace run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Transcribe an audio or video file with whisper.cpp.
    Transcribe,
    /// Recognize text in an image with Tesseract.
    Recognize,
    /// Translate the document with the gated AI provider.
    Translate,
    /// Speak the document text into a WAV file.
    Synthesize,
}

impl Stage {
    /// The catalogue key naming this stage.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Transcribe => "workspace.stage.asr",
            Self::Recognize => "workspace.stage.ocr",
            Self::Translate => "workspace.stage.translate",
            Self::Synthesize => "workspace.stage.tts",
        }
    }
}

/// The user's choices in the workspace panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Where the cues start.
    pub source: Source,
    /// Translate after the source stage.
    pub translate: bool,
    /// Synthesize speech after translation (or after the source stage).
    pub tts: bool,
}

impl Plan {
    /// The stages in the order they run.
    ///
    /// A speech or image source always produces the document cues first; the
    /// document source leaves the open document untouched.
    pub fn stages(self) -> Vec<Stage> {
        let mut stages = Vec::new();
        match self.source {
            Source::Document => {}
            Source::Speech => stages.push(Stage::Transcribe),
            Source::Ocr => stages.push(Stage::Recognize),
        }
        if self.translate {
            stages.push(Stage::Translate);
        }
        if self.tts {
            stages.push(Stage::Synthesize);
        }
        stages
    }

    /// Refuse a plan that would start no stage at all.
    pub fn validate(self) -> Result<(), PlanError> {
        if self.stages().is_empty() {
            Err(PlanError::NothingToDo)
        } else {
            Ok(())
        }
    }
}

/// Why a plan cannot start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// A document source with neither translation nor synthesis selected.
    NothingToDo,
}

impl PlanError {
    /// The catalogue key naming this refusal.
    pub fn message_key(self) -> &'static str {
        match self {
            Self::NothingToDo => "workspace.nothing_to_do",
        }
    }
}

/// A validated plan and the cursor of the stage being run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    stages: Vec<Stage>,
    next: usize,
}

impl Sequence {
    /// Build a sequence, refusing a plan with no stages.
    pub fn new(plan: Plan) -> Result<Self, PlanError> {
        plan.validate()?;
        Ok(Self {
            stages: plan.stages(),
            next: 0,
        })
    }

    /// The stage currently running, or `None` when the sequence is done.
    pub fn current(&self) -> Option<Stage> {
        self.stages.get(self.next).copied()
    }

    /// The stages not yet started, including the current one.
    pub fn remaining(&self) -> &[Stage] {
        self.stages.get(self.next..).unwrap_or(&[])
    }

    /// Move past the stage that just succeeded and return the next one.
    pub fn advance(&mut self) -> Option<Stage> {
        if self.next < self.stages.len() {
            self.next += 1;
        }
        self.current()
    }
}

/// Why the document text cannot be synthesized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthesisTextError {
    /// Every cue is empty.
    Empty,
    /// The document holds more than the synthesis limit.
    TooLong {
        /// The trimmed character count.
        chars: usize,
        /// The configured limit.
        limit: usize,
    },
}

/// Build a subtitle from timed cue text, numbering paragraphs from one.
pub fn subtitle_from_cues(cues: &[(String, f64, f64)]) -> core::Subtitle {
    let mut subtitle = core::Subtitle::empty();
    for (index, (text, start_ms, end_ms)) in cues.iter().enumerate() {
        subtitle.add_paragraph(core::Paragraph::new(
            index as i32 + 1,
            text.clone(),
            core::TimeCode::new(*start_ms),
            core::TimeCode::new(*end_ms),
        ));
    }
    subtitle
}

/// The text a synthesis stage speaks: every non-empty cue, one per line.
pub fn synthesis_text(subtitle: &core::Subtitle) -> String {
    subtitle
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Check the document text against the synthesis contract's text rules.
pub fn check_synthesis_text(text: &str) -> Result<(), SynthesisTextError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(SynthesisTextError::Empty);
    }
    let chars = trimmed.chars().count();
    if chars > speech::MAX_SYNTH_CHARS {
        return Err(SynthesisTextError::TooLong {
            chars,
            limit: speech::MAX_SYNTH_CHARS,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(text: &str, start: f64, end: f64) -> (String, f64, f64) {
        (text.to_string(), start, end)
    }

    #[test]
    fn document_source_runs_only_the_selected_post_steps() {
        let translate = Plan {
            source: Source::Document,
            translate: true,
            tts: false,
        };
        assert_eq!(translate.stages(), vec![Stage::Translate]);
        let both = Plan {
            source: Source::Document,
            translate: true,
            tts: true,
        };
        assert_eq!(both.stages(), vec![Stage::Translate, Stage::Synthesize]);
        let tts_only = Plan {
            source: Source::Document,
            translate: false,
            tts: true,
        };
        assert_eq!(tts_only.stages(), vec![Stage::Synthesize]);
    }

    #[test]
    fn source_stage_runs_before_translation_and_synthesis() {
        let speech = Plan {
            source: Source::Speech,
            translate: true,
            tts: true,
        };
        assert_eq!(
            speech.stages(),
            vec![Stage::Transcribe, Stage::Translate, Stage::Synthesize]
        );
        let ocr = Plan {
            source: Source::Ocr,
            translate: true,
            tts: false,
        };
        assert_eq!(ocr.stages(), vec![Stage::Recognize, Stage::Translate]);
    }

    #[test]
    fn an_empty_plan_is_refused() {
        let empty = Plan {
            source: Source::Document,
            translate: false,
            tts: false,
        };
        assert_eq!(empty.validate(), Err(PlanError::NothingToDo));
        assert_eq!(Sequence::new(empty), Err(PlanError::NothingToDo));
        assert_eq!(
            PlanError::NothingToDo.message_key(),
            "workspace.nothing_to_do"
        );
    }

    #[test]
    fn sequence_advances_once_through_each_stage_and_stops() {
        let plan = Plan {
            source: Source::Ocr,
            translate: true,
            tts: true,
        };
        let mut sequence = Sequence::new(plan).expect("a valid plan");
        assert_eq!(sequence.remaining().len(), 3);
        assert_eq!(sequence.current(), Some(Stage::Recognize));
        assert_eq!(sequence.advance(), Some(Stage::Translate));
        assert_eq!(sequence.advance(), Some(Stage::Synthesize));
        assert_eq!(sequence.remaining(), &[Stage::Synthesize]);
        assert_eq!(sequence.advance(), None);
        assert!(sequence.remaining().is_empty());
        assert_eq!(sequence.advance(), None);
    }

    #[test]
    fn source_cycle_visits_document_speech_and_ocr() {
        assert_eq!(Source::Document.label_key(), "workspace.source.document");
        assert_eq!(Source::Speech.label_key(), "workspace.source.speech");
        assert_eq!(Source::Ocr.label_key(), "workspace.source.ocr");
        assert_eq!(Stage::Transcribe.label_key(), "workspace.stage.asr");
        assert_eq!(Stage::Recognize.label_key(), "workspace.stage.ocr");
        assert_eq!(Stage::Translate.label_key(), "workspace.stage.translate");
        assert_eq!(Stage::Synthesize.label_key(), "workspace.stage.tts");
    }

    #[test]
    fn subtitle_from_cues_numbers_and_times_paragraphs() {
        let cues = vec![cue("one", 0.0, 1000.0), cue("two", 1000.0, 2500.0)];
        let subtitle = subtitle_from_cues(&cues);
        assert_eq!(subtitle.paragraphs.len(), 2);
        assert_eq!(subtitle.paragraphs[0].number, 1);
        assert_eq!(subtitle.paragraphs[0].text, "one");
        assert_eq!(subtitle.paragraphs[0].start_time.total_milliseconds(), 0.0);
        assert_eq!(subtitle.paragraphs[0].end_time.total_milliseconds(), 1000.0);
        assert_eq!(subtitle.paragraphs[1].number, 2);
        assert_eq!(
            subtitle.paragraphs[1].start_time.total_milliseconds(),
            1000.0
        );
        assert_eq!(subtitle.paragraphs[1].end_time.total_milliseconds(), 2500.0);
    }

    #[test]
    fn synthesis_text_joins_non_empty_cues() {
        let cues = vec![
            cue("  first  ", 0.0, 1000.0),
            cue("   ", 1000.0, 2000.0),
            cue("second", 2000.0, 3000.0),
        ];
        let subtitle = subtitle_from_cues(&cues);
        assert_eq!(synthesis_text(&subtitle), "first\nsecond");
    }

    #[test]
    fn synthesis_text_check_refuses_empty_and_over_limit() {
        assert_eq!(
            check_synthesis_text("   \n "),
            Err(SynthesisTextError::Empty)
        );
        assert_eq!(check_synthesis_text("hello"), Ok(()));
        let limit = speech::MAX_SYNTH_CHARS;
        let exact = "a".repeat(limit);
        assert_eq!(check_synthesis_text(&exact), Ok(()));
        let over = "a".repeat(limit + 1);
        assert_eq!(
            check_synthesis_text(&over),
            Err(SynthesisTextError::TooLong {
                chars: limit + 1,
                limit,
            })
        );
    }
}
