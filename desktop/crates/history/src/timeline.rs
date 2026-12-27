//! The word timeline as it is saved. The old app wrote the same JSON, in a file beside the sound.

use audie_timeline::{HISTORY_TIMELINE_VERSION, HistoryTimeline};
use serde::Deserialize;

use crate::HistoryError;

pub(crate) fn encode(timeline: &HistoryTimeline) -> Result<String, HistoryError> {
    serde_json::to_string(timeline).map_err(HistoryError::Timeline)
}

/// The saved timeline in the shape of this version. None when a newer version wrote it or it is
/// damaged: the reading only loses its highlight.
pub(crate) fn decode(json: &[u8]) -> Option<HistoryTimeline> {
    // Each version keeps its shape here when the next one comes: an arm below reads the old shape
    // and turns it into the current one.
    const _: () = assert!(
        HISTORY_TIMELINE_VERSION == 1,
        "add the step that reads the previous version"
    );

    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }
    let Versioned { version } = serde_json::from_slice(json).ok()?;
    match version {
        1 => serde_json::from_slice(json).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSION_1: &str =
        r#"{"version":1,"display_text":"Bom dia.","sample_rate":24000,"chunks":[]}"#;

    #[test]
    fn a_saved_timeline_comes_back_the_same() {
        let timeline = decode(VERSION_1.as_bytes()).unwrap();
        assert_eq!(timeline.sample_rate, 24_000);
        assert_eq!(encode(&timeline).unwrap(), VERSION_1);
    }

    #[test]
    fn a_timeline_this_version_cannot_read_is_no_timeline() {
        for json in [
            VERSION_1.replace(":1,", ":2,").as_str(),
            VERSION_1.replace(":1,", ":0,").as_str(),
            r#"{"version":1,"chunks":"another shape"}"#,
            "not json",
            "",
        ] {
            assert_eq!(decode(json.as_bytes()), None, "{json}");
        }
    }
}
