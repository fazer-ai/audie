use audie_speech::SpeechError;

/// A language Kokoro-82M was trained on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    AmericanEnglish,
    BritishEnglish,
    Spanish,
    French,
    Hindi,
    Italian,
    Japanese,
    BrazilianPortuguese,
    Mandarin,
}

impl Language {
    /// The language tag shown for a voice.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::AmericanEnglish => "en-US",
            Self::BritishEnglish => "en-GB",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::Hindi => "hi",
            Self::Italian => "it",
            Self::Japanese => "ja",
            Self::BrazilianPortuguese => "pt-BR",
            Self::Mandarin => "zh",
        }
    }

    /// The language of a tag or locale (`pt-BR`, `pt_BR`, `en`, `zh-Hans`). A bare `en` is American
    /// and every Portuguese is Brazilian.
    fn from_tag(tag: &str) -> Option<Self> {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let base = tag.split('-').next().unwrap_or_default();
        Some(match base {
            "en" if matches!(tag.as_str(), "en-gb" | "en-uk") => Self::BritishEnglish,
            "en" => Self::AmericanEnglish,
            "es" => Self::Spanish,
            "fr" => Self::French,
            "hi" => Self::Hindi,
            "it" => Self::Italian,
            "ja" => Self::Japanese,
            "pt" => Self::BrazilianPortuguese,
            // No voice speaks Cantonese, and Mandarin is the closest there is.
            "zh" | "cmn" | "yue" => Self::Mandarin,
            _ => return None,
        })
    }

    /// The language of a voice id such as `pf_dora`: a letter for the language, one for the gender
    /// and an underscore.
    pub(crate) fn of_voice(id: &str) -> Option<Self> {
        let [letter, b'f' | b'm', b'_', ..] = id.as_bytes() else {
            return None;
        };
        Some(match letter {
            b'a' => Self::AmericanEnglish,
            b'b' => Self::BritishEnglish,
            b'e' => Self::Spanish,
            b'f' => Self::French,
            b'h' => Self::Hindi,
            b'i' => Self::Italian,
            b'j' => Self::Japanese,
            b'p' => Self::BrazilianPortuguese,
            b'z' => Self::Mandarin,
            _ => return None,
        })
    }

    /// The language to pronounce a request in. A text in another language than the voice's keeps its
    /// own pronunciation, and a tag with no region (`en`) keeps the accent of a voice that speaks it.
    pub(crate) fn for_request(tag: Option<&str>, voice: Self) -> Result<Self, SpeechError> {
        let Some(tag) = tag else {
            return Ok(voice);
        };
        let asked = Self::from_tag(tag).ok_or_else(|| SpeechError::UnsupportedLanguage {
            language: tag.to_owned(),
        })?;
        let same_accent = asked.is_english() && voice.is_english() && !tag.contains(['-', '_']);
        Ok(if same_accent { voice } else { asked })
    }

    fn is_english(self) -> bool {
        matches!(self, Self::AmericanEnglish | Self::BritishEnglish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::{AmericanEnglish, BrazilianPortuguese, BritishEnglish, Mandarin};

    #[test]
    fn tags_and_locales_name_a_language() {
        for (tag, language) in [
            ("pt_BR", Some(BrazilianPortuguese)),
            ("pt-PT", Some(BrazilianPortuguese)),
            ("en", Some(AmericanEnglish)),
            ("en_GB", Some(BritishEnglish)),
            ("zh-Hans-CN", Some(Mandarin)),
            ("yue-HK", Some(Mandarin)),
            ("de-DE", None),
            ("", None),
        ] {
            assert_eq!(Language::from_tag(tag), language, "{tag}");
        }
    }

    #[test]
    fn a_voice_id_carries_its_language() {
        for (id, language) in [
            ("pf_dora", Some(BrazilianPortuguese)),
            ("bm_george", Some(BritishEnglish)),
            ("zf_xiaobei", Some(Mandarin)),
            ("ryan", None),
            ("p", None),
            ("xf_ana", None),
        ] {
            assert_eq!(Language::of_voice(id), language, "{id}");
        }
    }

    #[test]
    fn a_request_is_pronounced_in_its_own_language() {
        let of = |tag, voice| Language::for_request(tag, voice);
        assert_eq!(of(None, BritishEnglish), Ok(BritishEnglish));
        assert_eq!(of(Some("en"), BritishEnglish), Ok(BritishEnglish));
        assert_eq!(of(Some("en-US"), BritishEnglish), Ok(AmericanEnglish));
        assert_eq!(of(Some("en"), BrazilianPortuguese), Ok(AmericanEnglish));
        assert_eq!(of(Some("pt-BR"), AmericanEnglish), Ok(BrazilianPortuguese));
        assert_eq!(
            of(Some("de"), AmericanEnglish),
            Err(SpeechError::UnsupportedLanguage {
                language: "de".into()
            })
        );
    }
}
