mod follow;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{DMat4, DVec2, DVec3, Vec2, Vec3};
use loom_app::{Actions, Bind, Binds, CameraRig, Input, PadAxis, PadButton, RigActions, Source};

use crate::cases::Cases;

const CASES: u16 = 400;

fn between(cases: &mut Cases, low: f32, high: f32) -> f32 {
    low + (high - low) * f32::from(cases.below(10_001)) / 10_000.0
}

fn point(cases: &mut Cases, low: f32, high: f32) -> Vec2 {
    Vec2::new(between(cases, low, high), between(cases, low, high))
}

fn any_rig(cases: &mut Cases) -> CameraRig {
    CameraRig {
        focus: point(cases, -50.0, 50.0),
        yaw: between(cases, -9.0, 9.0),
        zoom: between(cases, 0.0, 1.0),
    }
}

fn distance(rig: &CameraRig) -> f64 {
    6.0 * 60.0_f64.powf(rig.zoom.into())
}

fn across_and_up(yaw: f32) -> [DVec2; 2] {
    let (sin, cos) = f64::from(yaw).sin_cos();
    [DVec2::new(sin, -cos), DVec2::new(-cos, -sin)]
}

fn panned(rig: &CameraRig, by: DVec2, [low, high]: [Vec2; 2]) -> DVec2 {
    let [across, up] = across_and_up(rig.yaw);
    let to = rig.focus.as_dvec2() + across * by.x + up * by.y;
    to.max(low.as_dvec2())
        .min(high.as_dvec2().max(low.as_dvec2()))
}

fn near(at: Vec2, want: DVec2, off: f64, case: &str) {
    assert!(
        at.as_dvec2().distance(want) < off,
        "{case}: {at}, not {want}"
    );
}

#[test]
fn a_pan_moves_across_and_up_the_screen_and_stops_at_the_edge() {
    let mut cases = Cases::new(198);
    for case in 0..CASES {
        let start = any_rig(&mut cases);
        let (by, size) = (
            point(&mut cases, -30.0, 30.0),
            point(&mut cases, 20.0, 90.0),
        );
        let mut rig = start;
        rig.pan(by, size);
        let want = panned(&start, by.as_dvec2(), [Vec2::ZERO, size]);
        near(rig.focus, want, 1e-3, &format!("case {case}"));
        assert_eq!((rig.yaw, rig.zoom), (start.yaw, start.zoom));
    }
}

#[test]
fn a_view_pan_keeps_the_ground_under_the_pointer() {
    let mut cases = Cases::new(199);
    let half_view = std::f64::consts::FRAC_PI_8.tan();
    for case in 0..CASES {
        let start = any_rig(&mut cases);
        let drag = point(&mut cases, -40.0, 40.0);
        let keys = point(&mut cases, -0.2, 0.2);
        let pixels = cases.pick(&[0.0, 0.5, 300.0, 1080.0]);
        let tilt = cases.pick(&[0.0, 0.05, 0.6, 1.5, 3.0]);
        let low = point(&mut cases, -200.0, 0.0);
        let bounds = [low, low + point(&mut cases, -40.0, 400.0)];
        let mut rig = start;
        rig.pan_view(drag, keys, pixels, tilt, bounds);
        let away = distance(&start);
        let metres = 2.0 * half_view / f64::from(pixels).max(1.0);
        let lean = f64::from(tilt).min(89.9_f64.to_radians()).sin().max(0.1);
        let by = DVec2::new(
            f64::from(keys.x) - f64::from(drag.x) * metres,
            f64::from(keys.y) + f64::from(drag.y) / lean * metres,
        );
        let want = panned(&start, by * away, bounds);
        let name = format!("case {case}: {drag} and {keys} at {tilt} over {pixels}");
        near(rig.focus, want, 1e-2, &name);
    }
}

#[test]
fn a_pan_by_nothing_known_stays_and_a_lost_focus_goes_to_the_low_edge() {
    let nan = f32::NAN;
    let start = CameraRig {
        focus: Vec2::new(4.0, 90.0),
        yaw: 0.0,
        zoom: 0.0,
    };
    let bounds = [Vec2::new(-3.0, -2.0), Vec2::new(40.0, 50.0)];
    let mut rig = start;
    rig.pan_view(Vec2::splat(nan), Vec2::ZERO, 100.0, 1.0, bounds);
    assert_eq!(rig.focus, Vec2::new(4.0, 50.0));
    let mut lost = CameraRig {
        focus: Vec2::splat(nan),
        ..start
    };
    lost.pan_view(Vec2::ZERO, Vec2::ZERO, 100.0, 1.0, bounds);
    assert_eq!(lost.focus, bounds[0]);
    for bad in [nan, f32::INFINITY] {
        for bounds in [
            [Vec2::splat(-bad), Vec2::ONE],
            [Vec2::ZERO, Vec2::new(1.0, bad)],
        ] {
            let mut rig = start;
            rig.pan_view(Vec2::ONE, Vec2::ONE, 100.0, 1.0, bounds);
            assert_eq!(rig, start, "{bounds:?}");
        }
    }
}

const STEER: RigActions<u8> = RigActions {
    pan_x: 0,
    pan_y: 1,
    turn: 2,
    zoom: 3,
};

fn pushed(levels: [f32; 4]) -> Actions<u8> {
    let pads = [
        PadButton::South,
        PadButton::East,
        PadButton::West,
        PadButton::North,
    ];
    let bind = |(act, pad)| {
        let from = Source::Pad(pad);
        (act, Bind { from, scale: 1.0 })
    };
    let mut actions = Actions::new(Binds((0..).zip(pads).map(bind).collect()));
    for (pad, level) in pads.into_iter().zip(levels) {
        actions.feed(Input::Pad(pad, level));
    }
    actions.feed(Input::Stick(PadAxis::LeftX, 1.0));
    actions.step();
    actions
}

#[test]
fn driving_pans_turns_and_zooms_by_the_seconds_gone() {
    let mut cases = Cases::new(200);
    for case in 0..CASES {
        let start = any_rig(&mut cases);
        let levels = [(); 4].map(|()| between(&mut cases, -1.0, 1.0));
        let (dt, size) = (between(&mut cases, 0.0, 0.4), Vec2::new(60.0, 45.0));
        let mut rig = start;
        rig.drive(&pushed(levels), &STEER, dt, size);
        let [x, y, turn, zoom] = levels.map(f64::from);
        let dt = f64::from(dt);
        let by = DVec2::new(x, y) * distance(&start) * dt;
        let name = format!("case {case}");
        near(
            rig.focus,
            panned(&start, by, [Vec2::ZERO, size]),
            1e-2,
            &name,
        );
        let yaw = f64::from(start.yaw) + turn * dt;
        assert!((f64::from(rig.yaw) - yaw).abs() < 1e-5, "{name}");
        let zoom = (f64::from(start.zoom) + zoom * dt).clamp(0.0, 1.0);
        assert!((f64::from(rig.zoom) - zoom).abs() < 1e-5, "{name}");
    }
}

#[test]
fn the_eye_stands_off_at_its_tilt_and_yaw_and_sees_the_focus_mid_screen() {
    let mut cases = Cases::new(201);
    for case in 0..CASES {
        let rig = any_rig(&mut cases);
        let (height, aspect) = (
            between(&mut cases, -9.0, 9.0),
            between(&mut cases, 0.4, 3.0),
        );
        let tilt = between(&mut cases, 0.0, 1.5);
        let eye = rig.eye_at_tilt(height, aspect, tilt);
        let away = distance(&rig);
        let ([_, up], (sin, cos)) = (across_and_up(rig.yaw), f64::from(tilt).sin_cos());
        let focus = Vec3::new(rig.focus.x, height, rig.focus.y).as_dvec3();
        let back = DVec3::new(-up.x * cos, sin, -up.y * cos);
        let at = eye.view.as_dmat4().inverse().transform_point3(DVec3::ZERO);
        assert!(
            at.distance(focus + back * away) < 1e-3 * away,
            "case {case}"
        );
        let seen: DMat4 = eye.proj.as_dmat4() * eye.view.as_dmat4();
        let mid = seen.project_point3(focus);
        assert!(mid.truncate().length() < 1e-3, "case {case}: {mid}");
        let depth = |metres: f64| seen.project_point3(focus + back * (away - metres * away)).z;
        assert!(depth(1.0 / 50.0).abs() < 1e-3, "case {case}: near");
        assert!((depth(20.0) - 1.0).abs() < 1e-3, "case {case}: far");
        let top = focus + back * away - back * away;
        let up = eye.view.row(1).truncate().as_dvec3() * away * std::f64::consts::FRAC_PI_8.tan();
        let edge = seen.project_point3(top + up);
        assert!((edge.y - 1.0).abs() < 1e-3, "case {case}: {edge}");
        let right = eye.view.row(0).truncate().as_dvec3();
        let wide = away * std::f64::consts::FRAC_PI_8.tan() * f64::from(aspect);
        let edge = seen.project_point3(top + right * wide);
        assert!((edge.x - 1.0).abs() < 1e-3, "case {case}: {edge}");
    }
}

#[test]
fn a_transition_eases_every_part_by_one_smooth_step() {
    let mut cases = Cases::new(202);
    for case in 0..CASES {
        let (from, to) = (any_rig(&mut cases), any_rig(&mut cases));
        let progress = between(&mut cases, 0.0, 1.0);
        let at = from.transition(to, progress);
        let t = f64::from(progress);
        let share = 3.0 * t.powi(2) - 2.0 * t.powi(3);
        let eased = |a: f32, b: f64| f64::from(a) + (b - f64::from(a)) * share;
        let whole = std::f64::consts::TAU;
        let arc = f64::from(to.yaw) - f64::from(from.yaw);
        let arc = arc - (arc / whole).round() * whole;
        let near = |got: f32, want: f64| (f64::from(got) - want).abs() < 1e-4;
        assert!(near(at.focus.x, eased(from.focus.x, to.focus.x.into())));
        assert!(near(at.focus.y, eased(from.focus.y, to.focus.y.into())));
        assert!(
            near(at.zoom, eased(from.zoom, to.zoom.into())),
            "case {case}"
        );
        let yaw = eased(from.yaw, f64::from(from.yaw) + arc);
        assert!(
            near(at.yaw, yaw) || progress >= 1.0,
            "case {case}: {}",
            at.yaw
        );
    }
}

fn just_fits() -> (f32, f32) {
    let tan = std::f32::consts::FRAC_PI_8.tan();
    let sine = |aspect: f32| (tan * aspect).atan().sin();
    (1..=100_u8)
        .map(|n| f32::from(n) / 100.0)
        .find_map(|aspect| {
            let near = sine(aspect) * 360.0;
            let radii = [near.next_down(), near, near.next_up()];
            let exact = radii
                .into_iter()
                .find(|r| (r / sine(aspect)).to_bits() == 360.0_f32.to_bits());
            exact.map(|radius| (aspect, radius))
        })
        .unwrap()
}

#[test]
fn a_sphere_is_framed_up_to_the_farthest_distance_itself() {
    let (aspect, radius) = just_fits();
    let mut rig = CameraRig {
        focus: Vec2::ONE,
        yaw: 0.0,
        zoom: 0.0,
    };
    assert_eq!(rig.frame_sphere(Vec3::Y, radius, aspect), Some(1.0));
    let more = radius * 1.000_01;
    assert_eq!(rig.frame_sphere(Vec3::Y, more, aspect), None);
}

#[test]
fn a_tilt_runs_from_35_to_70_degrees_with_the_zoom_or_is_held_under_the_zenith() {
    let mut rig = CameraRig {
        focus: Vec2::new(-12.0, 8.5),
        yaw: 0.4,
        zoom: 0.5,
    };
    for (by, degrees) in [(5.0, 70.0), (-5.0, 35.0), (0.4, 49.0)] {
        rig.zoom(by);
        assert!((rig.tilt().to_degrees() - degrees).abs() < 1e-4);
        assert_eq!(rig.eye(3.0, 1.5), rig.eye_at_tilt(3.0, 1.5, rig.tilt()));
    }
    let most = 89.9_f32.to_radians();
    let level = [-1.0, f32::NAN, f32::NEG_INFINITY].map(|tilt| (tilt, 0.0));
    let steep = [FRAC_PI_2, PI, f32::INFINITY].map(|tilt| (tilt, most));
    for (tilt, held) in level.into_iter().chain(steep) {
        let eye = rig.eye_at_tilt(3.0, 1.5, tilt);
        assert!((eye.proj * eye.view).is_finite());
        assert_eq!(eye, rig.eye_at_tilt(3.0, 1.5, held), "{tilt}");
    }
}

#[test]
fn a_framed_sphere_touches_the_edge_of_the_view_and_never_crosses_it() {
    let mut cases = Cases::new(203);
    for case in 0..CASES {
        let start = any_rig(&mut cases);
        let centre = point(&mut cases, -20.0, 20.0).extend(between(&mut cases, -5.0, 5.0));
        let (radius, aspect) = (
            between(&mut cases, 0.01, 60.0),
            between(&mut cases, 0.5, 2.5),
        );
        let mut rig = start;
        assert_eq!(rig.frame_sphere(centre, radius, aspect), Some(centre.y));
        assert_eq!(
            (rig.focus, rig.yaw),
            (Vec2::new(centre.x, centre.z), start.yaw)
        );
        let slope = std::f64::consts::FRAC_PI_8.tan() * f64::from(aspect).min(1.0);
        let touching = f64::from(radius) / slope.atan().sin();
        let away = touching.max(6.0);
        assert!((distance(&rig) - away).abs() < 1e-3 * away, "case {case}");
    }
}

#[test]
fn a_sphere_that_does_not_fit_or_is_no_sphere_leaves_the_rig_alone() {
    let start = any_rig(&mut Cases::new(204));
    let wrong = [0.0, -0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let sizes = wrong.iter().flat_map(|n| [(*n, 1.0), (5.0, *n)]);
    let unfit = [(140.0, 1.0), (80.0, 0.5), (1.0, 1e-6), (1e-39, 1e-40)];
    let spheres = sizes.chain(unfit).map(|(r, aspect)| (Vec3::Y, r, aspect));
    let lost = wrong[3..].iter().map(|n| (Vec3::Y * *n, 5.0, 1.0));
    for (centre, radius, aspect) in spheres.chain(lost) {
        let mut rig = start;
        assert_eq!(rig.frame_sphere(centre, radius, aspect), None);
        assert_eq!(rig, start, "{centre} by {radius} at {aspect}");
    }
}

#[test]
fn a_transition_is_its_ends_outside_and_turns_the_short_way_from_any_yaw() {
    let mut cases = Cases::new(205);
    let (from, to) = (any_rig(&mut cases), any_rig(&mut cases));
    for before in [-1.0, 0.0, f32::NAN, f32::NEG_INFINITY] {
        assert_eq!(from.transition(to, before), from);
    }
    for after in [1.0, 2.5, f32::INFINITY] {
        assert_eq!(from.transition(to, after), to);
    }
    let turned = |yaw| CameraRig { yaw, ..from };
    let seam = turned(3.1 + 4.0 * TAU).transition(turned(-3.1), 0.5);
    assert!((seam.yaw - 9.0 * PI).abs() < 1e-3, "{}", seam.yaw);
    let huge = turned(-f32::MAX).transition(turned(f32::MAX), 0.5);
    assert_eq!(huge.yaw, -f32::MAX, "an arc past every number is no turn");
}
