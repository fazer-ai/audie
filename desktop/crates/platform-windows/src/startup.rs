//! Opening with Windows, for the copy that came from the Microsoft Store: a task that the package
//! declares, which the person can also switch in the settings of Windows.

/// What Windows does with the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    On,
    Off,
    /// Turned off in Windows, by the person or by who manages the computer. The app cannot undo it.
    OffInWindows,
}

/// What to do when the app opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtStart {
    Nothing,
    TurnOn,
    /// The person turned it on in Windows while the settings of the app said no.
    KeepOn,
}

#[must_use]
pub fn at_start(wanted: bool, now: Startup) -> AtStart {
    match (wanted, now) {
        (true, Startup::Off) => AtStart::TurnOn,
        (false, Startup::On) => AtStart::KeepOn,
        _ => AtStart::Nothing,
    }
}

/// What the settings of the app should say, with it open. None when they are right, and also when it
/// is off in Windows: what the person wants from the app comes back with it.
#[must_use]
pub fn while_open(wanted: bool, now: Startup) -> Option<bool> {
    match now {
        Startup::On if !wanted => Some(true),
        Startup::Off if wanted => Some(false),
        _ => None,
    }
}
