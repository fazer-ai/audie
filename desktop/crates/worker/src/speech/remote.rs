//! The side of the app: the traits of `audie-speech` over a worker.

use std::ops::ControlFlow;
use std::time::Duration;

use audie_speech::{
    Cancel, Flow, SpeechError, SttOptions, Synthesizer, SynthesizerInfo, TRANSCRIPTION_RATE,
    Transcriber, TranscriberInfo, Transcript, TtsRequest, TtsSink,
};
use audie_user_text::UserText;
use serde::Serialize;

use super::client::Client;
use super::wire::{Heard, Spoken, Synthesize, Transcribe, WireTranscriberInfo};
use super::{Device, Load, WorkerSetup, pcm};
use crate::process::{Message, WorkerError};

/// Slower than people speak in the languages of the app, so the guess is long rather than short.
const BYTES_PER_SECOND: f32 = 10.0;

/// A [`Transcriber`] that runs in a worker started by [`serve_transcriber`](crate::serve_transcriber).
pub struct RemoteTranscriber {
    client: Client,
    info: TranscriberInfo,
}

impl RemoteTranscriber {
    /// Starts the worker and waits for the model to load.
    pub fn load(
        setup: WorkerSetup,
        load: &Load<impl Serialize>,
        cancel: &Cancel,
    ) -> Result<Self, SpeechError> {
        let (client, info) = Client::open::<WireTranscriberInfo>(setup, load, cancel)?;
        let info = info.into();
        Ok(Self { client, info })
    }

    /// Starts the worker again if it ended, without waiting for the model to load. For the moment the
    /// person starts to speak.
    pub fn prepare(&mut self) -> Result<(), SpeechError> {
        self.client.prepare()
    }

    /// Ends the worker if it was idle for too long, and says whether it did. The next job starts it
    /// again. The owner calls this from a timer.
    pub fn end_if_idle(&mut self) -> bool {
        self.client.end_if_idle()
    }

    /// `CpuOnly` after the GPU failed, whatever was asked for.
    #[must_use]
    pub fn device(&self) -> Device {
        self.client.device()
    }
}

impl Transcriber for RemoteTranscriber {
    fn info(&self) -> TranscriberInfo {
        self.info.clone()
    }

    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        let language = options.language.clone();
        let job = message(&Transcribe { language }, pcm::to_bytes(pcm))?;
        let samples = u32::try_from(pcm.len()).unwrap_or(u32::MAX);
        let sound = Duration::from_secs((samples / TRANSCRIPTION_RATE).into());
        let ignore = &mut |_| ControlFlow::Continue(());
        let (heard, text) = self.client.run::<Heard>(&job, sound, cancel, ignore)?;
        let text = String::from_utf8(text).map_err(|_| garbled("the transcript"))?;
        Ok(Transcript {
            text: UserText::new(text),
            language: heard.language,
        })
    }
}

/// A [`Synthesizer`] that runs in a worker started by [`serve_synthesizer`](crate::serve_synthesizer).
///
/// `cancel` is looked at while waiting for the worker. A sink that blocks has to answer
/// [`Flow::Stop`] by itself when the reading ends.
pub struct RemoteSynthesizer {
    client: Client,
    info: SynthesizerInfo,
}

impl RemoteSynthesizer {
    /// Starts the worker and waits for the model to load.
    pub fn load(
        setup: WorkerSetup,
        load: &Load<impl Serialize>,
        cancel: &Cancel,
    ) -> Result<Self, SpeechError> {
        let (client, info) = Client::open(setup, load, cancel)?;
        Ok(Self { client, info })
    }

    /// Starts the worker again if it ended, without waiting for the model to load.
    pub fn prepare(&mut self) -> Result<(), SpeechError> {
        self.client.prepare()
    }

    /// Ends the worker if it was idle for too long, and says whether it did. The next job starts it
    /// again. The owner calls this from a timer.
    pub fn end_if_idle(&mut self) -> bool {
        self.client.end_if_idle()
    }

    /// `CpuOnly` after the GPU failed, whatever was asked for.
    #[must_use]
    pub fn device(&self) -> Device {
        self.client.device()
    }
}

impl Synthesizer for RemoteSynthesizer {
    fn info(&self) -> SynthesizerInfo {
        self.info.clone()
    }

    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let text = request.text.expose();
        let work = Synthesize {
            voice: request.voice.clone(),
            language: request.language.clone(),
            speed: request.speed,
        };
        let job = message(&work, text.into())?;
        // Speed zero makes no sense and must not divide by zero.
        let speed = request.speed.factor().max(0.1);
        let sound = Duration::from_secs_f32(text.len() as f32 / BYTES_PER_SECOND / speed);

        // Why the parts stopped being taken, when it was not `cancel`.
        let mut stopped = None;
        let mut on_part = |part| match hand_over(part, sink) {
            Ok(Flow::Continue) => ControlFlow::Continue(()),
            end => {
                stopped = Some(end.map(|_| ()));
                ControlFlow::Break(())
            }
        };
        let ended = self.client.run::<()>(&job, sound, cancel, &mut on_part);
        match (stopped, ended) {
            (Some(end), _) if !cancel.is_cancelled() => end,
            (_, ended) => ended.map(|_| ()),
        }
    }
}

fn hand_over(part: Message, sink: &mut dyn TtsSink) -> Result<Flow, SpeechError> {
    let spoken = part.read().map_err(|error| garbled(&error.to_string()))?;
    match spoken {
        Spoken::Audio { rate } => {
            let sound = pcm::from_bytes(part.body()).ok_or_else(|| garbled("the sound"))?;
            Ok(sink.audio(&sound, rate))
        }
        Spoken::Word(word) => {
            sink.word(word);
            Ok(Flow::Continue)
        }
    }
}

fn message(payload: &impl Serialize, body: Vec<u8>) -> Result<Message, SpeechError> {
    Message::new(payload, body).map_err(|error: WorkerError| SpeechError::Failed {
        detail: error.to_string(),
    })
}

fn garbled(what: &str) -> SpeechError {
    SpeechError::EngineStopped {
        detail: format!("{what} did not arrive whole"),
    }
}
