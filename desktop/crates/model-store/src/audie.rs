//! The models of audie. The rest of the crate knows no model by name.

use crate::{Catalog, CatalogError};

/// The kind of the models that turn speech into text.
pub const DICTATION: &str = "dictation";
/// The kind of the models that turn text into speech.
pub const READING: &str = "reading";
/// The kind of the models that find the text in a picture. macOS and Windows do it by themselves.
pub const PICTURES: &str = "pictures";

/// Models the app offered once. What is left of them is deleted.
pub const RETIRED: [&str; 1] = ["canora-portuguese"];

/// The models the app offers.
pub fn audie_catalog() -> Result<Catalog, CatalogError> {
    Catalog::from_json(include_str!("../catalog/audie.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recommended(kind: &str, language: &str) -> Option<String> {
        let catalog = audie_catalog().unwrap();
        catalog.recommended(kind, language).map(|m| m.id.clone())
    }

    #[test]
    fn the_catalog_is_valid_and_has_the_models_of_the_app() {
        let catalog = audie_catalog().unwrap();
        let ids: Vec<_> = catalog.models().iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["parakeet-ultra", "kokoro", "pp-ocrv5"]);
        assert!(!ids.iter().any(|id| RETIRED.contains(id)));
    }

    #[test]
    fn each_language_gets_its_model() {
        assert_eq!(
            recommended(DICTATION, "pt-BR").as_deref(),
            Some("parakeet-ultra")
        );
        assert_eq!(recommended(READING, "pt-BR").as_deref(), Some("kokoro"));
        assert_eq!(recommended(READING, "en-US").as_deref(), Some("kokoro"));
        assert_eq!(recommended(PICTURES, "pt-BR").as_deref(), Some("pp-ocrv5"));
        assert_eq!(recommended(DICTATION, "ja"), None);
    }

    /// A branch or a tag that moves would start giving other bytes.
    #[test]
    fn hugging_face_files_are_pinned_to_a_commit() {
        for file in audie_catalog()
            .unwrap()
            .models()
            .iter()
            .flat_map(|m| &m.files)
        {
            if let Some((_, path)) = file.url.split_once("/resolve/") {
                let revision = path.split('/').next().unwrap();
                assert_eq!(revision.len(), 40, "{}", file.url);
                assert!(revision.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }
}
