use super::CASCADES;
use glam::Mat4;

const DRIFT: f32 = 0.02;

#[derive(Default)]
pub(super) struct Turns {
    pub(super) on: bool,
    drawn: Option<[Mat4; CASCADES]>,
    at: usize,
}

impl Turns {
    pub(super) fn next(&self, cascades: &mut [Mat4; CASCADES]) -> [bool; CASCADES] {
        let mut fresh = [true; CASCADES];
        let Some(drawn) = self.drawn.filter(|_| self.on) else {
            return fresh;
        };
        let mut still = true;
        let each = cascades.iter_mut().zip(drawn).zip(&mut fresh);
        for (at, ((cascade, drawn), fresh)) in each.enumerate() {
            let moved = drawn * cascade.inverse();
            still &= moved.abs_diff_eq(Mat4::IDENTITY, DRIFT);
            if still && at != 0 && at != self.at {
                *cascade = drawn;
                *fresh = false;
            }
        }
        fresh
    }

    pub(super) fn forget(&mut self) {
        *self = Self {
            on: self.on,
            ..Self::default()
        };
    }

    pub(super) fn submitted(&mut self, drawn: Option<[Mat4; CASCADES]>) {
        self.drawn = drawn;
        self.at = self.at % (CASCADES - 1) + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{CASCADES, DRIFT, Turns};
    use glam::{Mat4, Vec3};
    use proptest::collection::vec;
    use proptest::prelude::*;

    fn cascades(at: f32) -> [Mat4; CASCADES] {
        [8.0, 30.0, 90.0].map(|side: f32| {
            Mat4::from_scale(Vec3::splat(1.0 / side)) * Mat4::from_translation(Vec3::X * at)
        })
    }

    proptest! {
        #[test]
        fn prop_a_shadow_that_is_not_drawn_again_is_a_near_and_a_recent_one(
            on in any::<bool>(),
            frames in vec((prop_oneof![3 => Just(0.0), 2 => -0.3..0.3_f32, 1 => -40.0..40.0_f32], 0..12_u8), 1..40),
        ) {
            let mut turns = Turns { on, ..Turns::default() };
            let (mut at, mut ages, mut shown) = (0.0, [0; CASCADES], None);
            for (by, event) in frames {
                at += by;
                if event == 0 {
                    turns.forget();
                    shown = None;
                }
                let wanted = cascades(at);
                let mut drawn = wanted;
                let fresh = turns.next(&mut drawn);
                prop_assert!(fresh[0], "the nearest is drawn each frame");
                for nth in 0..CASCADES {
                    if fresh[nth] {
                        prop_assert_eq!(drawn[nth], wanted[nth]);
                        ages[nth] = 0;
                    } else {
                        prop_assert!(on);
                        let before: Option<[Mat4; CASCADES]> = shown;
                        prop_assert_eq!(Some(drawn[nth]), before.map(|own| own[nth]));
                        let off = drawn[nth] * wanted[nth].inverse();
                        prop_assert!(off.abs_diff_eq(Mat4::IDENTITY, DRIFT));
                        ages[nth] += 1;
                        prop_assert!(ages[nth] < CASCADES - 1, "cascade {nth} waits for {}", ages[nth]);
                    }
                }
                turns.submitted(Some(drawn));
                shown = Some(drawn);
            }
        }
    }
}
