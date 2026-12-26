use audie_inplace::layout::Layout;
use audie_inplace::space::{Rect, Scale};
use audie_inplace::{PanelFrame, WindowRef};

use crate::host::WindowNumber;
use crate::panel::{Inbox, Order};

fn show(x: f64) -> Order {
    Order::Show(PanelFrame {
        layout: Layout {
            frame: Rect::new(x, 0.0, 10.0, 10.0),
            shapes: Vec::new(),
        },
        window: WindowRef::new(WindowNumber(7)),
        scale: Scale::ONE,
    })
}

const ABOVE: Order = Order::KeepAbove(WindowNumber(7));

#[test]
fn a_frame_not_drawn_yet_is_replaced() {
    let inbox = Inbox::default();
    assert!(inbox.put(show(1.0)));
    // The main thread was already called.
    assert!(!inbox.put(show(2.0)));
    assert_eq!(inbox.take(), Some(show(2.0)));
    assert_eq!(inbox.take(), None);
    assert!(inbox.put(Order::Hide));
}

#[test]
fn putting_the_panel_above_does_not_take_the_place_of_a_frame() {
    let inbox = Inbox::default();
    inbox.put(show(1.0));
    inbox.put(ABOVE);
    assert_eq!(inbox.take(), Some(show(1.0)));
    inbox.put(Order::Hide);
    inbox.put(ABOVE);
    assert_eq!(inbox.take(), Some(Order::Hide));
    inbox.put(ABOVE);
    inbox.put(Order::Hide);
    assert_eq!(inbox.take(), Some(Order::Hide));
}
