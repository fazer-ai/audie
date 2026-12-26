use audie_speech::VoiceInfo;

use crate::system;

const SIRI: &str = "com.apple.siri.";
const COMPACT: &str = "com.apple.voice.compact.";
const SUPER_COMPACT: &str = "com.apple.voice.super-compact.";
const CURRENT: &str = "com.apple.voice.";

/// How good a voice sounds, as the system grades it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Basic,
    Enhanced,
    Premium,
}

/// A voice installed on this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// The system's identifier. It stays the same when the language of the system changes, and the
    /// name does not.
    pub id: String,
    pub name: String,
    /// Language and region (`pt-BR`).
    pub language: String,
    pub quality: Quality,
}

impl From<Voice> for VoiceInfo {
    fn from(voice: Voice) -> Self {
        Self {
            id: voice.id,
            name: voice.name,
            language: voice.language,
        }
    }
}

/// The voices worth reading with, by language and best first, so the first one of a language is its
/// best. It asks the system every time (about 0.1 s for 180 voices), because the person can install a
/// voice while the app runs.
#[must_use]
pub fn installed_voices() -> Vec<Voice> {
    offered(system::voices())
}

/// A voice as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listed {
    pub voice: Voice,
    /// A novelty voice (Bells, Zarvox) or the Personal Voice of the person.
    pub special: bool,
}

fn offered(listed: Vec<Listed>) -> Vec<Voice> {
    let mut voices: Vec<Voice> = listed
        .into_iter()
        .filter(is_offered)
        .map(|listed| with_full_name(listed.voice))
        .collect();
    voices.sort_by(|a, b| {
        (&a.language, b.quality, &a.name, &a.id).cmp(&(&b.language, a.quality, &b.name, &b.id))
    });
    voices.dedup_by(|a, b| a.id == b.id);
    voices
}

/// The current voices and the Siri ones the system lends to apps. Out go the robotic families
/// (Eloquence, MacinTalk) and the super compact voices, the smallest and poorest size.
fn is_offered(listed: &Listed) -> bool {
    let id = listed.voice.id.as_str();
    !listed.special
        && (id.starts_with(CURRENT) || id.starts_with(SIRI))
        && !id.starts_with(SUPER_COMPACT)
}

/// The system calls a Siri voice just "Voice 2".
fn with_full_name(mut voice: Voice) -> Voice {
    if voice.id.starts_with(SIRI) {
        voice.name = format!("Siri {}", voice.name);
    }
    voice
}

/// The kinds of voice that take the speaking rate differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    Compact,
    Siri,
    Other,
}

impl Family {
    pub(crate) fn of(id: &str) -> Self {
        if id.starts_with(COMPACT) {
            Self::Compact
        } else if id.starts_with(SIRI) {
            Self::Siri
        } else {
            Self::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(id: &str, name: &str, language: &str, quality: Quality) -> Listed {
        Listed {
            voice: Voice {
                id: id.into(),
                name: name.into(),
                language: language.into(),
                quality,
            },
            special: false,
        }
    }

    #[test]
    fn novelty_robotic_and_super_compact_voices_are_left_out() {
        let mut novelty = listed(
            "com.apple.voice.compact.en-US.Bells",
            "Bells",
            "en-US",
            Quality::Basic,
        );
        novelty.special = true;
        let basic = |id, name| listed(id, name, "pt-BR", Quality::Basic);
        let voices = offered(vec![
            basic("com.apple.eloquence.pt-BR.Eddy", "Eddy"),
            basic("com.apple.speech.synthesis.voice.Fred", "Fred"),
            basic("com.apple.voice.super-compact.pt-BR.Luciana", "Luciana"),
            novelty,
            basic("com.apple.voice.compact.pt-BR.Luciana", "Luciana"),
        ]);
        let ids: Vec<_> = voices.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["com.apple.voice.compact.pt-BR.Luciana"]);
    }

    #[test]
    fn voices_come_by_language_and_best_first() {
        let premium = listed(
            "com.apple.voice.premium.pt-BR.Luciana",
            "Luciana",
            "pt-BR",
            Quality::Premium,
        );
        let voices = offered(vec![
            listed(
                "com.apple.voice.compact.pt-BR.Luciana",
                "Luciana",
                "pt-BR",
                Quality::Basic,
            ),
            listed(
                "com.apple.siri.natural.Sandra",
                "Voz 2",
                "pt-BR",
                Quality::Enhanced,
            ),
            premium.clone(),
            listed(
                "com.apple.voice.compact.en-US.Samantha",
                "Samantha",
                "en-US",
                Quality::Basic,
            ),
            premium,
        ]);
        let got: Vec<_> = voices
            .iter()
            .map(|v| (v.language.as_str(), v.quality, v.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("en-US", Quality::Basic, "Samantha"),
                ("pt-BR", Quality::Premium, "Luciana"),
                ("pt-BR", Quality::Enhanced, "Siri Voz 2"),
                ("pt-BR", Quality::Basic, "Luciana"),
            ]
        );
    }
}
