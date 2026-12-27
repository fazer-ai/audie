//! Where the guide goes: beside the settings, so it covers nothing the person has to click.

/// In points, with the origin at the bottom left, as AppKit has them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const GAP: f64 = 12.0;

impl Area {
    fn right(self) -> f64 {
        self.x + self.width
    }

    fn top(self) -> f64 {
        self.y + self.height
    }

    pub(crate) fn shared(self, other: Self) -> f64 {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.top().min(other.top()) - self.y.max(other.y);
        width.max(0.0) * height.max(0.0)
    }
}

/// On the right, on the left, or in the corner of the screen when neither has room. The bottom left
/// of the guide.
pub(crate) fn beside(settings: Area, guide: (f64, f64), screen: Area) -> (f64, f64) {
    let (width, height) = guide;
    let right = settings.right() + GAP;
    let left = settings.x - GAP - width;
    let x = if right + width <= screen.right() {
        right
    } else if left >= screen.x {
        left
    } else {
        screen.right() - width - GAP
    };
    let y = (settings.top() - height)
        .min(screen.top() - height)
        .max(screen.y);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = area(0.0, 40.0, 1500.0, 900.0);

    const fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn goes_where_there_is_room() {
        let guide = (310.0, 300.0);
        let y = 400.0;
        for (settings, place) in [
            (area(200.0, 100.0, 800.0, 600.0), (1012.0, y)),
            (area(600.0, 100.0, 800.0, 600.0), (278.0, y)),
            (area(100.0, 100.0, 1300.0, 600.0), (1178.0, y)),
            // The settings are half out of the screen.
            (area(200.0, -500.0, 800.0, 600.0), (1012.0, 40.0)),
        ] {
            assert_eq!(beside(settings, guide, SCREEN), place);
        }
    }
}
