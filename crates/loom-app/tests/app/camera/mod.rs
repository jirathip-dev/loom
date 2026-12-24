mod follow;
mod framing;
mod orbit;

use glam::{Vec2, Vec3};
use loom_app::{
    Actions, Axis, Bind, Binds, CameraRig, Input, KeyCode, MouseButton, PadAxis, PadButton,
    RigActions, Source,
};
use loom_procgen::Terrain;

const MAP: (u32, u32) = (256, 128);

fn rig(zoom: f32) -> CameraRig {
    CameraRig {
        focus: Vec2::new(100.0, 60.0),
        yaw: 0.0,
        zoom,
    }
}

fn degrees(rig: &CameraRig) -> f32 {
    rig.tilt().to_degrees()
}

#[test]
fn tilt_is_35_degrees_at_zoom_0_and_70_at_zoom_1() {
    assert!((degrees(&rig(0.0)) - 35.0).abs() < 1e-4);
    assert!((degrees(&rig(1.0)) - 70.0).abs() < 1e-4);
    let mut zoomed = rig(0.0);
    zoomed.zoom(5.0);
    assert!((degrees(&zoomed) - 70.0).abs() < 1e-4);
    zoomed.zoom(-5.0);
    assert!((degrees(&zoomed) - 35.0).abs() < 1e-4);
}

#[test]
fn yaw_turns_without_a_limit() {
    let mut turned = rig(0.5);
    for _ in 0..10 {
        turned.turn(1.0);
    }
    assert!((turned.yaw - 10.0).abs() < 1e-4);
    turned.turn(-25.0);
    assert!((turned.yaw + 15.0).abs() < 1e-4);
}

#[test]
fn the_focus_is_kept_inside_the_map() {
    let ground = Terrain::flat(MAP);
    for yaw in [0.0, 1.0, 2.5, -2.0] {
        for by in [
            Vec2::new(1e4, 0.0),
            Vec2::new(-1e4, 0.0),
            Vec2::new(0.0, 1e4),
            Vec2::new(3e3, -1e4),
        ] {
            let mut panned = rig(0.0);
            panned.turn(yaw);
            panned.pan(by, ground.size());
            assert!(
                ground.inside(panned.focus),
                "{yaw} {by} -> {}",
                panned.focus
            );
        }
    }
    let mut inside = rig(0.0);
    inside.pan(Vec2::new(3.0, 0.0), ground.size());
    assert!((inside.focus.distance(rig(0.0).focus) - 3.0).abs() < 1e-3);
}

#[test]
fn zoom_takes_the_eye_from_6_to_360_metres_at_the_tilt() {
    let ground = Terrain::flat(MAP);
    for zoom in [0.0, 0.5, 1.0] {
        let at = rig(zoom);
        let height = ground.height(at.focus);
        let eye = at
            .eye(height, 16.0 / 9.0)
            .view
            .inverse()
            .transform_point3(Vec3::ZERO);
        let target = Vec3::new(at.focus.x, height, at.focus.y);
        let back = eye - target;
        assert!((back.length() - at.distance()).abs() < 1e-2 * at.distance());
        assert!(((back.y / back.length()).asin() - at.tilt()).abs() < 1e-3);
    }
    assert!((rig(0.0).distance() - 6.0).abs() < 1e-4);
    assert!((rig(1.0).distance() - 360.0).abs() < 1e-2);
    assert!(rig(0.3).distance() < rig(0.6).distance());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    PanX,
    PanY,
    Turn,
    Zoom,
}

const STEER: RigActions<Act> = RigActions {
    pan_x: Act::PanX,
    pan_y: Act::PanY,
    turn: Act::Turn,
    zoom: Act::Zoom,
};

fn bind(action: Act, from: Source, scale: f32) -> (Act, Bind) {
    (action, Bind { from, scale })
}

fn actions() -> Actions<Act> {
    Actions::new(Binds(vec![
        bind(Act::PanX, Source::Key(KeyCode::KeyD), 1.0),
        bind(Act::PanY, Source::Key(KeyCode::KeyW), 1.0),
        bind(Act::Turn, Source::Drag(MouseButton::Middle, Axis::X), 0.01),
        bind(Act::Zoom, Source::Wheel, 1.0),
        bind(Act::PanX, Source::Stick(PadAxis::LeftX), 1.0),
        bind(Act::PanY, Source::Stick(PadAxis::LeftY), 1.0),
        bind(Act::Turn, Source::Stick(PadAxis::RightX), 1.0),
        bind(Act::Zoom, Source::Pad(PadButton::RightTrigger), 1.0),
    ]))
}

fn driven(inputs: &[Input]) -> CameraRig {
    let mut actions = actions();
    for input in inputs {
        actions.feed(*input);
    }
    actions.step();
    let mut at = rig(0.5);
    at.drive(&actions, &STEER, 0.5, Terrain::flat(MAP).size());
    at
}

fn steers_from(pan: &[Input], turn: &[Input], zoom: &[Input]) {
    let start = rig(0.5);
    let panned = driven(pan);
    assert!((panned.focus.distance(start.focus) - start.distance() * 0.5).abs() < 1e-2);
    assert_eq!((panned.yaw, panned.zoom), (start.yaw, start.zoom));
    let turned = driven(turn);
    assert!(turned.yaw > start.yaw);
    assert_eq!((turned.focus, turned.zoom), (start.focus, start.zoom));
    let zoomed = driven(zoom);
    assert!((zoomed.zoom - 1.0).abs() < 1e-6);
    assert!(degrees(&zoomed) > degrees(&start));
    assert_eq!((zoomed.focus, zoomed.yaw), (start.focus, start.yaw));
    assert_eq!(driven(&[]), start);
}

#[test]
fn mouse_and_keyboard_steer_the_rig() {
    steers_from(
        &[Input::Key(KeyCode::KeyD, true)],
        &[
            Input::Mouse(MouseButton::Middle, true),
            Input::Moved(40.0, 0.0),
        ],
        &[Input::Wheel(3.0)],
    );
}

#[test]
fn a_gamepad_steers_the_rig() {
    steers_from(
        &[Input::Stick(PadAxis::LeftX, 1.0)],
        &[Input::Stick(PadAxis::RightX, 0.8)],
        &[Input::Pad(PadButton::RightTrigger, 1.0)],
    );
}
