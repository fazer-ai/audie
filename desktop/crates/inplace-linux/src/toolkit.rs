//! What an app is drawn with, and so how it has to be asked.

use audie_inplace::gnome::{Reading, Toolkit, Windowing};

use crate::host::AppInfo;

/// The first GNOME Shell where the place LibreOffice gives for a word on Wayland was seen to be
/// right. On 46 it leaves its toolbars out.
const LIBRE_OFFICE_SHELL: u32 = 50;

const CHROMIUM: &str = "chromium";
const GECKO: &str = "gecko";

/// `None` for an app whose answers are known to be wrong or were never measured: a wrong place looks
/// as good as a right one.
pub(crate) fn toolkit(
    app: &AppInfo,
    windowing: Windowing,
    shell_version: Option<u32>,
) -> Option<Toolkit> {
    // The PDF viewer of GNOME counts the corner of the page twice.
    if app.name.eq_ignore_ascii_case("papers") {
        return None;
    }
    match app.toolkit.to_ascii_lowercase().as_str() {
        "gtk" => Some(Toolkit::Gtk),
        CHROMIUM | GECKO => Some(Toolkit::Browser),
        "vcl" => {
            let right = windowing == Windowing::X11
                || shell_version.is_some_and(|v| v >= LIBRE_OFFICE_SHELL);
            right.then_some(Toolkit::LibreOffice)
        }
        _ => None,
    }
}

/// How to read the place of an object, when `words` is how to read that of its words.
///
/// Firefox on Wayland counts words in its own pixels and objects in logical units: seen with 162 at
/// 125%, the page at 26,96 and its words a quarter further than that. Chromium counts both alike.
pub(crate) fn objects(app: &AppInfo, windowing: Windowing, words: Reading) -> Reading {
    if windowing == Windowing::Wayland && app.toolkit.eq_ignore_ascii_case(GECKO) {
        // The same corner as LibreOffice, and its unit.
        Reading::of(Toolkit::LibreOffice, windowing)
    } else {
        words
    }
}

/// Whether the app describes what is inside its windows only once it is asked for more than their
/// outline.
pub(crate) fn starts_late(app: &AppInfo) -> bool {
    app.toolkit.eq_ignore_ascii_case(CHROMIUM)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, toolkit: &str) -> AppInfo {
        AppInfo {
            name: name.into(),
            toolkit: toolkit.into(),
        }
    }

    #[test]
    fn each_app_is_read_by_what_draws_it() {
        let on_wayland = |name, of| toolkit(&app(name, of), Windowing::Wayland, Some(50));
        assert_eq!(on_wayland("gedit", "gtk"), Some(Toolkit::Gtk));
        assert_eq!(on_wayland("gnome-text-editor", "GTK"), Some(Toolkit::Gtk));
        assert_eq!(on_wayland("Firefox", "Gecko"), Some(Toolkit::Browser));
        assert_eq!(on_wayland("Code", "Chromium"), Some(Toolkit::Browser));
        assert_eq!(on_wayland("papers", "GTK"), None);
        assert_eq!(on_wayland("other", ""), None);
    }

    #[test]
    fn libre_office_is_refused_where_it_answers_wrong() {
        let writer = |windowing, shell| toolkit(&app("soffice", "VCL"), windowing, shell);
        assert_eq!(writer(Windowing::Wayland, Some(46)), None);
        assert_eq!(writer(Windowing::Wayland, None), None);
        assert_eq!(
            writer(Windowing::Wayland, Some(50)),
            Some(Toolkit::LibreOffice)
        );
        assert_eq!(writer(Windowing::X11, Some(46)), Some(Toolkit::LibreOffice));
    }

    #[test]
    fn only_chromium_starts_late() {
        assert!(starts_late(&app("Google Chrome", "Chromium")));
        assert!(!starts_late(&app("Firefox", "Gecko")));
    }
}
