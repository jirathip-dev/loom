use glam::Vec3;

use super::{Dice, Emitter, over_life, small};

#[kani::proof]
fn a_roll_is_from_minus_one_to_below_one() {
    let mut dice = Dice(kani::any());
    assert!((-1.0..1.0).contains(&dice.signed()));
}

#[kani::proof]
#[kani::unwind(2)]
fn an_emitter_nowhere_or_before_its_start_has_no_particles() {
    let emitter = Emitter {
        seed: kani::any(),
        at: Vec3::new(kani::any(), kani::any(), kani::any()),
        time: kani::any(),
        count: kani::any(),
        ..Emitter::default()
    };
    kani::assume(!emitter.at.is_finite() || !emitter.time.is_finite() || emitter.time < 0.0);
    assert!(emitter.particles().is_empty());
}

#[kani::proof]
#[kani::unwind(4)]
fn a_value_over_life_starts_and_turns_on_its_keys() {
    let keys: [[f32; 1]; 3] = kani::any();
    kani::assume(keys.iter().all(|[key]| key.abs() <= 1.0e6));
    assert!(over_life(keys, 0.0) == keys[0]);
    assert!(over_life(keys, 0.5) == keys[1]);
}

#[kani::proof]
#[kani::unwind(4)]
fn a_faded_alpha_stays_an_alpha() {
    let alpha = || [f32::from(kani::any::<u8>()) * 0.003_906_25];
    let share = f32::from(kani::any::<u8>()) * 0.003_906_25;
    let [mixed] = over_life([alpha(), alpha(), alpha()], share);
    assert!((0.0..=1.0).contains(&mixed));
}

#[kani::proof]
fn particle_numbers_keep_their_order() {
    let (few, many): (u32, u32) = (kani::any(), kani::any());
    kani::assume(few <= many);
    assert!(small(few) <= small(many));
}
