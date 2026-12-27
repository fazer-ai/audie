//! A speech model as a [`Transcriber`].

use audie_dictation::decode::ModelTraits;
use audie_speech::{
    Cancel, Runs, SpeechError, SttOptions, TRANSCRIPTION_RATE, Transcriber, TranscriberInfo,
    Transcript,
};
use audie_user_text::UserText;
use transcribe_cpp::{CancelToken, Feature, Model, RunOptions, Session, TimestampKind};

use crate::cancel::follow;
use crate::error::run_outcome;
use crate::language::model_language;

/// Less than this holds no word, and the models refuse the shortest of it.
const SHORTEST: usize = TRANSCRIPTION_RATE as usize / 10;

/// A loaded speech model. Dropping it frees the model.
#[derive(Debug)]
pub struct GgmlTranscriber {
    session: Session,
    info: TranscriberInfo,
    long_form: bool,
}

impl GgmlTranscriber {
    pub(crate) fn new(model: &Model) -> transcribe_cpp::Result<Self> {
        let capabilities = model.capabilities()?;
        Ok(Self {
            session: model.session()?,
            info: TranscriberInfo {
                languages: capabilities.languages,
                detects_language: capabilities.supports_language_detect,
                runs: Runs::OnDevice,
            },
            long_form: model.supports(Feature::LongForm),
        })
    }

    /// What decides whether long audio is cut before it comes here. A model that is `long_form` cuts
    /// it by itself. `streaming` is never set, even for a model that can: a [`Transcriber`] takes
    /// whole audio.
    #[must_use]
    pub fn traits(&self) -> ModelTraits {
        ModelTraits {
            streaming: false,
            long_form: self.long_form,
        }
    }
}

impl Transcriber for GgmlTranscriber {
    fn info(&self) -> TranscriberInfo {
        self.info.clone()
    }

    /// A cancel waits for the step the engine is in. For a model that writes word by word that is
    /// one word. Parakeet takes up to 40 seconds of sound in one step.
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        let language = options
            .language
            .as_deref()
            .map(|asked| {
                model_language(asked, &self.info.languages).ok_or_else(|| {
                    SpeechError::UnsupportedLanguage {
                        language: asked.to_owned(),
                    }
                })
            })
            .transpose()?;
        if cancel.is_cancelled() {
            return Err(SpeechError::Cancelled);
        }
        if pcm.len() < SHORTEST {
            return Ok(Transcript {
                text: UserText::default(),
                language,
            });
        }

        let run = RunOptions {
            language,
            timestamps: TimestampKind::None,
            ..Default::default()
        };
        let token = CancelToken::new();
        self.session.set_cancel_token(&token);
        let ran = follow(cancel, &token, || self.session.run(pcm, &run));
        let heard = run_outcome(ran, cancel.is_cancelled())?;
        Ok(Transcript {
            text: UserText::new(heard.text.trim()),
            language: heard.language.or(run.language),
        })
    }
}
