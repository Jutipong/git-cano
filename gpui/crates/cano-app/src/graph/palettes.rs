//! Commit-graph lane palettes — the dark sets from `src/renderer/src/utils/lanePalettes.ts`.
//!
//! The GPUI app is dark-only (see `docs/gpui-progress.md`), so only each palette's dark colours are ported;
//! the light ink tones are not. Vivid, Classic, System and Pastel keep the product pick of
//! pink, green, blue, orange first; the rest are ordered so neighbouring lanes (wrap included) stay
//! ≥ 0.15 apart in OKLab — except Focus, whose quiet lanes blend on purpose so lane 0 stands out.
//! The tests below pin the same invariants as `tests/unit/lanePalettes.test.ts` (dark canvas only).

/// One palette: ten colours packed `0xRRGGBBAA` (alpha always FF).
pub struct LanePalette {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub dark: [u32; 10],
}

const fn pack(rgb: [u8; 3]) -> u32 {
    ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | 0xff
}

const fn hex6(n: u32) -> u32 {
    pack([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub const DEFAULT_LANE_PALETTE: &str = "vivid";

pub const LANE_PALETTES: &[LanePalette] = &[
    LanePalette {
        id: "vivid",
        label: "Vivid",
        description: "Highest chroma the screen can show",
        dark: [hex6(0xFF99C2), hex6(0x00BF34), hex6(0x91C1FF), hex6(0xE68100), hex6(0xA884FF), hex6(0xDFBB00), hex6(0xE45AEE), hex6(0x00DBC1), hex6(0xFFA191), hex6(0x00B1CE)],
    },
    LanePalette {
        id: "classic",
        label: "Classic",
        description: "The soft set from earlier versions",
        dark: [hex6(0xFF8FB4), hex6(0x7BD77F), hex6(0x529AF2), hex6(0xFFA650), hex6(0x00AA92), hex6(0xC36EC0), hex6(0xB09800), hex6(0xBFB0FF), hex6(0xDF6B53), hex6(0x00DBFF)],
    },
    LanePalette {
        id: "system",
        label: "System",
        description: "The app accent colours",
        dark: [hex6(0xFF375F), hex6(0x30D158), hex6(0x409CFF), hex6(0xFF9F0A), hex6(0x7D7AFF), hex6(0xFFD60A), hex6(0xBF5AF2), hex6(0x64D2FF), hex6(0xFF6961), hex6(0x63E6E2)],
    },
    LanePalette {
        id: "pastel",
        label: "Pastel",
        description: "Light and soft; muted ink on light themes",
        dark: [hex6(0xFFBFD7), hex6(0x8FCD91), hex6(0xB8D7FF), hex6(0xECAA74), hex6(0xBFADF7), hex6(0xEAD482), hex6(0xDDA3E0), hex6(0x7FEBD7), hex6(0xFFC4B9), hex6(0x5FCCE5)],
    },
    LanePalette {
        id: "cool",
        label: "Cool",
        description: "Blues, teals and violets, two warm lanes",
        dark: [hex6(0x95C9FF), hex6(0x75DF8F), hex6(0xCEB5FF), hex6(0x00A9CD), hex6(0xC675CB), hex6(0x00DFE8), hex6(0xFFAC97), hex6(0x00B194), hex6(0x7E8EF4), hex6(0xBF9000)],
    },
    LanePalette {
        id: "warm",
        label: "Warm",
        description: "Reds, oranges and golds, two cool lanes",
        dark: [hex6(0xFFA098), hex6(0x00D9D1), hex6(0xEA6F2F), hex6(0x319CFC), hex6(0xC5C619), hex6(0xFF99C2), hex6(0xB39600), hex6(0xF494F9), hex6(0xD18500), hex6(0xB179EB)],
    },
    LanePalette {
        id: "earth",
        label: "Earth",
        description: "Muted moss, ochre, clay and slate",
        dark: [hex6(0xA8CB86), hex6(0x579DCD), hex6(0xF7A792), hex6(0x35A7B2), hex6(0xCDC072), hex6(0xCA7B87), hex6(0x7CD2AE), hex6(0xB98C4A), hex6(0xE3A6DD), hex6(0xC58457)],
    },
    LanePalette {
        id: "jewel",
        label: "Jewel",
        description: "Deep saturated hues at one even lightness",
        dark: [hex6(0xFF6A95), hex6(0xA6AE00), hex6(0x65A6FF), hex6(0xD99600), hex6(0xAA8EFF), hex6(0x11C558), hex6(0xFF763F), hex6(0x00B6DE), hex6(0xE66FE1), hex6(0x00BEAF)],
    },
    LanePalette {
        id: "colorblind",
        label: "Colorblind-safe",
        description: "Okabe-Ito hues, lightness alternates per lane",
        dark: [hex6(0xEFA81C), hex6(0x6CC9FF), hex6(0xB27A00), hex6(0x3793D6), hex6(0xEFE341), hex6(0xD1D1D1), hex6(0xE08CBA), hex6(0x36B78B), hex6(0xE36A1C), hex6(0xBBE5FF)],
    },
    LanePalette {
        id: "focus",
        label: "Focus",
        description: "Main line in blue, other lanes quiet",
        dark: [hex6(0x409CFF), hex6(0x7E9C7E), hex6(0xD2A4A3), hex6(0x6A9D9A), hex6(0xCDA3B6), hex6(0x94966E), hex6(0xB6AAD0), hex6(0xA48F6C), hex6(0x8DB8CE), hex6(0xAF8974)],
    },
];

/// An unknown id (a stale persisted value) falls back to the default palette (Vivid, kept first).
pub fn lane_palette_colors(id: &str) -> &'static [u32; 10] {
    LANE_PALETTES.iter().find(|p| p.id == id).map(|p| &p.dark).unwrap_or(&LANE_PALETTES[0].dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported from tests/unit/helpers/color.ts (WCAG luminance/contrast + OKLab).
    fn linear(c: f32) -> f32 {
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }

    fn rgb01(packed: u32) -> (f32, f32, f32) {
        (
            ((packed >> 24) & 0xff) as f32 / 255.0,
            ((packed >> 16) & 0xff) as f32 / 255.0,
            ((packed >> 8) & 0xff) as f32 / 255.0,
        )
    }

    fn luminance(packed: u32) -> f32 {
        let (r, g, b) = rgb01(packed);
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    fn contrast(a: u32, b: u32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn oklab(packed: u32) -> (f32, f32, f32) {
        let (r, g, b) = rgb01(packed);
        let (r, g, b) = (linear(r), linear(g), linear(b));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        (
            0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
        )
    }

    fn lab_distance(a: u32, b: u32) -> f32 {
        let p = oklab(a);
        let q = oklab(b);
        ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2) + (p.2 - q.2).powi(2)).sqrt()
    }

    #[test]
    fn default_palette_is_first_and_unknown_ids_fall_back() {
        assert_eq!(LANE_PALETTES[0].id, DEFAULT_LANE_PALETTE);
        assert_eq!(lane_palette_colors("no-such-palette"), &LANE_PALETTES[0].dark);
        assert_eq!(lane_palette_colors("warm"), &LANE_PALETTES[5].dark);
    }

    #[test]
    fn every_dark_colour_clears_4_5_to_1_on_the_dark_canvas() {
        // --canvas of the dark theme (src/renderer/src/styles.css), matching our generated tokens.
        let canvas = crate::theme::tokens::DARK.canvas;
        for palette in LANE_PALETTES {
            for &color in &palette.dark {
                assert!(contrast(color, canvas) >= 4.5, "{} #{color:08x} on canvas", palette.id);
            }
        }
    }

    #[test]
    fn neighbouring_lanes_stay_apart_in_oklab_except_focus() {
        for palette in LANE_PALETTES {
            if palette.id == "focus" {
                continue;
            }
            for i in 0..palette.dark.len() {
                let a = palette.dark[i];
                let b = palette.dark[(i + 1) % palette.dark.len()];
                assert!(lab_distance(a, b) >= 0.15, "{} #{a:08x} -> #{b:08x}", palette.id);
            }
        }
    }
}
