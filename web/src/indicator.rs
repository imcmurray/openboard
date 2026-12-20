//! 💧 Liquid selection maths: a highlight that slides to the new choice on a spring, stretches along its
//! motion, and fuses with a hover drop that comes close. Pure Rust; the page glue lives in `ui/liquid.rs`.
//!
//! Ported from rust-glass (`crates/rust-glass/src/animation.rs` SpringRect, `widgets/tab_bar.rs`,
//! `widgets/segmented.rs` and the fuse of `gpu/glass.wgsl`), which is licensed under MIT and Apache-2.0.
//! The tunings are reconstructed, not copied.
//!
//! Nothing here runs by itself: the glue steps an `Indicator` from an animation frame only while it moves.
//! `Driver` is the frame state machine, so that "when to ask for a frame" is tested here too.

use crate::menu::Rect;
use crate::spring::{Spring, Tuning};

/// Centre motion: slightly under-damped so the blob settles with a small overshoot.
pub const CENTRE: Tuning = Tuning { response: 0.35, damping: 0.75 };
/// Size motion: near critical.
pub const SIZE: Tuning = Tuning { response: 0.3, damping: 0.9 };
/// Largest stretch along the motion (the across axis shrinks to 1 / this).
pub const MAX_STRETCH: f64 = 1.25;
/// Centre speed (CSS px/s) at which the stretch reaches MAX_STRETCH.
pub const STRETCH_SPEED: f64 = 1200.0;
/// Gap (CSS px) at and beyond which a hover drop no longer fuses.
pub const FUSE_GAP: f64 = 12.0;
/// Motion below this (CSS px, and px × 60 per second for velocities) is invisible: at rest.
pub const REST_PX: f64 = 0.25;
/// The goo filter's blur (stdDeviation, CSS px) at fuse 1.
pub const GOO_BLUR: f64 = 6.0;
/// Seconds used for the first frame after a wake (there is no previous timestamp).
pub const FIRST_FRAME: f64 = 1.0 / 60.0;
/// The id of the goo `<filter>`; style.css must use `url(#liquid-goo)`.
pub const GOO_FILTER_ID: &str = "liquid-goo";
/// The media queries under which the liquid selection is off, in this order. style.css has a reset
/// block for each.
pub const OFF_QUERIES: [&str; 4] = [
    "(prefers-reduced-motion: reduce)",
    "(prefers-reduced-transparency: reduce)",
    "(prefers-contrast: more)",
    "(forced-colors: active)",
];

/// `items[selected]` if `selected` is Some and in range and that rect has finite fields and
/// width > 0 and height > 0; otherwise None.
pub fn target(items: &[Rect], selected: Option<usize>) -> Option<Rect> {
    let rect = *items.get(selected?)?;
    let finite = [rect.left, rect.top, rect.width, rect.height].iter().all(|field| field.is_finite());
    (finite && rect.width > 0.0 && rect.height > 0.0).then_some(rect)
}

/// Distance between two rects' outlines: 0 when they touch or overlap, else
/// hypot(max(0, horizontal gap), max(0, vertical gap)). NaN in → f64::INFINITY.
pub fn gap(a: &Rect, b: &Rect) -> f64 {
    let fields = [a.left, a.top, a.width, a.height, b.left, b.top, b.width, b.height];
    if fields.iter().any(|field| !field.is_finite()) {
        return f64::INFINITY;
    }
    let horizontal = (a.left - (b.left + b.width)).max(b.left - (a.left + a.width)).max(0.0);
    let vertical = (a.top - (b.top + b.height)).max(b.top - (a.top + a.height)).max(0.0);
    horizontal.hypot(vertical)
}

/// 1 for gap ≤ 0, 0 for gap ≥ FUSE_GAP (and for NaN), 1 − smoothstep(gap / FUSE_GAP) between:
/// continuous and non-increasing in gap.
pub fn fuse(gap: f64) -> f64 {
    if gap.is_nan() || gap >= FUSE_GAP {
        return 0.0;
    }
    if gap <= 0.0 {
        return 1.0;
    }
    let t = gap / FUSE_GAP;
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// GOO_BLUR × fuse.clamp(0, 1); NaN → 0.
pub fn goo_blur(fuse: f64) -> f64 {
    if fuse.is_nan() { 0.0 } else { GOO_BLUR * fuse.clamp(0.0, 1.0) }
}

/// (scale x, scale y) for a centre velocity (px/s). along = 1 + (MAX_STRETCH − 1) × min(1, speed /
/// STRETCH_SPEED), speed = hypot(vx, vy); across = 1 / along. The axis with the larger |velocity| gets
/// `along`, the other `across` (ties → x). Zero or non-finite velocity → (1.0, 1.0).
pub fn stretch_for(vx: f64, vy: f64) -> (f64, f64) {
    if !vx.is_finite() || !vy.is_finite() {
        return (1.0, 1.0);
    }
    let speed = vx.hypot(vy);
    if speed == 0.0 {
        return (1.0, 1.0);
    }
    let along = 1.0 + (MAX_STRETCH - 1.0) * (speed / STRETCH_SPEED).min(1.0);
    let across = 1.0 / along;
    if vx.abs() >= vy.abs() { (along, across) } else { (across, along) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Spring,
    Snap,
}

/// The gate. True only if `!solid` and none of the four OFF_QUERIES matched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    pub solid: bool,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub more_contrast: bool,
    pub forced_colors: bool,
}

pub fn enabled(conditions: Conditions) -> bool {
    let motion = conditions.solid || conditions.reduced_motion;
    let material = conditions.reduced_transparency || conditions.more_contrast;
    !(motion || material || conditions.forced_colors)
}

/// A SpringRect: centre x/y on CENTRE, width/height on SIZE.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Indicator {
    cx: Spring,
    cy: Spring,
    width: Spring,
    height: Spring,
    target: Option<Rect>,
}

/// The goals of the four springs for a target: centre x, centre y, width, height.
fn goals(rect: Rect) -> [f64; 4] {
    [rect.left + rect.width / 2.0, rect.top + rect.height / 2.0, rect.width, rect.height]
}

impl Indicator {
    /// No target, nothing shown, at rest.
    pub fn new() -> Indicator {
        Indicator::default()
    }

    pub fn target(&self) -> Option<Rect> {
        self.target
    }

    /// Some(r) when there was no target (or after None): placed at r at rest (no fly-in).
    /// Some(r) otherwise: the new goal; current position and velocity are kept (interruptible).
    /// None: nothing shown; springs reset so the next Some snaps.
    pub fn set_target(&mut self, target: Option<Rect>) {
        match target {
            None => *self = Indicator::new(),
            Some(rect) => {
                let fresh = self.target.is_none();
                self.target = Some(rect);
                if fresh || self.at_rest() {
                    self.snap();
                }
            }
        }
    }

    /// Jumps to the target with zero velocity (layout change, resize, gate change).
    pub fn snap(&mut self) {
        let Some(rect) = self.target else { return };
        let [cx, cy, width, height] = goals(rect);
        self.cx = Spring::at(cx);
        self.cy = Spring::at(cy);
        self.width = Spring::at(width);
        self.height = Spring::at(height);
    }

    /// Advances `dt` seconds. Motion::Snap → snap(), returns false. No target → false.
    /// dt NaN or ≤ 0 → nothing changes, returns !at_rest().
    /// Otherwise steps each spring with `Spring::step_within(goal, dt, tuning, REST_PX)`; returns true
    /// while any is still moving. When it returns false every value equals the target exactly and every
    /// velocity is 0.
    pub fn step(&mut self, dt: f64, motion: Motion) -> bool {
        if motion == Motion::Snap {
            self.snap();
            return false;
        }
        let Some(rect) = self.target else { return false };
        if dt.is_nan() || dt <= 0.0 {
            return !self.at_rest();
        }
        let [cx, cy, width, height] = goals(rect);
        let moving = [
            self.cx.step_within(cx, dt, CENTRE, REST_PX),
            self.cy.step_within(cy, dt, CENTRE, REST_PX),
            self.width.step_within(width, dt, SIZE, REST_PX),
            self.height.step_within(height, dt, SIZE, REST_PX),
        ];
        moving.into_iter().any(|moving| moving)
    }

    /// True with no target, or when every spring is within REST_PX of its goal and its |velocity| is
    /// ≤ REST_PX × 60.
    pub fn at_rest(&self) -> bool {
        let Some(rect) = self.target else { return true };
        let springs = [self.cx, self.cy, self.width, self.height];
        springs
            .iter()
            .zip(goals(rect))
            .all(|(spring, goal)| (spring.value - goal).abs() <= REST_PX && spring.velocity.abs() <= REST_PX * 60.0)
    }

    /// The unstretched current rect (centre ± size/2), None with no target.
    pub fn rect(&self) -> Option<Rect> {
        let target = self.target?;
        let springs = [self.cx, self.cy, self.width, self.height];
        if springs.iter().zip(goals(target)).all(|(spring, goal)| spring.value == goal && spring.velocity == 0.0) {
            // Exactly there: no rounding from centre ± size/2.
            return Some(target);
        }
        let (width, height) = (self.width.value.max(0.0), self.height.value.max(0.0));
        Some(Rect { left: self.cx.value - width / 2.0, top: self.cy.value - height / 2.0, width, height })
    }

    /// stretch_for(cx.velocity, cy.velocity); exactly (1.0, 1.0) at rest.
    pub fn stretch(&self) -> (f64, f64) {
        if self.at_rest() { (1.0, 1.0) } else { stretch_for(self.cx.velocity, self.cy.velocity) }
    }

    /// What to draw: rect() scaled by stretch() about its centre. None with no target.
    pub fn shown(&self) -> Option<Rect> {
        let rect = self.rect()?;
        let (sx, sy) = self.stretch();
        if sx == 1.0 && sy == 1.0 {
            return Some(rect);
        }
        let (width, height) = (rect.width * sx, rect.height * sy);
        let (cx, cy) = (rect.left + rect.width / 2.0, rect.top + rect.height / 2.0);
        Some(Rect { left: cx - width / 2.0, top: cy - height / 2.0, width, height })
    }
}

/// The rAF state machine, pure. The glue owns one per group and does exactly what it returns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Driver {
    pending: bool,
    last: Option<f64>,
}

impl Driver {
    /// Nothing pending.
    pub const fn new() -> Driver {
        Driver { pending: false, last: None }
    }

    pub fn pending(&self) -> bool {
        self.pending
    }

    /// After set_target: true means "request one frame now" (and pending becomes true).
    /// False if a frame is already pending or the indicator is at rest.
    pub fn wake(&mut self, indicator: &Indicator) -> bool {
        if self.pending || indicator.at_rest() {
            return false;
        }
        self.pending = true;
        self.last = None;
        true
    }

    /// In the frame callback with the rAF timestamp in ms. dt = (now − last)/1000, or FIRST_FRAME when
    /// there is no last timestamp or the difference is not finite or ≤ 0. Steps the indicator with
    /// `motion`. Returns true when the glue must request another frame (pending stays true); false when
    /// at rest (pending false, last cleared).
    pub fn frame(&mut self, indicator: &mut Indicator, now_ms: f64, motion: Motion) -> bool {
        let dt = match self.last {
            Some(last) if (now_ms - last).is_finite() && now_ms - last > 0.0 => (now_ms - last) / 1000.0,
            _ => FIRST_FRAME,
        };
        if indicator.step(dt, motion) {
            self.pending = true;
            self.last = Some(now_ms);
            true
        } else {
            self.stop();
            false
        }
    }

    /// Nothing pending, last cleared (the glue cancels any requested frame).
    pub fn stop(&mut self) {
        self.pending = false;
        self.last = None;
    }
}
