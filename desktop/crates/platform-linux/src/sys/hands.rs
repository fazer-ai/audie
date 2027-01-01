//! Pressing keys: through the portal on Wayland, straight on the server on X11.

use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use audie_platform::PlatformError;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask};
use x11rb::protocol::xtest::ConnectionExt as _;

use super::portal::{Portal, Typing};
use super::xserver::{Failure, Server};
use crate::host::Chord;

/// Names of keys in X11, which the portal takes too.
const CONTROL: u32 = 0xffe3;
const SHIFT: u32 = 0xffe1;
const INSERT: u32 = 0xff63;
const ENTER: u32 = 0xff0d;
const V: u32 = 0x76;

/// Where the V is on a keyboard whose layout has no Latin letters. Apps know it by its place.
const V_BY_PLACE: u8 = 55;

/// For apps of X11 that look at the keyboard instead of at the event. The portal is slower already,
/// and a key that stays down for half a second repeats: the text would go twice.
const HOLD: Duration = Duration::from_millis(30);

pub(crate) enum Hands {
    Portal {
        portal: Arc<Portal>,
        typing: Mutex<Option<Typing>>,
    },
    XTest,
}

impl Hands {
    pub(crate) fn through(portal: Arc<Portal>) -> Self {
        Self::Portal {
            portal,
            typing: Mutex::default(),
        }
    }

    pub(super) fn open(&self) -> Result<(), PlatformError> {
        if let Self::Portal { portal, typing } = self {
            let opened = portal.open()?;
            *typing.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened);
        }
        Ok(())
    }

    pub(super) fn close(&self) {
        if let Self::Portal { portal, typing } = self
            && let Some(typing) = typing.lock().unwrap_or_else(PoisonError::into_inner).take()
        {
            portal.close(typing);
        }
    }

    pub(super) fn press(&self, chord: Chord) -> Result<(), PlatformError> {
        let (modifiers, key): (&[u32], u32) = match chord {
            Chord::CtrlV => (&[CONTROL], V),
            Chord::CtrlShiftV => (&[CONTROL, SHIFT], V),
            Chord::ShiftInsert => (&[SHIFT], INSERT),
            Chord::Enter => (&[], ENTER),
            Chord::CtrlEnter => (&[CONTROL], ENTER),
        };
        match self {
            Self::Portal { portal, typing } => {
                let typing = typing.lock().unwrap_or_else(PoisonError::into_inner);
                let typing = typing.as_ref().ok_or(PlatformError::NotAllowed)?;
                strike(modifiers, key, Duration::ZERO, |key, down| {
                    typing.key(key, down)
                })
                .inspect_err(|_| portal.forget())
            }
            Self::XTest => x_strike(modifiers, key),
        }
        .map_err(|error| PlatformError::Failed {
            detail: format!("the keys did not go: {error}"),
        })
    }

    pub(super) fn modifiers_held(&self) -> bool {
        match self {
            Self::Portal { .. } => false,
            Self::XTest => held().unwrap_or(false),
        }
    }
}

fn strike(
    modifiers: &[u32],
    key: u32,
    hold: Duration,
    send: impl Fn(u32, bool) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let pressed = modifiers
        .iter()
        .try_for_each(|modifier| send(*modifier, true))
        .and_then(|()| send(key, true))
        .and_then(|()| {
            thread::sleep(hold);
            send(key, false)
        });
    // All of them, also after a failure: Control left down would turn everything typed next into
    // shortcuts.
    modifiers
        .iter()
        .fold(pressed, |done, modifier| send(*modifier, false).and(done))
}

fn x_strike(modifiers: &[u32], key: u32) -> Result<(), Failure> {
    let server = Server::connect()?;
    let codes = Codes::of(&server)?;
    strike(modifiers, key, HOLD, |key, down| {
        let code = codes
            .find(key)
            .or((key == V).then_some(V_BY_PLACE))
            .ok_or("the layout does not have the key")?;
        let kind = if down {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        server
            .connection
            .xtest_fake_input(kind, code, x11rb::CURRENT_TIME, server.root, 0, 0, 0)?
            .check()?;
        Ok(())
    })
}

pub(super) fn held() -> Result<bool, Failure> {
    let server = Server::connect()?;
    let mask = server.connection.query_pointer(server.root)?.reply()?.mask;
    let modifiers = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
    Ok(u16::from(mask) & u16::from(modifiers) != 0)
}

/// The key of the keyboard that gives each symbol with no modifier.
pub(super) struct Codes {
    first: u8,
    each: usize,
    symbols: Vec<u32>,
}

impl Codes {
    pub(super) fn of(server: &Server) -> Result<Self, Failure> {
        let setup = server.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let reply = server
            .connection
            .get_keyboard_mapping(first, last - first + 1)?
            .reply()?;
        Ok(Self {
            first,
            each: usize::from(reply.keysyms_per_keycode).max(1),
            symbols: reply.keysyms,
        })
    }

    pub(super) fn find(&self, symbol: u32) -> Option<u8> {
        let at = self
            .symbols
            .chunks(self.each)
            .position(|key| key.first() == Some(&symbol))?;
        self.first.checked_add(u8::try_from(at).ok()?)
    }
}
