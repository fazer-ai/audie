//! The side that runs in the child: any engine, behind the protocol.

use audie_speech::{
    Cancel, Flow, SpeechError, SttOptions, Synthesizer, Transcriber, TtsRequest, TtsSink, WordMark,
};
use audie_user_text::UserText;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::pcm;
use super::wire::{Heard, Load, Opened, Spoken, Synthesize, Transcribe, WireTranscriberInfo};
use crate::process::{self, Message, Reply, WorkerError};

/// Sound goes out in pieces of this many samples, under a second each, so a sink that is full holds
/// the engine and a cancel is seen soon.
const PIECE: usize = 16_384;

/// An engine ready to work.
pub struct Loaded<E: ?Sized> {
    pub engine: Box<E>,
    /// Whether it runs on a GPU, which gets the blame if it fails.
    pub on_gpu: bool,
}

/// Runs a [`Transcriber`] for the app on the other side of stdin and stdout, and never returns. The
/// rules of [`process::serve`] apply.
pub fn serve_transcriber<C: DeserializeOwned>(
    build: &str,
    load: impl FnMut(Load<C>) -> Result<Loaded<dyn Transcriber>, SpeechError>,
) -> ! {
    let info = |engine: &(dyn Transcriber + 'static)| WireTranscriberInfo::from(engine.info());
    serve_engine(build, load, info, transcribe)
}

/// Runs a [`Synthesizer`] for the app on the other side of stdin and stdout, and never returns. The
/// rules of [`process::serve`] apply.
pub fn serve_synthesizer<C: DeserializeOwned>(
    build: &str,
    load: impl FnMut(Load<C>) -> Result<Loaded<dyn Synthesizer>, SpeechError>,
) -> ! {
    let info = |engine: &(dyn Synthesizer + 'static)| engine.info();
    serve_engine(build, load, info, synthesize)
}

/// The answer of a job: the bytes, with either what goes with them or the reason there is none.
type Answer<A> = Result<(A, Vec<u8>), SpeechError>;

fn serve_engine<C, E, I, A>(
    build: &str,
    mut load: impl FnMut(Load<C>) -> Result<Loaded<E>, SpeechError>,
    info: impl Fn(&E) -> I,
    work: impl Fn(&mut E, Message, &mut Reply<'_>, &Cancel) -> Result<Answer<A>, WorkerError>,
) -> !
where
    C: DeserializeOwned,
    E: ?Sized,
    I: Serialize,
    A: Serialize,
{
    let mut engine = None;
    process::serve(build, |message, reply| {
        let Some(engine) = &mut engine else {
            let opened = load(message.read()?).map(|loaded| {
                let on_gpu = loaded.on_gpu;
                let info = info(engine.insert(loaded.engine));
                (Opened { info, on_gpu }, Vec::new())
            });
            return answer(opened);
        };
        let cancel = Cancel::new();
        let asked = cancel.clone();
        reply.on_cancel(move || asked.cancel());
        answer(work(engine, message, reply, &cancel)?)
    })
}

fn answer<A: Serialize>(answer: Answer<A>) -> Result<Message, WorkerError> {
    let (payload, body) = match answer {
        Ok((payload, body)) => (Ok(payload), body),
        Err(error) => (Err(error), Vec::new()),
    };
    Message::new(&payload, body)
}

fn transcribe(
    engine: &mut (dyn Transcriber + 'static),
    message: Message,
    _: &mut Reply<'_>,
    cancel: &Cancel,
) -> Result<Answer<Heard>, WorkerError> {
    let Transcribe { language } = message.read()?;
    let Some(sound) = pcm::from_bytes(message.body()) else {
        return Err(garbled("the sound"));
    };
    let heard = engine.transcribe(&sound, &SttOptions { language }, cancel);
    Ok(heard.map(|transcript| {
        let language = transcript.language;
        (Heard { language }, transcript.text.into_exposed().into())
    }))
}

fn synthesize(
    engine: &mut (dyn Synthesizer + 'static),
    message: Message,
    reply: &mut Reply<'_>,
    cancel: &Cancel,
) -> Result<Answer<()>, WorkerError> {
    let Synthesize {
        voice,
        language,
        speed,
    } = message.read()?;
    let Ok(text) = String::from_utf8(message.into_body()) else {
        return Err(garbled("the text"));
    };
    let request = TtsRequest {
        text: UserText::new(text),
        voice,
        language,
        speed,
    };
    let spoken = engine.synthesize(&request, &mut ToApp(reply), cancel);
    Ok(spoken.map(|()| ((), Vec::new())))
}

fn garbled(what: &str) -> WorkerError {
    WorkerError::Garbled {
        detail: format!("{what} did not arrive whole"),
    }
}

struct ToApp<'a, 'b>(&'a mut Reply<'b>);

impl TtsSink for ToApp<'_, '_> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        for piece in pcm.chunks(PIECE) {
            let sound = pcm::to_bytes(piece);
            if self.0.part(&Spoken::Audio { rate }, sound).is_break() {
                return Flow::Stop;
            }
        }
        Flow::Continue
    }

    fn word(&mut self, word: WordMark) {
        // A sink cannot stop at a word. The next sound says it.
        self.0.part(&Spoken::Word(word), Vec::new()).is_break();
    }
}
