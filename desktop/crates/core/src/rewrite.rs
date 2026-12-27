//! A step that puts other words in the place of a text, and what happens when it cannot.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};

use audie_contract::AppError;
use audie_speech::{Cancel, SpeechError};
use audie_user_text::UserText;

/// Rewrites a text. It returns soon after it is cancelled.
pub type Rewrite = Arc<dyn Fn(&UserText, &Cancel) -> Result<UserText, NotRewritten> + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRewritten {
    /// The answer for this text was no good. The next one may go well.
    ThisText(AppError),
    /// Nothing will go well until something changes.
    Any(AppError),
}

impl NotRewritten {
    #[must_use]
    pub fn into_cause(self) -> AppError {
        match self {
            Self::ThisText(cause) | Self::Any(cause) => cause,
        }
    }
}

/// What a panic turns into.
impl From<SpeechError> for NotRewritten {
    fn from(error: SpeechError) -> Self {
        Self::Any(AppError::new(error.code()))
    }
}

/// The rewrites of the parts of one reading, made a little ahead of the voice: while a part is
/// spoken, the next one is ready or on its way.
pub(crate) struct Ahead(Option<Receiver<Result<UserText, NotRewritten>>>);

/// What to read in the place of a part.
pub(crate) enum Part {
    Rewritten(UserText),
    AsItIs,
    /// From here on every part is as it is, and the person should know why.
    GaveUp(AppError),
}

impl Ahead {
    pub(crate) fn none() -> Self {
        Self(None)
    }

    pub(crate) fn start(rewrite: Rewrite, parts: Vec<UserText>, cancel: Cancel) -> Self {
        let (done, results) = sync_channel(1);
        let started = std::thread::Builder::new()
            .name("rewriting".to_owned())
            .spawn(move || {
                for part in parts {
                    let result = rewrite(&part, &cancel);
                    let is_last = matches!(result, Err(NotRewritten::Any(_)));
                    // Nobody listens once the reading is over.
                    if cancel.is_cancelled() || done.send(result).is_err() || is_last {
                        return;
                    }
                }
            });
        match started {
            Ok(_) => Self(Some(results)),
            Err(error) => {
                tracing::error!(%error, "no thread to rewrite on");
                Self::none()
            }
        }
    }

    /// The next part, in order.
    pub(crate) fn next(&mut self) -> Part {
        let Some(results) = &self.0 else {
            return Part::AsItIs;
        };
        match results.recv() {
            Ok(Ok(text)) => Part::Rewritten(text),
            Ok(Err(NotRewritten::ThisText(cause))) => {
                tracing::warn!(code = %cause.code, "a part is read as it is");
                Part::AsItIs
            }
            Ok(Err(NotRewritten::Any(cause))) => {
                self.0 = None;
                Part::GaveUp(cause)
            }
            // It panicked, or the person stopped the reading.
            Err(_) => {
                self.0 = None;
                Part::AsItIs
            }
        }
    }
}
