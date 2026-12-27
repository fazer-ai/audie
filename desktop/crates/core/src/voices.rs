use std::collections::BTreeMap;

use audie_text::language::Lang;

/// A voice that can read now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledVoice {
    pub id: String,
    /// `pt-BR`.
    pub language: String,
}

/// The voice for each language, with `own`, the language of the person, first.
///
/// `installed` comes with the better voices first. `chosen` is by language without region, as the
/// settings keep it. A chosen voice that is gone gives way to the best one there is.
#[must_use]
pub fn voices_to_read(
    installed: &[InstalledVoice],
    chosen: &BTreeMap<String, String>,
    own: &str,
) -> Vec<(Lang, String)> {
    let mut bases: Vec<&str> = Vec::new();
    for voice in installed {
        let base = base(&voice.language);
        if !bases.contains(&base) {
            bases.push(base);
        }
    }
    bases.sort_by_key(|language| *language != base(own));
    bases
        .into_iter()
        .filter_map(|language| {
            let mut of_language = installed.iter().filter(|v| base(&v.language) == language);
            let voice = chosen
                .get(language)
                .and_then(|id| installed.iter().find(|voice| voice.id == *id))
                .or_else(|| {
                    // Portuguese is Brazilian and English American, unless there is only the other.
                    let usual = Lang::from_tag(language)?.tag();
                    of_language
                        .clone()
                        .find(|voice| voice.language == usual)
                        .or_else(|| of_language.next())
                })?;
            Some((Lang::from_tag(&voice.language)?, voice.id.clone()))
        })
        .collect()
}

fn base(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed() -> Vec<InstalledVoice> {
        [
            ("beatriz", "pt-BR"),
            ("daniel", "en-GB"),
            ("joana", "pt-PT"),
            ("samantha", "en-US"),
            ("luciana", "pt-BR"),
            ("satu", "fi-FI"),
        ]
        .map(|(id, language)| InstalledVoice {
            id: id.to_owned(),
            language: language.to_owned(),
        })
        .to_vec()
    }

    fn read(chosen: &[(&str, &str)], own: &str) -> Vec<(Lang, String)> {
        let chosen = chosen
            .iter()
            .map(|(language, id)| ((*language).to_owned(), (*id).to_owned()))
            .collect();
        voices_to_read(&installed(), &chosen, own)
    }

    #[test]
    fn the_language_of_the_person_comes_first_and_the_usual_region_wins() {
        let english = (Lang::EnUs, "samantha".to_owned());
        let portuguese = (Lang::PtBr, "beatriz".to_owned());
        assert_eq!(read(&[], "en-US"), [english.clone(), portuguese.clone()]);
        assert_eq!(read(&[], "pt-BR"), [portuguese, english]);
    }

    #[test]
    fn a_choice_is_kept_with_its_region_and_one_that_is_gone_is_not() {
        let voices = read(&[("en", "daniel"), ("pt", "removed")], "pt");
        assert_eq!(
            voices,
            [
                (Lang::PtBr, "beatriz".to_owned()),
                (Lang::EnGb, "daniel".to_owned())
            ]
        );
    }
}
