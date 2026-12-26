//! What the pointer does on the bar, from the messages of its window.

use audie_overlay::PointerEvent;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Input {
    Moved(f64, f64),
    Down(f64, f64),
    Up(f64, f64),
    /// It went out of the window, or the window went away.
    Left,
    /// Another window took the pointer. Windows also says so when the bar lets go of it.
    Taken,
}

/// Windows can say the same thing twice, or say that the button went up without having said that it
/// went down. This gives each event once and in order.
#[derive(Default)]
pub(crate) struct Pointer {
    inside: bool,
    pressed: bool,
}

impl Pointer {
    pub(crate) fn on(&mut self, input: Input) -> Option<PointerEvent> {
        match input {
            Input::Moved(x, y) => {
                self.inside = true;
                Some(PointerEvent::Moved { x, y })
            }
            Input::Down(x, y) => {
                self.inside = true;
                self.pressed = true;
                Some(PointerEvent::Pressed { x, y })
            }
            Input::Up(x, y) => {
                std::mem::take(&mut self.pressed).then_some(PointerEvent::Released { x, y })
            }
            Input::Taken if !self.pressed => None,
            Input::Left | Input::Taken => {
                self.pressed = false;
                std::mem::take(&mut self.inside).then_some(PointerEvent::Left)
            }
        }
    }
}
