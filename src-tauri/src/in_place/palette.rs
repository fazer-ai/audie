//! The colors of the highlight drawn over another app's text.
//!
//! `IN_PLACE_PALETTE` in `src/lib/reading/highlightStyle.ts` is the source:
//! its contrast is tested there, and `palette.json` next to this file is a
//! copy of it that a test in `tests/unit/highlightStyle.test.ts` keeps
//! equal, so the native panel and the TypeScript never drift apart.

use std::collections::HashMap;

use once_cell::sync::Lazy;
use serde::Deserialize;

use super::geometry::{Outline, Rgba, WordMark};
use crate::settings::{WordHighlightColor, WordHighlightStyle};

/// One entry of `IN_PLACE_PALETTE` on one surface.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InPlaceColors {
    pub fill: String,
    pub fill_alpha: f64,
    pub underline: String,
    pub underline_thickness: f64,
    pub outline_inner: String,
    pub outline_outer: String,
    pub outline_width: f64,
    pub solid: String,
    pub ink: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Surfaces {
    dark: InPlaceColors,
    light: InPlaceColors,
}

static PALETTE: Lazy<HashMap<String, Surfaces>> = Lazy::new(|| {
    serde_json::from_str(include_str!("palette.json")).expect("in_place/palette.json is valid")
});

/// The appearance of the app the text is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Dark,
    Light,
}

fn key(color: WordHighlightColor) -> String {
    serde_json::to_value(color)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "blue".to_string())
}

pub fn colors(color: WordHighlightColor, surface: Surface) -> InPlaceColors {
    let entry = PALETTE
        .get(&key(color))
        .or_else(|| PALETTE.get("blue"))
        .expect("the palette has blue");
    match surface {
        Surface::Dark => entry.dark.clone(),
        Surface::Light => entry.light.clone(),
    }
}

/// `#rrggbb` at `alpha`. Black for a malformed value.
pub fn rgba(hex: &str, alpha: f64) -> Rgba {
    let channel = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|c| u8::from_str_radix(c, 16).ok())
            .map_or(0.0, |c| f64::from(c) / 255.0)
    };
    Rgba {
        r: channel(1),
        g: channel(3),
        b: channel(5),
        a: alpha,
    }
}

impl InPlaceColors {
    /// The fill of each line of the sentence, drawn only when no word is.
    pub fn sentence(&self) -> Rgba {
        rgba(&self.fill, self.fill_alpha)
    }

    /// The word's mark in a style. Every word looks the same, timed by the
    /// engine or estimated: one strong highlight reads clearer.
    pub fn word(&self, style: WordHighlightStyle) -> WordMark {
        match style {
            WordHighlightStyle::Marker => WordMark::Fill {
                color: rgba(&self.fill, self.fill_alpha),
                outline: Outline {
                    inner: rgba(&self.outline_inner, 1.0),
                    outer: rgba(&self.outline_outer, 1.0),
                    width: self.outline_width,
                },
                solid: rgba(&self.solid, 1.0),
                ink: rgba(&self.ink, 1.0),
            },
            WordHighlightStyle::Underline => WordMark::Bar {
                color: rgba(&self.underline, 1.0),
                thickness: self.underline_thickness,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_has_both_surfaces() {
        for color in [
            WordHighlightColor::Blue,
            WordHighlightColor::Yellow,
            WordHighlightColor::Green,
            WordHighlightColor::Pink,
            WordHighlightColor::Orange,
            WordHighlightColor::Purple,
        ] {
            assert!(PALETTE.contains_key(&key(color)), "{color:?}");
        }
        let blue = colors(WordHighlightColor::Blue, Surface::Dark);
        assert_eq!(blue.fill, "#5aa9ff");
        assert_eq!(blue.outline_inner, "#1d1d1f");
        assert_eq!(blue.outline_outer, "#ffffff");
    }

    #[test]
    fn hex_becomes_channels() {
        let c = rgba("#409cff", 0.5);
        assert_eq!((c.r * 255.0).round(), 64.0);
        assert_eq!((c.g * 255.0).round(), 156.0);
        assert_eq!((c.b * 255.0).round(), 255.0);
        assert_eq!(c.a, 0.5);
    }

    #[test]
    fn the_marker_carries_its_outline_and_the_underline_is_opaque() {
        let c = colors(WordHighlightColor::Green, Surface::Light);
        let WordMark::Fill {
            color,
            outline,
            solid,
            ink,
        } = c.word(WordHighlightStyle::Marker)
        else {
            panic!("marker is a fill");
        };
        assert_eq!(color.a, c.fill_alpha);
        // The strong marker: the vivid marker opaque, near black ink.
        assert_eq!(solid, rgba("#4cd964", 1.0));
        assert_eq!(ink, rgba("#111114", 1.0));
        assert_eq!(outline.inner, rgba("#1d1d1f", 1.0));
        assert_eq!(outline.outer, rgba("#ffffff", 1.0));
        assert_eq!(outline.width, 1.0);
        let WordMark::Bar { color, thickness } = c.word(WordHighlightStyle::Underline) else {
            panic!("underline is a bar");
        };
        assert_eq!(color.a, 1.0);
        assert_eq!(thickness, 3.0);
    }
}
