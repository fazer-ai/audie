//! The engine's failures in the words of `audie-speech`.
//!
//! Only the message of an error is kept. Its `Debug` output holds the partial transcript.

use audie_speech::SpeechError;
use transcribe_cpp::{Error, Transcript};

pub(crate) fn load_failed(error: &Error) -> SpeechError {
    match error {
        Error::ModelFileNotFound(_) => SpeechError::ModelMissing,
        other => SpeechError::LoadFailed {
            detail: other.to_string(),
        },
    }
}

/// What a run gave, keeping the text of one the engine cut short: most of what was said is worth
/// more than an error.
pub(crate) fn run_outcome(
    run: Result<Transcript, Error>,
    cancelled: bool,
) -> Result<Transcript, SpeechError> {
    // A cancel can come too late for the engine to see, and still nobody wants the text.
    if cancelled {
        return Err(SpeechError::Cancelled);
    }
    match run {
        Ok(transcript) => Ok(transcript),
        Err(Error::OutputTruncated {
            message,
            partial: Some(partial),
        }) if !partial.text.trim().is_empty() => Ok(cut_short(*partial, &message)),
        Err(Error::OutputRepetition {
            message,
            partial: Some(partial),
        }) if !partial.text.trim().is_empty() => Ok(cut_short(*partial, &message)),
        Err(Error::Aborted { .. }) => Err(SpeechError::Cancelled),
        // A lost GPU leaves nothing in this process that the next run could use.
        Err(error @ Error::Backend(_)) => Err(SpeechError::EngineStopped {
            detail: error.to_string(),
        }),
        Err(error) => Err(SpeechError::Failed {
            detail: error.to_string(),
        }),
    }
}

fn cut_short(partial: Transcript, message: &str) -> Transcript {
    tracing::warn!(message, "the transcript is incomplete");
    partial
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Transcript {
        Transcript {
            text: text.into(),
            ..Default::default()
        }
    }

    fn truncated(text: &str) -> Error {
        Error::OutputTruncated {
            message: "budget".into(),
            partial: Some(Box::new(said(text))),
        }
    }

    #[test]
    fn a_run_cut_short_keeps_its_text() {
        let looped = Error::OutputRepetition {
            message: "loop".into(),
            partial: Some(Box::new(said("bom dia"))),
        };
        for error in [truncated("bom dia"), looped] {
            assert_eq!(run_outcome(Err(error), false).unwrap().text, "bom dia");
        }
    }

    #[test]
    fn a_run_cut_short_with_no_text_is_a_failure_and_not_silence() {
        assert!(matches!(
            run_outcome(Err(truncated(" ")), false),
            Err(SpeechError::Failed { .. })
        ));
    }

    #[test]
    fn a_cancelled_run_gives_no_text_even_when_it_finished() {
        assert_eq!(
            run_outcome(Ok(said("bom dia")), true),
            Err(SpeechError::Cancelled)
        );
        let aborted = Error::Aborted {
            message: "abort".into(),
            partial: Some(Box::new(said("bom"))),
        };
        assert_eq!(
            run_outcome(Err(aborted), false),
            Err(SpeechError::Cancelled)
        );
    }

    #[test]
    fn a_lost_gpu_stops_the_engine() {
        assert!(matches!(
            run_outcome(Err(Error::Backend("device lost".into())), false),
            Err(SpeechError::EngineStopped { .. })
        ));
    }
}
