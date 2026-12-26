use std::time::Duration;

use audie_platform::{PlatformError, SendKey};
use audie_user_text::UserText;

use super::fake::{FakeMac, Node, app, plain};
use crate::clipboard::Clipboard;
use crate::host::{Pasteboard, Silence};
use crate::insertion::insert;

fn dictate(mac: &FakeMac, clipboard: &Clipboard) -> Result<(), PlatformError> {
    insert(mac, clipboard, &UserText::new("ditado"), None)
}

fn on_clipboard(mac: &FakeMac) -> String {
    mac.text().unwrap().into_exposed()
}

#[test]
fn a_slow_app_still_finds_the_dictation_and_then_the_clipboard_goes_back() {
    let (mac, clipboard) = (FakeMac::new(), Clipboard::default());
    mac.on_shortcut(|mac| {
        mac.after(900, |mac| assert_eq!(on_clipboard(mac), "ditado"));
    });
    dictate(&mac, &clipboard).unwrap();
    assert!(mac.elapsed() < Duration::from_millis(100), "it waited");

    clipboard.settle(&mac);
    assert!(mac.has(&plain("antes")));
    assert!(mac.elapsed() >= Duration::from_secs(1));
}

#[test]
fn what_the_user_copies_after_the_paste_stays() {
    let (mac, clipboard) = (FakeMac::new(), Clipboard::default());
    dictate(&mac, &clipboard).unwrap();
    mac.after(300, |mac| mac.app_writes(&plain("do usuário")));
    clipboard.settle(&mac);
    assert!(mac.has(&plain("do usuário")));
}

#[test]
fn settling_twice_restores_once() {
    let (mac, clipboard) = (FakeMac::new(), Clipboard::default());
    dictate(&mac, &clipboard).unwrap();
    clipboard.settle(&mac);
    let count = mac.count.get();
    clipboard.settle(&mac);
    assert_eq!(mac.count.get(), count);
}

#[test]
fn a_second_dictation_does_not_take_the_first_for_the_users_copy() {
    let (mac, clipboard) = (FakeMac::new(), Clipboard::default());
    dictate(&mac, &clipboard).unwrap();
    // The app is slow to paste the first one.
    mac.after(900, |mac| assert_eq!(on_clipboard(mac), "ditado"));
    insert(&mac, &clipboard, &UserText::new("segundo"), None).unwrap();
    assert_eq!(on_clipboard(&mac), "segundo");
    clipboard.settle(&mac);
    assert!(mac.has(&plain("antes")));
}

#[test]
fn a_password_field_gets_nothing() {
    let mac = FakeMac::new();
    mac.focus(vec![Node {
        role: "AXTextField",
        subrole: "AXSecureTextField",
        ..Node::default()
    }]);
    assert_eq!(
        dictate(&mac, &Clipboard::default()),
        Err(PlatformError::Protected)
    );
    assert_eq!(mac.count.get(), 100);
}

#[test]
fn a_secure_keyboard_blocks_only_what_is_not_known_to_be_plain_text() {
    let vague = Node {
        role: "AXWebArea",
        ..Node::default()
    };
    for (tree, expected) in [
        (Err(Silence::Unknown), Err(PlatformError::Protected)),
        (Ok(vec![vague]), Err(PlatformError::Protected)),
        // Terminal, with its secure keyboard entry on.
        (Ok(vec![Node::default()]), Ok(())),
    ] {
        let mac = FakeMac::new();
        *mac.tree.borrow_mut() = tree;
        assert_eq!(dictate(&mac, &Clipboard::default()), Ok(()));
        mac.secure_input.set(true);
        assert_eq!(dictate(&mac, &Clipboard::default()), expected);
    }
}

#[test]
fn an_app_outside_the_permission_is_reported_not_pasted_into() {
    let mac = FakeMac::new();
    mac.trusted_for_all.set(Some(false));
    assert_eq!(
        dictate(&mac, &Clipboard::default()),
        Err(PlatformError::NotAllowed)
    );
    assert!(mac.posted.borrow().is_empty());
    assert_eq!(mac.count.get(), 100);
}

#[test]
fn an_app_switched_to_at_the_last_moment_gets_nothing() {
    let mac = FakeMac::new();
    *mac.during_snapshot.borrow_mut() = Some(Box::new(|mac| mac.switch_to(app("com.other", 11))));
    assert!(matches!(
        dictate(&mac, &Clipboard::default()),
        Err(PlatformError::Failed { .. })
    ));
    assert!(mac.posted.borrow().is_empty());
    assert!(mac.has(&plain("antes")));
}

#[test]
fn keys_that_fail_give_the_clipboard_back_at_once() {
    let mac = FakeMac::new();
    mac.fails_at.set(Some(0));
    assert!(dictate(&mac, &Clipboard::default()).is_err());
    assert!(mac.has(&plain("antes")));
}

#[test]
fn no_text_does_nothing() {
    let mac = FakeMac::new();
    insert(&mac, &Clipboard::default(), &UserText::default(), None).unwrap();
    assert_eq!(mac.count.get(), 100);
}

#[test]
fn the_key_that_sends_goes_after_the_app_had_time_and_only_to_the_same_app() {
    let send = |mac: &FakeMac, key| {
        let text = UserText::new("ditado");
        insert(mac, &Clipboard::default(), &text, Some(key)).unwrap();
        let enter = mac.posted.borrow();
        let enter: Vec<_> = enter.iter().filter(|event| event.code == 36).collect();
        enter
            .iter()
            .map(|event| (event.down, event.command))
            .collect::<Vec<_>>()
    };
    let mac = FakeMac::new();
    assert_eq!(send(&mac, SendKey::Enter), [(true, false), (false, false)]);
    assert!(mac.elapsed() >= Duration::from_millis(200));
    let mac = FakeMac::new();
    assert_eq!(
        send(&mac, SendKey::ModifierEnter),
        [(true, true), (false, true)]
    );
    let mac = FakeMac::new();
    mac.after(150, |mac| {
        *mac.front.borrow_mut() = Some(app("com.apple.Mail", 11));
    });
    assert_eq!(send(&mac, SendKey::Enter), []);
}
