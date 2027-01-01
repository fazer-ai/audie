//! From the key to the text in the app: record, transcribe, tidy, type.
//!
//! Two threads. One owns the microphone, because opening it can take a second on a headset. The other
//! owns the engine and types the text. A recording goes from one to the other, so a new dictation can
//! open the microphone while a cancelled transcription is still winding down.

use std::collections::HashMap;
use std::panic::catch_unwind;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use audie_contract::AppError;
use audie_dictation::cleanup::{Cleanup, clean};
use audie_dictation::insertion::{self, fit};
use audie_platform::{SendKey, TextInserter};
use audie_session::{DictationEffect, Event, RunId};
use audie_speech::{Cancel, SttOptions, TRANSCRIPTION_RATE, Transcriber};
use audie_user_text::UserText;

use crate::thread::{guarded, send};
use crate::{DictationDriver, Reporter, Rewrite};

/// The microphone, opened only between `open` and one of the other two.
pub trait Microphone: Send {
    /// Returns once it is capturing.
    fn open(&mut self) -> Result<(), AppError>;
    fn close(&mut self) -> Result<Recording, AppError>;
    fn discard(&mut self);
}

/// One channel at [`TRANSCRIPTION_RATE`].
#[derive(Clone, PartialEq)]
pub struct Recording(pub Vec<f32>);

impl Recording {
    #[must_use]
    pub fn duration(&self) -> Duration {
        Duration::from_secs(self.0.len() as u64) / TRANSCRIPTION_RATE
    }
}

/// What the person chose, read again for each dictation.
#[derive(Clone, Default)]
pub struct DictationOptions {
    pub language: Option<String>,
    pub cleanup: Cleanup,
    pub trailing_space: bool,
    /// Goes over the clean text before it is typed.
    pub tidy: Option<Rewrite>,
    /// Pressed after the text is typed.
    pub send: Option<SendKey>,
}

/// A dictation that ended, for the history. It has no text when the transcription failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dictated {
    pub raw: UserText,
    pub text: UserText,
    pub language: Option<String>,
    pub duration: Duration,
}

pub struct DictationParts {
    pub microphone: Box<dyn Microphone>,
    pub transcriber: Box<dyn Transcriber>,
    pub inserter: Box<dyn TextInserter>,
    pub options: Box<dyn Fn() -> DictationOptions + Send>,
    pub on_dictated: OnDictated,
}

/// Called once per dictation that had speech or failed, before it is typed: no failure loses it.
pub type OnDictated = Box<dyn FnMut(Dictated, Recording) + Send>;

/// The real [`DictationDriver`].
pub struct DictationPipeline {
    to_microphone: Sender<MicrophoneJob>,
    to_engine: Sender<EngineJob>,
    transcribing: Option<(RunId, Cancel)>,
}

enum MicrophoneJob {
    Open(RunId),
    Close(RunId),
    Discard(RunId),
    /// Goes through here to come after the `Close` that makes the recording.
    HandOver(RunId, Cancel),
}

enum EngineJob {
    Prepare,
    Transcribe(RunId, Recording, Cancel),
    Insert(RunId),
}

/// A text on its way to the app.
struct Ready {
    run: RunId,
    text: UserText,
    send: Option<SendKey>,
    /// Why it is not the tidy text the person asked for.
    as_is: Option<AppError>,
}

impl DictationPipeline {
    pub fn start(parts: DictationParts, reporter: Reporter) -> std::io::Result<Self> {
        let (to_microphone, microphone_jobs) = channel();
        let (to_engine, engine_jobs) = channel();
        let mut microphone = MicrophoneThread {
            microphone: parts.microphone,
            recordings: HashMap::new(),
            to_engine: to_engine.clone(),
            reporter: reporter.clone(),
        };
        let mut engine = EngineThread {
            transcriber: parts.transcriber,
            inserter: parts.inserter,
            options: parts.options,
            on_dictated: parts.on_dictated,
            ready: None,
            reporter,
        };
        std::thread::Builder::new()
            .name("microphone".to_owned())
            .spawn(move || microphone.serve(&microphone_jobs))?;
        std::thread::Builder::new()
            .name("transcription".to_owned())
            .spawn(move || engine.serve(&engine_jobs))?;
        Ok(Self {
            to_microphone,
            to_engine,
            transcribing: None,
        })
    }
}

impl DictationDriver for DictationPipeline {
    fn run(&mut self, effect: DictationEffect) {
        match effect {
            DictationEffect::StartRecording(run) => {
                send(&self.to_microphone, MicrophoneJob::Open(run));
                // The model loads while the person speaks.
                send(&self.to_engine, EngineJob::Prepare);
            }
            DictationEffect::StopRecording(run) => {
                send(&self.to_microphone, MicrophoneJob::Close(run));
            }
            DictationEffect::DiscardRecording(run) => {
                send(&self.to_microphone, MicrophoneJob::Discard(run));
            }
            DictationEffect::Transcribe(run) => {
                let cancel = Cancel::new();
                self.transcribing = Some((run, cancel.clone()));
                send(&self.to_microphone, MicrophoneJob::HandOver(run, cancel));
            }
            DictationEffect::CancelTranscription(run) => {
                if let Some((_, cancel)) = self.transcribing.take_if(|(other, _)| *other == run) {
                    cancel.cancel();
                }
            }
            DictationEffect::InsertText(run) => send(&self.to_engine, EngineJob::Insert(run)),
        }
    }
}

impl Drop for DictationPipeline {
    /// The threads end by themselves once the channels close. A long transcription must not hold them.
    fn drop(&mut self) {
        if let Some((_, cancel)) = self.transcribing.take() {
            cancel.cancel();
        }
    }
}

struct MicrophoneThread {
    microphone: Box<dyn Microphone>,
    recordings: HashMap<RunId, Recording>,
    to_engine: Sender<EngineJob>,
    reporter: Reporter,
}

impl MicrophoneThread {
    fn serve(&mut self, jobs: &Receiver<MicrophoneJob>) {
        for job in jobs {
            match job {
                MicrophoneJob::Open(run) => match self.microphone.open() {
                    Ok(()) => self.reporter.report(Event::RecordingStarted(run)),
                    Err(cause) => self.reporter.recording_failed(run, cause),
                },
                MicrophoneJob::Close(run) => match self.microphone.close() {
                    Ok(recording) => {
                        self.recordings.insert(run, recording);
                    }
                    Err(cause) => self.reporter.recording_failed(run, cause),
                },
                MicrophoneJob::Discard(run) => {
                    self.recordings.remove(&run);
                    self.microphone.discard();
                }
                MicrophoneJob::HandOver(run, cancel) => match self.recordings.remove(&run) {
                    Some(recording) => {
                        send(
                            &self.to_engine,
                            EngineJob::Transcribe(run, recording, cancel),
                        );
                    }
                    // Closing it failed, and that was already reported.
                    None => self
                        .reporter
                        .transcript_failed(run, AppError::new("recording_lost")),
                },
            }
        }
    }
}

struct EngineThread {
    transcriber: Box<dyn Transcriber>,
    inserter: Box<dyn TextInserter>,
    options: Box<dyn Fn() -> DictationOptions + Send>,
    on_dictated: OnDictated,
    ready: Option<Ready>,
    reporter: Reporter,
}

impl EngineThread {
    fn serve(&mut self, jobs: &Receiver<EngineJob>) {
        for job in jobs {
            match job {
                EngineJob::Prepare => {
                    // The transcription reports it, if it is still a problem then.
                    if let Err(error) = guarded(|| self.transcriber.prepare()) {
                        tracing::warn!(%error, "the transcription model is not ready");
                    }
                }
                EngineJob::Transcribe(run, recording, cancel) => {
                    self.transcribe(run, recording, &cancel);
                }
                EngineJob::Insert(run) => self.insert(run),
            }
        }
    }

    fn transcribe(&mut self, run: RunId, recording: Recording, cancel: &Cancel) {
        if cancel.is_cancelled() {
            return;
        }
        let options = (self.options)();
        let stt = SttOptions {
            language: options.language.clone(),
        };
        let result = guarded(|| self.transcriber.transcribe(&recording.0, &stt, cancel));
        if cancel.is_cancelled() {
            return;
        }
        let transcript = match result {
            Ok(transcript) => transcript,
            Err(error) => {
                tracing::error!(%error, "the transcription failed");
                // Said once: the sound may be all that is left of it.
                let failed = Dictated {
                    raw: UserText::new(""),
                    text: UserText::new(""),
                    language: options.language,
                    duration: recording.duration(),
                };
                (self.on_dictated)(failed, recording);
                self.reporter
                    .transcript_failed(run, AppError::new(error.code()));
                return;
            }
        };
        let language = transcript.language.or(options.language);
        let text = cleaned(&transcript.text, language.as_deref(), &options.cleanup);
        if text.is_blank() {
            self.reporter.report(Event::TranscriptEmpty(run));
            return;
        }
        let (text, as_is) = match options
            .tidy
            .map(|tidy| guarded(|| tidy(&text.clone().into(), cancel)))
        {
            None => (text, None),
            Some(Ok(tidy)) if !tidy.is_blank() => (tidy, None),
            Some(Ok(_)) => (text, None),
            Some(Err(_)) if cancel.is_cancelled() => return,
            Some(Err(error)) => (text, Some(error.into_cause())),
        };
        let dictated = Dictated {
            raw: transcript.text,
            text: text.clone(),
            language,
            duration: recording.duration(),
        };
        (self.on_dictated)(dictated, recording);
        self.ready = Some(Ready {
            run,
            text,
            // What was not tidied is for the person to look at before it goes.
            send: options.send.filter(|_| as_is.is_none()),
            as_is,
        });
        self.reporter.report(Event::TranscriptReady(run));
    }

    fn insert(&mut self, run: RunId) {
        let Some(ready) = self.ready.take_if(|ready| ready.run == run) else {
            self.reporter
                .insert_failed(run, AppError::new("transcript_lost"));
            return;
        };
        let around = self.inserter.surroundings();
        let around = around.as_ref().map(|around| insertion::Surroundings {
            before: around.before.expose(),
            after: around.after.expose(),
        });
        let fitted = fit(ready.text.expose(), around, (self.options)().trailing_space);
        match self.inserter.insert(&UserText::new(fitted), ready.send) {
            Ok(()) => {
                self.reporter.report(Event::TextInserted(run));
                // After it, since the end of the dictation is news and takes a notice away.
                if let Some(cause) = ready.as_is {
                    self.reporter.notice("typed_as_is", cause);
                }
            }
            Err(error) => {
                tracing::error!(%error, "could not type the text");
                self.reporter
                    .insert_failed(run, AppError::new(error.code()));
            }
        }
    }
}

/// A bug in the clean-up must not cost the person what they said.
pub(crate) fn cleaned(raw: &UserText, language: Option<&str>, cleanup: &Cleanup) -> UserText {
    let text = catch_unwind(|| clean(raw.expose(), language, cleanup)).unwrap_or_else(|_| {
        tracing::error!("the clean-up of a transcript panicked");
        raw.expose().to_owned()
    });
    UserText::new(text)
}

#[cfg(test)]
mod tests;
