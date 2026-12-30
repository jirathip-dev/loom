use super::{Camera, Move, Vec3, soft};
use std::f32::consts::PI;

fn any_vec3() -> Vec3 {
    Vec3::new(kani::any(), kani::any(), kani::any())
}

fn any_camera() -> Camera {
    let own = Camera {
        at: any_vec3(),
        target: any_vec3(),
        view: kani::any(),
    };
    kani::assume(own.at.is_finite() && own.target.is_finite());
    kani::assume((0.0..=PI).contains(&own.view));
    own
}

fn sixteenths(most: u8) -> f32 {
    let n: u8 = kani::any();
    kani::assume(n <= most);
    f32::from(n) * 0.0625
}

#[kani::proof]
fn a_camera_goes_all_the_way_and_no_further() {
    let (from, to) = (any_camera(), any_camera());
    let (start, end) = (from.towards(to, 0.0), from.towards(to, 1.0));
    assert!(start == from);
    assert!(end.at == to.at && end.target == to.target);
}

#[kani::proof]
fn a_soft_start_and_stop_is_a_share_that_never_turns_back() {
    let (one, other) = (sixteenths(16), sixteenths(16));
    kani::assume(one <= other);
    let (one, other) = (soft(one), soft(other));
    assert!(0.0 <= one && one <= other && other <= 1.0);
}

#[kani::proof]
fn nothing_has_gone_before_the_start() {
    let gone: f32 = kani::any();
    kani::assume(gone <= 0.0);
    assert!(soft(gone) == 0.0);
}

#[kani::proof]
fn all_of_it_has_gone_after_the_end() {
    let gone: f32 = kani::any();
    kani::assume(gone >= 1.0);
    assert!(soft(gone) == 1.0);
}

fn any_soft(gone: f32) -> f32 {
    let share = kani::any();
    kani::assume((0.0..=1.0).contains(&share));
    kani::assume((gone > 0.0 || share == 0.0) && (gone < 1.0 || share == 1.0));
    share
}

#[kani::proof]
#[kani::stub(super::soft, any_soft)]
fn a_move_is_still_before_it_sets_off_and_once_it_is_there() {
    let way = Move {
        from: Camera::new(Vec3::ZERO, Vec3::NEG_Z),
        to: Camera::new(Vec3::X, Vec3::Z),
        starts: sixteenths(u8::MAX),
        secs: sixteenths(u8::MAX),
    };
    let secs = sixteenths(u8::MAX) * 2.0;
    if secs < way.starts {
        assert!(way.at(secs).at == way.from.at);
    } else if secs >= way.starts + way.secs {
        assert!(way.at(secs).at == way.to.at);
    }
}
