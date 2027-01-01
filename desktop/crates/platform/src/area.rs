//! The part of the screen the person draws, from the messages of the window it is drawn on.

/// In pixels, from the top left corner of all the monitors together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Less than this on a side is a click with a hand that shakes. A line of small letters is taller.
const SMALLEST: i32 = 6;

/// The rectangle between where the button went down and where the pointer is.
pub struct Drawing {
    screen: (i32, i32),
    corners: Option<((i32, i32), (i32, i32))>,
}

impl Drawing {
    /// `screen` is how wide and how tall all the monitors are together.
    #[must_use]
    pub fn on(screen: (i32, i32)) -> Self {
        Self {
            screen,
            corners: None,
        }
    }

    pub fn down(&mut self, point: (i32, i32)) {
        let point = self.inside(point);
        self.corners = Some((point, point));
    }

    pub fn moved(&mut self, point: (i32, i32)) {
        let point = self.inside(point);
        if let Some((_, end)) = &mut self.corners {
            *end = point;
        }
    }

    /// What was chosen. With `None` the person can draw again.
    pub fn up(&mut self, point: (i32, i32)) -> Option<Area> {
        self.moved(point);
        let area = self.area();
        self.corners = None;
        area.filter(|area| area.width >= SMALLEST && area.height >= SMALLEST)
    }

    /// The system gave the pointer to another window.
    pub fn lost(&mut self) {
        self.corners = None;
    }

    #[must_use]
    pub fn area(&self) -> Option<Area> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: i32, top: i32, width: i32, height: i32) -> Area {
        Area {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn it_is_the_same_area_drawn_from_any_corner() {
        for (from, to) in [
            ((10, 20), (110, 60)),
            ((110, 60), (10, 20)),
            ((110, 20), (10, 60)),
        ] {
            let mut drawing = Drawing::on((800, 600));
            drawing.down(from);
            drawing.moved((50, 50));
            assert_eq!(drawing.up(to), Some(area(10, 20, 100, 40)));
        }
    }

    #[test]
    fn it_ends_at_the_edge_of_the_screen() {
        let mut drawing = Drawing::on((800, 600));
        drawing.down((700, 500));
        drawing.moved((-30, 900));
        assert_eq!(drawing.area(), Some(area(0, 500, 700, 100)));
        assert_eq!(drawing.up((900, 900)), Some(area(700, 500, 100, 100)));
    }

    #[test]
    fn a_click_chooses_nothing_and_the_person_draws_again() {
        let mut drawing = Drawing::on((800, 600));
        drawing.down((100, 100));
        assert_eq!(drawing.up((102, 300)), None);
        assert_eq!(drawing.area(), None);
        drawing.down((100, 100));
        assert_eq!(drawing.up((200, 110)), Some(area(100, 100, 100, 10)));
    }

    #[test]
    fn nothing_is_drawn_without_the_button() {
        let mut drawing = Drawing::on((800, 600));
        drawing.moved((100, 100));
        assert_eq!(drawing.up((200, 200)), None);
        drawing.down((100, 100));
        drawing.lost();
        drawing.moved((200, 200));
        assert_eq!(drawing.area(), None);
    }
}
