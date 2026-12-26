use audie_platform::Access;

use super::fake::{FakeMac, app};
use crate::access::{Step, covers, level, steps_to_ask};

fn mac(trusted: bool, for_all: Option<bool>) -> FakeMac {
    let mac = FakeMac::new();
    mac.trusted.set(trusted);
    mac.trusted_for_all.set(for_all);
    mac
}

#[test]
fn trust_for_some_apps_is_limited_and_only_exists_since_27_3() {
    assert_eq!(level(&mac(true, Some(true))), Access::Full);
    assert_eq!(level(&mac(true, Some(false))), Access::Limited);
    assert_eq!(level(&mac(true, None)), Access::Full);
    assert_eq!(level(&mac(false, Some(false))), Access::Denied);
    assert_eq!(level(&mac(false, None)), Access::Denied);
}

#[test]
fn an_app_with_no_identifier_is_not_covered_by_a_limited_permission() {
    let mac = mac(true, Some(false));
    mac.allowed.borrow_mut().push("com.apple.Notes");
    assert!(covers(&mac, &app("com.apple.Notes", 1)));
    assert!(!covers(&mac, &app("com.apple.Terminal", 2)));
    let mut bare = app("", 3);
    bare.bundle = None;
    assert!(!covers(&mac, &bare));
    mac.trusted_for_all.set(Some(true));
    assert!(covers(&mac, &bare));
}

#[test]
fn asking_never_drops_a_permission_that_is_given() {
    assert!(steps_to_ask(&mac(true, Some(true))).is_empty());
    assert!(steps_to_ask(&mac(true, None)).is_empty());
    assert_eq!(steps_to_ask(&mac(true, Some(false))), [Step::OpenSettings]);
}

#[test]
fn since_27_3_the_question_is_the_settings_screen() {
    assert_eq!(
        steps_to_ask(&mac(false, None)),
        [Step::ForgetAnswer, Step::Ask]
    );
    assert_eq!(
        steps_to_ask(&mac(false, Some(false))),
        [Step::ForgetAnswer, Step::Ask, Step::OpenSettings]
    );
}
