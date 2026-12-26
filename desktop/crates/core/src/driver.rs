use std::sync::mpsc::Sender;
use std::time::Instant;

use audie_contract::{AppError, Notice};
use audie_session::{DictationEffect, Event, ReadingEffect, RunId};

use crate::coordinator::Message;

/// Runs the dictation side: microphone, transcription and typing the text.
///
/// Called on the session thread, so a call must return at once. Effects of one run arrive in order,
/// and stopping something that already ended is a no-op.
pub trait DictationDriver: Send {
    fn run(&mut self, effect: DictationEffect);
}

/// Runs the reading side: the selection, the voice, the sound and the highlight. The same rules.
pub trait ReadingDriver: Send {
    fn run(&mut self, effect: ReadingEffect);
}

/// Stands in while dictation is off. The session never asks it for anything then, which is how a
/// person who only reads is never asked for the microphone.
#[derive(Debug, Default)]
pub struct NoDictation;

impl DictationDriver for NoDictation {
    fn run(&mut self, effect: DictationEffect) {
        tracing::error!(?effect, "a dictation effect with dictation off");
    }
}

/// How a driver answers. Cheap to clone, and safe to use from any thread.
#[derive(Debug, Clone)]
pub struct Reporter {
    to_session: Sender<Message>,
}

impl Reporter {
    pub(crate) fn new(to_session: Sender<Message>) -> Self {
        Self { to_session }
    }

    /// Reports something that has just happened.
    pub fn report(&self, event: Event) {
        self.send(Message::Event {
            event,
            at: Instant::now(),
            cause: None,
        });
    }

    /// Reports a failure with its cause, which the UI shows next to the notice.
    pub fn fail(&self, event: Event, cause: AppError) {
        self.send(Message::Event {
            event,
            at: Instant::now(),
            cause: Some(cause),
        });
    }

    /// Tells the person about something that stopped nothing.
    pub fn notice(&self, code: &str, cause: AppError) {
        self.send(Message::Notice(Notice {
            code: code.to_owned(),
            error: Some(cause),
        }));
    }

    pub fn recording_failed(&self, run: RunId, cause: AppError) {
        self.fail(Event::RecordingFailed(run), cause);
    }

    pub fn transcript_failed(&self, run: RunId, cause: AppError) {
        self.fail(Event::TranscriptFailed(run), cause);
    }

    pub fn insert_failed(&self, run: RunId, cause: AppError) {
        self.fail(Event::InsertFailed(run), cause);
    }

    pub fn speech_failed(&self, run: RunId, cause: AppError) {
        self.fail(Event::SpeechFailed(run), cause);
    }

    fn send(&self, message: Message) {
        // The session is gone only when the app is closing, and nobody is left to tell.
        if self.to_session.send(message).is_err() {
            tracing::debug!("the session has ended");
        }
    }
}
