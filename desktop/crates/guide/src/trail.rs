//! Where the person is in the settings, told only by the size and the layer of their windows. macOS
//! gives those to any app, without what is in the windows.

/// A window of the settings besides the main one, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub width: f64,
    pub height: f64,
    pub layer: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The list of apps, with nothing over it.
    List,
    /// A menu is open.
    Menu,
    /// The panel that picks an app from the disk.
    Picker,
    /// The choice between the whole Mac and some apps.
    Reach,
    /// The same sheet, grown by the warnings of the whole Mac.
    WholeMac,
    /// The apps that one app may control.
    Apps,
}

/// Looks with nothing open before the person is taken back to the list: between one sheet and the
/// next there is a moment with none.
const BLANKS: u8 = 5;
/// From this layer on it is a menu. Between it and zero, a panel.
const MENU_LAYER: i64 = 100;
/// Sizes measured on macOS 27.3: the choice is 540 wide and grows past 700 high, the apps are 460.
const NARROWEST_SHEET: f64 = 400.0;
const NARROWEST_CHOICE: f64 = 500.0;
const TALLEST_CHOICE: f64 = 700.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Trail {
    /// The app is already in the list: what is left is behind its name, not behind the `+`.
    pub is_listed: bool,
    pub stop: Stop,
    blanks: u8,
}

impl Trail {
    pub(crate) fn new(is_listed: bool) -> Self {
        Self {
            is_listed,
            stop: Stop::List,
            blanks: 0,
        }
    }

    pub(crate) fn see(&mut self, sheets: &[Sheet], is_listed: bool) {
        if let Some(stop) = stop(sheets) {
            self.stop = stop;
            self.blanks = 0;
            return;
        }
        self.blanks = self.blanks.saturating_add(1);
        if self.blanks >= BLANKS {
            self.stop = Stop::List;
            self.is_listed = is_listed;
        }
    }
}

fn stop(sheets: &[Sheet]) -> Option<Stop> {
    let sheet = sheets
        .iter()
        .find(|sheet| sheet.layer == 0 && sheet.width >= NARROWEST_SHEET);
    if let Some(sheet) = sheet {
        return Some(if sheet.width < NARROWEST_CHOICE {
            Stop::Apps
        } else if sheet.height > TALLEST_CHOICE {
            Stop::WholeMac
        } else {
            Stop::Reach
        });
    }
    if sheets.iter().any(|s| s.layer > 0 && s.layer < MENU_LAYER) {
        return Some(Stop::Picker);
    }
    (!sheets.is_empty()).then_some(Stop::Menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(width: f64, height: f64, layer: i64) -> Sheet {
        Sheet {
            width,
            height,
            layer,
        }
    }

    #[test]
    fn each_screen_is_told_by_its_size() {
        let reach = sheet(540.0, 420.0, 0);
        for (sheets, stop) in [
            (vec![sheet(220.0, 90.0, 101)], Stop::Menu),
            (vec![sheet(886.0, 448.0, 8)], Stop::Picker),
            (vec![reach], Stop::Reach),
            (vec![sheet(540.0, 760.0, 0)], Stop::WholeMac),
            // Picking an app from the disk, over the apps already there.
            (
                vec![sheet(886.0, 448.0, 8), sheet(460.0, 391.0, 0)],
                Stop::Apps,
            ),
        ] {
            let mut trail = Trail::new(false);
            trail.see(&sheets, false);
            assert_eq!(trail.stop, stop, "{sheets:?}");
        }
    }

    #[test]
    fn the_blink_between_two_sheets_is_not_the_list() {
        let mut trail = Trail::new(false);
        trail.see(&[sheet(540.0, 420.0, 0)], false);
        for _ in 1..BLANKS {
            trail.see(&[], true);
            assert_eq!((trail.stop, trail.is_listed), (Stop::Reach, false));
        }
        trail.see(&[], true);
        assert_eq!((trail.stop, trail.is_listed), (Stop::List, true));
    }
}
