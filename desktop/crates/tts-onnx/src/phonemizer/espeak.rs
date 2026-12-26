use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::process::Process;
use super::{Phonemizer, PhonemizerError};
use crate::Language;

/// eSpeak NG as a program of its own. It is under the GPL, so nothing here links to it: text goes in
/// by its input and phonemes come out by its output.
///
/// It starts at the first text of each language and stays, since starting it for each text costs
/// tens of times more than an answer. One that ended is started again once.
pub struct Espeak(Running<Process>);

impl Espeak {
    /// `program` is the `espeak-ng` executable and `data` its `espeak-ng-data` folder. Starts
    /// nothing yet.
    pub fn new(program: &Path, data: &Path) -> Result<Self, PhonemizerError> {
        // Without its phoneme table it starts, complains and answers nothing.
        for path in [program, &data.join("phontab")] {
            if !path.is_file() {
                return Err(PhonemizerError::Missing {
                    path: path.to_owned(),
                });
            }
        }
        let program = absolute(program)?;
        let data = absolute(data)?;
        Ok(Self(Running::new(move |language| {
            Process::start(&program, &data, voice(language))
        })))
    }
}

impl Phonemizer for Espeak {
    fn ipa(
        &mut self,
        language: Language,
        segments: &[&str],
    ) -> Result<Vec<String>, PhonemizerError> {
        self.0.ask_all(language, segments, Process::ask)
    }
}

/// It runs in another folder, so a relative path would name another file there.
fn absolute(path: &Path) -> Result<PathBuf, PhonemizerError> {
    std::path::absolute(path).map_err(|_| PhonemizerError::Missing {
        path: path.to_owned(),
    })
}

/// The espeak-ng voice of each language.
fn voice(language: Language) -> &'static str {
    match language {
        Language::AmericanEnglish => "en-us",
        Language::BritishEnglish => "en-gb",
        Language::Spanish => "es",
        Language::French => "fr",
        Language::Hindi => "hi",
        Language::Italian => "it",
        Language::Japanese => "ja",
        Language::BrazilianPortuguese => "pt-br",
        Language::Mandarin => "cmn",
    }
}

type Start<P> = dyn Fn(Language) -> Result<P, PhonemizerError> + Send;

/// The programs that run, one for each language.
struct Running<P> {
    start: Box<Start<P>>,
    programs: HashMap<Language, P>,
}

impl<P> Running<P> {
    fn new(start: impl Fn(Language) -> Result<P, PhonemizerError> + Send + 'static) -> Self {
        Self {
            start: Box::new(start),
            programs: HashMap::new(),
        }
    }

    fn ask_all(
        &mut self,
        language: Language,
        segments: &[&str],
        ask: impl Fn(&mut P, &str) -> Result<String, PhonemizerError>,
    ) -> Result<Vec<String>, PhonemizerError> {
        let all = |program: &mut P| segments.iter().map(|s| ask(program, s)).collect();
        // Taken out, so that one that fails is dropped and not asked again.
        if let Some(mut program) = self.programs.remove(&language) {
            match all(&mut program) {
                Ok(answers) => {
                    self.programs.insert(language, program);
                    return Ok(answers);
                }
                Err(error) => tracing::warn!(%error, "espeak-ng will be started again"),
            }
        }
        let mut program = (self.start)(language)?;
        let answers = all(&mut program)?;
        self.programs.insert(language, program);
        Ok(answers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use Language::{AmericanEnglish, BrazilianPortuguese};

    /// A program that answers `answers` segments and then is gone.
    struct Fake {
        number: usize,
        answers: usize,
    }

    fn ask(fake: &mut Fake, segment: &str) -> Result<String, PhonemizerError> {
        if fake.answers == 0 {
            return Err(PhonemizerError::Stopped {
                detail: "gone".into(),
            });
        }
        fake.answers -= 1;
        Ok(format!("{segment}{}", fake.number))
    }

    fn running(answers: usize) -> (Running<Fake>, Arc<AtomicUsize>) {
        let started = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&started);
        let running = Running::new(move |_| {
            let number = count.fetch_add(1, Ordering::Relaxed) + 1;
            Ok(Fake { number, answers })
        });
        (running, started)
    }

    #[test]
    fn a_program_is_started_once_for_each_language() {
        let (mut running, started) = running(100);
        for _ in 0..3 {
            let got = running.ask_all(BrazilianPortuguese, &["a", "b"], ask);
            assert_eq!(got.unwrap(), ["a1", "b1"]);
        }
        let got = running.ask_all(AmericanEnglish, &["c"], ask);
        assert_eq!(got.unwrap(), ["c2"]);
        assert_eq!(started.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_program_that_ended_is_started_again_and_the_text_asked_whole() {
        let (mut running, started) = running(3);
        running.ask_all(AmericanEnglish, &["a", "b"], ask).unwrap();
        let got = running.ask_all(AmericanEnglish, &["c", "d"], ask);
        assert_eq!(got.unwrap(), ["c2", "d2"]);
        assert_eq!(started.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_new_program_that_fails_is_not_started_over_and_over() {
        let (mut running, started) = running(1);
        assert!(running.ask_all(AmericanEnglish, &["a", "b"], ask).is_err());
        assert_eq!(started.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_missing_file_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("espeak-ng");
        let missing = |path: PathBuf| Some(PhonemizerError::Missing { path });
        let new = || Espeak::new(&program, folder.path()).err();
        assert_eq!(new(), missing(program.clone()));
        std::fs::write(&program, "").unwrap();
        assert_eq!(new(), missing(folder.path().join("phontab")));
    }
}
