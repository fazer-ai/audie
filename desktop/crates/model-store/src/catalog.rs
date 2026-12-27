use std::collections::HashSet;

use serde::Deserialize;

use crate::Sha256Digest;

/// The models an app offers, checked when it is made.
#[derive(Debug, Clone)]
pub struct Catalog {
    models: Vec<ModelEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    models: Vec<ModelEntry>,
}

/// One model, and everything a person should know before downloading it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelEntry {
    /// Also the name of its folder.
    pub id: String,
    /// What it is for, in the words of the app.
    pub kind: String,
    pub name: String,
    /// The page of the model.
    pub source: String,
    /// The languages it handles, as BCP 47 tags (`pt-BR`, `en`).
    pub languages: Vec<String>,
    /// The languages it is the first choice for. A tag covers its regions: `pt` is also `pt-BR`.
    pub recommended_for: Vec<String>,
    pub licence: Licence,
    pub files: Vec<ModelFile>,
}

/// The terms of a model. The app shows them next to it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Licence {
    /// The SPDX identifier.
    pub id: String,
    pub url: String,
    /// Who made it and what was changed, which some licences require to be visible.
    pub credit: String,
}

/// One file of a model. Other bytes need another `name`, or an installed copy of the older ones is
/// taken for this file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelFile {
    /// The name in the folder of the model.
    pub name: String,
    pub url: String,
    /// In bytes, exactly.
    pub size: u64,
    pub sha256: Sha256Digest,
}

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("the catalog could not be read: {0}")]
    Unreadable(#[from] serde_json::Error),
    /// Folders and files are made with these names, on systems that disagree about most characters.
    #[error("{name:?} cannot name a folder or a file")]
    UnsafeName { name: String },
    #[error("{name} appears twice")]
    Repeated { name: String },
    #[error("{model} has no files")]
    NoFiles { model: String },
    #[error("{url} is not https")]
    NotHttps { url: String },
    #[error("two models are the first choice for {language}")]
    TwoFirstChoices { language: String },
}

impl Catalog {
    pub fn new(models: Vec<ModelEntry>) -> Result<Self, CatalogError> {
        check(&models)?;
        Ok(Self { models })
    }

    pub fn from_json(json: &str) -> Result<Self, CatalogError> {
        let read: Unchecked = serde_json::from_str(json)?;
        Self::new(read.models)
    }

    #[must_use]
    pub fn models(&self) -> &[ModelEntry] {
        &self.models
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    /// The first choice of a kind for a language. The most specific tag wins: `pt-BR` is looked up
    /// as itself and then as `pt`.
    #[must_use]
    pub fn recommended(&self, kind: &str, language: &str) -> Option<&ModelEntry> {
        let mut tag = language;
        loop {
            let found = self.models.iter().find(|m| {
                m.kind == kind
                    && m.recommended_for
                        .iter()
                        .any(|l| l.eq_ignore_ascii_case(tag))
            });
            if found.is_some() {
                return found;
            }
            tag = tag.rsplit_once('-')?.0;
        }
    }
}

impl ModelEntry {
    /// The bytes of all its files.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

fn check(models: &[ModelEntry]) -> Result<(), CatalogError> {
    let mut ids = HashSet::new();
    let mut first_choices = HashSet::new();
    for model in models {
        claim_name(&mut ids, &model.id)?;
        if model.files.is_empty() {
            return Err(CatalogError::NoFiles {
                model: model.id.clone(),
            });
        }
        let mut names = HashSet::new();
        for file in &model.files {
            claim_name(&mut names, &file.name)?;
            if !(file.url.starts_with("https://") || is_this_computer(&file.url)) {
                return Err(CatalogError::NotHttps {
                    url: file.url.clone(),
                });
            }
        }
        for language in &model.recommended_for {
            if !first_choices.insert((&model.kind, language.to_ascii_lowercase())) {
                return Err(CatalogError::TwoFirstChoices {
                    language: language.clone(),
                });
            }
        }
    }
    Ok(())
}

/// Two names that differ only in case are one file on macOS and Windows.
fn claim_name(taken: &mut HashSet<String>, name: &str) -> Result<(), CatalogError> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let safe = !name.is_empty()
        && name.chars().all(allowed)
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.ends_with(crate::layout::PART_SUFFIX);
    if !safe {
        return Err(CatalogError::UnsafeName {
            name: name.to_owned(),
        });
    }
    if !taken.insert(name.to_ascii_lowercase()) {
        return Err(CatalogError::Repeated {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// Traffic that never leaves the computer needs no encryption, and a test server has none.
fn is_this_computer(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, recommended_for: &[&str]) -> ModelEntry {
        ModelEntry {
            id: id.into(),
            kind: "voice".into(),
            name: id.into(),
            source: String::new(),
            languages: Vec::new(),
            recommended_for: recommended_for.iter().map(|l| (*l).into()).collect(),
            licence: Licence {
                id: "MIT".into(),
                url: String::new(),
                credit: String::new(),
            },
            files: vec![ModelFile {
                name: "model.bin".into(),
                url: "https://example.com/model.bin".into(),
                size: 1,
                sha256: [0; 32].into(),
            }],
        }
    }

    #[test]
    fn the_most_specific_language_wins() {
        let catalog = Catalog::new(vec![entry("wide", &["pt"]), entry("narrow", &["pt-BR"])]);
        let catalog = catalog.unwrap();
        let pick = |language| {
            catalog
                .recommended("voice", language)
                .map(|m| m.id.as_str())
        };
        assert_eq!(pick("pt-BR"), Some("narrow"));
        assert_eq!(pick("pt-br"), Some("narrow"));
        assert_eq!(pick("pt-PT"), Some("wide"));
        assert_eq!(pick("en"), None);
        assert!(catalog.recommended("ears", "pt").is_none());
    }

    #[test]
    fn a_name_that_leaves_the_folder_is_refused() {
        for name in ["", "..", ".staging", "a/b", "a\\b", "C:x", "x.part", "x."] {
            let mut model = entry("model", &[]);
            model.files[0].name = name.into();
            let refused = Catalog::new(vec![model]);
            assert!(
                matches!(refused, Err(CatalogError::UnsafeName { .. })),
                "{name}"
            );
            let refused = Catalog::new(vec![entry(name, &[])]);
            assert!(
                matches!(refused, Err(CatalogError::UnsafeName { .. })),
                "{name}"
            );
        }
    }

    #[test]
    fn repeated_names_and_first_choices_are_refused() {
        let twice = Catalog::new(vec![entry("model", &[]), entry("Model", &[])]);
        assert!(matches!(twice, Err(CatalogError::Repeated { .. })));
        let both = Catalog::new(vec![entry("a", &["pt"]), entry("b", &["PT"])]);
        assert!(matches!(both, Err(CatalogError::TwoFirstChoices { .. })));
        let mut empty = entry("a", &[]);
        empty.files.clear();
        let empty = Catalog::new(vec![empty]);
        assert!(matches!(empty, Err(CatalogError::NoFiles { .. })));
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        let with_url = |url: &str| {
            let mut model = entry("model", &[]);
            model.files[0].url = url.into();
            Catalog::new(vec![model])
        };
        assert!(with_url("http://127.0.0.1:8080/x").is_ok());
        for url in [
            "http://example.com/x",
            "http://127.0.0.1.example.com/x",
            "x",
        ] {
            assert!(
                matches!(with_url(url), Err(CatalogError::NotHttps { .. })),
                "{url}"
            );
        }
    }
}
