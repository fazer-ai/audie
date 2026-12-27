//! When the highlight is drawn over the source app, and when the app shows the
//! text itself instead, in its overlay.

/// Why a segment is read with the text in the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fallback {
    /// The user turned the in-place highlight off.
    Disabled,
    /// No clean selection read matches the segment (a preview, a restart,
    /// a platform without it).
    NoAnchor,
    /// The selection came from the synthetic copy: where it is in the app
    /// is unknown.
    SyntheticCopy,
    /// The app exposes no range or text marker path for the selection.
    NoPath,
    /// The display text cannot be mapped back to the selection.
    NoMap,
    /// The first word's rectangle makes no sense (Chrome's zero
    /// rectangles, a whole display, off the element).
    ImplausibleFirstWord,
    /// The app's text at a word's range is not the text that was selected
    /// (it was edited, or the indexes differ).
    VerifyMismatch,
    /// The element holding the text is gone.
    ElementGone,
    /// The source window is minimized or on another workspace.
    WindowHidden,
}

/// How a moment of the read is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Drawn over the source app. `word`: the word too, not only the
    /// sentence.
    InPlace { word: bool },
    /// In the overlay, with the text.
    Overlay(Fallback),
}

/// How the selection of a segment was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Capture {
    /// None matches the segment.
    Missing,
    /// Through the synthetic copy.
    Copy,
    /// Through Accessibility, without a path to place a range.
    NoPath,
    /// Through Accessibility, with a range or text marker path.
    Anchored,
}

/// What is known about a segment and the moment being shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Facts {
    pub enabled: bool,
    pub capture: Capture,
    pub mapped: bool,
    /// The first word's rectangle was plausible when the segment began.
    pub first_word_plausible: bool,
    /// Every word drawn so far matched the selected text.
    pub verified: bool,
    pub element_alive: bool,
    pub window_visible: bool,
    /// The chunk being read was rewritten by the LLM: it has no words.
    pub chunk_rewritten: bool,
    /// The user wants the word marked, not only the sentence.
    pub word_highlight: bool,
}

/// The mode for a moment of the read. The checks run in the order a
/// segment meets them: the setting, how the selection was read, the map,
/// the first word, then what can change while it is read.
pub(crate) fn decide(f: &Facts) -> Mode {
    let fallback = if !f.enabled {
        Some(Fallback::Disabled)
    } else {
        match f.capture {
            Capture::Missing => Some(Fallback::NoAnchor),
            Capture::Copy => Some(Fallback::SyntheticCopy),
            Capture::NoPath => Some(Fallback::NoPath),
            Capture::Anchored if !f.mapped => Some(Fallback::NoMap),
            Capture::Anchored if !f.first_word_plausible => Some(Fallback::ImplausibleFirstWord),
            Capture::Anchored if !f.element_alive => Some(Fallback::ElementGone),
            Capture::Anchored if !f.verified => Some(Fallback::VerifyMismatch),
            Capture::Anchored if !f.window_visible => Some(Fallback::WindowHidden),
            Capture::Anchored => None,
        }
    };
    match fallback {
        Some(why) => Mode::Overlay(why),
        // A rewritten chunk lights only its sentence.
        None => Mode::InPlace {
            word: f.word_highlight && !f.chunk_rewritten,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: Facts = Facts {
        enabled: true,
        capture: Capture::Anchored,
        mapped: true,
        first_word_plausible: true,
        verified: true,
        element_alive: true,
        window_visible: true,
        chunk_rewritten: false,
        word_highlight: true,
    };

    #[test]
    fn the_fallback_table() {
        let rows: [(Facts, Mode); 12] = [
            (OK, Mode::InPlace { word: true }),
            (
                Facts {
                    enabled: false,
                    ..OK
                },
                Mode::Overlay(Fallback::Disabled),
            ),
            (
                Facts {
                    capture: Capture::Missing,
                    ..OK
                },
                Mode::Overlay(Fallback::NoAnchor),
            ),
            (
                Facts {
                    capture: Capture::Copy,
                    ..OK
                },
                Mode::Overlay(Fallback::SyntheticCopy),
            ),
            (
                Facts {
                    capture: Capture::NoPath,
                    ..OK
                },
                Mode::Overlay(Fallback::NoPath),
            ),
            (
                Facts {
                    mapped: false,
                    ..OK
                },
                Mode::Overlay(Fallback::NoMap),
            ),
            (
                Facts {
                    first_word_plausible: false,
                    ..OK
                },
                Mode::Overlay(Fallback::ImplausibleFirstWord),
            ),
            (
                Facts {
                    verified: false,
                    ..OK
                },
                Mode::Overlay(Fallback::VerifyMismatch),
            ),
            (
                Facts {
                    element_alive: false,
                    ..OK
                },
                Mode::Overlay(Fallback::ElementGone),
            ),
            (
                Facts {
                    window_visible: false,
                    ..OK
                },
                Mode::Overlay(Fallback::WindowHidden),
            ),
            (
                Facts {
                    chunk_rewritten: true,
                    ..OK
                },
                Mode::InPlace { word: false },
            ),
            (
                Facts {
                    word_highlight: false,
                    ..OK
                },
                Mode::InPlace { word: false },
            ),
        ];
        for (facts, mode) in rows {
            assert_eq!(decide(&facts), mode, "{facts:?}");
        }
    }

    #[test]
    fn the_setting_wins_over_everything() {
        let off = Facts {
            enabled: false,
            capture: Capture::Copy,
            verified: false,
            ..OK
        };
        assert_eq!(decide(&off), Mode::Overlay(Fallback::Disabled));
    }

    #[test]
    fn how_the_selection_was_read_comes_before_the_window() {
        let copied_and_hidden = Facts {
            capture: Capture::Copy,
            window_visible: false,
            ..OK
        };
        assert_eq!(
            decide(&copied_and_hidden),
            Mode::Overlay(Fallback::SyntheticCopy)
        );
    }
}
