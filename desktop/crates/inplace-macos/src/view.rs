//! What shows of an element.

use audie_inplace::Bounds;
use audie_inplace::space::{AxPoints, Rect, Scale};

use crate::host::Host;

/// How many elements are looked at above one, for its scroll areas or its page.
pub(crate) const LEVELS: usize = 12;

/// The frame of `element`, what every scroll area around it up to its window leaves of it, and the
/// screens.
pub(crate) fn bounds<H: Host>(host: &H, element: &H::Element) -> Bounds<AxPoints> {
    let frame = host.frame(element);
    let mut visible = frame;
    let mut above = host.parent(element);
    for _ in 0..LEVELS {
        let Some(node) = above else { break };
        let role = host.role(&node);
        let is_window = role.as_deref() == Some("AXWindow");
        if (is_window || role.as_deref() == Some("AXScrollArea"))
            && let Some(around) = host.frame(&node)
        {
            visible = Some(match visible {
                Some(rect) => rect
                    .intersection(&around)
                    .unwrap_or(Rect::new(around.x, around.y, 0.0, 0.0)),
                None => around,
            });
        }
        if is_window {
            break;
        }
        above = host.parent(&node);
    }
    Bounds {
        element: frame,
        visible,
        screens: host.screens(),
        // Accessibility answers in points on every screen.
        scale: Scale::ONE,
    }
}
