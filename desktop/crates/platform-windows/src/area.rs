//! The part of the screen the person draws, from the messages of the window it is drawn on.

/// In pixels, from the top left corner of all the monitors together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Less than this on a side is a click with a hand that shakes. A line of small letters is taller.
const SMALLEST: i32 = 6;

/// The rectangle between where the button went down and where the pointer is.
pub(crate) struct Drawing {
    screen: (i32, i32),
    corners: Option<((i32, i32), (i32, i32))>,
}

impl Drawing {
    pub(crate) fn on(screen: (i32, i32)) -> Self {
        Self {
            screen,
            corners: None,
        }
    }

    pub(crate) fn down(&mut self, point: (i32, i32)) {
        let point = self.inside(point);
        self.corners = Some((point, point));
    }

    pub(crate) fn moved(&mut self, point: (i32, i32)) {
        let point = self.inside(point);
        if let Some((_, end)) = &mut self.corners {
            *end = point;
        }
    }

    /// What was chosen. With `None` the person can draw again.
    pub(crate) fn up(&mut self, point: (i32, i32)) -> Option<Area> {
        self.moved(point);
        let area = self.area();
        self.corners = None;
        area.filter(|area| area.width >= SMALLEST && area.height >= SMALLEST)
    }

    /// Windows gave the pointer to another window.
    pub(crate) fn lost(&mut self) {
        self.corners = None;
    }

    pub(crate) fn area(&self) -> Option<Area> {
        let ((x, y), (to_x, to_y)) = self.corners?;
        Some(Area {
            left: x.min(to_x),
            top: y.min(to_y),
            width: (x - to_x).abs(),
            height: (y - to_y).abs(),
        })
    }

    /// With the button down the pointer is followed out of the window too.
    fn inside(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (x.clamp(0, self.screen.0), y.clamp(0, self.screen.1))
    }
}
