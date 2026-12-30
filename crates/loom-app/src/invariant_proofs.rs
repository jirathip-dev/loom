use glam::{Vec2, Vec3};

use crate::{CameraRig, Pacer};

fn any_rig() -> CameraRig {
    CameraRig {
        focus: Vec2::new(kani::any(), kani::any()),
        yaw: kani::any(),
        zoom: kani::any(),
    }
}

fn same_bits(a: CameraRig, b: CameraRig) -> bool {
    a.focus.x.to_bits() == b.focus.x.to_bits()
        && a.focus.y.to_bits() == b.focus.y.to_bits()
        && a.yaw.to_bits() == b.yaw.to_bits()
        && a.zoom.to_bits() == b.zoom.to_bits()
}

#[kani::proof]
fn transition_endpoints_are_exact() {
    let start = any_rig();
    let end = any_rig();
    let progress: f32 = kani::any();
    kani::assume(progress.is_nan() || progress <= 0.0 || progress >= 1.0);
    let out = start.transition(end, progress);
    if progress.is_nan() || progress <= 0.0 {
        assert!(same_bits(out, start));
    } else {
        assert!(same_bits(out, end));
    }
}

pub(crate) fn centred(yaw: f32, zoom: f32) -> CameraRig {
    CameraRig {
        focus: Vec2::ZERO,
        yaw,
        zoom,
    }
}

#[kani::proof]
fn transition_keeps_zoom_in_unit_interval() {
    let sixteenth = |most: u8| {
        let n: u8 = kani::any();
        kani::assume(n <= most);
        f32::from(n) * 0.0625
    };
    let (a, b) = (sixteenth(16), sixteenth(16));
    let progress = sixteenth(15);
    kani::assume(progress > 0.0);
    let out = centred(f32::NEG_INFINITY, a).transition(centred(f32::INFINITY, b), progress);
    assert!(out.zoom.is_finite() && (0.0..=1.0).contains(&out.zoom));
}

#[kani::proof]
fn transition_holds_yaw_when_arc_overflows() {
    let (start, end) = (centred(kani::any(), 0.0), centred(kani::any(), 1.0));
    kani::assume(start.yaw.is_finite() && end.yaw.is_finite());
    kani::assume(!(end.yaw - start.yaw).is_finite());
    let progress: f32 = kani::any();
    kani::assume(progress > 0.0 && progress < 1.0);
    let out = start.transition(end, progress);
    assert!(out.yaw.to_bits() == start.yaw.to_bits());
}

#[kani::proof]
fn frame_sphere_refuses_invalid_input_without_moving_the_rig() {
    let before = any_rig();
    let mut rig = before;
    let centre = Vec3::new(kani::any(), kani::any(), kani::any());
    let radius: f32 = kani::any();
    let aspect: f32 = kani::any();
    let measures = [radius, aspect];
    kani::assume(!centre.is_finite() || measures.iter().any(|m| !m.is_finite() || *m <= 0.0));
    assert!(rig.frame_sphere(centre, radius, aspect).is_none());
    assert!(same_bits(rig, before));
}

#[kani::proof]
#[kani::unwind(9)]
fn pacer_never_panics_and_caps_its_ticks() {
    let mut pacer = Pacer::new(20);
    let dt: f32 = kani::any();
    let speed: u32 = kani::any();
    let ticks = pacer.add(dt, speed);
    assert!(ticks <= 8);
    if dt.is_nan() || dt <= 0.0 || speed == 0 {
        assert_eq!(ticks, 0);
    }
}
