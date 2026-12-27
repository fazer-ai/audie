use std::collections::VecDeque;
use std::num::NonZeroUsize;

use audie_dictation::vad::{SpeechDetector, VadError};
use audie_speech::{Runs, TranscriberInfo};

use super::*;

const FRAME: usize = 512;

/// Loud frames are speech.
struct Loudness;

impl SpeechDetector for Loudness {
    fn frame_samples(&self) -> NonZeroUsize {
        NonZeroUsize::new(FRAME).unwrap()
    }

    fn score(&mut self, frames: &[f32]) -> Result<Vec<f32>, VadError> {
        Ok(frames.chunks(FRAME).map(|frame| frame[0]).collect())
    }

    fn reset(&mut self) {}
}

fn detector() -> LoadDetector {
    Box::new(|| Ok(Box::new(Loudness)))
}

/// 20 seconds of speech and one of silence, over and over.
fn speech(seconds: usize) -> Vec<f32> {
    (0..seconds * SAMPLE_RATE)
        .map(|at| if at / SAMPLE_RATE % 21 < 20 { 1.0 } else { 0.0 })
        .collect()
}

type Answer = Result<(&'static str, Option<&'static str>), SpeechError>;

/// Answers from a script, and then with no text. Remembers what it was asked.
#[derive(Default)]
struct Scripted {
    answers: VecDeque<Answer>,
    asked: Vec<(usize, Option<String>)>,
}

impl Scripted {
    fn new(answers: impl IntoIterator<Item = Answer>) -> Self {
        Self {
            answers: answers.into_iter().collect(),
            asked: Vec::new(),
        }
    }

    fn samples(&self) -> usize {
        self.asked.iter().map(|(samples, _)| samples).sum()
    }
}

impl Transcriber for Scripted {
    fn info(&self) -> TranscriberInfo {
        TranscriberInfo {
            languages: Vec::new(),
            detects_language: true,
            runs: Runs::OnDevice,
        }
    }

    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        _: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        self.asked.push((pcm.len(), options.language.clone()));
        let (text, language) = self.answers.pop_front().unwrap_or(Ok(("", None)))?;
        Ok(Transcript {
            text: UserText::new(text),
            language: language.map(Into::into),
        })
    }
}

/// Always gives a turn, like background work that was never stopped.
struct Always;

impl ChunkTurns for Always {
    fn next_turn(&mut self) -> Option<Cancel> {
        Some(Cancel::new())
    }
}

fn clip(pcm: &[f32], engine: &mut Scripted) -> Result<Transcript, SpeechError> {
    decode_clip(pcm, SttOptions::default(), detector(), engine, &mut Always)
}

fn failed() -> SpeechError {
    SpeechError::Failed {
        detail: "broken".into(),
    }
}

#[test]
fn every_sample_is_decoded_once_and_the_texts_are_joined() {
    let pcm = speech(84);
    let mut engine = Scripted::new([Ok(("um", None)), Ok(("", None)), Ok(("dois", None))]);
    let heard = clip(&pcm, &mut engine).unwrap();
    assert_eq!(heard.text.expose(), "um dois");
    assert!(engine.asked.len() >= 3, "{:?}", engine.asked);
    assert_eq!(engine.samples(), pcm.len());
}

#[test]
fn audio_that_arrives_slowly_is_decoded_before_the_end() {
    let mut engine = Scripted::default();
    let mut decode = LongDecode::new(detector(), SttOptions::default());
    for piece in speech(84).chunks(SAMPLE_RATE) {
        decode.push(piece, &mut engine, &mut Always);
    }
    let before = engine.asked.len();
    assert!(before >= 1);
    decode.finish(&mut engine, &mut Always).unwrap();
    assert!(engine.asked.len() > before);
}

#[test]
fn nothing_is_decoded_after_the_first_failure() {
    let mut engine = Scripted::new([Ok(("um", None)), Err(failed()), Ok(("três", None))]);
    assert_eq!(clip(&speech(200), &mut engine), Err(failed()));
    assert_eq!(engine.asked.len(), 2);
}

#[test]
fn the_first_chunk_with_text_chooses_the_language_of_the_rest() {
    let mut engine = Scripted::new([
        Ok(("", Some("en"))),
        Ok(("um", Some("pt"))),
        Ok(("dois", Some("es"))),
    ]);
    let heard = clip(&speech(105), &mut engine).unwrap();
    assert_eq!(heard.language.as_deref(), Some("pt"));
    let asked: Vec<_> = engine.asked.iter().map(|(_, l)| l.as_deref()).collect();
    assert_eq!(asked[..2], [None, None]);
    assert!(asked.len() > 3 && asked[2..].iter().all(|language| *language == Some("pt")));
}

#[test]
fn a_chunk_stopped_by_a_dictation_is_tried_again() {
    let mut engine = Scripted::new([Err(SpeechError::Cancelled), Ok(("um", None))]);
    assert_eq!(clip(&speech(5), &mut engine).unwrap().text.expose(), "um");
    assert_eq!(engine.asked.len(), 2);
}

#[test]
fn a_chunk_is_not_tried_for_ever() {
    let mut engine = Scripted::new(vec![Err(SpeechError::Cancelled); 10]);
    assert_eq!(clip(&speech(5), &mut engine), Err(SpeechError::Cancelled));
    assert_eq!(engine.asked.len(), MAX_ATTEMPTS);
}

/// Cancels itself while the first chunk runs.
struct CancelledByTheUser {
    engine: Scripted,
    cancel: Cancel,
}

impl Transcriber for CancelledByTheUser {
    fn info(&self) -> TranscriberInfo {
        self.engine.info()
    }

    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        self.cancel.cancel();
        assert!(cancel.is_cancelled(), "the chunk got another cancel");
        self.engine.transcribe(pcm, options, cancel)?;
        Err(SpeechError::Cancelled)
    }
}

#[test]
fn a_cancelled_recording_stops_and_is_not_tried_again() {
    let mut cancel = Cancel::new();
    let mut engine = CancelledByTheUser {
        engine: Scripted::default(),
        cancel: cancel.clone(),
    };
    let heard = decode_clip(
        &speech(84),
        SttOptions::default(),
        detector(),
        &mut engine,
        &mut cancel,
    );
    assert_eq!(heard, Err(SpeechError::Cancelled));
    assert_eq!(engine.engine.asked.len(), 1);
}

#[test]
fn a_detector_that_does_not_load_costs_the_cuts_and_not_the_text() {
    let pcm = speech(84);
    let mut engine = Scripted::new([Ok(("tudo", None))]);
    let heard = decode_clip(
        &pcm,
        SttOptions::default(),
        Box::new(|| Err(VadError::Detector("no file".into()))),
        &mut engine,
        &mut Always,
    );
    assert_eq!(heard.unwrap().text.expose(), "tudo");
    assert_eq!(engine.samples(), pcm.len());
}

#[test]
fn an_empty_clip_has_no_text() {
    let mut engine = Scripted::default();
    assert!(clip(&[], &mut engine).unwrap().text.is_blank());
    assert!(engine.asked.is_empty());
}
