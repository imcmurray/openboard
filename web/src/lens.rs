//! Refraction and colour dispersion for the floating glass surfaces (Chromium only), as plain Rust.
//!
//! Technique ported from rust-glass (`crates/rust-glass/src/gpu/glass.wgsl`, `material.rs`), MIT OR Apache-2.0.
//! It is a re-derivation of the bevel profile, not a line-by-line port: a rounded-rectangle distance field,
//! an inward offset that grows toward the outline, a displacement map encoded as RGBA, and one scale per
//! colour channel so red bends a little more than green and green more than blue.
//!
//! Nothing here touches the browser: `ui::lens` builds the SVG filters from these numbers, and only when an
//! element's size bucket changes.

/// Size buckets are multiples of this, in CSS px.
pub const BUCKET: u32 = 8;
/// The longest side of a displacement map, in map pixels.
pub const MAX_MAP_SIDE: u32 = 256;
/// The number of SVG filters (slots) kept in the page.
pub const SLOTS: usize = 12;
/// The encoded "no offset" channel value.
pub const NEUTRAL: u8 = 128;
/// Band width (CSS px) for large surfaces (shorter side > SMALL_SIDE), before the one-third cap.
pub const BAND: f64 = 24.0;
/// Offset (CSS px) at the rim for large surfaces, before the band cap.
pub const PEAK: f64 = 16.0;
/// Surfaces whose shorter side (CSS px, after bucketing) is ≤ this use the SMALL_* strength.
pub const SMALL_SIDE: f64 = 48.0;
/// Band width (CSS px) for small surfaces (header controls, the current space tile), before the one-third cap.
pub const SMALL_BAND: f64 = 10.0;
/// Offset (CSS px) at the rim for small surfaces, before the band cap.
pub const SMALL_PEAK: f64 = 6.0;
/// Red scale = G × (1 + DISPERSION), blue = G × (1 − DISPERSION).
pub const DISPERSION: f64 = 0.2;
/// The floating glass surfaces that get the lens. style.css's `:where(…)` list must be this string verbatim.
pub const SELECTOR: &str = ".menu, .all-projects, .dialog, .palette, .space[aria-current=\"true\"], .page-header .button:not(.primary), .page-header .segmented, .page-header .filter, .page-header .scope-chip";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    /// Configured band (BAND or SMALL_BAND).
    pub band: f64,
    /// Configured peak (PEAK or SMALL_PEAK).
    pub peak: f64,
    pub dispersion: f64,
}

impl Lens {
    /// Small tier (width.min(height) <= SMALL_SIDE): SMALL_BAND / SMALL_PEAK; otherwise BAND / PEAK.
    /// DISPERSION in both. radius clamped to 0..=min(width, height)/2.
    pub fn for_size(width: f64, height: f64, radius: f64) -> Lens {
        let half = (width.min(height) / 2.0).max(0.0);
        let (band, peak) = if width.min(height) <= SMALL_SIDE { (SMALL_BAND, SMALL_PEAK) } else { (BAND, PEAK) };
        Lens { width, height, radius: radius.max(0.0).min(half), band, peak, dispersion: DISPERSION }
    }

    /// The effective band width: min(band, min(width, height) / 3), never negative.
    pub fn bevel(&self) -> f64 {
        self.band.min(self.width.min(self.height) / 3.0).max(0.0)
    }

    /// The effective offset at the rim: min(peak, bevel()), never negative. Never beyond the band, so the
    /// sample point stays inside the element.
    pub fn max_offset(&self) -> f64 {
        self.peak.min(self.bevel()).max(0.0)
    }
}

/// The share of max_offset at fraction `s` of the band, measured inward from the rim (0 at the rim, 1 at the
/// inner edge of the band). `s` is clamped to 0..=1; NaN counts as 1 (returns 0).
/// It is (1 − s)² · (1 + 2s), i.e. 1 − smoothstep(s): 1 at the rim, 0.5 at mid-band, 0 at the inner edge,
/// zero slope at both ends, strictly decreasing between.
pub fn profile(s: f64) -> f64 {
    let s = if s.is_nan() { 1.0 } else { s.clamp(0.0, 1.0) };
    (1.0 - s) * (1.0 - s) * (1.0 + 2.0 * s)
}

/// Signed distance from (x, y) (CSS px from the top-left corner) to the outline of a width × height
/// rectangle with corner radius `radius` (clamped to 0..=min(w,h)/2): negative inside, 0 on, positive outside.
pub fn rounded_rect_sdf(x: f64, y: f64, width: f64, height: f64, radius: f64) -> f64 {
    let half = (width.min(height) / 2.0).max(0.0);
    let r = radius.max(0.0).min(half);
    let px = x - width / 2.0;
    let py = y - height / 2.0;
    let qx = px.abs() - (width / 2.0 - r);
    let qy = py.abs() - (height / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// The backdrop offset (dx, dy) in CSS px at (x, y): where to sample, relative to (x, y). Inside the band it
/// points inward along the SDF normal with magnitude max_offset() × profile(inward / bevel()); zero in the
/// flat middle, on or outside the outline, and where the gradient is degenerate.
pub fn displacement(lens: &Lens, x: f64, y: f64) -> (f64, f64) {
    let sdf = |x: f64, y: f64| rounded_rect_sdf(x, y, lens.width, lens.height, lens.radius);
    let here = sdf(x, y);
    let bevel = lens.bevel();
    let inward = -here;
    if here >= 0.0 || bevel <= 0.0 || inward >= bevel {
        return (0.0, 0.0);
    }
    let magnitude = lens.max_offset() * profile(inward / bevel);
    const STEP: f64 = 0.5;
    let gx = (sdf(x + STEP, y) - sdf(x - STEP, y)) / (2.0 * STEP);
    let gy = (sdf(x, y + STEP) - sdf(x, y - STEP)) / (2.0 * STEP);
    let norm = gx.hypot(gy);
    if !norm.is_finite() || norm < 1e-9 {
        return (0.0, 0.0);
    }
    (-gx / norm * magnitude, -gy / norm * magnitude)
}

/// Map dimensions for an element of width × height CSS px: aspect kept, longest side ≤ MAX_MAP_SIDE, each ≥ 1.
pub fn map_size(width: f64, height: f64) -> (u32, u32) {
    let clean = |v: f64| if v.is_finite() && v > 0.0 { v } else { 1.0 };
    let (w, h) = (clean(width), clean(height));
    let scale = (f64::from(MAX_MAP_SIDE) / w.max(h)).min(1.0);
    let side = |v: f64| ((v * scale).round().max(1.0)).min(f64::from(MAX_MAP_SIDE)) as u32;
    (side(w), side(h))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub width: u32,
    pub height: u32,
    pub max_offset: f64,
    pub rgba: Vec<u8>,
}

/// Samples displacement() at each map pixel's centre, mapped to CSS px, and encodes it.
pub fn build_map(lens: &Lens) -> Map {
    let (mw, mh) = map_size(lens.width, lens.height);
    let max_offset = lens.max_offset();
    let mut rgba = Vec::with_capacity(4 * mw as usize * mh as usize);
    for j in 0..mh {
        for i in 0..mw {
            let x = (f64::from(i) + 0.5) * lens.width / f64::from(mw);
            let y = (f64::from(j) + 0.5) * lens.height / f64::from(mh);
            let (dx, dy) = displacement(lens, x, y);
            rgba.extend_from_slice(&encode(dx, dy, max_offset));
        }
    }
    Map { width: mw, height: mh, max_offset, rgba }
}

/// [R, G, B, A] = [x, y, NEUTRAL, 255]; each channel is round(128 + 127 × clamp(v / max_offset, −1, 1)).
/// If max_offset ≤ 0 or is not finite: [128, 128, 128, 255].
pub fn encode(dx: f64, dy: f64, max_offset: f64) -> [u8; 4] {
    if !(max_offset.is_finite() && max_offset > 0.0) {
        return [NEUTRAL, NEUTRAL, NEUTRAL, 255];
    }
    let channel = |v: f64| {
        let share = if v.is_finite() { (v / max_offset).clamp(-1.0, 1.0) } else { 0.0 };
        (f64::from(NEUTRAL) + 127.0 * share).round() as u8
    };
    [channel(dx), channel(dy), NEUTRAL, 255]
}

/// The inverse: ((R − 128) × max_offset / 127, (G − 128) × max_offset / 127).
pub fn decode(pixel: [u8; 4], max_offset: f64) -> (f64, f64) {
    let channel = |c: u8| (f64::from(c) - f64::from(NEUTRAL)) * max_offset / 127.0;
    (channel(pixel[0]), channel(pixel[1]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

/// feDisplacementMap `scale` per channel pass: g = max_offset × 255 / 127; r = g × (1 + d); b = g × (1 − d),
/// with d = lens.dispersion clamped to 0..=0.5.
pub fn scales(lens: &Lens) -> Scales {
    let g = lens.max_offset() * 255.0 / 127.0;
    let d = lens.dispersion.clamp(0.0, 0.5);
    Scales { r: g * (1.0 + d), g, b: g * (1.0 - d) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bucket {
    pub width: u32,
    pub height: u32,
    pub radius: u32,
}

/// None if a value is not finite, or width or height < 1. width and height are rounded UP to a multiple of
/// BUCKET; radius is rounded to the nearest integer and clamped to 0..=min(bucket width, bucket height)/2.
pub fn bucket_of(width: f64, height: f64, radius: f64) -> Option<Bucket> {
    if !(width.is_finite() && height.is_finite() && radius.is_finite()) || width < 1.0 || height < 1.0 {
        return None;
    }
    let up = |v: f64| ((v / f64::from(BUCKET)).ceil() * f64::from(BUCKET)) as u32;
    let (w, h) = (up(width), up(height));
    let limit = f64::from(w.min(h) / 2);
    let radius = radius.round().max(0.0).min(limit) as u32;
    Some(Bucket { width: w, height: h, radius })
}

impl Bucket {
    /// Lens::for_size(width, height, radius) as f64.
    pub fn lens(&self) -> Lens {
        Lens::for_size(f64::from(self.width), f64::from(self.height), f64::from(self.radius))
    }
}

/// "lens-{slot}".
pub fn filter_id(slot: usize) -> String {
    format!("lens-{slot}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Acquired {
    pub slot: usize,
    pub rebuild: bool,
    pub evicted: Option<Bucket>,
}

/// At most SLOTS buckets, each in a slot 0..SLOTS; least recently acquired dropped first.
#[derive(Clone, Debug, Default)]
pub struct Slots {
    /// The index is the slot; the number is the clock tick of the last acquire.
    entries: Vec<(Bucket, u64)>,
    clock: u64,
}

impl Slots {
    pub fn new() -> Slots {
        Slots::default()
    }

    /// A known bucket keeps its slot (no rebuild). A new one takes the next free slot, or replaces the least
    /// recently acquired slot whose bucket is not in `in_use` (the oldest overall if all are in use).
    pub fn acquire(&mut self, bucket: Bucket, in_use: &[Bucket]) -> Acquired {
        self.clock += 1;
        let tick = self.clock;
        if let Some(slot) = self.entries.iter().position(|(known, _)| *known == bucket) {
            self.entries[slot].1 = tick;
            return Acquired { slot, rebuild: false, evicted: None };
        }
        if self.entries.len() < SLOTS {
            self.entries.push((bucket, tick));
            return Acquired { slot: self.entries.len() - 1, rebuild: true, evicted: None };
        }
        // `min_by_key` keeps the first of equal keys, so ties go to the lowest index.
        let oldest = |free_only: bool| {
            self.entries
                .iter()
                .enumerate()
                .filter(|(_, (known, _))| !free_only || !in_use.contains(known))
                .min_by_key(|(_, (_, used))| *used)
                .map(|(slot, _)| slot)
        };
        let slot = oldest(true).or_else(|| oldest(false)).unwrap_or(0);
        let old = self.entries[slot].0;
        self.entries[slot] = (bucket, tick);
        Acquired { slot, rebuild: true, evicted: Some(old) }
    }

    pub fn bucket(&self, slot: usize) -> Option<Bucket> {
        self.entries.get(slot).map(|(bucket, _)| *bucket)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// True if any brand, trimmed, equals "Chromium" ignoring ASCII case.
pub fn is_chromium(brands: &[&str]) -> bool {
    brands.iter().any(|brand| brand.trim().eq_ignore_ascii_case("Chromium"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    fn sample() -> Lens {
        Lens::for_size(200.0, 120.0, 12.0)
    }

    fn mag(l: &Lens, x: f64, y: f64) -> f64 {
        let (dx, dy) = displacement(l, x, y);
        dx.hypot(dy)
    }

    fn bk(n: u32) -> Bucket {
        Bucket { width: 8 * n, height: 8, radius: 0 }
    }

    fn full() -> Slots {
        let mut s = Slots::new();
        for i in 0..SLOTS {
            s.acquire(bk(i as u32 + 1), &[]);
        }
        s
    }

    // SDF

    #[test]
    fn should_have_a_negative_sdf_at_the_centre() {
        assert!(close(rounded_rect_sdf(100.0, 60.0, 200.0, 120.0, 0.0), -60.0, 1e-9));
        assert!(close(rounded_rect_sdf(50.0, 50.0, 100.0, 100.0, 0.0), -50.0, 1e-9));
        assert!(rounded_rect_sdf(100.0, 60.0, 200.0, 120.0, 12.0) < 0.0);
    }

    #[test]
    fn should_have_a_zero_sdf_on_edge_midpoints() {
        for r in [0.0, 12.0, 40.0] {
            let (w, h) = (200.0, 120.0);
            for (x, y) in [(0.0, h / 2.0), (w, h / 2.0), (w / 2.0, 0.0), (w / 2.0, h)] {
                let d = rounded_rect_sdf(x, y, w, h, r);
                assert!(d.abs() < 1e-9, "r={r} ({x},{y}) d={d}");
            }
        }
    }

    #[test]
    fn should_have_a_zero_sdf_on_the_corner_arc_point() {
        for r in [4.0, 12.0, 30.0] {
            let (w, h) = (200.0, 120.0);
            let o = r - r / 2f64.sqrt();
            for (x, y) in [(o, o), (w - o, o), (o, h - o), (w - o, h - o)] {
                let d = rounded_rect_sdf(x, y, w, h, r);
                assert!(d.abs() < 1e-9, "r={r} ({x},{y}) d={d}");
            }
        }
    }

    #[test]
    fn should_have_a_positive_sdf_outside() {
        assert!(rounded_rect_sdf(-5.0, 60.0, 200.0, 120.0, 12.0) > 0.0);
        assert!(rounded_rect_sdf(205.0, 60.0, 200.0, 120.0, 12.0) > 0.0);
        assert!(rounded_rect_sdf(100.0, -1.0, 200.0, 120.0, 0.0) > 0.0);
        assert!(rounded_rect_sdf(100.0, 121.0, 200.0, 120.0, 12.0) > 0.0);
        for r in [4.0, 12.0, 40.0] {
            assert!(rounded_rect_sdf(0.5, 0.5, 200.0, 120.0, r) > 0.0, "r={r}");
        }
    }

    // Displacement

    #[test]
    fn should_follow_the_constants_by_default() {
        let l = sample();
        assert_eq!(l.band, BAND);
        assert_eq!(l.peak, PEAK);
        assert_eq!(l.dispersion, DISPERSION);
        assert!(close(l.max_offset(), PEAK, 1e-12));
        assert!(close(l.bevel(), 24.0, 1e-12));
        assert!(close(Lens::for_size(10.0, 100.0, 0.0).bevel(), 10.0 / 3.0, 1e-12));
        assert!(close(Lens::for_size(40.0, 20.0, 999.0).radius, 10.0, 1e-12));
        assert!(Lens::for_size(40.0, 20.0, -3.0).radius >= 0.0);
    }

    #[test]
    fn should_not_displace_the_flat_middle() {
        let l = sample();
        assert_eq!(displacement(&l, 100.0, 60.0), (0.0, 0.0));
        let b = l.bevel();
        let mut y = b + 0.5;
        while y < 120.0 - b - 0.4 {
            let mut x = b + 0.5;
            while x < 200.0 - b - 0.4 {
                assert_eq!(displacement(&l, x, y), (0.0, 0.0), "({x},{y})");
                x += 7.0;
            }
            y += 7.0;
        }
    }

    #[test]
    fn should_not_displace_exactly_at_the_band_edge_or_without_a_band() {
        for l in [sample(), Lens::for_size(32.0, 32.0, 8.0)] {
            let b = l.bevel();
            assert_eq!(displacement(&l, b, l.height / 2.0), (0.0, 0.0));
            assert_eq!(displacement(&l, l.width - b, l.height / 2.0), (0.0, 0.0));
            assert_eq!(displacement(&l, l.width / 2.0, b), (0.0, 0.0));
        }
        let flat = Lens { band: 0.0, ..sample() };
        assert_eq!(flat.bevel(), 0.0);
        for (x, y) in [(0.5, 60.0), (3.0, 60.0), (100.0, 1.0)] {
            assert_eq!(displacement(&flat, x, y), (0.0, 0.0));
        }
        let none = Lens::for_size(0.0, 0.0, 0.0);
        assert!(none.bevel() <= 0.0);
        assert_eq!(displacement(&none, 0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn should_never_decrease_toward_the_rim_in_either_tier() {
        for l in [sample(), Lens::for_size(32.0, 32.0, 8.0)] {
            let (w, h) = (l.width, l.height);
            for name in ["row", "column", "diagonal"] {
                // t runs from the middle toward the rim, stopping before the corner arc leaves the outline.
                let mut last = 0.0;
                let mut t = if name == "column" { h / 2.0 } else { w / 2.0 };
                let stop = if name == "diagonal" { 5.0 } else { 3.5 };
                while t >= stop {
                    let (x, y) = match name {
                        "row" => (t, h / 2.0),
                        "column" => (w / 2.0, t),
                        _ => (t, t * h / w),
                    };
                    let m = mag(&l, x, y);
                    assert!(m + 1e-9 >= last, "{name} t={t} m={m} last={last}");
                    assert!(m <= l.max_offset() + 1e-9, "{name} t={t}");
                    last = m;
                    t -= 0.5;
                }
            }
            assert!(mag(&l, 0.5, h / 2.0) > 0.9 * l.max_offset());
            assert!(mag(&l, w / 2.0, 0.5) > 0.9 * l.max_offset());
        }
    }

    #[test]
    fn should_point_inward_near_edges() {
        let l = sample();
        let (dx, dy) = displacement(&l, 1.0, 60.0);
        assert!(dx > 0.0 && dy.abs() < 1e-6, "left {dx},{dy}");
        let (dx, dy) = displacement(&l, 199.0, 60.0);
        assert!(dx < 0.0 && dy.abs() < 1e-6, "right {dx},{dy}");
        let (dx, dy) = displacement(&l, 100.0, 1.0);
        assert!(dy > 0.0 && dx.abs() < 1e-6, "top {dx},{dy}");
        let (dx, dy) = displacement(&l, 100.0, 119.0);
        assert!(dy < 0.0 && dx.abs() < 1e-6, "bottom {dx},{dy}");
    }

    #[test]
    fn should_point_toward_the_centre_near_corners() {
        let l = sample();
        let (w, h) = (200.0, 120.0);
        for (x, y) in [(6.0, 6.0), (w - 6.0, 6.0), (6.0, h - 6.0), (w - 6.0, h - 6.0)] {
            let (dx, dy) = displacement(&l, x, y);
            let dot = dx * (w / 2.0 - x) + dy * (h / 2.0 - y);
            assert!(dot > 0.0, "({x},{y}) -> ({dx},{dy})");
        }
    }

    #[test]
    fn should_grow_toward_the_left_edge() {
        let l = sample();
        let b = l.bevel();
        let mut last = 0.0;
        let mut x = 100.0;
        while x >= 0.5 {
            let m = mag(&l, x, 60.0);
            assert!(m + 1e-9 >= last, "x={x} m={m} last={last}");
            assert!(m <= l.max_offset() + 1e-9);
            last = m;
            x -= 0.5;
        }
        assert!(last > mag(&l, b, 60.0));
        assert!(last > 0.0);
    }

    #[test]
    fn should_grow_along_the_corner_diagonal() {
        let l = sample();
        let mut last = 0.0;
        let mut s = 1.0;
        while s >= 0.08 {
            let m = mag(&l, 100.0 * s, 60.0 * s);
            assert!(m + 1e-9 >= last, "s={s} m={m} last={last}");
            assert!(m <= l.max_offset() + 1e-9);
            last = m;
            s -= 0.005;
        }
        assert!(last > 0.0);
    }

    #[test]
    fn should_not_displace_outside_the_outline() {
        let l = sample();
        assert_eq!(displacement(&l, -3.0, 60.0), (0.0, 0.0));
        assert_eq!(displacement(&l, 0.5, 0.5), (0.0, 0.0));
        assert_eq!(displacement(&l, 250.0, 60.0), (0.0, 0.0));
    }

    // Scales

    #[test]
    fn should_bend_red_more_than_green_and_green_more_than_blue() {
        let l = sample();
        let s = scales(&l);
        assert!(s.r > s.g && s.g > s.b && s.b > 0.0, "{s:?}");
        assert!(close(s.g, l.max_offset() * 255.0 / 127.0, 1e-9));
        assert!(close(s.r, s.g * (1.0 + DISPERSION), 1e-9));
        assert!(close(s.b, s.g * (1.0 - DISPERSION), 1e-9));
    }

    #[test]
    fn should_disperse_both_tiers() {
        const { assert!(DISPERSION > 0.0) };
        for l in [Lens::for_size(200.0, 120.0, 12.0), Lens::for_size(32.0, 32.0, 8.0)] {
            let s = scales(&l);
            assert!(s.r > s.g && s.g > s.b && s.b > 0.0, "{s:?}");
            assert!(close(s.r, s.g * (1.0 + DISPERSION), 1e-9));
            assert!(close(s.b, s.g * (1.0 - DISPERSION), 1e-9));
        }
    }

    #[test]
    fn should_pick_the_strength_tier_by_the_shorter_side() {
        for (w, h) in [(48.0, 200.0), (200.0, 48.0), (32.0, 32.0), (8.0, 8.0)] {
            let l = Lens::for_size(w, h, 0.0);
            assert_eq!((l.band, l.peak, l.dispersion), (SMALL_BAND, SMALL_PEAK, DISPERSION), "{w}x{h}");
        }
        for (w, h) in [(56.0, 200.0), (200.0, 56.0), (400.0, 400.0)] {
            let l = Lens::for_size(w, h, 0.0);
            assert_eq!((l.band, l.peak, l.dispersion), (BAND, PEAK, DISPERSION), "{w}x{h}");
        }
    }

    #[test]
    fn should_keep_the_offsets_in_range_for_every_bucket() {
        let large: [f64; 10] = [56.0, 64.0, 72.0, 120.0, 200.0, 224.0, 376.0, 400.0, 640.0, 1024.0];
        let small: [f64; 4] = [24.0, 32.0, 40.0, 48.0];
        for &w in &large {
            for &h in &large {
                for r in [0.0, w.min(h) / 2.0] {
                    let l = Lens::for_size(w, h, r);
                    let min = w.min(h);
                    assert!(close(l.bevel(), BAND.min(min / 3.0), 1e-9), "{w}x{h}");
                    if min >= 72.0 {
                        assert_eq!(l.bevel(), 24.0, "{w}x{h}");
                    }
                    assert!((14.0..=18.0).contains(&l.max_offset()), "{w}x{h}");
                }
            }
        }
        for &s in &small {
            for &long in small.iter().chain(large.iter()) {
                for l in [Lens::for_size(s, long, 0.0), Lens::for_size(long, s, 0.0)] {
                    let m = l.max_offset();
                    // The shorter side decides the tier: 24 gives a band of 8, 32..=48 gives 10.
                    if s.min(long) >= 32.0 {
                        assert_eq!(l.bevel(), 10.0, "{s}x{long}");
                    } else {
                        assert!(close(l.bevel(), 8.0, 1e-9), "{s}x{long}");
                    }
                    assert!((5.0..=7.0).contains(&m), "{s}x{long}");
                }
            }
        }
        for s in [8.0, 16.0] {
            for long in [8.0, 16.0, 200.0, 1024.0] {
                let l = Lens::for_size(s, long, 0.0);
                let m = l.max_offset();
                assert!(m > 0.0 && m <= 7.0, "{s}x{long} {m}");
                assert!(l.bevel() <= s.min(long) / 3.0 + 1e-9 && m <= l.bevel() + 1e-9, "{s}x{long}");
            }
        }
    }

    #[test]
    fn should_ease_the_profile() {
        assert!(close(profile(0.0), 1.0, 1e-12));
        assert!(close(profile(1.0), 0.0, 1e-12));
        assert!(close(profile(0.5), 0.5, 1e-12));
        assert_eq!(profile(-3.0), 1.0);
        assert_eq!(profile(7.0), 0.0);
        assert_eq!(profile(f64::NAN), 0.0);
        let mut last = profile(0.001);
        let mut s = 0.002;
        while s < 1.0 {
            let p = profile(s);
            assert!(p < last, "s={s}");
            last = p;
            s += 0.001;
        }
    }

    #[test]
    fn should_bend_half_strength_at_mid_band() {
        for l in [Lens::for_size(200.0, 120.0, 12.0), Lens::for_size(32.0, 32.0, 8.0)] {
            let m = mag(&l, l.bevel() / 2.0, l.height / 2.0);
            assert!(m >= 0.3 * l.max_offset(), "{m}");
            assert!(close(m, 0.5 * l.max_offset(), 1e-6), "{m}");
        }
    }

    #[test]
    fn should_give_equal_scales_without_dispersion() {
        let mut l = sample();
        l.dispersion = 0.0;
        let s = scales(&l);
        assert_eq!(s.r, s.g);
        assert_eq!(s.g, s.b);
    }

    // Encoding

    #[test]
    fn should_round_trip_within_one_step() {
        let m = 16.0;
        let step = m / 127.0;
        let mut a = -m;
        while a <= m + 1e-12 {
            let mut b = -m;
            while b <= m + 1e-12 {
                let px = encode(a, b, m);
                assert_eq!(px[2], NEUTRAL);
                assert_eq!(px[3], 255);
                let (x, y) = decode(px, m);
                assert!((x - a).abs() <= step + 1e-9, "{a} -> {x}");
                assert!((y - b).abs() <= step + 1e-9, "{b} -> {y}");
                b += 0.37;
            }
            a += 0.37;
        }
    }

    #[test]
    fn should_encode_zero_as_neutral_and_clamp() {
        assert_eq!(encode(0.0, 0.0, 6.0), [128, 128, 128, 255]);
        assert_eq!(encode(100.0, -100.0, 6.0), [255, 1, 128, 255]);
        assert_eq!(encode(6.0, -6.0, 6.0), [255, 1, 128, 255]);
    }

    #[test]
    fn should_encode_neutral_for_a_bad_max() {
        for max in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(encode(3.0, 3.0, max), [128, 128, 128, 255]);
        }
    }

    // Map

    #[test]
    fn should_keep_the_aspect_and_cap_the_map_size() {
        let (w, h) = map_size(1000.0, 400.0);
        assert_eq!(w, 256);
        assert!(h == 102 || h == 103, "{h}");
        assert_eq!(map_size(40.0, 32.0), (40, 32));
    }

    #[test]
    fn should_resolve_a_wide_profile_in_a_menu_sized_map() {
        assert_eq!(map_size(224.0, 376.0), (153, 256));
        let l = Lens::for_size(224.0, 376.0, 8.0);
        let map = build_map(&l);
        assert_eq!((map.width, map.height), (153, 256));
        assert!(close(map.max_offset, l.max_offset(), 1e-12));
        let row = (map.height / 2) as usize * map.width as usize;
        let reds: Vec<u8> = (0..map.width as usize).map(|i| map.rgba[(row + i) * 4]).collect();
        assert!(reds[0] > NEUTRAL, "the rim pushes the sample inward");
        assert!(reds.windows(2).take(40).all(|p| p[1] <= p[0]), "{reds:?}");
        let first_neutral = reds.iter().position(|&r| r == NEUTRAL).expect("the middle is neutral");
        assert!(first_neutral >= 12, "the band is {first_neutral} map pixels wide");
    }

    #[test]
    fn should_keep_every_map_side_in_range() {
        let inputs = [1e9, 1e-9, 0.0, -5.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0, 256.0, 257.0, 10000.0];
        for &w in &inputs {
            for &h in &inputs {
                let (mw, mh) = map_size(w, h);
                assert!((1..=MAX_MAP_SIDE).contains(&mw), "{w}x{h} -> {mw}x{mh}");
                assert!((1..=MAX_MAP_SIDE).contains(&mh), "{w}x{h} -> {mw}x{mh}");
            }
        }
    }

    #[test]
    fn should_build_a_well_formed_map() {
        let l = Lens::for_size(300.0, 200.0, 12.0);
        let map = build_map(&l);
        let (mw, mh) = map_size(300.0, 200.0);
        assert_eq!((map.width, map.height), (mw, mh));
        assert_eq!(map.rgba.len(), 4 * (mw * mh) as usize);
        assert!(close(map.max_offset, l.max_offset(), 1e-12));
        assert!(map.rgba.chunks(4).all(|p| p[3] == 255 && p[2] == NEUTRAL));
        let i = ((mh / 2) * mw + mw / 2) as usize * 4;
        assert_eq!(&map.rgba[i..i + 4], &[128, 128, 128, 255]);
        let left_mid = ((mh / 2) * mw) as usize * 4;
        assert!(map.rgba[left_mid] > NEUTRAL, "left edge pushes the sample right");
    }

    #[test]
    fn should_build_the_same_map_every_time() {
        let l = Lens::for_size(120.0, 40.0, 20.0);
        assert_eq!(build_map(&l), build_map(&l));
    }

    // Buckets and ids

    #[test]
    fn should_bucket_like_the_examples() {
        assert_eq!(bucket_of(33.0, 28.0, 8.0), Some(Bucket { width: 40, height: 32, radius: 8 }));
        assert_eq!(bucket_of(30.0, 30.0, 999.0), Some(Bucket { width: 32, height: 32, radius: 16 }));
        assert_eq!(bucket_of(0.0, 10.0, 4.0), None);
        assert_eq!(bucket_of(10.0, 0.5, 4.0), None);
        assert_eq!(bucket_of(f64::NAN, 10.0, 4.0), None);
        assert_eq!(bucket_of(10.0, 10.0, f64::NAN), None);
        assert_eq!(bucket_of(f64::INFINITY, 10.0, 4.0), None);
        assert_eq!(bucket_of(32.0, 16.0, 3.4), Some(Bucket { width: 32, height: 16, radius: 3 }));
        assert_eq!(bucket_of(32.0, 16.0, 3.6), Some(Bucket { width: 32, height: 16, radius: 4 }));
    }

    #[test]
    fn should_make_the_bucket_lens_like_for_size() {
        let b = bucket_of(33.0, 28.0, 8.0).unwrap();
        assert_eq!(b.lens(), Lens::for_size(40.0, 32.0, 8.0));
    }

    #[test]
    fn should_name_filters_by_slot() {
        assert_eq!(filter_id(3), "lens-3");
        assert_eq!(filter_id(0), "lens-0");
        assert_eq!(filter_id(11), "lens-11");
    }

    // Slots

    #[test]
    fn should_fill_slots_in_order() {
        let mut s = Slots::new();
        assert!(s.is_empty());
        for i in 0..SLOTS {
            let a = s.acquire(bk(i as u32 + 1), &[]);
            assert_eq!(a, Acquired { slot: i, rebuild: true, evicted: None });
            assert_eq!(s.len(), i + 1);
            assert_eq!(s.bucket(i), Some(bk(i as u32 + 1)));
        }
        assert!(!s.is_empty());
    }

    #[test]
    fn should_reuse_the_slot_of_a_known_bucket() {
        let mut s = Slots::new();
        for i in 0..5 {
            s.acquire(bk(i + 1), &[]);
        }
        let a = s.acquire(bk(3), &[]);
        assert_eq!(a, Acquired { slot: 2, rebuild: false, evicted: None });
        assert_eq!(s.len(), 5);
    }

    #[test]
    fn should_evict_the_least_recently_acquired_for_a_thirteenth_bucket() {
        let mut s = full();
        let a = s.acquire(bk(100), &[]);
        assert_eq!(a, Acquired { slot: 0, rebuild: true, evicted: Some(bk(1)) });
        assert_eq!(s.len(), SLOTS);
        assert_eq!(s.bucket(0), Some(bk(100)));
        s.acquire(bk(2), &[]);
        let a = s.acquire(bk(101), &[]);
        assert_eq!(a, Acquired { slot: 2, rebuild: true, evicted: Some(bk(3)) });
        assert!(s.len() <= SLOTS);
    }

    #[test]
    fn should_not_evict_a_bucket_in_use_while_others_exist() {
        let mut s = full();
        let a = s.acquire(bk(100), &[bk(1), bk(2)]);
        assert_eq!(a.slot, 2);
        assert_eq!(a.evicted, Some(bk(3)));
        assert!(a.rebuild);
    }

    #[test]
    fn should_evict_the_oldest_when_all_are_in_use() {
        let mut s = full();
        let in_use: Vec<Bucket> = (1..=SLOTS as u32).map(bk).collect();
        let a = s.acquire(bk(100), &in_use);
        assert_eq!(a, Acquired { slot: 0, rebuild: true, evicted: Some(bk(1)) });
    }

    #[test]
    fn should_never_exceed_the_slot_capacity() {
        let mut s = Slots::new();
        for i in 0..200u32 {
            let a = s.acquire(bk(i % 37 + 1), &[]);
            assert!(a.slot < SLOTS);
            assert!(s.len() <= SLOTS);
            assert_eq!(s.bucket(a.slot), Some(bk(i % 37 + 1)));
        }
    }

    // Brand

    #[test]
    fn should_detect_chromium_by_brand() {
        assert!(is_chromium(&["Chromium", "Google Chrome", "Not=A?Brand"]));
        assert!(is_chromium(&[" chromium "]));
        assert!(is_chromium(&["Microsoft Edge", "Chromium"]));
        assert!(is_chromium(&["CHROMIUM"]));
        assert!(!is_chromium(&[]));
        assert!(!is_chromium(&["Firefox"]));
        assert!(!is_chromium(&["Google Chrome", "Safari"]));
    }
}
