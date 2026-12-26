//! The colors of the bar: the tokens of the app's `index.css`, kept equal to it by a test.

use audie_inplace::color::Rgba;
use audie_inplace::palette::Appearance;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Theme {
    /// `bg-secondary`.
    pub surface: Rgba,
    /// `border-hover`: the stronger hairline, since what is behind the bar is unknown.
    pub border: Rgba,
    /// `bg-hover`.
    pub hover: Rgba,
    /// `text-primary`.
    pub text: Rgba,
    /// `text-muted`.
    pub muted: Rgba,
    pub accent: Rgba,
    pub accent_solid: Rgba,
    pub accent_solid_hover: Rgba,
    pub accent_foreground: Rgba,
    pub success: Rgba,
    pub error: Rgba,
    /// How dark the shadow is where the bar touches it. Not a token: the app draws no shadow.
    pub shadow: f32,
}

const DARK: Theme = Theme {
    surface: Rgba::hex(0x15_15_14),
    border: Rgba::hex(0xff_ff_ff).at(31.0 / 255.0),
    hover: Rgba::hex(0x25_25_24),
    text: Rgba::hex(0xf7_f7_f5),
    muted: Rgba::hex(0x97_96_90),
    accent: Rgba::hex(0x82_8f_ff),
    accent_solid: Rgba::hex(0x5e_6a_d2),
    accent_solid_hover: Rgba::hex(0x50_5c_c4),
    accent_foreground: Rgba::hex(0xff_ff_ff),
    success: Rgba::hex(0x4c_b7_82),
    error: Rgba::hex(0xf2_7a_7a),
    shadow: 0.34,
};

const LIGHT: Theme = Theme {
    surface: Rgba::hex(0xff_ff_ff),
    border: Rgba::hex(0xd6_d6_d3),
    hover: Rgba::hex(0xe8_e8_e6),
    text: Rgba::hex(0x1c_1c_1a),
    muted: Rgba::hex(0x66_65_5f),
    accent: Rgba::hex(0x4b_55_c8),
    accent_solid: Rgba::hex(0x5e_6a_d2),
    accent_solid_hover: Rgba::hex(0x50_5c_c4),
    accent_foreground: Rgba::hex(0xff_ff_ff),
    success: Rgba::hex(0x17_6a_3b),
    error: Rgba::hex(0xb5_24_24),
    shadow: 0.2,
};

pub(crate) const fn theme(appearance: Appearance) -> &'static Theme {
    match appearance {
        Appearance::Dark => &DARK,
        Appearance::Light => &LIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSS: &str = include_str!("../../../../public/index.css");

    /// The color of a token in a block of the CSS, `#rrggbb` or `#rrggbbaa`.
    fn token(block: &str, name: &str) -> Rgba {
        let line = format!("--color-{name}: #");
        let start = block.find(&line).unwrap() + line.len();
        let hex = block[start..].split(';').next().unwrap();
        let color = Rgba::hex(u32::from_str_radix(&hex[..6], 16).unwrap());
        match hex.get(6..8).filter(|alpha| !alpha.is_empty()) {
            Some(alpha) => color.at(f64::from(u8::from_str_radix(alpha, 16).unwrap()) / 255.0),
            None => color,
        }
    }

    #[test]
    fn the_colors_are_the_tokens_of_the_app() {
        let (dark, light) = CSS.split_once("html[data-theme=\"light\"]").unwrap();
        for (block, theme) in [(dark, DARK), (light, LIGHT)] {
            let same = Theme {
                surface: token(block, "bg-secondary"),
                border: token(block, "border-hover"),
                hover: token(block, "bg-hover"),
                text: token(block, "text-primary"),
                muted: token(block, "text-muted"),
                accent: token(block, "accent"),
                accent_solid: token(block, "accent-solid"),
                accent_solid_hover: token(block, "accent-solid-hover"),
                accent_foreground: token(block, "accent-foreground"),
                success: token(block, "success"),
                error: token(block, "error"),
                shadow: theme.shadow,
            };
            assert_eq!(theme, same);
        }
    }
}
