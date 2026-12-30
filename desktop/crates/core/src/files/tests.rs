use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use audie_dictation::cleanup::{Cleanup, Fillers};
use audie_speech::{Runs, TranscriberInfo, Transcript};

use super::*;

const PATIENCE: Duration = Duration::from_secs(10);
const RECORDING: Activity = Activity::Recording {
    ready: true,
    locked: false,
};

/// Says each piece that got to the engine, and waits for what the test makes of it. It takes what has
/// no words, like music and noise, for English.
struct FakeEngine {
    asked: Sender<(usize, Cancel)>,
    told: Sender<Option<String>>,
    answers: Receiver<Result<&'static str, SpeechError>>,
}

impl Transcriber for FakeEngine {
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
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        self.asked.send((pcm.len(), cancel.clone())).unwrap();
        self.told.send(options.language.clone()).unwrap();
        loop {
            if cancel.is_cancelled() {
                return Err(SpeechError::Cancelled);
            }
            if let Ok(answer) = self.answers.recv_timeout(Duration::from_millis(5)) {
                return answer.map(|text| Transcript {
                    text: UserText::new(text),
                    language: Some(
                        if text.contains(char::is_alphanumeric) {
                            "pt"
                        } else {
                            "en"
                        }
                        .to_owned(),
                    ),
                });
            }
        }
    }
}

struct FakeDraft {
    samples: usize,
    kept: Sender<Kept>,
}

#[derive(Debug, PartialEq)]
struct Kept {
    name: String,
    raw: String,
    text: String,
    samples: usize,
    seconds: u64,
}

impl FileDraft for FakeDraft {
    fn push(&mut self, pcm: &[f32]) {
        self.samples += pcm.len();
    }

    fn keep(self: Box<Self>, name: String, dictated: Dictated) -> Result<(), AppError> {
        if name == "full.wav" {
            return Err(AppError::new("disk_full"));
        }
        let kept = Kept {
            name,
            raw: dictated.raw.into_exposed(),
            text: dictated.text.into_exposed(),
            samples: self.samples,
            seconds: dictated.duration.as_secs(),
        };
        self.kept.send(kept).unwrap();
        Ok(())
    }
}

struct Desk {
    folder: tempfile::TempDir,
    files: Files,
    asked: Receiver<(usize, Cancel)>,
    told: Receiver<Option<String>>,
    answer: Sender<Result<&'static str, SpeechError>>,
    kept: Receiver<Kept>,
}

impl Desk {
    fn new() -> Self {
        let (tell_asked, asked) = channel();
        let (tell_told, told) = channel();
        let (answer, answers) = channel();
        let (tell_kept, kept) = channel();
        let files = Files::start(FileParts {
            transcriber: Box::new(FakeEngine {
                asked: tell_asked,
                told: tell_told,
                answers,
            }),
            options: Box::new(|| DictationOptions {
                cleanup: Cleanup {
                    fillers: Fillers::SoundsAndMarkers,
                    ..Cleanup::default()
                },
                // The person has it on for every dictation.
                tidy: Some(Arc::new(|_, _| panic!("a file was sent to the AI"))),
                ..DictationOptions::default()
            }),
            draft: Box::new(move || {
                Box::new(FakeDraft {
                    samples: 0,
                    kept: tell_kept.clone(),
                })
            }),
            on_failed: Box::new(|_| {}),
            on_changed: Box::new(|| {}),
        })
        .unwrap();
        Self {
            folder: tempfile::tempdir().unwrap(),
            files,
            asked,
            told,
            answer,
            kept,
        }
    }

    /// A WAV of a steady sound at `level`.
    fn sound(&self, name: &str, seconds: u32, level: f32) -> PathBuf {
        let samples = seconds * TRANSCRIPTION_RATE;
        let mut file = b"RIFF".to_vec();
        file.extend((samples * 2 + 36).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        file.extend(TRANSCRIPTION_RATE.to_le_bytes());
        file.extend((TRANSCRIPTION_RATE * 2).to_le_bytes());
        file.extend(b"\x02\0\x10\0data");
        file.extend((samples * 2).to_le_bytes());
        let sample = ((level * 32_767.0) as i16).to_le_bytes();
        file.extend(sample.repeat(samples as usize));
        self.write(name, &file)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn asked(&self) -> (usize, Cancel) {
        self.asked.recv_timeout(PATIENCE).unwrap()
    }

    fn kept(&self) -> Kept {
        self.kept.recv_timeout(PATIENCE).unwrap()
    }

    fn states(&self) -> Vec<(String, FileState)> {
        let jobs = self.files.list();
        jobs.into_iter().map(|job| (job.name, job.state)).collect()
    }

    fn wait_for(&self, states: &[(&str, FileState)]) {
        let since = Instant::now();
        loop {
            let now = self.states();
            if now
                .iter()
                .map(|(n, s)| (n.as_str(), s))
                .eq(states.iter().map(|(n, s)| (*n, s)))
            {
                return;
            }
            assert!(since.elapsed() < PATIENCE, "{now:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn stays_quiet(&self) {
        let asked = self.asked.recv_timeout(Duration::from_millis(150));
        assert!(asked.is_err(), "the engine was asked for a piece");
    }
}

fn failed(code: &'static str) -> FileState {
    FileState::Failed {
        error: AppError::new(code),
    }
}

const WORKING: FileState = FileState::Working { percent: 0 };

#[test]
fn a_long_file_goes_in_pieces_and_comes_back_as_one_clean_text() {
    let desk = Desk::new();
    desk.files.add(vec![desk.sound("aula.wav", 70, 0.2)]);
    let first = desk.asked().0;
    desk.answer.send(Ok("É, hum, bom dia.")).unwrap();
    let second = desk.asked().0;
    let states = desk.states();
    let FileState::Working { percent } = states[0].1 else {
        panic!("{states:?}");
    };
    assert!((30..70).contains(&percent), "{percent}");
    desk.answer.send(Ok("Vamos começar.")).unwrap();
    let third = desk.asked().0;
    desk.answer.send(Ok("Tchau.")).unwrap();
    assert_eq!(first + second + third, 70 * 16_000);
    assert_eq!(
        desk.kept(),
        Kept {
            name: "aula.wav".to_owned(),
            raw: "É, hum, bom dia. Vamos começar. Tchau.".to_owned(),
            text: "Bom dia. Vamos começar. Tchau.".to_owned(),
            samples: 70 * 16_000,
            seconds: 70,
        }
    );
    desk.wait_for(&[]);
}

#[test]
fn a_piece_with_no_words_leaves_nothing_and_does_not_choose_the_language() {
    // A model answers a lone period to noise. Cleaned as English, the text would lose "um".
    for no_words in ["", ".", " ♪ "] {
        let desk = Desk::new();
        desk.files.add(vec![desk.sound("aula.wav", 70, 0.2)]);
        for text in [no_words, "Tenho um filho.", "E um gato."] {
            desk.answer.send(Ok(text)).unwrap();
        }
        let kept = desk.kept();
        assert_eq!(kept.text, "Tenho um filho. E um gato.", "{no_words:?}");
        assert_eq!(kept.raw, kept.text, "{no_words:?}");
        let told: Vec<_> = desk.told.try_iter().collect();
        assert_eq!(told, [None, None, Some("pt".to_owned())], "{no_words:?}");
    }
}

#[test]
fn a_piece_with_only_a_number_has_words() {
    let desk = Desk::new();
    desk.files.add(vec![desk.sound("aula.wav", 70, 0.2)]);
    for text in ["42.", "Tenho um filho.", "."] {
        desk.answer.send(Ok(text)).unwrap();
    }
    assert_eq!(desk.kept().raw, "42. Tenho um filho.");
    let told: Vec<_> = desk.told.try_iter().collect();
    assert_eq!(told, [None, Some("pt".to_owned()), Some("pt".to_owned())]);
}

#[test]
fn a_file_that_fails_stays_with_its_reason_and_the_others_go_on_in_order() {
    let desk = Desk::new();
    desk.files.add(vec![
        desk.sound("um.wav", 1, 0.2),
        desk.write("dois.mp3", b"isto nao e som"),
        desk.sound("mudo.wav", 1, 0.0),
        desk.sound("engine.wav", 1, 0.2),
        desk.sound("full.wav", 1, 0.2),
        desk.sound("ultimo.wav", 1, 0.2),
    ]);
    desk.answer.send(Ok("Um.")).unwrap();
    assert_eq!(desk.kept().name, "um.wav");
    desk.answer.send(Err(SpeechError::ModelMissing)).unwrap();
    desk.answer.send(Ok("Cheio.")).unwrap();
    desk.answer.send(Ok("Último.")).unwrap();
    assert_eq!(desk.kept().name, "ultimo.wav");
    desk.wait_for(&[
        ("dois.mp3", failed("file_unsupported")),
        ("mudo.wav", failed("file_no_speech")),
        ("engine.wav", failed("model_missing")),
        ("full.wav", failed("disk_full")),
    ]);
    // Closing a message is the same as cancelling.
    let second = desk.files.list()[1].id;
    desk.files.cancel(second);
    assert_eq!(desk.files.list().len(), 3);
}

#[test]
fn a_file_cut_short_is_kept_and_says_so() {
    let desk = Desk::new();
    let whole = std::fs::read(desk.sound("aula.wav", 10, 0.2)).unwrap();
    desk.files
        .add(vec![desk.write("aula.wav", &whole[..whole.len() / 2])]);
    desk.answer.send(Ok("Bom dia.")).unwrap();
    assert_eq!(desk.kept().text, "Bom dia.");
    desk.wait_for(&[("aula.wav", failed("file_cut_short"))]);
}

#[test]
fn a_cancelled_file_leaves_nothing_even_with_a_twin_in_the_queue() {
    let desk = Desk::new();
    let path = desk.sound("igual.wav", 1, 0.2);
    desk.files.add(vec![path.clone(), path.clone(), path]);
    let (_, piece) = desk.asked();
    let ids: Vec<u32> = desk.files.list().iter().map(|job| job.id).collect();
    desk.files.cancel(ids[0]);
    assert!(piece.is_cancelled());
    desk.files.cancel(ids[2]);
    desk.asked();
    desk.wait_for(&[("igual.wav", WORKING)]);
    assert_eq!(desk.files.list()[0].id, ids[1]);
    desk.answer.send(Ok("Só o segundo.")).unwrap();
    assert_eq!(desk.kept().text, "Só o segundo.");
    desk.wait_for(&[]);
    assert!(desk.kept.try_recv().is_err());
}

#[test]
fn a_dictation_goes_first_and_the_file_goes_on_after_it() {
    let desk = Desk::new();
    desk.files.follow(RECORDING);
    desk.files.add(vec![desk.sound("aula.wav", 1, 0.2)]);
    desk.stays_quiet();
    desk.files.follow(Activity::Idle);
    let (_, piece) = desk.asked();
    desk.files.follow(RECORDING);
    assert!(piece.is_cancelled());
    desk.files.follow(Activity::Transcribing);
    desk.files.follow(Activity::Inserting);
    desk.stays_quiet();
    desk.wait_for(&[("aula.wav", WORKING)]);
    // A reading takes nothing from it.
    desk.files.follow(Activity::Reading {
        speaking: true,
        paused: false,
    });
    desk.asked();
    desk.answer.send(Ok("Bom dia.")).unwrap();
    assert_eq!(desk.kept().text, "Bom dia.");
}

#[test]
fn closing_the_app_keeps_nothing_unfinished() {
    let desk = Desk::new();
    let path = desk.sound("aula.wav", 1, 0.2);
    desk.files.add(vec![path.clone(), path]);
    let (_, piece) = desk.asked();
    desk.files.stop();
    assert!(piece.is_cancelled());
    desk.stays_quiet();
    assert!(desk.kept.try_recv().is_err());
}
