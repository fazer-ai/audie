use std::fs;

use audie_speech::Speed;
use audie_user_text::UserText;

use super::*;
use crate::network::Spoken;
use crate::phonemizer::PhonemizerError;
use crate::voices::STYLE_SIZE;

/// Samples of each phoneme and of each silence at the ends.
const LASTS: u64 = 1_200;

/// Every letter is its own phoneme.
struct Letters;

impl Phonemizer for Letters {
    fn ipa(&mut self, _: Language, segments: &[&str]) -> Result<Vec<String>, PhonemizerError> {
        Ok(segments.iter().map(|s| (*s).to_owned()).collect())
    }
}

/// Speaks each phoneme for [`LASTS`] samples, loud in a vowel and quiet in the rest.
#[derive(Default)]
struct Beeps {
    /// Cancels the job as if somebody had, while it speaks.
    cancels: bool,
    /// Leaves out the silence at the end.
    ends_at_once: bool,
}

impl Network for Beeps {
    fn speak(
        &mut self,
        phonemes: &[i64],
        style: &[f32],
        cancel: &Cancel,
    ) -> Result<Spoken, SpeechError> {
        // Style `n` is for `n + 1` phonemes, and is filled with its number.
        assert_eq!(style, vec![phonemes.len() as f32 - 1.0; STYLE_SIZE]);
        if self.cancels {
            cancel.cancel();
        }
        let around = [0].into_iter();
        let all = around.clone().chain(phonemes.iter().copied()).chain(around);
        let is_a = |id: i64| id == 43;
        let audio = all.flat_map(|id| (0..LASTS).map(move |_| if is_a(id) { 0.8 } else { 0.0 }));
        let mut audio: Vec<f32> = audio.collect();
        let mut frames = vec![2; phonemes.len() + 2];
        if self.ends_at_once {
            audio.truncate(audio.len() - LASTS as usize);
            frames[phonemes.len() + 1] = 0;
        }
        Ok(Spoken { audio, frames })
    }
}

fn synthesizer(network: Beeps) -> OnnxSynthesizer {
    let folder = tempfile::tempdir().unwrap();
    let styles = (0..510_u16).flat_map(|row| std::iter::repeat_n(f32::from(row), STYLE_SIZE));
    let styles: Vec<u8> = styles.flat_map(f32::to_le_bytes).collect();
    for voice in Model::Canora.own_voices() {
        fs::write(folder.path().join(format!("{voice}.voice")), &styles).unwrap();
    }
    let mut voices = Voices::open(Model::Canora, folder.path()).unwrap();
    // Read while the folder is there.
    voices.get("pf_beatriz").unwrap();
    OnnxSynthesizer {
        voices,
        network: Box::new(network),
        style: Style::Plain,
        phonemizer: Box::new(Letters),
    }
}

fn request(text: &str, speed: u16) -> TtsRequest {
    TtsRequest {
        text: UserText::new(text),
        voice: "pf_beatriz".into(),
        language: None,
        speed: Speed(speed),
    }
}

#[derive(Default)]
struct Kept {
    sound: Vec<f32>,
    pieces: usize,
    words: Vec<WordMark>,
    /// Stops after this many pieces.
    wants: Option<usize>,
}

impl TtsSink for Kept {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        assert_eq!(rate, 24_000);
        self.sound.extend_from_slice(pcm);
        self.pieces += 1;
        if self.wants == Some(self.pieces) {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    fn word(&mut self, word: WordMark) {
        self.words.push(word);
    }
}

fn speak(text: &str, speed: u16) -> Kept {
    let mut kept = Kept::default();
    synthesizer(Beeps::default())
        .synthesize(&request(text, speed), &mut kept, &Cancel::new())
        .unwrap();
    kept
}

fn marked<'a>(text: &'a str, kept: &Kept) -> Vec<&'a str> {
    kept.words.iter().map(|w| &text[w.text.clone()]).collect()
}

#[test]
fn each_word_is_marked_where_it_sounds() {
    let text = "ta 'aa', ta";
    let kept = speak(text, 100);
    assert_eq!(marked(text, &kept), ["ta", "aa", "ta"]);
    // Silence, then `ta aa,ta`.
    let at = |phonemes: std::ops::Range<u64>| phonemes.start * LASTS..phonemes.end * LASTS;
    let times: Vec<_> = kept.words.iter().map(|w| w.samples.clone()).collect();
    assert_eq!(times, [at(1..3), at(4..6), at(7..9)]);
    assert_eq!(kept.sound.len() as u64, 10 * LASTS);
}

#[test]
fn the_words_follow_the_speed_and_stay_inside_the_sound() {
    let text = "aaaa bbb aaaa bbb aaaa";
    for speed in [50, 80, 150, 200, 450] {
        let kept = speak(text, speed);
        let length = kept.sound.len() as u64;
        assert_eq!(kept.words.len(), 5, "{speed}");
        for (word, loud) in kept.words.iter().zip([true, false, true, false, true]) {
            let at = word.samples.clone();
            assert!(at.start < at.end && at.end <= length, "{speed}: {word:?}");
            let middle = kept.sound[usize::try_from((at.start + at.end) / 2).unwrap()];
            assert_eq!(middle.abs() > 0.4, loud, "{speed}: {word:?}");
        }
    }
}

/// The changed sound can be some samples shorter than the times say.
#[test]
fn the_last_word_ends_with_the_sound_at_the_latest() {
    let ends_at_once = Beeps {
        ends_at_once: true,
        ..Beeps::default()
    };
    let mut kept = Kept::default();
    synthesizer(ends_at_once)
        .synthesize(&request("aaaa", 50), &mut kept, &Cancel::new())
        .unwrap();
    assert_eq!(kept.words[0].samples.end, kept.sound.len() as u64);
    assert!(kept.sound.len() < 10 * LASTS as usize);
}

#[test]
fn a_long_text_comes_in_pieces_and_no_word_is_lost_between_them() {
    // 703 phonemes with no pause, cut at 510, in the word 63.
    let text = "aaaaaaa ".repeat(88);
    let kept = speak(text.trim_end(), 100);
    assert_eq!(kept.pieces, 2);
    assert_eq!(kept.words.len(), 88);
    for pair in kept.words.windows(2) {
        assert!(pair[0].text.end < pair[1].text.start);
        assert!(pair[0].samples.end <= pair[1].samples.start, "{pair:?}");
    }
    // That word also has the silences and the join of the two runs inside it.
    for (at, word) in kept.words.iter().enumerate() {
        let lasts = if at == 63 { 9 * LASTS - 240 } else { 7 * LASTS };
        assert_eq!(word.samples.end - word.samples.start, lasts, "{at}");
    }
}

#[test]
fn a_sink_that_has_enough_gets_no_more() {
    let mut kept = Kept {
        wants: Some(1),
        ..Kept::default()
    };
    let long = request(&"aaaaaa ".repeat(300), 100);
    let ended = synthesizer(Beeps::default()).synthesize(&long, &mut kept, &Cancel::new());
    assert_eq!((ended, kept.pieces), (Ok(()), 1));
}

#[test]
fn a_cancelled_job_says_so() {
    let long = request(&"aaaaaa ".repeat(300), 100);
    let mut kept = Kept::default();
    let cancelled = Cancel::new();
    cancelled.cancel();
    let ended = synthesizer(Beeps::default()).synthesize(&long, &mut kept, &cancelled);
    assert_eq!((ended, kept.pieces), (Err(SpeechError::Cancelled), 0));
    // In the middle, what was made before stays.
    let cancels = Beeps {
        cancels: true,
        ..Beeps::default()
    };
    let ended = synthesizer(cancels).synthesize(&long, &mut kept, &Cancel::new());
    assert_eq!((ended, kept.pieces), (Err(SpeechError::Cancelled), 1));
}

#[test]
fn a_text_with_nothing_to_say_is_silent_and_no_error() {
    for text in ["", "  \n ", "\u{1f389}"] {
        let kept = speak(text, 100);
        assert!(kept.sound.is_empty() && kept.words.is_empty(), "{text:?}");
    }
}

#[test]
fn a_request_the_model_cannot_serve_is_an_error_of_its_own() {
    let speak = |request: TtsRequest| {
        synthesizer(Beeps::default()).synthesize(&request, &mut Kept::default(), &Cancel::new())
    };
    let voice = TtsRequest {
        voice: "pf_dora".into(),
        ..request("a", 100)
    };
    assert!(matches!(
        speak(voice),
        Err(SpeechError::UnknownVoice { .. })
    ));
    let language = TtsRequest {
        language: Some("de".into()),
        ..request("a", 100)
    };
    assert!(matches!(
        speak(language),
        Err(SpeechError::UnsupportedLanguage { .. })
    ));
}
