//! Unit tests of the spring maths and of the popup origin. Run with `cargo test --test spring_unit`.

use openboard_web::menu::{Anchor, Rect, origin, origin_css};
use openboard_web::spring::{
    MAX_DURATION_MS, MAX_POINTS, NAMED, POPOVER, SMOOTH, Spring, Tuning, css_linear, duration_ms, root_properties,
};

const FRAME: f64 = 1.0 / 60.0;

/// The numbers inside `linear(...)`.
fn points(linear: &str) -> Vec<f64> {
    let inner = linear.strip_prefix("linear(").and_then(|rest| rest.strip_suffix(')')).expect("linear(...)");
    inner
        .split(", ")
        .map(|number| number.parse::<f64>().unwrap_or_else(|_| panic!("`{number}` is not a number")))
        .collect()
}

#[test]
fn first_step_snaps() {
    for dt in [0.0, FRAME, 1.0, 1e9, f64::NAN, -1.0] {
        let mut spring = Spring::new();
        assert_eq!(spring.step(5.0, dt, POPOVER), 5.0, "dt {dt}");
        assert_eq!(spring.value, 5.0);
        assert_eq!(spring.velocity, 0.0);
        assert!(spring.started);
    }
}

#[test]
fn frame_rate_independent() {
    let run = |steps: u32, dt: f64| {
        let mut spring = Spring::at(0.0);
        for _ in 0..steps {
            spring.step(1.0, dt, POPOVER);
        }
        spring
    };
    let (a, b, c) = (run(60, 1.0 / 60.0), run(120, 1.0 / 120.0), run(1, 1.0));
    for other in [b, c] {
        assert!((a.value - other.value).abs() < 1e-9, "{a:?} vs {other:?}");
        assert!((a.velocity - other.velocity).abs() < 1e-9, "{a:?} vs {other:?}");
    }
}

#[test]
fn settles_and_overshoots_only_when_underdamped() {
    let run = |damping: f64| {
        let tuning = Tuning { response: 0.35, damping };
        let mut spring = Spring::at(0.0);
        let mut highest = f64::MIN;
        for _ in 0..180 {
            highest = highest.max(spring.step(1.0, FRAME, tuning));
        }
        (highest, spring.value)
    };
    let (highest, end) = run(0.5);
    assert!(highest > 1.0, "underdamped must overshoot");
    assert!((end - 1.0).abs() < 1e-3);
    for damping in [1.0, 1.5] {
        let (highest, end) = run(damping);
        assert!(highest <= 1.0 + 1e-12, "damping {damping} overshot to {highest}");
        assert!((end - 1.0).abs() < 1e-3, "damping {damping} ended at {end}");
    }
}

#[test]
fn stops_when_the_rest_is_invisible() {
    let mut spring = Spring::at(0.0);
    let mut stopped = false;
    for _ in 0..120 {
        if !spring.step_within(100.0, FRAME, POPOVER, 0.5) {
            stopped = true;
            break;
        }
    }
    assert!(stopped, "never came to rest");
    assert_eq!(spring.value, 100.0);
    assert_eq!(spring.velocity, 0.0);
    for _ in 0..5 {
        assert!(!spring.step_within(100.0, FRAME, POPOVER, 0.5));
        assert_eq!(spring.value, 100.0);
        assert_eq!(spring.velocity, 0.0);
    }
}

#[test]
fn step_within_treats_a_bad_epsilon_as_zero() {
    for epsilon in [-1.0, f64::NAN] {
        let mut spring = Spring::at(0.0);
        assert!(spring.step_within(1.0, FRAME, POPOVER, epsilon), "epsilon {epsilon}");
        // Already exactly at the target and at rest: zero epsilon accepts that.
        let mut resting = Spring::at(1.0);
        assert!(!resting.step_within(1.0, FRAME, POPOVER, epsilon));
    }
}

#[test]
fn survives_huge_frames() {
    let mut tunings: Vec<Tuning> = NAMED.iter().map(|(_, tuning)| *tuning).collect();
    for damping in [0.0, 0.5, 1.0, 3.0] {
        tunings.push(Tuning { response: 0.35, damping });
    }
    for tuning in tunings {
        for dt in [1e9, f64::INFINITY, f64::MAX] {
            let mut spring = Spring::at(0.0);
            spring.step(1.0, FRAME, tuning);
            let value = spring.step(7.0, dt, tuning);
            assert!(value.is_finite() && spring.velocity.is_finite(), "{tuning:?} dt {dt}: {spring:?}");
            assert_eq!(value, 7.0, "{tuning:?} dt {dt}");
        }
        for dt in [f64::NAN, 0.0, -1.0] {
            let mut spring = Spring::at(0.0);
            spring.step(1.0, FRAME, tuning);
            let before = spring;
            spring.step(7.0, dt, tuning);
            assert_eq!(spring, before, "{tuning:?} dt {dt}");
        }
    }
}

#[test]
fn bad_tunings_and_targets_never_give_nan() {
    for tuning in [
        Tuning { response: 0.0, damping: 0.8 },
        Tuning { response: -1.0, damping: 0.8 },
        Tuning { response: f64::NAN, damping: 0.8 },
        Tuning { response: 0.3, damping: f64::NAN },
        Tuning { response: 0.3, damping: f64::INFINITY },
    ] {
        let mut spring = Spring::at(0.0);
        assert_eq!(spring.step(2.0, FRAME, tuning), 2.0, "{tuning:?}");
        assert_eq!(spring.velocity, 0.0);
    }
    let mut spring = Spring::at(3.0);
    assert_eq!(spring.step(f64::NAN, FRAME, POPOVER), 3.0);
    assert_eq!(spring.step(f64::INFINITY, FRAME, POPOVER), 3.0);
}

#[test]
fn css_linear_is_well_formed_for_every_named_tuning() {
    for (name, tuning) in NAMED {
        let (text, ms) = css_linear(tuning, 0.0, 1.0);
        assert!(text.starts_with("linear(0, "), "{name}: {text}");
        assert!(text.ends_with(", 1)"), "{name}: {text}");
        let numbers = points(&text);
        assert!((2..=MAX_POINTS).contains(&numbers.len()), "{name}: {} points", numbers.len());
        assert_eq!(numbers.len(), MAX_POINTS, "{name}");
        assert!(ms > 0 && ms <= MAX_DURATION_MS, "{name}: {ms} ms");
        assert!(!text.contains("-0,") && !text.contains("(-0"), "{name}: negative zero in {text}");
        for number in text.trim_start_matches("linear(").trim_end_matches(')').split(", ") {
            let decimals = number.split_once('.').map_or(0, |(_, after)| after.len());
            assert!(decimals <= 4, "{name}: `{number}` has more than 4 decimals");
            if number.contains('.') {
                assert!(!number.ends_with('0'), "{name}: `{number}` has a trailing zero");
            }
        }
    }
}

#[test]
fn css_linear_of_a_critically_damped_spring_is_monotonic_and_never_exceeds_one() {
    let numbers = points(&css_linear(SMOOTH, 0.0, 1.0).0);
    for pair in numbers.windows(2) {
        assert!(pair[1] >= pair[0], "decreases: {pair:?}");
    }
    assert!(numbers.iter().all(|number| *number <= 1.0), "{numbers:?}");
}

#[test]
fn css_linear_of_an_underdamped_spring_overshoots() {
    let numbers = points(&css_linear(Tuning { response: 0.4, damping: 0.5 }, 0.0, 1.0).0);
    assert!(numbers.iter().any(|number| *number > 1.0), "{numbers:?}");
}

#[test]
fn css_linear_does_not_depend_on_from_and_to() {
    for (_, tuning) in NAMED {
        let expected = css_linear(tuning, 0.0, 1.0);
        assert_eq!(css_linear(tuning, 0.92, 1.0), expected);
        assert_eq!(css_linear(tuning, 100.0, -50.0), expected);
    }
}

#[test]
fn css_linear_gives_the_plain_ease_for_degenerate_input() {
    let plain = ("linear(0, 1)".to_string(), 0);
    assert_eq!(css_linear(POPOVER, 1.0, 1.0), plain);
    assert_eq!(css_linear(POPOVER, f64::NAN, 1.0), plain);
    assert_eq!(css_linear(POPOVER, 0.0, f64::NAN), plain);
    assert_eq!(css_linear(POPOVER, 0.0, f64::INFINITY), plain);
    assert_eq!(css_linear(Tuning { response: 0.0, damping: 0.8 }, 0.0, 1.0), plain);
    assert_eq!(css_linear(Tuning { response: -1.0, damping: 0.8 }, 0.0, 1.0), plain);
}

#[test]
fn css_linear_of_an_undamped_spring_runs_to_the_maximum_duration() {
    let (text, ms) = css_linear(Tuning { response: 0.4, damping: 0.0 }, 0.0, 1.0);
    assert_eq!(ms, MAX_DURATION_MS);
    assert!(text.ends_with(", 1)"), "{text}");
}

#[test]
fn duration_ms_matches_css_linear() {
    for (name, tuning) in NAMED {
        assert_eq!(duration_ms(tuning), css_linear(tuning, 0.0, 1.0).1, "{name}");
    }
}

#[test]
fn root_properties_lists_every_named_spring_in_order() {
    let properties = root_properties();
    let names: Vec<&str> = properties.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "--spring-snappy",
            "--spring-snappy-ms",
            "--spring-popover",
            "--spring-popover-ms",
            "--spring-sheet",
            "--spring-sheet-ms",
            "--spring-smooth",
            "--spring-smooth-ms",
        ]
    );
    for ((_, tuning), pair) in NAMED.iter().zip(properties.chunks(2)) {
        assert!(pair[0].1.starts_with("linear("), "{}", pair[0].1);
        let milliseconds = pair[1].1.strip_suffix("ms").expect("ends in ms");
        assert_eq!(milliseconds.parse::<u32>().expect("an integer"), duration_ms(*tuning));
    }
}

fn below(left: f64, top: f64) -> Anchor {
    Anchor::Below(Rect { left, top, width: 24.0, height: 24.0 })
}

#[test]
fn origin_is_the_trigger_relative_to_the_menu() {
    assert_eq!(origin(Anchor::Point { x: 150.0, y: 120.0 }, (100.0, 100.0), (200.0, 300.0)), (50.0, 20.0));
}

#[test]
fn origin_clamps_a_point_outside_the_menu() {
    let size = (200.0, 300.0);
    assert_eq!(origin(Anchor::Point { x: 10.0, y: 10.0 }, (100.0, 100.0), size), (0.0, 0.0));
    assert_eq!(origin(Anchor::Point { x: 900.0, y: 900.0 }, (100.0, 100.0), size), (200.0, 300.0));
}

#[test]
fn origin_is_at_the_top_for_a_menu_below_and_the_bottom_for_one_above() {
    assert_eq!(origin(below(100.0, 50.0), (100.0, 78.0), (200.0, 300.0)), (12.0, 0.0));
    assert_eq!(origin(below(100.0, 680.0), (100.0, 376.0), (200.0, 300.0)), (12.0, 300.0));
}

#[test]
fn origin_gives_zero_for_bad_numbers_and_empty_sizes() {
    let nan = f64::NAN;
    assert_eq!(origin(Anchor::Point { x: nan, y: 120.0 }, (100.0, 100.0), (200.0, 300.0)), (0.0, 20.0));
    assert_eq!(origin(Anchor::Point { x: 150.0, y: nan }, (100.0, 100.0), (200.0, 300.0)), (50.0, 0.0));
    assert_eq!(origin(Anchor::Point { x: 150.0, y: 120.0 }, (nan, 100.0), (200.0, 300.0)), (0.0, 20.0));
    assert_eq!(origin(Anchor::Point { x: 150.0, y: 120.0 }, (100.0, 100.0), (0.0, 300.0)), (0.0, 20.0));
    assert_eq!(origin(Anchor::Point { x: 150.0, y: 120.0 }, (100.0, 100.0), (200.0, -5.0)), (50.0, 0.0));
    assert_eq!(origin(Anchor::Point { x: 150.0, y: 120.0 }, (100.0, 100.0), (nan, nan)), (0.0, 0.0));
}

#[test]
fn origin_css_rounds_to_whole_pixels() {
    assert_eq!(origin_css((12.4, 0.0)), "12px 0px");
    assert_eq!(origin_css((12.6, 299.5)), "13px 300px");
    assert_eq!(origin_css((-0.2, 0.0)), "0px 0px");
}
