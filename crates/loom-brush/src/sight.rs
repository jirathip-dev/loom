use glam::Vec4;
use loom_render::{Eye, Vec3};

const SPECK: f32 = 0.004;
const FARTHEST: f32 = 300.0;
const LEVEL: f32 = 1e-3;
const ENDLESS: f32 = 1e5;
const ROUNDING: f32 = 1e-3;

type Spot = (f64, f64);

/// What a camera shows, and what throws a shadow into it.
pub struct Sight {
    from: Vec3,
    sides: [Vec4; 6],
    sun: Vec3,
    ground: f32,
}

impl Sight {
    /// What `eye` shows while the sun stands towards `sun`, of any length: straight up for one of none, as the renderer has it. `ground` is the lowest height at which anything in the scene takes a shadow; `f32::NEG_INFINITY` when nobody knows it, which keeps more.
    #[must_use]
    pub fn new(eye: Eye, sun: Vec3, ground: f32) -> Self {
        let all = (eye.proj * eye.view).transpose();
        let (x, y, z, w) = (all.x_axis, all.y_axis, all.z_axis, all.w_axis);
        let sides = [w + x, w - x, w + y, w - y, z, w - z];
        Self {
            from: eye.view.inverse().transform_point3(Vec3::ZERO),
            sides: sides.map(|side| side / side.truncate().length().max(1e-6)),
            sun: sun.normalize_or(Vec3::Y),
            ground,
        }
    }

    /// Whether something with its foot here, `reach` wide and `tall` high, shows or throws a shadow into view. What is too small or too far does not. A shadow ends at the ground, or at the foot of what stands lower, and goes on out of any view when the sun is level or lower.
    #[must_use]
    pub fn covers(&self, foot: Vec3, reach: f32, tall: f32) -> bool {
        let top = foot + Vec3::Y * tall;
        let nearest = self.from.y.min(foot.y.max(top.y)).max(foot.y.min(top.y));
        let far = self.from.distance(foot.with_y(nearest));
        let large = reach.max(tall.abs() * 0.5) > SPECK * far;
        large && far < FARTHEST && self.sweeps(foot, top, reach)
    }

    fn sweeps(&self, foot: Vec3, top: Vec3, reach: f32) -> bool {
        let floor = self.ground.min(foot.y).min(top.y);
        let long = |from: Vec3| {
            if self.sun.y > LEVEL {
                ((from.y - floor) / self.sun.y).min(ENDLESS)
            } else {
                ENDLESS
            }
        };
        let (tall, slack) = (f64::from(top.y - foot.y), reach.max(0.1) + ROUNDING);
        let sheet = vec![
            (0., 0.),
            (tall, 0.),
            (tall, f64::from(long(top))),
            (0., f64::from(long(foot))),
        ];
        let left = self.sides.iter().fold(sheet, |sheet, side| {
            let start = f64::from(side.dot(foot.extend(1.)) + slack);
            let rise = f64::from(side.y);
            let along = f64::from(side.truncate().dot(self.sun));
            within(&sheet, |(up, on)| start + rise * up - along * on)
        });
        !left.is_empty()
    }
}

fn within(sheet: &[Spot], depth: impl Fn(Spot) -> f64) -> Vec<Spot> {
    let mut kept = Vec::with_capacity(sheet.len() + 1);
    let turned = sheet.iter().cycle().skip(1);
    for (&one, &next) in sheet.iter().zip(turned) {
        let (here, there) = (depth(one), depth(next));
        if here >= 0. {
            kept.push(one);
        }
        if (here >= 0.) != (there >= 0.) {
            let part = here / (here - there);
            let between = |from: f64, to: f64| from + (to - from) * part;
            kept.push((between(one.0, next.0), between(one.1, next.1)));
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::{proj::directx, view::look_at_mat4};

    fn eye() -> Eye {
        Eye {
            view: look_at_mat4(Vec3::new(0., 10., 10.), Vec3::ZERO, Vec3::Y),
            proj: directx::perspective(0.6, 1.5, 0.1, 100.),
        }
    }

    const GROUND: f32 = -1.;

    const FLAT: Eye = Eye {
        view: glam::Mat4::IDENTITY,
        proj: glam::Mat4::IDENTITY,
    };

    #[test]
    fn a_low_sun_throws_its_long_shadows_into_view() {
        let (left, right) = (Vec3::new(-30., 0., 0.), Vec3::new(30., 0., 0.));
        for sun in [[-10., 1., 0.], [-1., 0., 0.], [-10., -1., 0.]] {
            let sun = Vec3::from_array(sun);
            for sun in [sun, sun.normalize(), sun * 0.01] {
                let sight = Sight::new(eye(), sun, GROUND);
                assert!(sight.covers(left, 0.5, 3.), "{sun}");
                assert!(!sight.covers(right, 0.5, 3.), "{sun}");
            }
        }
        let high = Sight::new(eye(), Vec3::new(-1., 1., 0.), GROUND);
        assert!(!high.covers(left, 0.5, 3.), "it ends short of the view");
    }

    #[test]
    fn an_endless_shadow_that_runs_beside_the_view_never_enters_it() {
        for turn in 0..16_u8 {
            let turn = glam::Quat::from_rotation_y(f32::from(turn) * 0.39);
            let eye = Eye {
                view: look_at_mat4(turn * Vec3::new(0., 10., 10.), Vec3::ZERO, Vec3::Y),
                ..eye()
            };
            for sun in [Vec3::X, -Vec3::X] {
                let sight = Sight::new(eye, turn * sun, GROUND);
                let covers = |at: Vec3| sight.covers(turn * at, 0.5, 1.);
                assert!(!covers(Vec3::new(0., 0., 30.)), "behind, {turn} {sun}");
                assert!(!covers(Vec3::new(0., 0., -40.)), "beyond, {turn} {sun}");
                assert!(covers(sun * 30.), "it crosses the view, {turn} {sun}");
                assert!(!covers(sun * -30.), "it runs away, {turn} {sun}");
            }
        }
        let sight = Sight::new(FLAT, Vec3::X, GROUND);
        assert!(!sight.covers(Vec3::new(0., 10., 0.5), 0.5, 1.));
    }

    #[test]
    fn an_endless_shadow_that_leans_ever_so_little_into_view_is_kept() {
        for turn in 0..16_u8 {
            let turn = glam::Quat::from_rotation_z(f32::from(turn) * 0.39);
            let eye = Eye {
                view: glam::Mat4::from_quat(turn.inverse()),
                ..FLAT
            };
            for lean in [8e-7, 1e-5, 1e-3] {
                let covers = |x, sun| {
                    let level = Vec3::new(sun, 0., 1.);
                    Sight::new(eye, turn * level, GROUND).covers(
                        turn * Vec3::new(x, 0., 40.),
                        0.25,
                        0.,
                    )
                };
                assert!(covers(1.25 + lean * 12., lean), "right, {turn} {lean}");
                assert!(covers(-1.25 - lean * 12., -lean), "left, {turn} {lean}");
                assert!(!covers(1.3, -lean), "it leans away, {turn} {lean}");
            }
        }
        let sight = Sight::new(FLAT, Vec3::new(0.000_000_8, 0., 1.), GROUND);
        assert!(sight.covers(Vec3::new(1.250_01, 0., 40.), 0.25, 1.));
    }

    #[test]
    fn what_lies_before_or_beyond_the_depth_a_camera_shows_is_left_out() {
        let noon = Sight::new(FLAT, Vec3::Y, GROUND);
        let at = |z: f32| Vec3::new(0., 0., z);
        for (z, seen) in [(10., false), (1.4, true), (0.5, true), (-0.4, true)] {
            assert_eq!(noon.covers(at(z), 0.5, 0.5), seen, "{z}");
            assert_eq!(FLAT.sees(at(z), 0.5), seen, "{z}");
        }
        assert!(!noon.covers(at(-10.), 0.5, 0.5));
        let (behind, beyond) = (Vec3::new(0., 0., -1.), Vec3::Z);
        for (z, sun) in [(-3., behind), (3., beyond)] {
            for sun in [sun + Vec3::Y * 0.3, sun] {
                let covers = |sun| Sight::new(FLAT, sun, GROUND).covers(at(z), 0.5, 0.5);
                assert!(covers(sun), "its shadow falls into view, {z}");
                assert!(!covers(sun * Vec3::new(1., 1., -1.)), "and away, {z}");
            }
        }
    }

    #[test]
    fn a_shadow_that_falls_from_on_high_is_followed_to_the_ground() {
        let sight = Sight::new(eye(), Vec3::new(-1., 1., 0.), GROUND);
        assert!(sight.covers(Vec3::new(-20., 20., 0.), 0.5, 0.5));
        assert!(sight.covers(Vec3::new(-20., 19., 0.), 0.5, 40.));
        let noon = Sight::new(eye(), Vec3::ZERO, GROUND);
        assert!(noon.covers(Vec3::new(0., 30., 0.), 0.5, 0.5));
        assert!(!noon.covers(Vec3::new(-20., 20., 0.), 0.5, 0.5));
    }

    #[test]
    fn only_what_shows_or_throws_a_shadow_into_view_is_drawn() {
        let sight = Sight::new(eye(), Vec3::new(-1., 1., 0.).normalize(), GROUND);
        assert!(sight.covers(Vec3::ZERO, 0.3, 0.3));
        assert!(!sight.covers(Vec3::new(0., 0., -30.), 0.3, 0.3));
        assert!(!sight.covers(Vec3::new(0., 0., 12.), 0.3, 0.3));
        let (left, right) = (Vec3::new(-10., 0., 0.), Vec3::new(10., 0., 0.));
        assert!(sight.covers(left, 0.5, 6.), "its shadow falls to the right");
        assert!(!sight.covers(right, 0.5, 6.));
        assert!(!sight.covers(left, 0.5, 0.5));
    }

    #[test]
    fn a_shadow_goes_down_to_the_lowest_ground_there_is() {
        let pit = Eye {
            view: glam::Mat4::from_translation(Vec3::Y * 5.),
            ..FLAT
        };
        let covers =
            |ground, foot| Sight::new(pit, Vec3::new(1., 1., 0.), ground).covers(foot, 0.1, 1.);
        let caster = Vec3::new(6., 0., 0.5);
        for ground in [-5., -40., f32::NEG_INFINITY] {
            assert!(covers(ground, caster), "{ground}");
            assert!(!covers(ground, caster * Vec3::new(-1., 1., 1.)), "{ground}");
        }
        assert!(!covers(-1., caster), "it lands above the view");
        assert!(covers(-1., Vec3::new(0., -5., 0.5)), "it stands in a pit");
        let level = Sight::new(FLAT, Vec3::X, f32::NEG_INFINITY);
        assert!(level.covers(Vec3::new(9., 0., 0.5), 0.5, 1.));
    }

    #[test]
    fn a_thing_is_as_large_as_the_longer_of_its_sides() {
        let ahead = Eye {
            view: glam::Mat4::IDENTITY,
            ..eye()
        };
        let sight = Sight::new(ahead, Vec3::Y, GROUND);
        let foot = Vec3::new(0., 0., -50.);
        assert!(sight.covers(foot, 0.1, 8.), "a post");
        assert!(sight.covers(foot + Vec3::Y * 8., 0.1, -8.), "it hangs");
        assert!(sight.covers(foot, 0.3, 0.1), "a plate");
        assert!(!sight.covers(foot, 0.1, 0.3), "a speck");
        let mast = Vec3::new(0., -400., -20.);
        assert!(sight.covers(mast, 0.5, 400.), "its top is near");
        assert!(!sight.covers(mast, 0.5, 90.), "all of it is far");
    }

    #[test]
    fn a_shadow_that_passes_each_side_at_another_time_never_enters_the_view() {
        for turn in 0..16_u8 {
            let turn = glam::Quat::from_rotation_z(f32::from(turn) * 0.39);
            let eye = Eye {
                view: glam::Mat4::from_quat(turn.inverse()),
                ..FLAT
            };
            let sight = Sight::new(eye, turn * Vec3::new(1., 0., 1.), GROUND);
            let covers = |x| sight.covers(turn * Vec3::new(x, 0., 40.), 0.5, 0.);
            assert!(!covers(10.), "it passes on the left, {turn}");
            assert!(covers(40.), "it goes through, {turn}");
            assert!(!covers(70.), "it passes on the right, {turn}");
        }
    }

    #[test]
    fn whatever_has_a_part_or_a_shadow_in_view_is_kept() {
        let (eye, mut kept) = (eye(), 0);
        let suns = [[-1., 1., 0.3], [0.4, 0.2, -1.], [1., 0., 0.2], [0., 1., 0.]];
        let shown = |at: Vec3| {
            let clip = eye.proj * eye.view * at.extend(1.);
            clip.truncate().truncate().abs().max_element() < clip.w
                && (0. ..clip.w).contains(&clip.z)
        };
        for (sun, spot) in suns
            .iter()
            .flat_map(|sun| (0..400_u16).map(move |spot| (sun, spot)))
        {
            let sun = Vec3::from_array(*sun).normalize();
            let foot = Vec3::new(f32::from(spot % 20), 0., f32::from(spot / 20)) * 4.
                - Vec3::new(38., 3., 38.);
            let shadow = |part: u8, step: u8| {
                let at = foot + Vec3::Y * f32::from(part) - sun * f32::from(step) * 0.5;
                at.y >= -6. && shown(at)
            };
            if (0..=4).any(|part| (0..200).any(|step| shadow(part, step))) {
                assert!(
                    Sight::new(eye, sun, -6.).covers(foot, 0.4, 4.),
                    "{foot} {sun}"
                );
                kept += 1;
            }
        }
        assert!(kept > 100, "{kept}");
    }

    #[test]
    fn a_thing_at_the_very_edge_of_what_counts_is_left_out() {
        let wide = Eye {
            proj: glam::Mat4::from_scale(Vec3::splat(0.001)),
            ..FLAT
        };
        let noon = Sight::new(wide, Vec3::Y, GROUND);
        let covers = |far, reach| noon.covers(Vec3::Z * far, reach, 0.);
        assert!(!covers(FARTHEST, 9.) && covers(FARTHEST.next_down(), 9.));
        let least = SPECK * 250.;
        assert!(!covers(250., least) && covers(250., least.next_up()));
        let low = |up: f32| {
            let mut sight = Sight::new(FLAT, Vec3::X, -0.1);
            sight.sun = Vec3::new(-1., up, 0.);
            sight.covers(Vec3::new(-200., 0., 0.5), 0.9, 0.)
        };
        assert!(low(LEVEL), "as good as level: its shadow never ends");
        assert!(!low(LEVEL.next_up()), "it ends half-way");
    }

    proptest::proptest! {
        #[test]
        fn prop_whatever_shows_or_shades_a_place_in_view_is_kept(
            (seen, away) in ([-0.95..0.95_f32, -0.95..0.95_f32], 1.0..90.0_f32),
            (turn, up) in (0.0..6.3_f32, 0.0..30.0_f32),
            (bearing, height) in (0.0..6.3_f32, -0.2..1.5_f32),
            (along, below) in (proptest::prop_oneof![proptest::strategy::Just(0.0), 0.0..60.0_f32], 0.0..5.0_f32),
            (reach, tall, share) in (0.3..3.0_f32, 0.0..12.0_f32, 0.0..=1.0_f32),
            (aside, off) in (0.0..6.3_f32, 0.0..=1.0_f32),
        ) {
            let from = Vec3::new(turn.cos() * 12., up, turn.sin() * 12.);
            let eye = Eye {
                view: look_at_mat4(from, Vec3::ZERO, Vec3::Y),
                ..eye()
            };
            let near = eye.proj.inverse().project_point3(Vec3::new(seen[0], seen[1], 0.5));
            let place = eye.view.inverse().transform_point3(near * (away / -near.z));
            let sun = Vec3::new(bearing.cos(), height, bearing.sin()).normalize();
            let caster = place + sun * along;
            let sideways = Vec3::new(aside.cos(), 0., aside.sin()) * (reach * off);
            let foot = caster - Vec3::Y * (tall * share) + sideways;
            let ground = place.y - below;
            let far = foot.distance(from);
            proptest::prop_assume!(far < 280. && reach.max(tall * 0.5) > SPECK * 1.01 * far);
            let sight = Sight::new(eye, sun, ground);
            proptest::prop_assert!(sight.covers(foot, reach, tall), "{foot} shades {place}");
            if along <= 0. {
                proptest::prop_assert!(eye.sees(foot, reach + tall));
            }
        }
    }
}
