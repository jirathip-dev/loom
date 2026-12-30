use super::{Around, Gait, Solid, Vec2};

fn any_gap(_solid: &Solid, _at: Vec2) -> (f32, Vec2) {
    (kani::any(), Vec2::X)
}

fn any_solid() -> Solid {
    let mut solid = Solid::post(Vec2::ZERO, 0.5, [kani::any(), kani::any()]);
    solid.round = kani::any();
    solid
}

#[kani::proof]
#[kani::unwind(10)]
#[kani::stub(super::Solid::gap, any_gap)]
fn nothing_higher_than_it_can_step_lifts_a_body_off_the_ground() {
    let (height, feet, most): (f32, f32, f32) = (kani::any(), kani::any(), kani::any());
    kani::assume(feet.is_finite() && most.is_finite());
    let (solid, gait) = (any_solid(), Gait::default());
    let around = Around {
        ground: &|_| height,
        water: &|_| None,
        solids: &[solid],
    };
    let floor = around.floor(Vec2::ZERO, feet, most, &gait);
    let level = if height.is_finite() { height } else { feet };
    assert!(floor >= level);
    let step = most.min(feet + gait.step);
    assert!(floor == level || (floor == solid.high && floor <= step && solid.sound()));
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(super::Solid::gap, any_gap)]
fn a_ceiling_is_the_underside_of_something_out_of_step() {
    let feet: f32 = kani::any();
    kani::assume(feet.is_finite());
    let (solid, gait) = (any_solid(), Gait::default());
    let around = Around {
        ground: &|_| 0.0,
        water: &|_| None,
        solids: &[solid],
    };
    let low = around.ceiling(Vec2::ZERO, feet, &gait);
    assert!(low == f32::INFINITY || (low == solid.low && low > feet && solid.sound()));
}
