//! 🪟 Glass readability: WCAG contrast of text on the thinnest glass over the strongest space wash.

/// An sRGB colour, channels 0.0–1.0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    /// "#rrggbb" (any case, trimmed); None otherwise.
    pub fn hex(hex: &str) -> Option<Rgb> {
        let digits = hex.trim().strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| {
            let value = u8::from_str_radix(&digits[at..at + 2], 16).ok()?;
            Some(f64::from(value) / 255.0)
        };
        Some(Rgb { r: channel(0)?, g: channel(2)?, b: channel(4)? })
    }
}

/// The colours and numbers of one scheme, as style.css declares them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheme {
    /// `--background`
    pub background: &'static str,
    /// `--surface`
    pub surface: &'static str,
    /// `--text`
    pub text: &'static str,
    /// `--muted`
    pub muted: &'static str,
    /// `--tint-scale`
    pub tint_scale: f64,
    /// `--material-brightness`
    pub brightness: f64,
    /// `--material-contrast`
    pub contrast: f64,
}

pub const LIGHT: Scheme = Scheme {
    background: "#f5f5f7",
    surface: "#ffffff",
    text: "#1d1d1f",
    muted: "#6e6e73",
    tint_scale: 1.0,
    brightness: 1.04,
    contrast: 0.9,
};
pub const DARK: Scheme = Scheme {
    background: "#161618",
    surface: "#1f1f22",
    text: "#f2f2f4",
    muted: "#a1a1a8",
    tint_scale: 0.8,
    brightness: 0.9,
    contrast: 0.9,
};

/// saturate() amount of --glass-filter.
pub const SATURATION: f64 = 1.8;
/// Surface share of the most transparent glass face token (today --glass-bar, 60%).
pub const THINNEST_FACE: f64 = 0.6;
pub const TEXT_MIN: f64 = 4.5;
pub const MUTED_MIN: f64 = 3.0;

/// color-mix(in srgb, top share, bottom), i.e. `top` at alpha `share` over opaque `bottom`. share clamped 0–1.
pub fn mix(top: Rgb, share: f64, bottom: Rgb) -> Rgb {
    let share = share.clamp(0.0, 1.0);
    let blend = |above: f64, below: f64| above * share + below * (1.0 - share);
    Rgb { r: blend(top.r, bottom.r), g: blend(top.g, bottom.g), b: blend(top.b, bottom.b) }
}

/// WCAG 2 relative luminance.
pub fn luminance(color: Rgb) -> f64 {
    let linear = |channel: f64| {
        if channel <= 0.03928 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// WCAG 2 contrast ratio, (lighter + 0.05) / (darker + 0.05); symmetric, 1.0–21.0.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (first, second) = (luminance(a), luminance(b));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

fn clamp(color: Rgb) -> Rgb {
    Rgb { r: color.r.clamp(0.0, 1.0), g: color.g.clamp(0.0, 1.0), b: color.b.clamp(0.0, 1.0) }
}

/// CSS saturate(amount) (Filter Effects matrix), channels clamped 0–1.
pub fn saturate(color: Rgb, amount: f64) -> Rgb {
    let s = amount;
    let Rgb { r, g, b } = color;
    clamp(Rgb {
        r: (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b,
        g: (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b,
        b: (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b,
    })
}

/// CSS brightness(amount): each channel × amount, clamped.
pub fn brightness(color: Rgb, amount: f64) -> Rgb {
    clamp(Rgb { r: color.r * amount, g: color.g * amount, b: color.b * amount })
}

/// CSS contrast(amount): (channel − 0.5) × amount + 0.5, clamped.
pub fn remap_contrast(color: Rgb, amount: f64) -> Rgb {
    let remap = |channel: f64| (channel - 0.5) * amount + 0.5;
    clamp(Rgb { r: remap(color.r), g: remap(color.g), b: remap(color.b) })
}

/// The .shell wash share: (0.25 + 0.55 × strength) × tint_scale × 0.30. strength clamped 0–1.
pub fn wash_share(strength: f64, tint_scale: f64) -> f64 {
    (0.25 + 0.55 * strength.clamp(0.0, 1.0)) * tint_scale * 0.30
}

/// What text sits on: the shell (space colour at the full-strength wash over --background), through
/// saturate → brightness → contrast, under --surface at THINNEST_FACE.
///
/// # Panics
/// If the scheme holds a colour that is not "#rrggbb"; the constants of this module are.
pub fn face(scheme: &Scheme, space: Rgb) -> Rgb {
    let background = Rgb::hex(scheme.background).expect("a scheme background is #rrggbb");
    let surface = Rgb::hex(scheme.surface).expect("a scheme surface is #rrggbb");
    let shell = mix(space, wash_share(1.0, scheme.tint_scale), background);
    let backdrop = remap_contrast(brightness(saturate(shell, SATURATION), scheme.brightness), scheme.contrast);
    mix(surface, THINNEST_FACE, backdrop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    const BLACK: Rgb = Rgb { r: 0.0, g: 0.0, b: 0.0 };
    const WHITE: Rgb = Rgb { r: 1.0, g: 1.0, b: 1.0 };

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn should_give_black_on_white_a_ratio_of_21() {
        assert!(close(contrast(BLACK, WHITE), 21.0));
    }

    #[test]
    fn should_give_a_colour_on_itself_a_ratio_of_1() {
        let gray = Rgb::hex("#6e6e73").unwrap();
        assert!(close(contrast(gray, gray), 1.0));
    }

    #[test]
    fn should_compare_colours_symmetrically() {
        let (a, b) = (Rgb::hex("#1d1d1f").unwrap(), Rgb::hex("#e5484d").unwrap());
        assert_eq!(contrast(a, b), contrast(b, a));
    }

    #[test]
    fn should_read_only_hash_and_six_hex_digits() {
        assert_eq!(Rgb::hex(" #FFFFFF "), Some(WHITE));
        assert_eq!(Rgb::hex("#000000"), Some(BLACK));
        for bad in ["fff", "#ggg000", "", "#fff", "#fffffff", "ffffff", "#ffff+f"] {
            assert_eq!(Rgb::hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn should_mix_to_the_bottom_at_0_and_the_top_at_1() {
        assert_eq!(mix(WHITE, 0.0, BLACK), BLACK);
        assert_eq!(mix(WHITE, 1.0, BLACK), WHITE);
        assert_eq!(mix(WHITE, 5.0, BLACK), WHITE);
        assert_eq!(mix(WHITE, -1.0, BLACK), BLACK);
        assert!(close(mix(WHITE, 0.5, BLACK).g, 0.5));
    }

    #[test]
    fn should_size_the_wash_like_the_shell() {
        assert!(close(wash_share(1.0, 1.0), 0.24));
        assert!((wash_share(1.0, 0.8) - 0.192).abs() < 1e-9);
        assert!((wash_share(0.0, 1.0) - 0.075).abs() < 1e-9);
        assert_eq!(wash_share(3.0, 1.0), wash_share(1.0, 1.0));
    }

    #[test]
    fn should_clamp_the_filter_functions() {
        let bright = Rgb { r: 0.9, g: 0.5, b: 0.1 };
        let outs = [saturate(bright, 10.0), brightness(bright, 5.0), remap_contrast(bright, 10.0)];
        for out in outs {
            for channel in [out.r, out.g, out.b] {
                assert!((0.0..=1.0).contains(&channel));
            }
        }
        assert_eq!(brightness(bright, 0.0), BLACK);
        let gray = saturate(bright, 0.0);
        assert!(close(gray.r, gray.g) && close(gray.g, gray.b));
    }

    #[test]
    fn should_leave_gray_alone_when_saturating() {
        let gray = Rgb { r: 0.4, g: 0.4, b: 0.4 };
        let out = saturate(gray, SATURATION);
        assert!(close(out.r, 0.4) && close(out.g, 0.4) && close(out.b, 0.4));
        assert!(close(remap_contrast(gray, 1.0).r, 0.4));
    }

    #[test]
    fn should_keep_text_readable_on_the_thinnest_glass_over_every_space_colour() {
        let mut spaces = vec![BLACK, WHITE];
        spaces.extend(theme::PRESETS.iter().map(|hex| Rgb::hex(hex).unwrap()));
        for token in ["indigo", "blue", "teal", "green", "orange", "pink", "purple", "red", "yellow", "gray"] {
            spaces.push(Rgb::hex(theme::token_hex(token)).unwrap());
        }
        for scheme in [LIGHT, DARK] {
            let (text, muted) = (Rgb::hex(scheme.text).unwrap(), Rgb::hex(scheme.muted).unwrap());
            for space in &spaces {
                let face = face(&scheme, *space);
                assert!(contrast(text, face) >= TEXT_MIN, "text on {space:?} in {scheme:?}");
                assert!(contrast(muted, face) >= MUTED_MIN, "muted on {space:?} in {scheme:?}");
            }
        }
    }
}
