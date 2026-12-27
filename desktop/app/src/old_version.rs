//! What a person who had audie 0.4 finds here. Its files are only read, so going back to it works.

use std::path::Path;
use std::time::Duration;

use audie_contract::{HistoryKeep, Pronunciation};
use audie_history::import::{OldProfile, OldSettings};
use audie_history::{History, Retention};
use audie_settings::{Origin, SettingsStore};

use crate::voices::id_from_old;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn was_here(data: &Path) -> bool {
    OldProfile::find(data).is_some()
}

/// Only on the first run: after that, the settings here are the ones that count.
pub(crate) fn bring_settings(data: &Path, settings: &SettingsStore) {
    if settings.origin() != Origin::New {
        return;
    }
    let Some(old) = OldProfile::find(data) else {
        return;
    };
    let old = match old.settings() {
        Ok(Some(old)) => old,
        Ok(None) => return,
        Err(error) => {
            tracing::error!(%error, "the settings of the older version did not come");
            return;
        }
    };
    for skipped in &old.skipped {
        tracing::warn!(field = skipped.field, reason = ?skipped.reason, "an old setting was left out");
    }
    let new = translate(old);
    match settings.update(|settings| *settings = new) {
        Ok(_) => tracing::info!("the settings of the older version came"),
        Err(error) => tracing::error!(%error, "the settings of the older version were not saved"),
    }
}

fn translate(old: OldSettings) -> audie_contract::Settings {
    let mut new = old.settings;
    new.reading.voices = std::mem::take(&mut new.reading.voices)
        .into_iter()
        .map(|(language, voice)| {
            let base = language.split('-').next().unwrap_or(&language).to_owned();
            (base, id_from_old(&voice))
        })
        .collect();
    new.reading.dictionary = old
        .rules
        .into_iter()
        .map(|rule| Pronunciation {
            term: rule.term,
            replacement: rule.replacement,
            case_sensitive: rule.case_sensitive,
            enabled: rule.enabled,
        })
        .collect();
    match old.retention {
        Retention::Everything => new.history.keep = HistoryKeep::Forever,
        Retention::For(age) if age <= DAY * 7 => new.history.keep = HistoryKeep::Week,
        Retention::For(age) if age <= DAY * 31 => new.history.keep = HistoryKeep::Month,
        Retention::For(_) => new.history.keep = HistoryKeep::Year,
        Retention::Newest(0) => new.reading.keep_history = false,
        // The limit there was a number and here it is an age: any age would delete what they had kept.
        Retention::Newest(_) => new.history.keep = HistoryKeep::Forever,
    }
    new
}

/// Says whether anything came. What came once does not come again, even after it is deleted here.
pub(crate) fn bring_history(data: &Path, history: &History) -> bool {
    let Some(old) = OldProfile::find(data) else {
        return false;
    };
    let result = old.import_history(history);
    if let Some(error) = &result.stopped {
        tracing::error!(%error, "the history of the older version stopped halfway");
    }
    if result.imported > 0 {
        tracing::info!(
            imported = result.imported,
            without_audio = result.without_audio,
            damaged = result.damaged,
            "the history of the older version came"
        );
    }
    result.imported > 0
}

#[cfg(test)]
mod tests {
    use audie_contract::Settings;

    use super::*;

    #[test]
    fn the_choices_of_the_older_version_mean_the_same_here() {
        let mut settings = Settings::default();
        let voices = &mut settings.reading.voices;
        voices.insert("pt-BR".to_owned(), "pf_beatriz".to_owned());
        voices.insert("en-US".to_owned(), "af_heart".to_owned());
        let new = translate(OldSettings {
            settings,
            rules: Vec::new(),
            retention: Retention::For(DAY * 14),
            skipped: Vec::new(),
        });
        assert_eq!(
            new.reading.voices.into_iter().collect::<Vec<_>>(),
            [
                ("en".to_owned(), "kokoro/af_heart".to_owned()),
                ("pt".to_owned(), "canora-portuguese/pf_beatriz".to_owned())
            ]
        );
        assert_eq!(new.history.keep, HistoryKeep::Month);
    }

    #[test]
    fn readings_kept_by_number_are_not_deleted_by_age() {
        let keep = |limit| {
            translate(OldSettings {
                settings: Settings::default(),
                rules: Vec::new(),
                retention: Retention::Newest(limit),
                skipped: Vec::new(),
            })
        };
        assert_eq!(keep(100).history.keep, HistoryKeep::Forever);
        assert!(!keep(0).reading.keep_history);
    }
}
