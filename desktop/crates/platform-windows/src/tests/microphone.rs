use audie_platform::Access;

use crate::microphone::{Switches, access};

const ON: Option<bool> = Some(true);
const OFF: Option<bool> = Some(false);

fn with(device: Option<bool>, desktop_apps: Option<bool>, apps: Option<bool>) -> Access {
    access(Switches {
        device,
        desktop_apps,
        apps,
    })
}

#[test]
fn every_switch_on_is_full() {
    assert_eq!(with(ON, ON, ON), Access::Full);
}

#[test]
fn the_machine_or_the_desktop_apps_off_is_denied() {
    assert_eq!(with(OFF, ON, ON), Access::Denied);
    assert_eq!(with(ON, OFF, ON), Access::Denied);
}

#[test]
fn the_switch_of_the_store_apps_counts_only_without_the_other() {
    assert_eq!(with(ON, ON, OFF), Access::Full);
    assert_eq!(with(ON, None, OFF), Access::Denied);
}

#[test]
fn a_windows_with_no_switches_needs_no_permission() {
    assert_eq!(with(None, None, None), Access::NotNeeded);
    assert_eq!(with(None, None, ON), Access::Full);
}
