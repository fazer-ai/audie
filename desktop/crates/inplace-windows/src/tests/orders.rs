use audie_inplace::layout::Layout;
use audie_inplace::space::{Rect, Scale};
use audie_inplace::{PanelFrame, WindowRef};

use super::fake::WINDOW;
use crate::host::Source;
use crate::orders::{Order, Orders};

fn source() -> Source {
    Source::new(WINDOW, false)
}

fn show(x: f64) -> Order {
    Order::Show(PanelFrame {
        layout: Layout {
            frame: Rect::new(x, 0.0, 10.0, 10.0),
            shapes: Vec::new(),
        },
        window: WindowRef::new(source()),
        scale: Scale::ONE,
    })
}

#[test]
fn only_the_last_order_is_carried_out() {
    let orders = Orders::default();
    assert!(orders.put(show(1.0)));
    assert!(!orders.put(show(2.0)));
    assert_eq!(orders.take(), Some(show(2.0)));
    assert_eq!(orders.take(), None);
    assert!(orders.put(show(3.0)));
    assert!(!orders.put(Order::Hide));
    assert_eq!(orders.take(), Some(Order::Hide));
}

#[test]
fn putting_the_panel_above_never_replaces_what_waits() {
    let orders = Orders::default();
    assert!(orders.put(Order::KeepAbove(source())));
    assert_eq!(orders.take(), Some(Order::KeepAbove(source())));
    for waiting in [show(1.0), Order::Hide] {
        orders.put(waiting.clone());
        orders.put(Order::KeepAbove(source()));
        assert_eq!(orders.take(), Some(waiting));
    }
}
