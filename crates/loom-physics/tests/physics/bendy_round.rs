use crate::bendy_knocked::even;
use crate::bendy_sizes::{LINKS, ball_past};
use crate::bendy_strict::still;
use crate::{free, run};
use loom_physics::{Quat, Shape, Slice, Soft, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

fn none(_: Vec2) -> f32 {
    f32::NAN
}

struct Struck {
    told: bool,
    went: f32,
}

fn swept(soft: &Soft, (about, by): (Vec3, Quat), (at, parts): (Vec3, u8)) -> Struck {
    let mut world = still();
    let id = world.add_soft(soft.clone());
    let hit = world.add(free(Shape::Ball { radius: 0.01 }, at));
    let mut told = false;
    for part in 0..=parts {
        let turn = Quat::IDENTITY.slerp(by, f32::from(part) / f32::from(parts));
        world.lead(id, &|own| turn * (own - about) + about, 0.0);
        run(&mut world, 1, &none);
        told |= !world.presses().is_empty();
    }
    let went = world.piece(hit).unwrap().centre().distance(at);
    Struck { told, went }
}

#[test]
fn a_pose_that_turns_about_any_point_strikes_what_is_on_its_way_round() {
    let abouts = [Vec3::ZERO, Vec3::Y * 0.1, Vec3::Y * 0.3, Vec3::Y * -0.2];
    for links in LINKS {
        for (wide, thick) in [(0.3, 0.004), (0.01, 0.01)] {
            for held in [false, true] {
                let mut soft = even(0.3, wide, thick, links);
                soft.firmness = 1e9;
                if held {
                    soft.hold(Vec3::ZERO);
                }
                for about in abouts {
                    for angle in [FRAC_PI_2, -2.8] {
                        for up in [0.02, 0.17, 0.25, 0.295] {
                            let arm = Vec3::Y * up - about;
                            if arm.length() < 0.06 {
                                continue;
                            }
                            let half = Quat::from_rotation_x(angle * 0.5);
                            let at = about + half * arm;
                            let turn = (about, Quat::from_rotation_x(angle));
                            let which = format!(
                                "{links} links, {wide} wide, held {held}, {angle} about {about}, {up} up"
                            );
                            for parts in [1, 2] {
                                let own = swept(&soft, turn, (at, parts));
                                let far = own.went;
                                assert!(own.told && far > 0.01, "{which} in {parts}: {far}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_pose_that_turns_pushes_nothing_beyond_its_way_round() {
    for links in LINKS {
        for (wide, thick) in [(0.3, 0.004), (0.01, 0.01)] {
            let soft = even(0.3, wide, thick, links).held(Vec3::ZERO);
            for angle in [FRAC_PI_2, 2.8, PI] {
                let turn = (Vec3::ZERO, Quat::from_rotation_x(angle));
                let half = Quat::from_rotation_x(angle * 0.5);
                let beyond = swept(&soft, turn, (half * Vec3::Y * 0.33, 1));
                let which = format!("{links} links, {wide} wide, {angle}");
                assert!(!beyond.told && beyond.went < 1e-6, "{which}");
            }
        }
    }
}

fn mixed(base: f32, tip: (f32, f32), links: u8) -> (Soft, f32) {
    let from = base * 1.5;
    let cuts = [(0.0, (base, base)), (from, tip), (from + 0.3, tip)];
    let slices = cuts.map(|(up, (wide, thick))| Slice {
        at: Vec3::Y * up,
        wide,
        thick,
    });
    let mut soft = Soft::bendy(slices, Vec3::X, 500.0, links);
    soft.firmness = 1e10;
    let ups = (0..=links).map(|i| (from + 0.3) * f32::from(i) / f32::from(links));
    (ups.fold(soft, |soft, up| soft.held(Vec3::Y * up)), from)
}

#[test]
fn a_thin_tip_is_met_as_wide_as_it_is_however_thick_its_base() {
    for links in LINKS {
        for base in [0.02, 0.1, 0.7, 0.8, 2.0] {
            for tip in [(0.016, 0.001), (0.3, 0.002), (0.001, 0.016)] {
                let half = tip.0 * 0.5;
                for (aside, hit) in [
                    (0.0, true),
                    (half * 0.5, true),
                    (half * 0.875, true),
                    (half + 0.003, true),
                    (half + 0.007, false),
                ] {
                    for aside in [-aside, aside] {
                        let (soft, from) = mixed(base, tip, links);
                        let told = ball_past(soft, Vec3::new(aside, from + 0.15, -0.05));
                        let which = format!("{links} links, {base} to {tip:?}, {aside} aside");
                        assert_eq!(told, hit, "{which}");
                    }
                }
            }
        }
    }
}
