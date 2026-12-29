use super::*;

mod mutants;

#[test]
fn noise_holds_at_any_finite_place() {
    for far in [2_147_483_648., -2_147_483_648., f32::MAX, f32::MIN] {
        for (x, z) in [(far, 0.), (0., far), (far, far)] {
            let bump = noise(x, z);
            assert!((-0.5..=0.5).contains(&bump), "{bump} at {x}, {z}");
        }
    }
}
