//! Long recordings, decoded in the chunks `audie-dictation` cuts at pauses.

use audie_dictation::SAMPLE_RATE;
use audie_dictation::chunking::{Chunker, LoadDetector};
use audie_dictation::join_transcripts;
use audie_speech::{Cancel, SpeechError, SttOptions, Transcriber, Transcript};
use audie_user_text::UserText;

/// How often one chunk is tried when somebody else keeps cancelling it.
const MAX_ATTEMPTS: usize = 3;

/// How much of a clip is searched for pauses before asking for a turn again.
const CLIP_PIECE: usize = 60 * SAMPLE_RATE;

/// Says when the next chunk may use the engine.
///
/// For a recording in progress it is the recording's own [`Cancel`]. Background work shares the
/// engine with dictation: it waits here while someone dictates, and hands out a new `Cancel` each
/// time, which a dictation uses to get the engine at once. The chunk it stopped is tried again.
pub trait ChunkTurns {
    /// Waits for the turn and gives what cancels the next chunk. `None` ends the whole work.
    fn next_turn(&mut self) -> Option<Cancel>;
}

impl ChunkTurns for Cancel {
    fn next_turn(&mut self) -> Option<Cancel> {
        (!self.is_cancelled()).then(|| self.clone())
    }
}

/// Decodes a recording as it arrives, so only its end is left to do when the person stops.
///
/// The first chunk that fails ends the work, because a text with a hole in it reads as if it were
/// whole. The language of the first chunk with text is used for the rest, because a short chunk
/// alone is easy to mistake for another language.
pub struct LongDecode {
    chunker: Chunker,
    heard: Heard,
}

impl LongDecode {
    /// `load_detector` is only called when there is enough audio to cut.
    #[must_use]
    pub fn new(load_detector: LoadDetector, options: SttOptions) -> Self {
        Self {
            chunker: Chunker::new(load_detector),
            heard: Heard {
                options,
                texts: Vec::new(),
                failure: None,
            },
        }
    }

    /// Adds audio and decodes the chunks it completes. A failure is kept for
    /// [`finish`](Self::finish), and nothing is cut or decoded after it.
    pub fn push(
        &mut self,
        pcm: impl Into<Vec<f32>>,
        transcriber: &mut dyn Transcriber,
        turns: &mut dyn ChunkTurns,
    ) {
        if !self.failed() {
            self.heard
                .decode(&self.chunker.push(pcm), transcriber, turns);
        }
    }

    /// Whether a chunk failed, so that no more audio is worth pushing.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.heard.failure.is_some()
    }

    /// Decodes what is left and joins the texts.
    ///
    /// # Errors
    ///
    /// What the first chunk that failed answered, or [`SpeechError::Cancelled`].
    pub fn finish(
        mut self,
        transcriber: &mut dyn Transcriber,
        turns: &mut dyn ChunkTurns,
    ) -> Result<Transcript, SpeechError> {
        if !self.failed() {
            let last = self.chunker.finish();
            if let Some(error) = last.failure {
                tracing::warn!(%error, "the recording was not cut at pauses");
            }
            self.heard.decode(&last.chunks, transcriber, turns);
        }
        self.heard.join()
    }
}

/// Decodes a clip that is already whole. The answers are those of [`LongDecode`].
///
/// # Errors
///
/// Those of [`LongDecode::finish`].
pub fn decode_clip(
    pcm: &[f32],
    options: SttOptions,
    load_detector: LoadDetector,
    transcriber: &mut dyn Transcriber,
    turns: &mut dyn ChunkTurns,
) -> Result<Transcript, SpeechError> {
    let mut decode = LongDecode::new(load_detector, options);
    for piece in pcm.chunks(CLIP_PIECE) {
        // Looking for pauses takes the processor too, so it also waits for a turn.
        if turns.next_turn().is_none() {
            return Err(SpeechError::Cancelled);
        }
        decode.push(piece, transcriber, turns);
        if decode.failed() {
            break;
        }
    }
    decode.finish(transcriber, turns)
}

/// What the chunks said so far.
struct Heard {
    options: SttOptions,
    texts: Vec<UserText>,
    failure: Option<SpeechError>,
}

impl Heard {
    fn decode(
        &mut self,
        chunks: &[Vec<f32>],
        transcriber: &mut dyn Transcriber,
        turns: &mut dyn ChunkTurns,
    ) {
        for chunk in chunks {
            match decode_chunk(chunk, &self.options, transcriber, turns) {
                Ok(chunk) if chunk.text.is_blank() => {}
                Ok(chunk) => {
                    if self.texts.is_empty() && chunk.language.is_some() {
                        self.options.language = chunk.language;
                    }
                    self.texts.push(chunk.text);
                }
                Err(error) => {
                    self.failure = Some(error);
                    return;
                }
            }
        }
    }

    fn join(self) -> Result<Transcript, SpeechError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        let texts: Vec<&str> = self.texts.iter().map(UserText::expose).collect();
        Ok(Transcript {
            text: UserText::new(join_transcripts(&texts)),
            language: self.options.language,
        })
    }
}

fn decode_chunk(
    pcm: &[f32],
    options: &SttOptions,
    transcriber: &mut dyn Transcriber,
    turns: &mut dyn ChunkTurns,
) -> Result<Transcript, SpeechError> {
    for _ in 0..MAX_ATTEMPTS {
        let Some(cancel) = turns.next_turn() else {
            break;
        };
        match transcriber.transcribe(pcm, options, &cancel) {
            Err(SpeechError::Cancelled) => {}
            answer => return answer,
        }
    }
    Err(SpeechError::Cancelled)
}

#[cfg(test)]
mod tests;
