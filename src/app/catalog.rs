//! Color roles adapted from https://github.com/tinted-theming/schemes/tree/spec-0.11/base16,
//! Kanagawa Lotus, GNOME Adwaita and KDE Breeze. Dracula and Monokai have
//! custom light companions. Some tones are adjusted for contrast on glass.
use super::{
    Color32,
    palette::{Palette, rgb},
};

pub(super) struct Theme {
    pub(super) name: &'static str,
    variants: [Variant; 2],
}

struct Variant {
    palette: Palette,
    accents: [Color32; 4],
}

impl Theme {
    pub(super) fn palette(&self, light: bool) -> Palette {
        self.variants[light as usize].palette
    }

    pub(super) fn accents(&self, light: bool) -> [Color32; 4] {
        self.variants[light as usize].accents
    }
}

const fn variant([surface, text, accent, green, blue, purple, amber]: [u32; 7]) -> Variant {
    Variant {
        palette: Palette {
            primary: rgb(surface),
            secondary: rgb(text),
            tertiary: rgb(accent),
        },
        accents: [rgb(green), rgb(blue), rgb(purple), rgb(amber)],
    }
}

const fn theme(name: &'static str, dark: [u32; 7], light: [u32; 7]) -> Theme {
    Theme {
        name,
        variants: [variant(dark), variant(light)],
    }
}

// Order is persisted in settings. Append new families without reordering.
// Each pair is dark then light: surface, text, accent, green, blue, purple, amber.
pub(super) const THEMES: [Theme; 20] = [
    theme(
        "Gruvbox",
        [
            0x1d2021, 0xebdbb2, 0xfabd2f, 0xb8bb26, 0x83a598, 0xd3869b, 0xfe8019,
        ],
        [
            0xf9f5d7, 0x504945, 0xaf3a03, 0x79740e, 0x076678, 0x8f3f71, 0xb57614,
        ],
    ),
    theme(
        "Catppuccin",
        [
            0x1e1e2e, 0xcdd6f4, 0xcba6f7, 0xa6e3a1, 0x89b4fa, 0xcba6f7, 0xf9e2af,
        ],
        [
            0xeff1f5, 0x4c4f69, 0x8839ef, 0x3f9d2a, 0x1e66f5, 0x8839ef, 0xc07a19,
        ],
    ),
    theme(
        "Nord",
        [
            0x2e3440, 0xe5e9f0, 0x88c0d0, 0xa3be8c, 0x81a1c1, 0xb48ead, 0xebcb8b,
        ],
        [
            0xe5e9f0, 0x2e3440, 0x24737c, 0x4f894c, 0x3b6ea8, 0x97365b, 0x9a7500,
        ],
    ),
    theme(
        "Dracula",
        [
            0x282a36, 0xf8f8f2, 0xff79c6, 0x50fa7b, 0x8be9fd, 0xbd93f9, 0xffb86c,
        ],
        [
            0xf8f8f2, 0x282a36, 0xa31469, 0x147d3b, 0x007c98, 0x7040a5, 0xa25309,
        ],
    ),
    theme(
        "Tokyo Night",
        [
            0x1a1b26, 0xc0caf5, 0x7aa2f7, 0x9ece6a, 0x7aa2f7, 0xbb9af7, 0xe0af68,
        ],
        [
            0xd5d6db, 0x343b59, 0x34548a, 0x485e30, 0x34548a, 0x5a4a78, 0x965027,
        ],
    ),
    theme(
        "Rosé Pine",
        [
            0x191724, 0xe0def4, 0xebbcba, 0x9ccfd8, 0x5196b1, 0xc4a7e7, 0xf6c177,
        ],
        [
            0xfaf4ed, 0x575279, 0xa2596e, 0x56949f, 0x286983, 0x907aa9, 0xbe7f2a,
        ],
    ),
    theme(
        "Everforest",
        [
            0x2d353b, 0xd3c6aa, 0xa7c080, 0xa7c080, 0x7fbbb3, 0xd699b6, 0xdbbc7f,
        ],
        [
            0xfdf6e3, 0x5c6a72, 0x687701, 0x839601, 0x3a94c5, 0xd665b3, 0xb78300,
        ],
    ),
    theme(
        "Solarized",
        [
            0x002b36, 0x93a1a1, 0x2aa198, 0x859900, 0x268bd2, 0x6c71c4, 0xb58900,
        ],
        [
            0xfdf6e3, 0x586e75, 0x217e77, 0x829600, 0x268bd2, 0x6c71c4, 0xb18600,
        ],
    ),
    theme(
        "Kanagawa",
        [
            0x1f1f28, 0xdcd7ba, 0xffa066, 0x76946a, 0x7e9cd8, 0x957fb8, 0xc0a36e,
        ],
        [
            0xf2ecbc, 0x545464, 0xa15600, 0x6f894e, 0x4d699b, 0x624c83, 0x836f4a,
        ],
    ),
    theme(
        "Monokai",
        [
            0x272822, 0xf8f8f2, 0xfa4989, 0xa6e22e, 0x66d9ef, 0xae81ff, 0xf4bf75,
        ],
        [
            0xfaf9f5, 0x272822, 0xc8205c, 0x668803, 0x00778a, 0x7548bc, 0xb77110,
        ],
    ),
    theme(
        "Adwaita",
        [
            0x242424, 0xffffff, 0x78aeed, 0x57e389, 0x62a0ea, 0xc061cb, 0xffc300,
        ],
        [
            0xfafafa, 0x2e3436, 0x1c71d8, 0x26a269, 0x3584e4, 0x813d9c, 0xb98608,
        ],
    ),
    theme(
        "Breeze",
        [
            0x292c30, 0xfcfcfc, 0x3daee9, 0x27ae60, 0x1d99f3, 0x9c5bb7, 0xf67400,
        ],
        [
            0xeff0f1, 0x232629, 0x1571b4, 0x239d56, 0x1b8ee2, 0x9b59b6, 0xdb6700,
        ],
    ),
    theme(
        "GitHub",
        [
            0x0d1117, 0xd1d7e0, 0x3fb950, 0x3fb950, 0x58a6ff, 0xbe8fff, 0xd29922,
        ],
        [
            0xffffff, 0x25292e, 0x116329, 0x116329, 0x0969da, 0x8250df, 0x9a6700,
        ],
    ),
    theme(
        "Atom One",
        [
            0x282c34, 0xabb2bf, 0x61afef, 0x98c379, 0x61afef, 0xc678dd, 0xe5c07b,
        ],
        [
            0xfafafa, 0x383a42, 0x3a6ddc, 0x50a14f, 0x4078f2, 0xa626a4, 0xc18401,
        ],
    ),
    theme(
        "Ayu",
        [
            0x0b0e14, 0xbfbdb6, 0xe6b450, 0xaad94c, 0x59c2ff, 0xd2a6ff, 0xffb454,
        ],
        [
            0xf8f9fa, 0x5c6166, 0xaa602a, 0x5a9f3d, 0x3696da, 0xa37acc, 0xb88437,
        ],
    ),
    theme(
        "Material",
        [
            0x292d3e, 0xbfc7d5, 0x89ddff, 0xc3e88d, 0x82aaff, 0xc792ea, 0xffcb6b,
        ],
        [
            0xfafafa, 0x455a64, 0x347f78, 0x78994a, 0x6182b8, 0x7c4dff, 0xba8520,
        ],
    ),
    theme(
        "Flexoki",
        [
            0x100f0f, 0xcecdc3, 0xda702c, 0x879a39, 0x4385be, 0x8b7ec8, 0xd0a215,
        ],
        [
            0xfffcf0, 0x403e3c, 0xbc5215, 0x66800b, 0x205ea6, 0x5e409d, 0xad8301,
        ],
    ),
    theme(
        "Oxocarbon",
        [
            0x161616, 0xf2f4f8, 0xff7eb6, 0x42be65, 0x33b1ff, 0xbe95ff, 0xff6f00,
        ],
        [
            0xf2f4f8, 0x3d4652, 0xbc4276, 0x379e54, 0x0f62fe, 0x673ab7, 0xe66400,
        ],
    ),
    theme(
        "PaperColor",
        [
            0x1c1c1c, 0xd0d0d0, 0xffaf00, 0x5faf5f, 0x5fafd7, 0xaf87d7, 0xd7af5f,
        ],
        [
            0xeeeeee, 0x444444, 0xb24f00, 0x008700, 0x005f87, 0x8700af, 0xd75f00,
        ],
    ),
    theme(
        "Tomorrow",
        [
            0x1d1f21, 0xc5c8c6, 0xcd6868, 0xb5bd68, 0x81a2be, 0xb294bb, 0xf0c674,
        ],
        [
            0xffffff, 0x373b41, 0xc82829, 0x718c00, 0x4271ae, 0x8959a8, 0xb48d00,
        ],
    ),
];

#[cfg(test)]
pub(super) fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |c: Color32| {
        let linear = |v: u8| {
            let x = f32::from(v) / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    };
    let ratio = (luminance(a) + 0.05) / (luminance(b) + 0.05);
    ratio.max(1. / ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_modes_have_readable_text_and_distinct_chart_colors() {
        for theme in &THEMES {
            for light in [false, true] {
                let p = theme.palette(light);
                let bg = p.primary;
                assert_eq!(
                    3 * u16::from(bg.r()) + 6 * u16::from(bg.g()) + u16::from(bg.b()) > 1280,
                    light,
                    "{}",
                    theme.name
                );
                let contrast = |c| contrast(c, bg);
                for color in [p.secondary, p.tertiary] {
                    assert!(contrast(color) >= 4.5, "{} {light}", theme.name);
                }
                let accents = theme.accents(light);
                for (i, color) in accents.into_iter().enumerate() {
                    assert!(contrast(color) >= 3., "{} {light}", theme.name);
                    assert!(!accents[..i].contains(&color), "{}", theme.name);
                }
            }
        }
    }
}
