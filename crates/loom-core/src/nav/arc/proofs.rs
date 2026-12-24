use glam::{Vec2, Vec3};

use super::{Arc, CellPos};

fn any_vec3() -> Vec3 {
    Vec3::new(kani::any(), kani::any(), kani::any())
}

fn world_vec3() -> Vec3 {
    let at = any_vec3();
    kani::assume(at.is_finite() && at.abs().max_element() <= 1.0e6);
    at
}

#[kani::proof]
fn only_a_finite_arc_is_thrown() {
    let arc = Arc {
        from: any_vec3(),
        velocity: any_vec3(),
        gravity: kani::any(),
    };
    let finite = arc.from.is_finite() && arc.velocity.is_finite() && arc.gravity.is_finite();
    assert!(arc.clean().is_some() == finite);
}

#[kani::proof]
fn a_landing_is_timed_and_finite_or_refused() {
    let (time, gravity): (f32, f32) = (kani::any(), kani::any());
    kani::assume(time <= 1.0e6 && gravity.abs() <= 1.0e6);
    let landing = Arc::landing(world_vec3(), world_vec3(), time, gravity);
    let Some(arc) = landing else { return };
    assert!(time > 0.0);
    assert!(arc.clean().is_some() && arc.gravity >= 0.0);
}

#[kani::proof]
fn an_arc_starts_where_it_was_thrown() {
    let arc = Arc {
        from: any_vec3(),
        velocity: any_vec3(),
        gravity: kani::any(),
    };
    kani::assume(arc.clean().is_some());
    assert!(arc.at(0.0) == arc.from);
}

#[kani::proof]
#[kani::unwind(2)]
fn a_flight_refuses_broken_input() {
    let arc = Arc {
        from: any_vec3(),
        velocity: any_vec3(),
        gravity: kani::any(),
    };
    let (time, size): (f32, f32) = (kani::any(), kani::any());
    let timed = time.is_finite() && time >= 0.0;
    let sized = size.is_finite() && size > 0.0;
    kani::assume(arc.clean().is_none() || !timed || !sized);
    let hit = arc.first_hit(time, size, |_: Vec2| 0.0, |_: CellPos| None);
    assert!(hit.is_none());
}
