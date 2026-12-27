use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};

use crate::host::{KeyEvent, Keyboard, Letter, NotPosted};

use super::{Mac, layout};

impl Keyboard for Mac {
    fn key_for(&self, letter: Letter) -> Option<u16> {
        layout::key_for(match letter {
            Letter::C => 'c',
            Letter::V => 'v',
        })
    }

    fn modifiers_held(&self) -> bool {
        let modifiers = CGEventFlags::MaskCommand
            | CGEventFlags::MaskShift
            | CGEventFlags::MaskControl
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskSecondaryFn;
        CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).intersects(modifiers)
    }

    /// Goes to the session, not to the hardware level: with the permission for chosen apps only,
    /// macOS 27.3 drops what is posted there.
    fn post(&self, event: KeyEvent) -> Result<(), NotPosted> {
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState);
        let made = CGEvent::new_keyboard_event(source.as_deref(), event.code, event.down)
            .ok_or(NotPosted)?;
        // Set in every event, so a modifier held on the real keyboard does not join in.
        let flags = if event.command {
            CGEventFlags::MaskCommand
        } else {
            CGEventFlags::empty()
        };
        CGEvent::set_flags(Some(&made), flags);
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&made));
        Ok(())
    }
}

pub(super) fn secure_input() -> bool {
    carbon::is_secure_event_input_enabled()
}

#[allow(unsafe_code, reason = "no maintained crate has this Carbon function")]
mod carbon {
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        // It takes nothing and reads a flag of the session.
        safe fn IsSecureEventInputEnabled() -> u8;
    }

    pub(super) fn is_secure_event_input_enabled() -> bool {
        IsSecureEventInputEnabled() != 0
    }
}
