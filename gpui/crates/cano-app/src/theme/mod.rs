//! Design tokens for the one shipped theme (plan §5.5). Decision 13/12/2026: the GPUI app is **dark-only** —
//! the other five Electron themes (`light`, `dark-modern`, `light-retro`, both Win9x) are not ported, and a
//! persisted non-dark theme from an imported Electron profile normalizes to `dark`. Colour/metrics values live
//! in the generated `tokens` module (`gpui/tools/gen-theme.mjs` reads the `dark`/`:root` block of
//! `src/renderer/src/styles.css` plus the base `.tok-*` rules); this file only converts packed `0xRRGGBBAA`
//! values to GPUI `Hsla` and adds the composed focus-ring colour.

#[allow(dead_code)] // fields are consumed incrementally as views land
pub mod tokens;

use gpui::{App, Font, FontFallbacks, Global, Hsla, font};
use tokens::{ThemeColors, ThemeMetrics};

/// The active theme as a GPUI global: views read it during render (`cx.global::<ThemeGlobal>().0`)
/// instead of threading a `Theme` through every constructor. The app updates it when the persisted
/// theme setting changes.
pub struct ThemeGlobal(pub Theme);

impl Global for ThemeGlobal {}

/// Reads the active theme (falls back to `dark` before the global is installed at startup).
pub fn active(cx: &App) -> Theme {
    cx.try_global::<ThemeGlobal>()
        .map(|g| g.0)
        .unwrap_or_else(|| Theme::new(ThemeName::Dark))
}

/// The one shipped theme, by its CSS `data-theme` name. A single-variant enum (rather than a bare constant)
/// keeps the `UiSettings.theme` plumbing typed: persisted values from the Electron app resolve through
/// `from_css_name`, and anything but `dark` falls back to `Dark` there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeName {
    #[default]
    Dark,
}

impl ThemeName {
    pub const ALL: [ThemeName; 1] = [ThemeName::Dark];

    pub fn as_str(self) -> &'static str {
        "dark"
    }

    pub fn from_css_name(name: &str) -> Option<ThemeName> {
        ThemeName::ALL.iter().copied().find(|t| t.as_str() == name)
    }

    fn tokens(self) -> (&'static ThemeColors, &'static ThemeMetrics) {
        (&tokens::DARK, &tokens::DARK_METRICS)
    }
}

/// One resolved theme with colours already converted to `Hsla`. Field names mirror the CSS custom properties.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: ThemeName,
    pub canvas: Hsla,
    pub surface_0: Hsla,
    pub surface_1: Hsla,
    pub surface_2: Hsla,
    pub surface_3: Hsla,
    pub surface_hover: Hsla,
    pub surface_selected: Hsla,
    pub line: Hsla,
    pub line_soft: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub teal: Hsla,
    pub teal_dark: Hsla,
    pub blue: Hsla,
    pub green: Hsla,
    pub orange: Hsla,
    pub red: Hsla,
    pub purple: Hsla,
    pub yellow: Hsla,
    pub pink: Hsla,
    pub diff_bg: Hsla,
    pub diff_inline_bg: Hsla,
    pub diff_add: Hsla,
    pub diff_del: Hsla,
    pub toast_bg: Hsla,
    pub toast_border: Hsla,
    pub conflict_bg: Hsla,
    pub conflict_border: Hsla,
    pub conflict_text: Hsla,
    pub conflict_ours_bg: Hsla,
    pub conflict_theirs_bg: Hsla,
    pub conflict_base_bg: Hsla,
    pub shadow: Hsla,
    pub glass_bg: Hsla,
    pub glass_border: Hsla,
    pub glass_highlight: Hsla,
    pub tok_comment: Hsla,
    pub tok_string: Hsla,
    pub tok_number: Hsla,
    pub tok_keyword: Hsla,
    pub tok_function: Hsla,
    pub tok_param: Hsla,
    pub tok_type: Hsla,
    pub tok_support: Hsla,
    pub radius_card: f32,
    pub radius_pill: f32,
    /// `--diff-row-tint` (0..1): how much diff add/del colour washes a row.
    pub diff_row_tint: f32,
    /// `--diff-mark-strength` (0..1): word-level mark intensity.
    pub diff_mark_strength: f32,
    pub focus_offset: f32,
    pub font_ui: &'static [&'static str],
    pub font_mono: &'static [&'static str],
}

impl Theme {
    pub fn new(name: ThemeName) -> Theme {
        let (c, m) = name.tokens();
        Theme {
            name,
            canvas: hsla(c.canvas),
            surface_0: hsla(c.surface_0),
            surface_1: hsla(c.surface_1),
            surface_2: hsla(c.surface_2),
            surface_3: hsla(c.surface_3),
            surface_hover: hsla(c.surface_hover),
            surface_selected: hsla(c.surface_selected),
            line: hsla(c.line),
            line_soft: hsla(c.line_soft),
            text: hsla(c.text),
            text_secondary: hsla(c.text_secondary),
            text_muted: hsla(c.text_muted),
            teal: hsla(c.teal),
            teal_dark: hsla(c.teal_dark),
            blue: hsla(c.blue),
            green: hsla(c.green),
            orange: hsla(c.orange),
            red: hsla(c.red),
            purple: hsla(c.purple),
            yellow: hsla(c.yellow),
            pink: hsla(c.pink),
            diff_bg: hsla(c.diff_bg),
            diff_inline_bg: hsla(c.diff_inline_bg),
            diff_add: hsla(c.diff_add),
            diff_del: hsla(c.diff_del),
            toast_bg: hsla(c.toast_bg),
            toast_border: hsla(c.toast_border),
            conflict_bg: hsla(c.conflict_bg),
            conflict_border: hsla(c.conflict_border),
            conflict_text: hsla(c.conflict_text),
            conflict_ours_bg: hsla(c.conflict_ours_bg),
            conflict_theirs_bg: hsla(c.conflict_theirs_bg),
            conflict_base_bg: hsla(c.conflict_base_bg),
            shadow: hsla(c.shadow),
            glass_bg: hsla(c.glass_bg),
            glass_border: hsla(c.glass_border),
            glass_highlight: hsla(c.glass_highlight),
            tok_comment: hsla(c.tok_comment),
            tok_string: hsla(c.tok_string),
            tok_number: hsla(c.tok_number),
            tok_keyword: hsla(c.tok_keyword),
            tok_function: hsla(c.tok_function),
            tok_param: hsla(c.tok_param),
            tok_type: hsla(c.tok_type),
            tok_support: hsla(c.tok_support),
            radius_card: m.radius_card,
            radius_pill: m.radius_pill,
            diff_row_tint: m.diff_row_tint,
            diff_mark_strength: m.diff_mark_strength,
            focus_offset: m.focus_offset,
            font_ui: m.font_ui,
            font_mono: m.font_mono,
        }
    }

    /// `--focus-ring` colour: `color-mix(in srgb, var(--teal) 60%, transparent)` (the dark theme's ring).
    pub fn focus_color(self) -> Hsla {
        with_alpha(self.teal, 0.6)
    }

    pub fn ui_font(self) -> Font {
        stack_font(self.font_ui)
    }

    pub fn mono_font(self) -> Font {
        stack_font(self.font_mono)
    }
}

fn stack_font(stack: &[&str]) -> Font {
    let mut iter = stack.iter();
    let first = iter.next().copied().unwrap_or("sans-serif");
    let mut chosen = font(first);
    let fallbacks: Vec<String> = iter.map(|s| s.to_string()).collect();
    if !fallbacks.is_empty() {
        chosen.fallbacks = Some(FontFallbacks::from_fonts(fallbacks));
    }
    chosen
}

/// Packed `0xRRGGBBAA` → `Hsla` (sRGB → HSL, alpha preserved).
pub fn hsla(packed: u32) -> Hsla {
    let r = ((packed >> 24) & 0xff) as f32 / 255.0;
    let g = ((packed >> 16) & 0xff) as f32 / 255.0;
    let b = ((packed >> 8) & 0xff) as f32 / 255.0;
    let a = (packed & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return Hsla {
            h: 0.0,
            s: 0.0,
            l,
            a,
        };
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Hsla {
        h: h / 6.0,
        s,
        l,
        a,
    }
}

pub fn with_alpha(color: Hsla, a: f32) -> Hsla {
    Hsla { a, ..color }
}

/// `color-mix(in srgb, a p%, b)`: per-channel mix in sRGB space (what CSS `color-mix` does for the tints this app uses).
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (ar, ag, ab) = to_rgb_f32(a);
    let (br, bg, bb) = to_rgb_f32(b);
    from_rgb_f32(
        ar + (br - ar) * t,
        ag + (bg - ag) * t,
        ab + (bb - ab) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// `color-mix(in srgb, a p%, transparent)`.
pub fn tint(a: Hsla, t: f32) -> Hsla {
    Hsla { a: a.a * t, ..a }
}

fn to_rgb_f32(c: Hsla) -> (f32, f32, f32) {
    let l = c.l;
    let s = c.s;
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = c.h * 6.0;
    let x = chroma * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = l - chroma / 2.0;
    let (r, g, b) = if h < 1.0 {
        (chroma, x, 0.0)
    } else if h < 2.0 {
        (x, chroma, 0.0)
    } else if h < 3.0 {
        (0.0, chroma, x)
    } else if h < 4.0 {
        (0.0, x, chroma)
    } else if h < 5.0 {
        (x, 0.0, chroma)
    } else {
        (chroma, 0.0, x)
    };
    (r + m, g + m, b + m)
}

fn from_rgb_f32(r: f32, g: f32, b: f32, a: f32) -> Hsla {
    let packed = ((r.clamp(0.0, 1.0) * 255.0).round() as u32) << 24
        | ((g.clamp(0.0, 1.0) * 255.0).round() as u32) << 16
        | ((b.clamp(0.0, 1.0) * 255.0).round() as u32) << 8
        | (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    hsla(packed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_resolves_and_dark_matches_css_source() {
        for name in ThemeName::ALL {
            let t = Theme::new(name);
            // canvas spot-checks against the styles.css blocks.
            let _ = t.focus_color();
        }
        let dark = Theme::new(ThemeName::Dark);
        assert_eq!(dark.canvas, hsla(0x0f0f14ff));
        assert_eq!(ThemeName::from_css_name("dark"), Some(ThemeName::Dark));
        // Dark-only decision: every other Electron theme name resolves to nothing (callers fall back to Dark).
        assert_eq!(ThemeName::from_css_name("light"), None);
        assert_eq!(ThemeName::from_css_name("win9x-dark"), None);
        assert_eq!(ThemeName::from_css_name("nope"), None);
        // Alpha survives the packed round trip (rgba(255,255,255,0.08) -> 0x14).
        assert!((dark.line_soft.a - 0x14 as f32 / 255.0).abs() < 0.001);
        // mix() of a colour with itself is itself.
        let red = hsla(0xff453aff);
        assert_eq!(mix(red, red, 0.3), red);
    }
}
