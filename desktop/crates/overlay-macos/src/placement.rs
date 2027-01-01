//! Where the panel goes and where the picture is in it, in points with the origin at the bottom left,
//! as AppKit has them.

use audie_overlay::{Picture, Spot};
use audie_overlay_access::Place;

/// Larger than the bar gets. A picture that is larger still makes the panel grow.
const PANEL: (f64, f64) = (640.0, 200.0);
/// Under this the picture is shadow, or a bar on its way out, and a click is for the app below.
const SOLID: u8 = 128;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    /// On the desktop.
    pub panel: Area,
    /// In the panel.
    pub picture: Area,
    pub scale: f64,
}

impl Placement {
    /// `free` is what the Dock and the menu bar leave of the screen.
    pub(crate) fn new(size: (u32, u32), scale: f64, spot: Spot, free: Area) -> Self {
        let (width, height) = (f64::from(size.0) / scale, f64::from(size.1) / scale);
        let panel = (width.max(PANEL.0), height.max(PANEL.1));
        // On a whole pixel, or the picture is blurred.
        let along = |share: f32, room: f64, thing: f64| {
            ((room - thing) * f64::from(share) * scale).floor() / scale
        };
        // The origin is at the bottom.
        let (across, up) = (spot.across.share(), 1.0 - spot.down.share());
        Self {
            panel: Area {
                x: free.x + along(across, free.width, panel.0),
                y: free.y + along(up, free.height, panel.1),
                width: panel.0,
                height: panel.1,
            },
            picture: Area {
                x: along(across, panel.0, width),
                y: along(up, panel.1, height),
                width,
                height,
            },
            scale,
        }
    }

    /// Where the picture is from the top left corner of the panel, in the pixels of a window that has
    /// `backing` of them to a point.
    pub(crate) fn of_buttons(&self, backing: f64) -> Place {
        let above = self.panel.height - self.picture.y - self.picture.height;
        Place {
            x: self.picture.x * backing,
            y: above * backing,
            scale: backing / self.scale,
        }
    }

    /// A point of the desktop, in pixels from the top left corner of the picture.
    pub(crate) fn in_picture(&self, x: f64, y: f64) -> (f64, f64) {
        let top = self.panel.y + self.picture.y + self.picture.height;
        (
            (x - self.panel.x - self.picture.x) * self.scale,
            (top - y) * self.scale,
        )
    }
}

/// Whether a pixel is of the bar itself.
pub(crate) fn is_solid(picture: &Picture, (x, y): (f64, f64)) -> bool {
    let inside = |at: f64, size: u32| (0.0..f64::from(size)).contains(&at);
    if !inside(x, picture.width) || !inside(y, picture.height) {
        return false;
    }
    let index = (y as usize * picture.width as usize + x as usize) * 4 + 3;
    picture
        .pixels
        .get(index)
        .is_some_and(|alpha| *alpha >= SOLID)
}

#[cfg(test)]
mod tests {
    use audie_overlay::Side;

    use super::*;

    const FREE: Area = Area {
        x: -1000.0,
        y: 70.0,
        width: 1001.0,
        height: 800.0,
    };

    #[test]
    fn the_picture_is_in_the_middle_of_its_edge() {
        let placed = Placement::new((300, 100), 2.0, Spot::BOTTOM, FREE);
        let left = placed.panel.x + placed.picture.x;
        assert_eq!(left - FREE.x, (FREE.width - 150.0) / 2.0);
        assert_eq!(placed.panel.y + placed.picture.y, FREE.y);

        let placed = Placement::new((300, 100), 2.0, Spot::TOP, FREE);
        let top = placed.panel.y + placed.picture.y + placed.picture.height;
        assert_eq!(top, FREE.y + FREE.height);
    }

    #[test]
    fn the_picture_is_against_the_edges_of_its_corner() {
        let corner = |across, down| {
            let placed = Placement::new((300, 100), 2.0, Spot::new(across, down), FREE);
            (
                placed.panel.x + placed.picture.x - FREE.x,
                placed.panel.y + placed.picture.y - FREE.y,
            )
        };
        assert_eq!(corner(Side::Start, Side::End), (0.0, 0.0));
        assert_eq!(corner(Side::End, Side::Start), (851.0, 750.0));
        assert_eq!(corner(Side::Middle, Side::Middle), (425.5, 375.0));
    }

    #[test]
    fn the_panel_stays_while_the_bar_changes_its_size() {
        for spot in [Spot::TOP, Spot::BOTTOM] {
            let small = Placement::new((200, 90), 1.0, spot, FREE);
            let large = Placement::new((520, 130), 1.0, spot, FREE);
            assert_eq!(small.panel, large.panel);
            assert_ne!(small.picture, large.picture);
        }
        let huge = Placement::new((900, 130), 1.0, Spot::BOTTOM, FREE);
        assert_eq!(huge.panel.width, 900.0);
    }

    #[test]
    fn everything_is_on_a_whole_pixel() {
        for scale in [1.0, 2.0] {
            for width in [201, 202, 203] {
                let placed = Placement::new((width, 91), scale, Spot::BOTTOM, FREE);
                for at in [
                    placed.panel.x,
                    placed.picture.x,
                    placed.panel.x + placed.picture.x,
                ] {
                    assert_eq!((at * scale).fract(), 0.0, "{width} at {scale}");
                }
            }
        }
    }

    #[test]
    fn a_point_of_the_desktop_is_a_pixel_of_the_picture() {
        for spot in [Spot::TOP, Spot::BOTTOM] {
            let placed = Placement::new((300, 100), 2.0, spot, FREE);
            let left = placed.panel.x + placed.picture.x;
            let top = placed.panel.y + placed.picture.y + placed.picture.height;
            assert_eq!(placed.in_picture(left, top), (0.0, 0.0));
            assert_eq!(placed.in_picture(left + 10.0, top - 4.0), (20.0, 8.0));
        }
    }

    #[test]
    fn the_buttons_are_counted_from_the_top_of_the_panel() {
        let place = |spot| Placement::new((300, 100), 2.0, spot, FREE).of_buttons(2.0);
        let whole = |x, y| Place { x, y, scale: 1.0 };
        assert_eq!(place(Spot::TOP), whole(490.0, 0.0));
        assert_eq!(place(Spot::BOTTOM), whole(490.0, 300.0));
        // A window that is not on the screen the picture was drawn for yet.
        let other = Placement::new((300, 100), 2.0, Spot::BOTTOM, FREE).of_buttons(1.0);
        assert_eq!((other.x, other.y, other.scale), (245.0, 150.0, 0.5));
    }

    #[test]
    fn only_the_bar_itself_takes_a_click() {
        let mut picture = Picture {
            width: 3,
            height: 2,
            pixels: vec![0; 24],
        };
        // A shadow, and the bar.
        picture.pixels[4 * 4 + 3] = 87;
        picture.pixels[5 * 4 + 3] = 255;
        assert!(is_solid(&picture, (2.5, 1.5)));
        assert!(!is_solid(&picture, (1.5, 1.5)));
        assert!(!is_solid(&picture, (0.5, 0.5)));
        for outside in [(-0.5, 1.5), (3.0, 1.5), (2.5, 2.0), (2.5, -1.0)] {
            assert!(!is_solid(&picture, outside));
        }
    }
}
