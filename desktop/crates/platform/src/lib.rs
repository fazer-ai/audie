//! What the app asks of the system, with no system in it. `platform-macos`, `platform-windows` and
//! `platform-linux` implement it. The word highlight has traits of its own, in `inplace`.

use std::sync::Arc;

use audie_user_text::UserText;
use picture::Picture;

pub mod area;
pub mod picture;
mod table;

/// Reads the text selected in the app in focus.
pub trait SelectionReader: Send {
    /// Leaves the clipboard as it was, whichever way it gets the text.
    fn read(&mut self) -> Result<Selection, PlatformError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub text: UserText,
    /// The process it came from, when the system says it.
    pub process: Option<u32>,
    /// The part of the screen it was read from, when it was.
    pub picture: Option<Arc<Picture>>,
}

impl Selection {
    #[must_use]
    pub const fn new(text: UserText, process: Option<u32>) -> Self {
        Self {
            text,
            process,
            picture: None,
        }
    }
}

/// Reads what is written in a part of the screen.
pub trait ScreenReader: Send {
    /// The person chooses the part, for as long as it takes. `None` when they give up, which is also
    /// what comes soon after `is_cancelled` says yes. `on_chosen` is called before the text is
    /// looked for. The picture stays only in what this answers, and nothing else sees it.
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError>;
}

/// For a system where this does not work yet.
pub struct NoScreenReader;

impl ScreenReader for NoScreenReader {
    fn read(
        &mut self,
        _: &dyn Fn() -> bool,
        _: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

/// Puts text where the cursor is, in the app in focus.
pub trait TextInserter: Send {
    /// Leaves the clipboard as it was. `Ok` means the app was given the text, which most systems do
    /// not confirm. `then` is pressed after it, if the same app is still in focus.
    fn insert(&mut self, text: &UserText, then: Option<SendKey>) -> Result<(), PlatformError>;

    /// The text on each side of the cursor or of the selection, to choose the space and the capital.
    /// A few words are enough. None when the app does not say, or in a password field.
    fn surroundings(&mut self) -> Option<Surroundings>;
}

/// What sends a message in the app it was typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendKey {
    Enter,
    /// Command on macOS, Control on the others.
    ModifierEnter,
}

/// How long an app has to put the text in before the key that sends it.
pub const BEFORE_SENDING: std::time::Duration = std::time::Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surroundings {
    pub before: UserText,
    pub after: UserText,
}

/// What the person lets the app do.
pub trait Permissions: Send + Sync {
    fn accessibility(&self) -> Access;
    fn microphone(&self) -> Access;
    /// Seeing what is on the screen.
    fn screen(&self) -> Access {
        Access::NotNeeded
    }
    /// Shows the question of the system, the first time. It only works from something the person did.
    fn request(&self, permission: Permission);
    /// Opens the system's screen where the answer can be changed.
    fn open_settings(&self, permission: Permission) -> Result<(), PlatformError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    Microphone,
    Screen,
}

/// The answer the system has now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    NotAsked,
    Denied,
    /// Only for some apps (macOS 27.3 and later).
    Limited,
    Full,
    /// The system has no such permission.
    NotNeeded,
}

/// `detail` is for the log and never holds user text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    #[error("nothing is selected")]
    NothingSelected,
    /// Also when the permission is limited and does not cover the app in focus.
    #[error("the system did not allow it")]
    NotAllowed,
    /// Seeing what is on the screen has a permission of its own.
    #[error("the system did not let the app see the screen")]
    ScreenNotAllowed,
    /// The person said no to the question of the system, which keeps the answer. It is shared when
    /// the system does not know which app asked, and the answer is of all of them.
    #[error("the person did not let the app see the screen")]
    ScreenRefused { is_shared: bool },
    #[error("there is no text in the picture")]
    NoText,
    /// The system reads pictures, but not in the language of this one.
    #[error("the system cannot read the language of the picture")]
    NoLanguage,
    /// A password field, which is never read.
    #[error("the field is protected")]
    Protected,
    #[error("the app in focus did not answer in time")]
    TimedOut,
    #[error("this system cannot do it")]
    Unsupported,
    #[error("the system failed: {detail}")]
    Failed { detail: String },
}

impl PlatformError {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NothingSelected => "nothing_selected",
            Self::NotAllowed => "not_allowed",
            Self::ScreenNotAllowed => "screen_not_allowed",
            Self::ScreenRefused { is_shared: false } => "screen_refused",
            Self::ScreenRefused { is_shared: true } => "screen_refused_shared",
            Self::NoText => "no_text_in_picture",
            Self::NoLanguage => "no_picture_language",
            Self::Protected => "protected_field",
            Self::TimedOut => "app_not_answering",
            Self::Unsupported => "unsupported",
            Self::Failed { .. } => "system_failed",
        }
    }
}
