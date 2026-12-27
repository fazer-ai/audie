//! Reading the selection: UI Automation first, and a copy when the app does not say.

use audie_platform::{PlatformError, Selection};

use crate::clipboard::Clipboard;
use crate::focus::Selected;
use crate::host::{Host, Silence};
use crate::reach;

pub(crate) fn read(host: &impl Host, clipboard: &Clipboard) -> Result<Selection, PlatformError> {
    // Before anything that waits: this is the window the user asked to read.
    let target = host.front_window().ok_or(PlatformError::NothingSelected)?;
    reach::check(host, &target)?;
    let silence = match host.selection() {
        Selected::Text { text, process } => return Ok(Selection { text, process }),
        Selected::Protected => return Err(PlatformError::Protected),
        Selected::Silent(silence) => silence,
    };
    // "Nothing selected" is not trusted: VS Code, PDF viewers and LibreOffice say it always. In a
    // terminal it has to be, because of what Ctrl+C does there.
    let copied = if reach::is_terminal(&target) {
        None
    } else {
        clipboard.copy_from(host, &target)?
    };
    match copied {
        Some(text) => Ok(Selection {
            text,
            process: Some(target.process),
        }),
        None if silence == Silence::TimedOut => Err(PlatformError::TimedOut),
        None => Err(PlatformError::NothingSelected),
    }
}
