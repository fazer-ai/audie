//! The AI the person set up, as the reading and the dictation use it.

use std::sync::Arc;
use std::time::Duration;

use audie_assistant::{
    Address, Assistant, AssistantError, ENGLISH, PORTUGUESE, Service, Texts, models,
};
use audie_contract::{
    AppError, AssistantKey, AssistantSettings, AssistantTexts, AssistantUse, Effort, Language,
    Preset, Settings, Tidy,
};
use audie_core::{NotRewritten, Passage, Rewrite};
use audie_speech::Cancel;
use audie_user_text::UserText;

use crate::keys::Keys;
use crate::native_text::is_portuguese;

pub(crate) struct Assistance {
    assistant: Assistant,
    keys: Keys,
}

impl Assistance {
    pub(crate) fn new(keys: Keys) -> Self {
        Self {
            assistant: Assistant::default(),
            keys,
        }
    }

    /// What goes over a text before it is read. None when the person does not want it.
    pub(crate) fn for_reading(self: &Arc<Self>, settings: &Settings) -> Option<Rewrite> {
        let rewrite = &settings.reading.rewrite;
        rewrite
            .enabled
            .then(|| self.rewrite(settings, AssistantUse::Reading))
    }

    /// What goes over a dictation before it is typed. `is_asked` is for this one alone.
    pub(crate) fn for_dictation(
        self: &Arc<Self>,
        settings: &Settings,
        is_asked: bool,
    ) -> Option<Rewrite> {
        (settings.dictation.tidy.always || is_asked)
            .then(|| self.rewrite(settings, AssistantUse::Dictation))
    }

    fn rewrite(self: &Arc<Self>, settings: &Settings, wanted: AssistantUse) -> Rewrite {
        let this = Arc::clone(self);
        let settings = settings.clone();
        Arc::new(move |passage, cancel| {
            this.ask(&settings, wanted, passage, false, cancel)
                .map_err(|failure| match failure {
                    Failure::Assistant(
                        error @ (AssistantError::Unfinished
                        | AssistantError::StrangeAnswer
                        | AssistantError::Unfaithful { .. }),
                    ) => NotRewritten::ThisText(AppError::new(error.code())),
                    failure => NotRewritten::Any(failure.into()),
                })
        })
    }

    /// The same as the reading and the dictation do, with a text the person is trying it on. It always
    /// asks: what is tested is the service, and how long it takes.
    pub(crate) fn try_on(
        &self,
        settings: &Settings,
        wanted: AssistantUse,
        text: &UserText,
    ) -> Result<UserText, AppError> {
        let passage = text.clone().into();
        Ok(self.ask(settings, wanted, &passage, true, &Cancel::new())?)
    }

    fn ask(
        &self,
        settings: &Settings,
        wanted: AssistantUse,
        passage: &Passage,
        is_test: bool,
        cancel: &Cancel,
    ) -> Result<UserText, Failure> {
        let mut service = self.service(&settings.assistant)?;
        if let (AssistantUse::Reading, Some(model)) = (wanted, &settings.assistant.reading_model) {
            service.model.clone_from(model);
        }
        let texts = texts_in(settings.language);
        let (text, columns) = (&passage.text, passage.columns.as_ref());
        let answer = match wanted {
            AssistantUse::Reading => {
                let saved = settings.reading.rewrite.instructions.as_deref();
                let instructions = for_reading(saved, texts);
                if is_test {
                    self.assistant
                        .for_reading_anew(&service, instructions, text, columns, cancel)
                } else {
                    self.assistant
                        .for_reading(&service, instructions, text, columns, cancel)
                }
            }
            AssistantUse::Dictation => {
                let instructions = for_dictation(&settings.dictation.tidy, texts);
                self.assistant
                    .for_dictation(&service, instructions, text, cancel)
            }
        };
        answer.map_err(|error| {
            if error != AssistantError::Cancelled {
                tracing::warn!(%error, ?wanted, "the text was not rewritten");
            }
            Failure::Assistant(error)
        })
    }

    pub(crate) fn models(&self, settings: &AssistantSettings) -> Result<Vec<String>, AppError> {
        let service = self.service(settings)?;
        models(&service, &Cancel::new()).map_err(|error| {
            tracing::warn!(%error, "the server did not say which models it has");
            AppError::new(error.code())
        })
    }

    fn service(&self, settings: &AssistantSettings) -> Result<Service, Failure> {
        let address = address(settings)?;
        Ok(Service {
            key: self.keys.get(&address)?,
            address,
            model: settings.model.clone(),
            effort: match settings.effort {
                Effort::Automatic => audie_assistant::Effort::Automatic,
                Effort::None => audie_assistant::Effort::None,
                Effort::Low => audie_assistant::Effort::Low,
                Effort::Medium => audie_assistant::Effort::Medium,
                Effort::High => audie_assistant::Effort::High,
            },
            wait: Duration::from_secs(settings.wait.into()),
        })
    }

    pub(crate) fn key(&self, settings: &AssistantSettings) -> AssistantKey {
        let Ok(address) = address(settings) else {
            return AssistantKey::Missing;
        };
        match self.keys.get(&address) {
            Ok(Some(key)) => AssistantKey::Saved { end: end_of(&key) },
            Ok(None) => AssistantKey::Missing,
            Err(_) => AssistantKey::Unavailable,
        }
    }

    /// An empty one takes it away.
    pub(crate) fn set_key(&self, settings: &AssistantSettings, key: &str) -> Result<(), AppError> {
        let address = address(settings).map_err(Failure::Assistant)?;
        let key = key.trim();
        self.keys
            .set(&address, (!key.is_empty()).then(|| key.to_owned()))
    }
}

pub(crate) fn texts(language: Language) -> AssistantTexts {
    let texts = texts_in(language);
    AssistantTexts {
        reading: texts.reading.trim().to_owned(),
        every_reading: EVERY
            .iter()
            .map(|texts| texts.reading.trim().to_owned())
            .collect(),
        dictation: texts
            .dictation
            .iter()
            .map(|(id, instructions)| Preset {
                id: (*id).to_owned(),
                instructions: (*instructions).to_owned(),
            })
            .collect(),
    }
}

const EVERY: [Texts; 2] = [ENGLISH, PORTUGUESE];

fn texts_in(language: Language) -> Texts {
    if is_portuguese(language) {
        PORTUGUESE
    } else {
        ENGLISH
    }
}

/// What the person wrote, or the one of the app. One of the app that was saved, in any language, is
/// not something the person wrote.
fn for_reading(saved: Option<&str>, texts: Texts) -> &str {
    saved
        .filter(|saved| {
            let saved = saved.trim();
            !saved.is_empty() && EVERY.iter().all(|texts| texts.reading.trim() != saved)
        })
        .unwrap_or(texts.reading)
}

/// What the person chose, or the first one when it is gone.
fn for_dictation(tidy: &Tidy, texts: Texts) -> &str {
    let own = tidy.prompts.iter().find(|prompt| prompt.id == tidy.prompt);
    if let Some(own) = own {
        return &own.instructions;
    }
    let preset = texts.dictation.iter().find(|(id, _)| *id == tidy.prompt);
    preset.unwrap_or(&texts.dictation[0]).1
}

fn address(settings: &AssistantSettings) -> Result<Address, AssistantError> {
    if settings.address.trim().is_empty() {
        return Err(AssistantError::NotSetUp);
    }
    Address::parse(&settings.address)
}

/// Four characters are what the services themselves show. A short key would be given away.
fn end_of(key: &str) -> Option<String> {
    let characters: Vec<char> = key.chars().collect();
    (characters.len() >= 20).then(|| characters[characters.len() - 4..].iter().collect())
}

enum Failure {
    Assistant(AssistantError),
    Keys(AppError),
}

impl From<AssistantError> for Failure {
    fn from(error: AssistantError) -> Self {
        Self::Assistant(error)
    }
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Self {
        Self::Keys(error)
    }
}

impl From<Failure> for AppError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Assistant(error) => Self::new(error.code()),
            Failure::Keys(error) => error,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use audie_contract::Prompt;

    use super::*;

    /// A server on this computer that gives one of `answers` to each question.
    fn server(answers: [&'static str; 2]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = Vec::new();
                // The end of the only JSON there is.
                while !asked.ends_with(b"}") {
                    let mut some = [0; 4096];
                    let count = stream.read(&mut some).unwrap();
                    asked.extend_from_slice(&some[..count]);
                }
                let body = format!(r#"{{"choices":[{{"message":{{"content":"{answer}"}}}}]}}"#);
                let length = body.len();
                let head =
                    format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {length}");
                write!(stream, "{head}\r\n\r\n{body}").unwrap();
            }
        });
        address
    }

    #[test]
    fn the_test_of_the_screen_asks_again_about_a_text_that_was_refused() {
        let mut settings = Settings::default();
        settings.assistant.address = server(["", "Deu certo."]);
        settings.assistant.model = "m".to_owned();
        settings.reading.rewrite.enabled = true;
        let keys = Keys::none_for(&address(&settings.assistant).ok().unwrap());
        let assistance = Arc::new(Assistance::new(keys));
        let text = UserText::new("Deu certo.");
        let read = assistance.for_reading(&settings).unwrap();
        assert!(read(&text.clone().into(), &Cancel::new()).is_err());
        assert!(read(&text.clone().into(), &Cancel::new()).is_err());
        let tested = assistance.try_on(&settings, AssistantUse::Reading, &text);
        assert_eq!(tested.unwrap().expose(), "Deu certo.");
    }

    #[test]
    fn a_prompt_that_was_deleted_gives_way_to_the_first_one_of_the_app() {
        let mut tidy = Tidy {
            prompt: "mine".to_owned(),
            prompts: vec![Prompt {
                id: "mine".to_owned(),
                name: "Meu".to_owned(),
                instructions: "Escreva em verso.".to_owned(),
            }],
            ..Tidy::default()
        };
        assert_eq!(for_dictation(&tidy, PORTUGUESE), "Escreva em verso.");
        tidy.prompts.clear();
        assert_eq!(for_dictation(&tidy, ENGLISH), ENGLISH.dictation[0].1);
        // The default of the settings is one that exists.
        assert_eq!(Tidy::default().prompt, ENGLISH.dictation[0].0);
    }

    #[test]
    fn only_the_end_of_a_long_key_is_shown() {
        assert_eq!(end_of("sk-0123456789abcdefWXYZ").as_deref(), Some("WXYZ"));
        assert_eq!(end_of("short-key"), None);
    }

    #[test]
    fn what_the_app_asks_for_follows_its_language_and_what_the_person_wrote_does_not() {
        for (language, texts, other) in [
            (Language::English, ENGLISH, PORTUGUESE),
            (Language::Portuguese, PORTUGUESE, ENGLISH),
        ] {
            let asked = texts_in(language);
            assert_eq!(for_reading(None, asked), texts.reading);
            assert_eq!(for_reading(Some(" "), asked), texts.reading);
            // Saved while the app was in the other language.
            assert_eq!(
                for_reading(Some(other.reading.trim()), asked),
                texts.reading
            );
            assert_eq!(for_reading(Some("Leia devagar."), asked), "Leia devagar.");
            assert_eq!(for_dictation(&Tidy::default(), asked), texts.dictation[0].1);
        }
        let ids = |texts: Texts| texts.dictation.map(|(id, _)| id);
        assert_eq!(ids(ENGLISH), ids(PORTUGUESE));
    }

    #[test]
    fn nothing_is_asked_until_the_person_wants_it() {
        let assistance = Arc::new(Assistance::new(Keys::new("test".to_owned())));
        let mut settings = Settings::default();
        assert!(assistance.for_reading(&settings).is_none());
        assert!(assistance.for_dictation(&settings, false).is_none());
        settings.reading.rewrite.enabled = true;
        let rewrite = assistance.for_reading(&settings).unwrap();
        // With no address there is nobody to ask, and the keychain is left alone.
        assert_eq!(
            rewrite(&UserText::new("oi").into(), &Cancel::new()),
            Err(NotRewritten::Any(AppError::new("assistant_not_set_up")))
        );
    }
}
