use std::sync::atomic::{AtomicU32, Ordering};

use gpui::Hsla;

pub const BG_PRIMARY: u32 = 0x17161b;
pub const BG_CARD: u32 = 0x252329;
pub const BG_CARD_HOVER: u32 = 0x302d34;
pub const BG_BUTTON: u32 = 0x312e35;
pub const BG_BUTTON_HOVER: u32 = 0x413b43;

pub const TEXT_PRIMARY: u32 = 0xf2efeb;
pub const TEXT_SECONDARY: u32 = 0xb5adb6;
pub const TOGGLE_OFF: u32 = 0x504b54;

pub const DEFAULT_ACCENT: u32 = 0xefb28c;
pub const ACCENT_PRESETS: [u32; 6] = [0xefb28c, 0x7cc4ff, 0xb69bff, 0x8fe0b6, 0xff9fb1, 0xf2c66b];

static ACCENT: AtomicU32 = AtomicU32::new(DEFAULT_ACCENT);

pub const BORDER: Hsla = Hsla {
    h: 0.0,
    s: 0.0,
    l: 1.0,
    a: 0.10,
};

pub fn accent() -> u32 {
    ACCENT.load(Ordering::Relaxed)
}

pub fn set_accent(color: u32) {
    ACCENT.store(color & 0x00ffffff, Ordering::Relaxed);
}

pub fn with_alpha(color: u32, alpha: u32) -> u32 {
    ((color & 0x00ffffff) << 8) | (alpha & 0xff)
}

pub fn accent_alpha(alpha: u32) -> u32 {
    with_alpha(accent(), alpha)
}

pub fn rgb_to_hsl(color: u32) -> (f32, f32, f32) {
    let r = ((color >> 16) & 0xff) as f32 / 255.;
    let g = ((color >> 8) & 0xff) as f32 / 255.;
    let b = (color & 0xff) as f32 / 255.;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.;
    let delta = max - min;
    if delta <= f32::EPSILON {
        return (0., 0., lightness);
    }
    let saturation = delta / (1. - (2. * lightness - 1.).abs());
    let hue = if max == r {
        60. * ((g - b) / delta).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / delta + 2.)
    } else {
        60. * ((r - g) / delta + 4.)
    };
    (hue.rem_euclid(360.), saturation.clamp(0., 1.), lightness)
}

pub fn recolor_svg(bytes: &[u8]) -> Vec<u8> {
    let shift = rgb_to_hsl(accent()).0 - rgb_to_hsl(DEFAULT_ACCENT).0;
    recolor_svg_with_shift(bytes, shift)
}

fn recolor_svg_with_shift(bytes: &[u8], shift: f32) -> Vec<u8> {
    if shift.abs() < 0.5 {
        return bytes.to_vec();
    }
    let base_hue = rgb_to_hsl(DEFAULT_ACCENT).0;

    let source = String::from_utf8_lossy(bytes);
    let mut result = String::with_capacity(source.len());
    let mut index = 0;
    while index < source.len() {
        let rest = &source[index..];
        let color = rest
            .strip_prefix('#')
            .filter(|value| value.len() >= 6)
            .and_then(|value| {
                value
                    .get(..6)
                    .filter(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()))
            })
            .map(|hex| u32::from_str_radix(hex, 16));
        if let Some(Ok(color)) = color {
            let (hue, saturation, lightness) = rgb_to_hsl(color);
            if saturation > 0.08 && hue_distance(hue, base_hue) <= 45. {
                let shifted = hsl_to_rgb(hue + shift, saturation, lightness);
                result.push_str(&format!("#{shifted:06x}"));
                index += 7;
                continue;
            }
        }
        let character = rest.chars().next().unwrap_or_default();
        result.push(character);
        index += character.len_utf8();
    }
    result.into_bytes()
}

fn hue_distance(a: f32, b: f32) -> f32 {
    ((a - b + 180.).rem_euclid(360.) - 180.).abs()
}

pub fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> u32 {
    let hue = hue.rem_euclid(360.);
    let saturation = saturation.clamp(0., 1.);
    let lightness = lightness.clamp(0., 1.);
    let chroma = (1. - (2. * lightness - 1.).abs()) * saturation;
    let x = chroma * (1. - ((hue / 60.).rem_euclid(2.) - 1.).abs());
    let (r, g, b) = match (hue / 60.) as u32 {
        0 => (chroma, x, 0.),
        1 => (x, chroma, 0.),
        2 => (0., chroma, x),
        3 => (0., x, chroma),
        4 => (x, 0., chroma),
        _ => (chroma, 0., x),
    };
    let m = lightness - chroma / 2.;
    let channel = |value: f32| ((value + m) * 255.).round().clamp(0., 255.) as u32;
    (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_round_trips_through_hsl() {
        for color in ACCENT_PRESETS {
            let (hue, saturation, lightness) = rgb_to_hsl(color);
            assert_eq!(hsl_to_rgb(hue, saturation, lightness), color);
        }
    }

    #[test]
    fn packs_alpha_into_accent() {
        assert_eq!(with_alpha(0xefb28c, 0x40), 0xefb28c40);
        assert_eq!(with_alpha(0xff00aa, 0xff), 0xff00aaff);
    }

    #[test]
    fn shifts_warm_artwork_colors() {
        let svg = br##"<stop stop-color="#b86e3d"/>"##;
        let (hue, saturation, lightness) = rgb_to_hsl(0xb86e3d);
        let expected = hsl_to_rgb(hue + 120., saturation, lightness);

        let recolored = String::from_utf8(recolor_svg_with_shift(svg, 120.)).unwrap();

        assert_eq!(
            recolored,
            format!(r##"<stop stop-color="#{expected:06x}"/>"##)
        );
    }

    #[test]
    fn keeps_neutral_artwork_colors() {
        let svg = br##"<stop stop-color="#1b1b20"/>"##;

        assert_eq!(recolor_svg_with_shift(svg, 233.), svg);
    }

    #[test]
    fn background_artwork_ignores_the_accent() {
        let facets = include_bytes!("../assets/obsidian/facets.svg");

        assert_eq!(recolor_svg_with_shift(facets, 233.), &facets[..]);
    }
}
