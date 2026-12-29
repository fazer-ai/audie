use crate::startup::{AtStart, Startup, at_start, while_open};

#[test]
fn what_the_person_did_in_windows_counts_when_the_app_opens() {
    assert_eq!(at_start(true, Startup::OffInWindows), AtStart::Nothing);
    assert_eq!(at_start(false, Startup::On), AtStart::KeepOn);
}

#[test]
fn the_app_turns_it_on_when_the_settings_already_say_so() {
    // As with the settings of the normal app, which this copy goes on using.
    assert_eq!(at_start(true, Startup::Off), AtStart::TurnOn);
    assert_eq!(at_start(true, Startup::On), AtStart::Nothing);
    assert_eq!(at_start(false, Startup::Off), AtStart::Nothing);
}

#[test]
fn the_settings_follow_what_windows_does_with_the_app_open() {
    assert_eq!(while_open(false, Startup::On), Some(true));
    assert_eq!(while_open(true, Startup::Off), Some(false));
    assert_eq!(while_open(true, Startup::OffInWindows), None);
    assert_eq!(while_open(true, Startup::On), None);
}
