//! The AI the person set up, as the reading and the dictation use it.

use std::sync::Arc;
use std::time::Duration;

use audie_assistant::{Address, Assistant, AssistantError, FOR_READING, PRESETS, Service, models};
use audie_contract::{
    AppError, AssistantKey, AssistantSettings, AssistantTexts, AssistantUse, Effort, Preset,
    Settings, Tidy,
};
use audie_core::{NotRewritten, Rewrite};
use audie_speech::Cancel;
use audie_user_text::UserText;

use crate::keys::Keys;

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
        Arc::new(move |text, cancel| {
            this.ask(&settings, wanted, text, cancel)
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

    /// The same as the reading and the dictation do, with a text the person is trying it on.
    pub(crate) fn try_on(
        &self,
        settings: &Settings,
        wanted: AssistantUse,
        text: &UserText,
    ) -> Result<UserText, AppError> {
        Ok(self.ask(settings, wanted, text, &Cancel::new())?)
    }

    fn ask(
        &self,
        settings: &Settings,
        wanted: AssistantUse,
        text: &UserText,
        cancel: &Cancel,
    ) -> Result<UserText, Failure> {
        let mut service = self.service(&settings.assistant)?;
        if let (AssistantUse::Reading, Some(model)) = (wanted, &settings.assistant.reading_model) {
            service.model.clone_from(model);
        }
        let answer = match wanted {
            AssistantUse::Reading => {
                let own = settings.reading.rewrite.instructions.as_deref();
                let own = own.filter(|own| !own.trim().is_empty());
                let instructions = own.unwrap_or(FOR_READING);
                self.assistant
                    .for_reading(&service, instructions, text, cancel)
            }
            AssistantUse::Dictation => {
                let instructions = instructions(&settings.dictation.tidy);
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
            Ok(Some(_)) => AssistantKey::Saved,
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

pub(crate) fn texts() -> AssistantTexts {
    AssistantTexts {
        reading: FOR_READING.trim().to_owned(),
        dictation: PRESETS
            .iter()
            .map(|(id, instructions)| Preset {
                id: (*id).to_owned(),
                instructions: (*instructions).to_owned(),
            })
            .collect(),
    }
}

/// What the person chose, or the first one when it is gone.
fn instructions(tidy: &Tidy) -> &str {
    let own = tidy.prompts.iter().find(|prompt| prompt.id == tidy.prompt);
    if let Some(own) = own {
        return &own.instructions;
    }
    let preset = PRESETS.iter().find(|(id, _)| *id == tidy.prompt);
    preset.unwrap_or(&PRESETS[0]).1
}

fn address(settings: &AssistantSettings) -> Result<Address, AssistantError> {
    if settings.address.trim().is_empty() {
        return Err(AssistantError::NotSetUp);
    }
    Address::parse(&settings.address)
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
    use audie_contract::Prompt;

    use super::*;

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
        assert_eq!(instructions(&tidy), "Escreva em verso.");
        tidy.prompts.clear();
        assert_eq!(instructions(&tidy), PRESETS[0].1);
        // The default of the settings is one that exists.
        assert_eq!(Tidy::default().prompt, PRESETS[0].0);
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
            rewrite(&UserText::new("oi"), &Cancel::new()),
            Err(NotRewritten::Any(AppError::new("assistant_not_set_up")))
        );
    }
}
