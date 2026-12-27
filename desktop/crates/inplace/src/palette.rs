//! The colors of the highlight drawn over another app's text.
//!
//! The table below is the source. `palette.json` beside it is the same table for
//! the settings screen, which shows the colors, and a test keeps the two equal.

use crate::color::Rgba;
use crate::layout::{Outline, WordMark};

/// How the word is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightStyle {
    Underline,
    #[default]
    Marker,
}

/// The color of the highlight, from a fixed palette: a free color could not
/// promise that the text on it stays readable. Yellow is the default because
/// the text read stays selected, and most systems select in blue: a blue marker
/// would vanish into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightColor {
    Blue,
    #[default]
    Yellow,
    Green,
    Pink,
    Orange,
    Purple,
}

/// Whether the app the text is in is dark or light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
}

/// One color of the palette on one appearance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// The translucent fill.
    pub fill: Rgba,
    pub underline: Rgba,
    /// The opaque fill of the strong marker, and the text on it.
    pub solid: Rgba,
    pub ink: Rgba,
}

/// In points.
const UNDERLINE_THICKNESS: f64 = 3.0;
const OUTLINE: Outline = Outline {
    inner: Rgba::hex(0x1d1d1f),
    outer: Rgba::hex(0xffffff),
    width: 1.0,
};
const INK: Rgba = Rgba::hex(0x111114);

/// The alpha of the translucent fill.
const DARK_FILL: f64 = 0.35;
const LIGHT_FILL: f64 = 0.4;

const fn dark(fill: u32, underline: u32) -> Colors {
    Colors {
        fill: Rgba::hex(fill).at(DARK_FILL),
        underline: Rgba::hex(underline),
        solid: Rgba::hex(fill),
        ink: INK,
    }
}

/// `solid` is the fill of the dark appearance: the strong marker is the same on
/// both.
const fn light(fill: u32, underline: u32, solid: u32) -> Colors {
    Colors {
        fill: Rgba::hex(fill).at(LIGHT_FILL),
        underline: Rgba::hex(underline),
        solid: Rgba::hex(solid),
        ink: INK,
    }
}

/// The colors to draw with.
pub const fn colors(color: HighlightColor, appearance: Appearance) -> Colors {
    use Appearance::{Dark, Light};
    use HighlightColor::{Blue, Green, Orange, Pink, Purple, Yellow};
    match (color, appearance) {
        (Blue, Dark) => dark(0x5aa9ff, 0x409cff),
        (Blue, Light) => light(0x409cff, 0x0071e3, 0x5aa9ff),
        (Yellow, Dark) => dark(0xffd60a, 0xffd60a),
        (Yellow, Light) => light(0xffd60a, 0xa67c00, 0xffd60a),
        (Green, Dark) => dark(0x4cd964, 0x30d158),
        (Green, Light) => light(0x30d158, 0x1d8a3a, 0x4cd964),
        (Pink, Dark) => dark(0xff85c0, 0xff6eb4),
        (Pink, Light) => light(0xff6eb4, 0xc8246b, 0xff85c0),
        (Orange, Dark) => dark(0xffa733, 0xff9f0a),
        (Orange, Light) => light(0xff9f0a, 0xc25700, 0xffa733),
        (Purple, Dark) => dark(0xc98bff, 0xbf5af2),
        (Purple, Light) => light(0xbf5af2, 0x8a3fb8, 0xc98bff),
    }
}

impl Colors {
    /// The word's mark in a style. Every word looks the same, timed by the
    /// engine or estimated: one strong highlight reads clearer.
    pub fn word(&self, style: HighlightStyle) -> WordMark {
        match style {
            HighlightStyle::Marker => WordMark::Fill {
                color: self.fill,
                outline: OUTLINE,
                solid: self.solid,
                ink: self.ink,
            },
            HighlightStyle::Underline => WordMark::Bar {
                color: self.underline,
                thickness: UNDERLINE_THICKNESS,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;

    use super::*;

    /// One entry of `palette.json` on one appearance.
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Entry {
        fill: String,
        fill_alpha: f64,
        underline: String,
        underline_thickness: f64,
        outline_inner: String,
        outline_outer: String,
        outline_width: f64,
        solid: String,
        ink: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entries {
        dark: Entry,
        light: Entry,
    }

    fn rgb(hex: &str) -> Rgba {
        Rgba::hex(u32::from_str_radix(hex.strip_prefix('#').unwrap(), 16).unwrap())
    }

    #[test]
    fn the_table_and_the_json_are_the_same() {
        let json: BTreeMap<String, Entries> =
            serde_json::from_str(include_str!("palette.json")).unwrap();
        let table = [
            ("blue", HighlightColor::Blue),
            ("yellow", HighlightColor::Yellow),
            ("green", HighlightColor::Green),
            ("pink", HighlightColor::Pink),
            ("orange", HighlightColor::Orange),
            ("purple", HighlightColor::Purple),
        ];
        assert_eq!(json.len(), table.len());
        for (name, color) in table {
            let entries = &json[name];
            for (entry, appearance) in [
                (&entries.dark, Appearance::Dark),
                (&entries.light, Appearance::Light),
            ] {
                let colors = colors(color, appearance);
                assert_eq!(
                    colors.word(HighlightStyle::Marker),
                    WordMark::Fill {
                        color: rgb(&entry.fill).at(entry.fill_alpha),
                        outline: Outline {
                            inner: rgb(&entry.outline_inner),
                            outer: rgb(&entry.outline_outer),
                            width: entry.outline_width,
                        },
                        solid: rgb(&entry.solid),
                        ink: rgb(&entry.ink),
                    },
                    "{name} {appearance:?}"
                );
                assert_eq!(
                    colors.word(HighlightStyle::Underline),
                    WordMark::Bar {
                        color: rgb(&entry.underline),
                        thickness: entry.underline_thickness,
                    },
                    "{name} {appearance:?}"
                );
            }
        }
    }

    #[test]
    fn the_marker_carries_its_outline_and_the_underline_is_opaque() {
        let c = colors(HighlightColor::Green, Appearance::Light);
        let WordMark::Fill {
            color,
            outline,
            solid,
            ink,
        } = c.word(HighlightStyle::Marker)
        else {
            panic!("marker is a fill");
        };
        assert_eq!(color, Rgba::hex(0x30d158).at(0.4));
        // The strong marker: the vivid marker opaque, near black ink.
        assert_eq!(solid, Rgba::hex(0x4cd964));
        assert_eq!(ink, Rgba::hex(0x111114));
        assert_eq!(outline.inner, Rgba::hex(0x1d1d1f));
        assert_eq!(outline.outer, Rgba::hex(0xffffff));
        assert_eq!(outline.width, 1.0);
        let WordMark::Bar { color, thickness } = c.word(HighlightStyle::Underline) else {
            panic!("underline is a bar");
        };
        assert_eq!(color.a, 1.0);
        assert_eq!(thickness, 3.0);
    }
}
