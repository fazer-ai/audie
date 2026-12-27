//! Colors, and when a fill needs an outline to be told from the selection.

/// A color with alpha, channels from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    /// An opaque color from `0xrrggbb`.
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as f64 / 255.0,
            g: ((rgb >> 8) & 0xff) as f64 / 255.0,
            b: (rgb & 0xff) as f64 / 255.0,
            a: 1.0,
        }
    }

    /// The same color at `alpha`.
    pub const fn at(self, alpha: f64) -> Self {
        Self { a: alpha, ..self }
    }

    /// Hue in degrees and saturation (HSV), from the sRGB channels.
    fn hue_saturation(&self) -> (f64, f64) {
        let max = self.r.max(self.g).max(self.b);
        let min = self.r.min(self.g).min(self.b);
        let delta = max - min;
        if delta <= f64::EPSILON || max <= f64::EPSILON {
            return (0.0, 0.0);
        }
        let hue = if max == self.r {
            60.0 * ((self.g - self.b) / delta).rem_euclid(6.0)
        } else if max == self.g {
            60.0 * ((self.b - self.r) / delta + 2.0)
        } else {
            60.0 * ((self.r - self.g) / delta + 4.0)
        };
        (hue, delta / max)
    }
}

/// Hue difference, in degrees, under which a fill is taken for the
/// selection color.
const NEAR_HUE: f64 = 40.0;
/// Under this saturation a color has no hue to speak of (a graphite
/// selection), so it never matches a palette color.
const MIN_SATURATION: f64 = 0.15;

/// Whether a fill of `fill` would vanish into a selection of `selection`:
/// both have a hue, and the hues are close.
fn near_in_hue(fill: Rgba, selection: Rgba) -> bool {
    let (a, sa) = fill.hue_saturation();
    let (b, sb) = selection.hue_saturation();
    if sa < MIN_SATURATION || sb < MIN_SATURATION {
        return false;
    }
    let diff = (a - b).abs();
    diff.min(360.0 - diff) < NEAR_HUE
}

impl Rgba {
    /// WCAG 2 relative luminance (alpha ignored).
    fn luminance(&self) -> f64 {
        let lin = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// `self` at its alpha laid over the opaque `under`.
    fn over(&self, under: Rgba) -> Rgba {
        let blend = |f: f64, b: f64| f * self.a + b * (1.0 - self.a);
        Rgba {
            r: blend(self.r, under.r),
            g: blend(self.g, under.g),
            b: blend(self.b, under.b),
            a: 1.0,
        }
    }

    fn contrast(&self, other: Rgba) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// Under this contrast with the selection around it, a fill laid over the
/// selection reads as a smudge of it.
const MIN_FILL_CONTRAST: f64 = 1.5;

/// Whether an opaque marker needs the outline: only over a selection of a
/// close hue (a blue marker on the blue selection). Any other color of the
/// palette, opaque, is plainly not the selection, even where its
/// brightness is close (the vivid yellow next to the light blue).
pub fn solid_needs_outline(solid: Rgba, selection: Rgba) -> bool {
    near_in_hue(solid, selection)
}

/// Whether a translucent `fill` over a selected text of `selection` needs
/// an outline to read: its hue is close to the selection's, or, laid over
/// the selection, it barely changes its brightness. The system color is
/// that of the system appearance, but a web page stays light in a dark
/// system, so a dark selection color is also checked in its light form.
/// Every palette fill falls under 1.5:1 over a light selection, so in
/// practice the marker is outlined over any light selection.
pub fn needs_outline(fill: Rgba, selection: Rgba) -> bool {
    if near_in_hue(fill, selection) {
        return true;
    }
    let shown = selection.at(1.0);
    let light = (shown.luminance() < 0.4).then(|| shown.at(0.4).over(Rgba::hex(0xffffff)));
    [Some(shown), light]
        .into_iter()
        .flatten()
        .any(|under| fill.over(under).contrast(under) < MIN_FILL_CONTRAST)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOLID: Rgba = Rgba {
        r: 1.0,
        g: 0.84,
        b: 0.04,
        a: 1.0,
    };

    #[test]
    fn the_solid_marker_is_outlined_only_over_a_selection_of_its_hue() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        let light_selection = rgb(0.70, 0.84, 1.0);
        let dark_selection = rgb(0.25, 0.39, 0.55);
        // Opaque yellow plainly is not the selection, light or dark.
        assert!(!solid_needs_outline(SOLID, light_selection));
        assert!(!solid_needs_outline(SOLID, dark_selection));
        // A blue marker on the blue selection still gets the ring.
        assert!(solid_needs_outline(rgb(0.35, 0.66, 1.0), light_selection));
    }

    #[test]
    fn a_fill_over_a_light_selection_is_outlined_whatever_its_hue() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        let yellow = Rgba {
            a: 0.4,
            ..rgb(1.0, 0.84, 0.04)
        };
        // Yellow over the light blue selection turns to a gray smudge.
        assert!(needs_outline(yellow, rgb(0.70, 0.84, 1.0)));
        // A dark system selection: a light page under it still is light.
        assert!(needs_outline(yellow, rgb(0.25, 0.39, 0.55)));
        // A blue as dark as it takes to stand out still is the selection's.
        assert!(needs_outline(rgb(0.0, 0.2, 0.6), rgb(0.70, 0.84, 1.0)));
        // A vivid fill over a black selection stands out on its own.
        let opaque_yellow = Rgba { a: 1.0, ..yellow };
        assert!(!needs_outline(opaque_yellow, rgb(0.05, 0.05, 0.3)));
    }

    #[test]
    fn a_fill_matches_a_selection_of_a_close_hue_only() {
        let rgb = |r: f64, g: f64, b: f64| Rgba { r, g, b, a: 1.0 };
        // The default macOS selection, light and dark.
        let light_selection = rgb(0.70, 0.84, 1.0);
        let dark_selection = rgb(0.25, 0.39, 0.55);
        let blue = rgb(0.25, 0.61, 1.0);
        let yellow = rgb(1.0, 0.84, 0.04);
        let purple = rgb(0.75, 0.35, 0.95);
        assert!(near_in_hue(blue, light_selection));
        assert!(near_in_hue(blue, dark_selection));
        assert!(!near_in_hue(yellow, light_selection));
        assert!(!near_in_hue(purple, light_selection));
        // A yellow selection takes the yellow marker for its own.
        assert!(near_in_hue(yellow, rgb(1.0, 0.93, 0.55)));
        // Hue wraps around: red at 355 and at 5 degrees are close.
        assert!(near_in_hue(rgb(1.0, 0.0, 0.09), rgb(1.0, 0.09, 0.0)));
        // A graphite selection has no hue.
        assert!(!near_in_hue(blue, rgb(0.8, 0.8, 0.82)));
    }

    #[test]
    fn hex_becomes_channels() {
        let c = Rgba::hex(0x409cff).at(0.5);
        assert_eq!((c.r * 255.0).round(), 64.0);
        assert_eq!((c.g * 255.0).round(), 156.0);
        assert_eq!((c.b * 255.0).round(), 255.0);
        assert_eq!(c.a, 0.5);
    }
}
