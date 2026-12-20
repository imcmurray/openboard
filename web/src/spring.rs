//! 🌀 Spring motion maths: a damped oscillator solved exactly, and CSS `linear()` easings sampled from it.
//!
//! Ported from rust-glass (`crates/rust-glass/src/animation.rs`), which is licensed under MIT and
//! Apache-2.0. The tunings are reconstructed, not copied.
//!
//! Nothing here runs per frame in the page: at load, `root_properties` turns each named tuning into
//! a CSS easing and a duration that style.css reads. `Spring::step` is exact, so it does not depend
//! on the frame rate.

/// How a spring moves: `response` is the period of the undamped oscillation in seconds,
/// `damping` the damping ratio ζ (1 = critical, below 1 overshoots).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub response: f64,
    pub damping: f64,
}

/// Presses.
pub const SNAPPY: Tuning = Tuning { response: 0.25, damping: 0.8 };
/// Menus, All projects, the palette and dialogs.
pub const POPOVER: Tuning = Tuning { response: 0.35, damping: 0.82 };
/// The task panel and the project slide.
pub const SHEET: Tuning = Tuning { response: 0.45, damping: 0.9 };
/// Fades and focus: never overshoots.
pub const SMOOTH: Tuning = Tuning { response: 0.3, damping: 1.0 };
pub const NAMED: [(&str, Tuning); 4] = [("snappy", SNAPPY), ("popover", POPOVER), ("sheet", SHEET), ("smooth", SMOOTH)];

/// Points in a `linear()` easing.
pub const MAX_POINTS: usize = 40;
pub const MAX_DURATION_MS: u32 = 2000;
/// At-rest threshold of `css_linear`, in progress units (0..1).
pub const REST: f64 = 0.001;

const CRITICAL: f64 = 1e-6;

/// A frame longer than this (a tab that slept, say) snaps to the target at rest. Without it an
/// undamped spring would land on an arbitrary point of its swing.
const HUGE_FRAME_SECONDS: f64 = 60.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub value: f64,
    pub velocity: f64,
    pub started: bool,
}

fn valid(tuning: Tuning) -> bool {
    tuning.response.is_finite() && tuning.response > 0.0 && tuning.damping.is_finite()
}

/// Offset and velocity after `t` seconds, from offset `x0` and velocity `v0`.
fn solve(tuning: Tuning, x0: f64, v0: f64, t: f64) -> (f64, f64) {
    let omega = std::f64::consts::TAU / tuning.response;
    let zeta = tuning.damping.max(0.0);
    if zeta < 1.0 - CRITICAL {
        let damped = omega * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * omega * t).exp();
        let (sin, cos) = (damped * t).sin_cos();
        let b = (v0 + zeta * omega * x0) / damped;
        let x = decay * (x0 * cos + b * sin);
        let v = decay * ((b * damped - zeta * omega * x0) * cos - (x0 * damped + zeta * omega * b) * sin);
        (x, v)
    } else if (zeta - 1.0).abs() <= CRITICAL {
        let decay = (-omega * t).exp();
        let b = v0 + omega * x0;
        (decay * (x0 + b * t), decay * (v0 - omega * b * t))
    } else {
        let root = (zeta * zeta - 1.0).sqrt();
        let (r1, r2) = (-omega * (zeta - root), -omega * (zeta + root));
        let c1 = (v0 - r2 * x0) / (r1 - r2);
        let c2 = x0 - c1;
        let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
        (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }
}

impl Spring {
    /// Not started; value 0, velocity 0.
    pub const fn new() -> Spring {
        Spring { value: 0.0, velocity: 0.0, started: false }
    }

    /// Started and at rest at `value`.
    pub const fn at(value: f64) -> Spring {
        Spring { value, velocity: 0.0, started: true }
    }

    fn snap(&mut self, target: f64) -> f64 {
        self.value = target;
        self.velocity = 0.0;
        self.started = true;
        self.value
    }

    /// Advances `dt` seconds toward `target` by the exact damped-oscillator solution; returns the new value.
    pub fn step(&mut self, target: f64, dt: f64, tuning: Tuning) -> f64 {
        if !target.is_finite() {
            return self.value;
        }
        if !self.started {
            return self.snap(target);
        }
        if dt.is_nan() || dt <= 0.0 {
            return self.value;
        }
        if dt > HUGE_FRAME_SECONDS || !valid(tuning) {
            return self.snap(target);
        }
        let (x, v) = solve(tuning, self.value - target, self.velocity, dt);
        let value = target + x;
        if !value.is_finite() || !v.is_finite() {
            return self.snap(target);
        }
        self.value = value;
        self.velocity = v;
        self.value
    }

    /// `step`, then if |value − target| ≤ epsilon and |velocity| ≤ epsilon × 60, snaps to target with
    /// velocity 0 and returns false (at rest). Otherwise returns true (still moving).
    pub fn step_within(&mut self, target: f64, dt: f64, tuning: Tuning, epsilon: f64) -> bool {
        let epsilon = if epsilon.is_nan() || epsilon < 0.0 { 0.0 } else { epsilon };
        self.step(target, dt, tuning);
        if (self.value - target).abs() <= epsilon && self.velocity.abs() <= epsilon * 60.0 {
            self.snap(target);
            false
        } else {
            true
        }
    }
}

/// A CSS `linear(...)` easing sampled from the spring moving `from` → `to` (starting at rest), and its
/// duration in ms (the time until at rest).
pub fn css_linear(tuning: Tuning, from: f64, to: f64) -> (String, u32) {
    let plain = || ("linear(0, 1)".to_string(), 0);
    if !from.is_finite() || !to.is_finite() || from == to || !valid(tuning) {
        return plain();
    }
    // The system is linear, so progress has the same shape for every from and to.
    let progress = |seconds: f64| {
        let (x, v) = solve(tuning, -1.0, 0.0, seconds);
        (1.0 + x, v)
    };
    let omega = std::f64::consts::TAU / tuning.response;
    let duration = (1..=MAX_DURATION_MS)
        .find(|&ms| {
            let (p, v) = progress(f64::from(ms) / 1000.0);
            (p - 1.0).abs() < REST && v.abs() < REST * omega
        })
        .unwrap_or(MAX_DURATION_MS)
        .clamp(1, MAX_DURATION_MS);
    let last = MAX_POINTS - 1;
    let points: Vec<String> = (0..MAX_POINTS)
        .map(|index| {
            if index == 0 {
                return "0".to_string();
            }
            if index == last {
                return "1".to_string();
            }
            let seconds = f64::from(duration) / 1000.0 * index as f64 / last as f64;
            number(progress(seconds).0)
        })
        .collect();
    (format!("linear({})", points.join(", ")), duration)
}

/// At most 4 decimals, trailing zeros trimmed, never `-0`.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" { "0".to_string() } else { text.to_string() }
}

/// `css_linear(tuning, 0.0, 1.0).1`
pub fn duration_ms(tuning: Tuning) -> u32 {
    css_linear(tuning, 0.0, 1.0).1
}

/// For each NAMED entry, in order: ("--spring-<name>", linear) then ("--spring-<name>-ms", "<ms>ms").
pub fn root_properties() -> Vec<(String, String)> {
    let mut properties = Vec::with_capacity(NAMED.len() * 2);
    for (name, tuning) in NAMED {
        let (linear, ms) = css_linear(tuning, 0.0, 1.0);
        properties.push((format!("--spring-{name}"), linear));
        properties.push((format!("--spring-{name}-ms"), format!("{ms}ms")));
    }
    properties
}
