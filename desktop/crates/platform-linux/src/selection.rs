//! Reading the selection.
//!
//! The text is the primary selection of X11, which apps fill with what is selected and GNOME gives
//! for Wayland apps too. So nothing is copied: the clipboard is not touched, and a terminal does not
//! get the Ctrl+C that ends the program running in it.
//!
//! It outlives the selection, though: an app that lets go of its text may leave it there. What the
//! field in focus says tells old text from new, and keeps this away from passwords.

use audie_platform::{PlatformError, Selection};
use audie_user_text::UserText;

use crate::focus::{self, Selected};
use crate::host::{Host, Role, Silence, Which};

pub(crate) fn read(host: &impl Host) -> Result<Selection, PlatformError> {
    let field = focus::field(host);
    if field
        .as_ref()
        .is_ok_and(|field| field.role == Role::Password)
    {
        return Err(PlatformError::Protected);
    }
    let said = field
        .as_ref()
        .map_or(Selected::Vague, |field| focus::selected(host, field));
    if said == Selected::Nothing {
        return Err(PlatformError::NothingSelected);
    }
    let primary = host.text_of(Which::Primary);
    let text = match (said, primary) {
        (Selected::Text(said), Ok(Some(primary))) if is_same(&said, &primary) => primary,
        (Selected::Text(said), _) if !field.as_ref().is_ok_and(|it| focus::is_gtk(host, it)) => {
            said
        }
        // GTK puts all that the person selects on the primary selection, except what a field hides,
        // and in GTK 4 not every field that hides its text says it is one of passwords.
        (Selected::Text(_), Ok(_)) => return Err(PlatformError::NothingSelected),
        (_, Ok(Some(primary))) if !primary.is_blank() => primary,
        (_, Err(Silence::TimedOut)) => return Err(PlatformError::TimedOut),
        (_, Ok(_) | Err(Silence::Refused)) => return Err(PlatformError::NothingSelected),
    };
    let process = field.ok().and_then(|field| focus::process(host, &field));
    Ok(Selection::new(text, process))
}

/// Whether the primary selection is the text the field says is selected. Browsers lose spaces and
/// line breaks in what they say, and Chromium loses its end when there are emoji.
fn is_same(said: &UserText, primary: &UserText) -> bool {
    let letters = |text: &UserText| -> String {
        text.expose()
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '\u{FEFF}')
            .collect()
    };
    letters(primary).starts_with(&letters(said))
}
