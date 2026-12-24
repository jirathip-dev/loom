use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use loom_app::{
    Actions, Axis, Bind, Binds, CameraRig, Input, KeyCode, MouseButton, PadAxis, PadButton,
    RigActions, Source,
};
use loom_procgen::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum OrbitAct {
    PanX,
    PanY,
    DragX,
    DragY,
    Turn,
    Zoom,
}

const ORBIT_STEER: RigActions<OrbitAct> = RigActions {
    pan_x: OrbitAct::PanX,
    pan_y: OrbitAct::PanY,
    turn: OrbitAct::Turn,
    zoom: OrbitAct::Zoom,
};

fn orbit_actions() -> Actions<OrbitAct> {
    let bind = |act, from, scale| (act, Bind { from, scale });
    Actions::new(Binds(vec![
        bind(OrbitAct::PanX, Source::Key(KeyCode::KeyD), 1.0),
        bind(OrbitAct::PanX, Source::Key(KeyCode::KeyA), -1.0),
        bind(OrbitAct::PanY, Source::Key(KeyCode::KeyW), 1.0),
        bind(OrbitAct::PanY, Source::Key(KeyCode::KeyS), -1.0),
        bind(OrbitAct::PanX, Source::Stick(PadAxis::LeftX), 1.0),
        bind(OrbitAct::PanY, Source::Stick(PadAxis::LeftY), 1.0),
        bind(
            OrbitAct::DragX,
            Source::Drag(MouseButton::Left, Axis::X),
            0.01,
        ),
        bind(
            OrbitAct::DragY,
            Source::Drag(MouseButton::Left, Axis::Y),
            0.01,
        ),
        bind(
            OrbitAct::Turn,
            Source::Drag(MouseButton::Middle, Axis::X),
            0.02,
        ),
        bind(OrbitAct::Turn, Source::Stick(PadAxis::RightX), 1.0),
        bind(OrbitAct::Zoom, Source::Wheel, 0.25),
        bind(OrbitAct::Zoom, Source::Pad(PadButton::RightTrigger), 0.5),
    ]))
}

fn step_inputs(actions: &mut Actions<OrbitAct>, inputs: &[Input]) {
    for input in inputs {
        actions.feed(*input);
    }
    actions.step();
}

#[test]
fn manual_orbit_transforms_are_finite_and_zoom_invariant_through_caller() {
    let mut actions = orbit_actions();
    let mut rig = CameraRig {
        focus: Vec2::new(-12.0, 8.5),
        yaw: 0.4,
        zoom: 0.0,
    };
    let map = Terrain::flat((256, 128)).size();

    for wheel in [0.0_f32, 1.6, 1.6, 2.0] {
        step_inputs(&mut actions, &[Input::Wheel(wheel)]);
        rig.drive(&actions, &ORBIT_STEER, 1.0, map);
        let before = rig;
        let auto_eye = rig.eye(3.0, 16.0 / 9.0);
        let auto_deg = rig.tilt().to_degrees();
        assert!((35.0..=70.0).contains(&auto_deg));
        assert_eq!(rig.eye_at_tilt(3.0, 16.0 / 9.0, rig.tilt()), auto_eye);

        for tilt in [
            -1.0_f32,
            0.0,
            20.0_f32.to_radians(),
            89.9_f32.to_radians(),
            FRAC_PI_2,
            PI,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let eye = rig.eye_at_tilt(3.0, 16.0 / 9.0, tilt);
            assert!(eye.view.is_finite() && eye.proj.is_finite());
            assert!((eye.proj * eye.view).is_finite());
            assert_eq!(eye.proj, auto_eye.proj);
            assert_eq!(rig, before);
            let pos = eye.view.inverse().transform_point3(Vec3::ZERO);
            assert!(pos.is_finite());
            let back = pos - Vec3::new(rig.focus.x, 3.0, rig.focus.y);
            assert!((back.length() - rig.distance()).abs() < 1e-2 * rig.distance());
            let elev_deg = (back.y / back.length()).asin().to_degrees();
            assert!((-1e-2..=89.95).contains(&elev_deg));
        }
    }
}

#[test]
fn signed_pan_respects_mouse_and_keyboard_axes_through_caller() {
    let mut actions = orbit_actions();
    let mut rig = CameraRig {
        focus: Vec2::ZERO,
        yaw: FRAC_PI_2,
        zoom: 0.5,
    };
    let bounds = [Vec2::splat(-10.0), Vec2::splat(10.0)];

    step_inputs(
        &mut actions,
        &[
            Input::Mouse(MouseButton::Left, true),
            Input::Moved(50.0, 0.0),
        ],
    );
    let drag = Vec2::new(
        actions.value(OrbitAct::DragX) * 100.0,
        actions.value(OrbitAct::DragY) * 100.0,
    );
    let keys = Vec2::new(actions.value(OrbitAct::PanX), actions.value(OrbitAct::PanY));
    let zoom_before = rig.zoom;
    rig.pan_view(drag, keys, 800.0, 1.0, bounds);
    assert!(rig.focus.x < 0.0 && rig.focus.y.abs() < 1e-3);
    assert_eq!(rig.zoom, zoom_before);

    step_inputs(
        &mut actions,
        &[
            Input::Mouse(MouseButton::Left, false),
            Input::Key(KeyCode::KeyW, true),
        ],
    );
    let keys = Vec2::new(actions.value(OrbitAct::PanX), actions.value(OrbitAct::PanY));
    rig.pan_view(Vec2::ZERO, keys, 800.0, 0.0, bounds);
    assert_eq!(rig.focus.y, -10.0);
}

#[test]
fn signed_pan_clamps_asymmetric_negative_and_degenerate_bounds() {
    let mut actions = orbit_actions();
    let asymmetric = [Vec2::new(-3.0, -1000.0), Vec2::new(0.1, 0.1)];
    let mut edge = CameraRig {
        focus: Vec2::new(-1.0, -1.0),
        yaw: 0.0,
        zoom: 1.0,
    };
    step_inputs(
        &mut actions,
        &[
            Input::Stick(PadAxis::LeftX, 1.0),
            Input::Stick(PadAxis::LeftY, 1.0),
        ],
    );
    let stick = Vec2::new(actions.value(OrbitAct::PanX), actions.value(OrbitAct::PanY));
    edge.pan_view(Vec2::new(-500.0, 500.0), stick, 0.0, f32::NAN, asymmetric);
    assert!(edge.focus.is_finite());
    assert!((asymmetric[0].x..=asymmetric[1].x).contains(&edge.focus.x));
    assert!((asymmetric[0].y..=asymmetric[1].y).contains(&edge.focus.y));

    let negative_only = [Vec2::new(-120.0, -80.0), Vec2::new(-20.0, -10.0)];
    edge.pan_view(Vec2::splat(f32::NAN), Vec2::ZERO, 800.0, 0.5, negative_only);
    assert!(edge.focus.is_finite());
    assert!((negative_only[0].x..=negative_only[1].x).contains(&edge.focus.x));
    assert!((negative_only[0].y..=negative_only[1].y).contains(&edge.focus.y));

    let inverted = [Vec2::splat(10.0), Vec2::splat(-10.0)];
    edge.pan_view(Vec2::ZERO, Vec2::ONE, 800.0, 0.5, inverted);
    assert_eq!(edge.focus, inverted[0]);
}

#[test]
fn yaw_wrap_and_framing_work_through_input_caller() {
    let mut actions = orbit_actions();
    let mut rig = CameraRig {
        focus: Vec2::new(10.0, -15.0),
        yaw: 2.9,
        zoom: 0.3,
    };
    let map = Vec2::splat(500.0);

    step_inputs(
        &mut actions,
        &[
            Input::Mouse(MouseButton::Middle, true),
            Input::Moved(50.0, 0.0),
        ],
    );
    for _ in 0..8 {
        rig.drive(&actions, &ORBIT_STEER, 1.0, map);
        step_inputs(&mut actions, &[Input::Moved(50.0, 0.0)]);
    }
    assert!(rig.yaw > TAU);
    assert!(rig.eye_at_tilt(0.0, 1.5, 0.0).view.is_finite());
    assert!(rig.eye_at_tilt(0.0, 1.5, FRAC_PI_2).view.is_finite());

    let mut framed = rig;
    assert_eq!(
        framed.frame_sphere(Vec3::new(-4.0, 2.0, 6.0), 12.0, 1.0),
        Some(2.0)
    );
    let driven_target = CameraRig {
        yaw: rig.yaw - TAU + 0.1,
        ..framed
    };
    let driven_mid = rig.transition(driven_target, 0.5);
    assert!((driven_mid.yaw - (rig.yaw + 0.05)).abs() < 1e-3);

    let seam_target = CameraRig {
        yaw: -3.1,
        ..framed
    };
    let seam_start = CameraRig {
        yaw: 3.1 + 2.0 * TAU,
        ..rig
    };
    let mid = seam_start.transition(seam_target, 0.5);
    assert!(mid.yaw.cos() < -0.999);
    assert!((mid.yaw - seam_start.yaw).abs() <= PI);
    assert_eq!(seam_start.transition(seam_target, 0.0), seam_start);
    assert_eq!(seam_start.transition(seam_target, 1.0), seam_target);
}
