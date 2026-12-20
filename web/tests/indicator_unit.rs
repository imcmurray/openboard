//! Unit tests of the liquid selection maths. Run with `cargo test --test indicator_unit`.

use openboard_web::indicator::{
    Conditions, Driver, FIRST_FRAME, FUSE_GAP, GOO_BLUR, Indicator, MAX_STRETCH, Motion, OFF_QUERIES, enabled, fuse,
    gap, goo_blur, stretch_for, target,
};
use openboard_web::menu::Rect;

fn rect(left: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect { left, top, width, height }
}

fn a() -> Rect {
    rect(0.0, 0.0, 80.0, 30.0)
}

fn b() -> Rect {
    rect(200.0, 0.0, 80.0, 30.0)
}

fn placed(at: Rect, to: Rect) -> Indicator {
    let mut it = Indicator::new();
    it.set_target(Some(at));
    it.set_target(Some(to));
    it
}

fn centre(r: &Rect) -> (f64, f64) {
    (r.left + r.width / 2.0, r.top + r.height / 2.0)
}

// Criterion 1
#[test]
fn target_picks_valid_items_only() {
    let items = [a(), b()];
    assert_eq!(target(&items, Some(1)), Some(b()));
    assert_eq!(target(&items, Some(0)), Some(a()));
    assert_eq!(target(&items, None), None);
    assert_eq!(target(&items, Some(2)), None);
    assert_eq!(target(&[], Some(0)), None);
    assert_eq!(target(&[rect(0.0, 0.0, 0.0, 10.0)], Some(0)), None);
    assert_eq!(target(&[rect(0.0, 0.0, 10.0, 0.0)], Some(0)), None);
    assert_eq!(target(&[rect(0.0, 0.0, -1.0, 10.0)], Some(0)), None);
    assert_eq!(target(&[rect(f64::NAN, 0.0, 10.0, 10.0)], Some(0)), None);
    assert_eq!(target(&[rect(0.0, f64::INFINITY, 10.0, 10.0)], Some(0)), None);
    assert_eq!(target(&[rect(0.0, 0.0, f64::NAN, 10.0)], Some(0)), None);
    assert_eq!(target(&[rect(0.0, 0.0, 10.0, f64::INFINITY)], Some(0)), None);
}

// Criterion 2
#[test]
fn a_fresh_target_is_placed_at_rest() {
    let mut it = Indicator::new();
    assert_eq!(it.target(), None);
    it.set_target(Some(a()));
    assert!(it.at_rest());
    assert_eq!(it.rect(), Some(a()));
    assert_eq!(it.stretch(), (1.0, 1.0));
    assert!(!Driver::new().wake(&it));
}

// Criterion 3
#[test]
fn a_far_target_springs_and_settles_exactly() {
    let mut it = placed(a(), b());
    assert!(!it.at_rest());
    let mut settled = false;
    for _ in 0..300 {
        if !it.step(1.0 / 60.0, Motion::Spring) {
            settled = true;
            break;
        }
    }
    assert!(settled, "did not settle in 300 steps");
    assert_eq!(it.rect(), Some(b()));
    assert_eq!(it.stretch(), (1.0, 1.0));
    assert!(it.at_rest());
}

// Criterion 4
#[test]
fn settling_does_not_depend_on_the_frame_rate() {
    let mut at_time = Vec::new();
    for dt in [1.0_f64 / 30.0, 1.0 / 60.0, 1.0 / 144.0] {
        let mut it = placed(a(), b());
        let steps = (0.2 / dt).round() as usize;
        for _ in 0..steps {
            it.step(dt, Motion::Spring);
        }
        at_time.push(centre(&it.rect().expect("rect")));
        let mut it = placed(a(), b());
        let mut done = false;
        for _ in 0..2000 {
            if !it.step(dt, Motion::Spring) {
                done = true;
                break;
            }
        }
        assert!(done, "dt {dt} never settled");
        assert_eq!(it.rect(), Some(b()), "dt {dt}");
    }
    for pair in at_time.windows(2) {
        assert!((pair[0].0 - pair[1].0).abs() < 0.5, "{at_time:?}");
        assert!((pair[0].1 - pair[1].1).abs() < 0.5, "{at_time:?}");
    }
}

// Criterion 5
#[test]
fn stretch_is_bounded_visible_and_along_the_motion() {
    for (from, to, horizontal) in [(a(), b(), true), (a(), rect(0.0, 200.0, 80.0, 30.0), false)] {
        let mut it = placed(from, to);
        let mut biggest: f64 = 1.0;
        for _ in 0..300 {
            let more = it.step(1.0 / 60.0, Motion::Spring);
            let (sx, sy) = it.stretch();
            let (along, across) = if horizontal { (sx, sy) } else { (sy, sx) };
            if sx != sy {
                assert!(along > across, "larger factor on the wrong axis ({sx}, {sy})");
            }
            assert!((1.0..=MAX_STRETCH + 1e-12).contains(&along), "along {along}");
            assert!((across - 1.0 / along).abs() < 1e-9, "across {across} along {along}");
            biggest = biggest.max(along);
            if !more {
                break;
            }
        }
        assert!(biggest > 1.05, "stretch never visible: {biggest}");
    }
}

// Criterion 6
#[test]
fn stretch_for_edge_cases() {
    assert_eq!(stretch_for(0.0, 0.0), (1.0, 1.0));
    assert_eq!(stretch_for(f64::NAN, 0.0), (1.0, 1.0));
    assert_eq!(stretch_for(0.0, f64::NAN), (1.0, 1.0));
    assert_eq!(stretch_for(f64::INFINITY, 0.0), (1.0, 1.0));
    assert_eq!(stretch_for(0.0, f64::NEG_INFINITY), (1.0, 1.0));
    assert_eq!(stretch_for(1e9, 0.0), (MAX_STRETCH, 1.0 / MAX_STRETCH));
    assert_eq!(stretch_for(-1e9, 0.0), (MAX_STRETCH, 1.0 / MAX_STRETCH));
    assert_eq!(stretch_for(0.0, 1e9), (1.0 / MAX_STRETCH, MAX_STRETCH));
    assert_eq!(stretch_for(0.0, -1e9), (1.0 / MAX_STRETCH, MAX_STRETCH));
    assert_eq!(stretch_for(1e9, 1e9), (MAX_STRETCH, 1.0 / MAX_STRETCH), "ties go to x");
    let (x, y) = stretch_for(100.0, 10.0);
    assert!(x > 1.0 && x < MAX_STRETCH && y < 1.0);
}

// Criterion 7
#[test]
fn shown_keeps_centre_and_area() {
    let mut it = placed(a(), b());
    let mut seen_stretch = false;
    for _ in 0..300 {
        let more = it.step(1.0 / 60.0, Motion::Spring);
        let r = it.rect().expect("rect");
        let s = it.shown().expect("shown");
        let (rc, sc) = (centre(&r), centre(&s));
        assert!((rc.0 - sc.0).abs() < 1e-6 && (rc.1 - sc.1).abs() < 1e-6, "{r:?} {s:?}");
        assert!((r.width * r.height - s.width * s.height).abs() < 1e-6, "{r:?} {s:?}");
        seen_stretch |= (s.width - r.width).abs() > 1e-3;
        if !more {
            break;
        }
    }
    assert!(seen_stretch);
}

// Criterion 8
#[test]
fn fuse_is_one_to_zero_and_monotonic() {
    assert_eq!(fuse(0.0), 1.0);
    assert_eq!(fuse(-3.0), 1.0);
    assert_eq!(fuse(FUSE_GAP), 0.0);
    assert_eq!(fuse(100.0), 0.0);
    assert_eq!(fuse(f64::NAN), 0.0);
    let mut last = 1.0;
    for i in 0..=120 {
        let g = f64::from(i) * 0.1;
        let f = fuse(g);
        assert!(f <= last + 1e-12, "increases at {g}: {f} > {last}");
        if g > 0.0 && g < FUSE_GAP - 1e-9 {
            assert!(f > 0.0 && f < 1.0, "fuse({g}) = {f}");
        }
        last = f;
    }
}

// Criterion 9
#[test]
fn gap_measures_outline_distance() {
    let base = rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(gap(&base, &rect(10.0, 0.0, 10.0, 10.0)), 0.0, "touching");
    assert_eq!(gap(&base, &rect(5.0, 5.0, 10.0, 10.0)), 0.0, "overlapping");
    assert_eq!(gap(&base, &base), 0.0);
    assert_eq!(gap(&base, &rect(14.0, 0.0, 10.0, 10.0)), 4.0, "side by side");
    assert_eq!(gap(&base, &rect(0.0, 17.0, 10.0, 10.0)), 7.0, "stacked");
    assert_eq!(gap(&base, &rect(13.0, 14.0, 10.0, 10.0)), 5.0, "corner: 3-4-5");
    let other = rect(13.0, 14.0, 10.0, 10.0);
    assert_eq!(gap(&base, &other), gap(&other, &base));
    assert_eq!(gap(&base, &rect(f64::NAN, 0.0, 10.0, 10.0)), f64::INFINITY);
}

// Criterion 10
#[test]
fn goo_blur_scales_and_clamps() {
    assert_eq!(goo_blur(1.0), GOO_BLUR);
    assert_eq!(goo_blur(0.0), 0.0);
    assert_eq!(goo_blur(2.0), GOO_BLUR);
    assert_eq!(goo_blur(-1.0), 0.0);
    assert_eq!(goo_blur(f64::NAN), 0.0);
    assert!((goo_blur(0.5) - GOO_BLUR * 0.5).abs() < 1e-12);
}

// Criterion 11
#[test]
fn snap_motion_jumps_at_once() {
    let mut it = placed(a(), b());
    assert!(!it.step(1.0 / 60.0, Motion::Snap));
    assert_eq!(it.rect(), Some(b()));
    assert_eq!(it.stretch(), (1.0, 1.0));
    assert!(it.at_rest());
    assert_eq!(it.shown(), Some(b()));
}

// Criterion 12
#[test]
fn snap_mid_motion_rests_at_the_target() {
    let mut it = placed(a(), b());
    for _ in 0..4 {
        it.step(1.0 / 60.0, Motion::Spring);
    }
    assert!(!it.at_rest());
    it.snap();
    assert!(it.at_rest());
    assert_eq!(it.rect(), Some(b()));
    assert_eq!(it.stretch(), (1.0, 1.0));
    assert!(!it.step(1.0 / 60.0, Motion::Spring));
    assert_eq!(it.rect(), Some(b()));
}

// Criterion 13
#[test]
fn a_bad_dt_changes_nothing() {
    let mut it = placed(a(), b());
    for _ in 0..3 {
        it.step(1.0 / 60.0, Motion::Spring);
    }
    let before = it;
    for dt in [0.0, -0.016, f64::NAN] {
        assert!(it.step(dt, Motion::Spring), "dt {dt} while moving");
        assert_eq!(it, before, "dt {dt}");
    }
    let mut rest = Indicator::new();
    rest.set_target(Some(a()));
    let before = rest;
    assert!(!rest.step(0.0, Motion::Spring));
    assert_eq!(rest, before);
}

// Criterion 14
#[test]
fn no_target_shows_nothing_and_the_next_one_snaps() {
    let mut it = placed(a(), b());
    it.step(1.0 / 60.0, Motion::Spring);
    it.set_target(None);
    assert_eq!(it.rect(), None);
    assert_eq!(it.shown(), None);
    assert_eq!(it.target(), None);
    assert!(it.at_rest());
    assert!(!it.step(1.0 / 60.0, Motion::Spring));
    let c = rect(50.0, 60.0, 70.0, 20.0);
    it.set_target(Some(c));
    assert!(it.at_rest());
    assert_eq!(it.rect(), Some(c));
    assert_eq!(it.stretch(), (1.0, 1.0));
}

// Criterion 15
#[test]
fn retargeting_mid_flight_is_continuous() {
    let mut it = placed(a(), b());
    for _ in 0..5 {
        it.step(1.0 / 60.0, Motion::Spring);
    }
    let before = it.rect().expect("rect");
    let c = rect(100.0, 150.0, 60.0, 40.0);
    it.set_target(Some(c));
    assert_eq!(it.rect(), Some(before));
    assert!(!it.at_rest());
    let mut settled = false;
    for _ in 0..600 {
        if !it.step(1.0 / 60.0, Motion::Spring) {
            settled = true;
            break;
        }
    }
    assert!(settled);
    assert_eq!(it.rect(), Some(c));
}

// Criterion 16
#[test]
fn the_driver_runs_frames_only_while_moving() {
    let mut it = placed(a(), b());
    let mut driver = Driver::new();
    assert!(!driver.pending());
    assert!(driver.wake(&it));
    assert!(driver.pending());
    assert!(!driver.wake(&it), "a frame is already pending");
    let mut now = 1000.0;
    let mut finished = false;
    for _ in 0..300 {
        now += 16.67;
        if !driver.frame(&mut it, now, Motion::Spring) {
            finished = true;
            break;
        }
        assert!(driver.pending());
    }
    assert!(finished, "never came to rest");
    assert!(!driver.pending());
    assert_eq!(it.rect(), Some(b()));
    assert!(!driver.wake(&it));
    assert!(!driver.frame(&mut it, now + 16.67, Motion::Spring));
}

#[test]
fn the_driver_snaps_and_stops() {
    let mut it = placed(a(), b());
    let mut driver = Driver::new();
    assert!(driver.wake(&it));
    assert!(!driver.frame(&mut it, 10.0, Motion::Snap));
    assert!(!driver.pending());
    assert_eq!(it.rect(), Some(b()));

    let it = placed(b(), a());
    let mut driver = Driver::new();
    assert!(driver.wake(&it));
    driver.stop();
    assert!(!driver.pending());
    assert!(driver.wake(&it), "after stop a wake requests a frame again");
}

#[test]
fn the_first_frame_uses_first_frame() {
    let mut expected = placed(a(), b());
    expected.step(FIRST_FRAME, Motion::Spring);
    for first in [1.0e12, -5.0, 0.0, f64::NAN, 16.0] {
        let mut it = placed(a(), b());
        let mut driver = Driver::new();
        assert!(driver.wake(&it));
        assert!(driver.frame(&mut it, first, Motion::Spring));
        assert_eq!(it, expected, "first timestamp {first}");
    }
}

#[test]
fn the_driver_uses_the_timestamp_difference_after_the_first_frame() {
    let mut it = placed(a(), b());
    let mut driver = Driver::new();
    driver.wake(&it);
    driver.frame(&mut it, 100.0, Motion::Spring);
    driver.frame(&mut it, 133.0, Motion::Spring);
    let mut expected = placed(a(), b());
    expected.step(FIRST_FRAME, Motion::Spring);
    expected.step(0.033, Motion::Spring);
    assert_eq!(it, expected);
    // A backwards or repeated timestamp falls back to FIRST_FRAME.
    let mut again = it;
    let mut other = it;
    let mut d1 = driver;
    d1.frame(&mut again, 133.0, Motion::Spring);
    other.step(FIRST_FRAME, Motion::Spring);
    assert_eq!(again, other);
}

#[test]
fn the_gate_is_open_only_with_no_off_condition() {
    assert!(enabled(Conditions::default()));
    let each = [
        Conditions { solid: true, ..Conditions::default() },
        Conditions { reduced_motion: true, ..Conditions::default() },
        Conditions { reduced_transparency: true, ..Conditions::default() },
        Conditions { more_contrast: true, ..Conditions::default() },
        Conditions { forced_colors: true, ..Conditions::default() },
    ];
    for conditions in each {
        assert!(!enabled(conditions), "{conditions:?}");
    }
    assert_eq!(OFF_QUERIES.len(), 4);
}
