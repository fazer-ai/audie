//! The "no" of the person to the pictures of the screen, which GNOME keeps for good. Ubuntu 24.04 has
//! no setting that undoes it, and does not know which app asked, so there one answer is of them all.
//!
//! Asking to read the screen never undoes it. Only [`ask_again`] does, which is for a button that
//! says what it does.

use audie_platform::PlatformError;

/// How the system knows an app that has not said its name.
pub(crate) const NO_NAME: &str = "";

/// What GNOME keeps of the answers. An app is known by its own name, by none, or by both.
pub(crate) trait Answers {
    fn names(&self) -> &[&str];
    fn is_refused(&self, name: &str) -> bool;
    fn forget(&self, name: &str) -> Result<(), PlatformError>;
}

pub(crate) fn refusal(answers: &impl Answers) -> Option<PlatformError> {
    let refused = || {
        let names = answers.names().iter();
        names.filter(|name| answers.is_refused(name))
    };
    let is_shared = refused().any(|name| *name == NO_NAME);
    (is_shared || refused().next().is_some()).then_some(PlatformError::ScreenRefused { is_shared })
}

/// `take` is only called when there is no refusal, and may end in one.
pub(crate) fn unless_refused<T>(
    answers: &impl Answers,
    take: impl FnOnce() -> Result<T, PlatformError>,
) -> Result<T, PlatformError> {
    if let Some(refusal) = refusal(answers) {
        return Err(refusal);
    }
    // The portal gives a refusal no name of its own.
    take().map_err(|error| refusal(answers).unwrap_or(error))
}

/// Forgets the refusal, so that the next picture asks the person.
pub(crate) fn ask_again(answers: &impl Answers) -> Result<(), PlatformError> {
    for name in answers.names() {
        if answers.is_refused(name) {
            answers.forget(name)?;
        }
    }
    Ok(())
}
