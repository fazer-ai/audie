//! What the caller can put on the bar.

use std::ops::Range;
use std::sync::Arc;

use audie_inplace::palette::{Appearance, HighlightColor, HighlightStyle};
use audie_user_text::UserText;

use crate::window::Spot;

/// What the bar shows. The sentences are the app's own: the text of the user only goes in a
/// [`Passage`].
#[derive(Debug, Clone, PartialEq)]
pub enum View {
    /// The microphone is open. `hands_free` is the key let go: buttons to finish and to cancel show
    /// up, since there is no key to release.
    Listening {
        hands_free: bool,
        hint: Option<String>,
    },
    Transcribing {
        label: String,
    },
    Inserting {
        label: String,
    },
    Reading {
        paused: bool,
        words: Words,
    },
}

/// Where the person follows the words of a reading.
#[derive(Debug, Clone, PartialEq)]
pub enum Words {
    /// They are marked over the app the text is in, or none was spoken yet.
    Elsewhere,
    /// The bar has them, behind a button.
    Closed,
    Open(Passage),
}

/// The text being read. It is laid out whole, so it should be the segment being spoken and not a
/// whole book.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub text: Arc<UserText>,
    /// The word being spoken, in bytes of `text`. Between two words it is `None`, and the text stays
    /// where it is.
    pub word: Option<Range<usize>>,
}

/// A sentence for a moment, over whatever the bar was showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub tone: Tone,
    /// The label of a button that asks for [`Action::Copy`].
    pub copy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Done,
    Error,
}

/// What the person asked for with a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Ends the recording and transcribes it, or ends the reading.
    Stop,
    Pause,
    Resume,
    OpenText,
    CloseText,
    /// Throws the dictation away.
    Cancel,
    Copy,
}

/// What each button is called, for who does not see the icon on it. [`Notice::copy`] has the name of
/// the other one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    pub pause: String,
    pub resume: String,
    /// Ends the reading.
    pub stop: String,
    /// Ends the recording, and the text comes.
    pub finish: String,
    pub cancel: String,
    pub open_text: String,
    pub close_text: String,
}

/// How the bar looks and where it goes. Can change while it is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub appearance: Appearance,
    pub spot: Spot,
    /// Nothing moves but the level of the voice, which is information.
    pub reduced_motion: bool,
    /// The mark of the spoken word, the same as over the other apps.
    pub mark: (HighlightStyle, HighlightColor),
}

impl Default for Look {
    fn default() -> Self {
        Self {
            appearance: Appearance::Dark,
            spot: Spot::default(),
            reduced_motion: false,
            mark: (HighlightStyle::default(), HighlightColor::default()),
        }
    }
}
