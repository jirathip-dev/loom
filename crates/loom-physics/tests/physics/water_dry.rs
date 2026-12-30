use crate::drops_soft::{leaf, sheet};
use crate::water::{BASE, THICK, cup, deep, pass};
use crate::{TICK, cube, dense, drum, flat, free, orb};
use loom_physics::{Kind, Quat, Shape, Soft, Tap, Thing, Vec3, Water, World};

const NEAR: Vec3 = Vec3::new(0.075, BASE + 0.05, 0.0);

fn poured() -> [Water; 2] {
    let mut shut = Water::live();
    shut.taps.push(Tap::new(NEAR, 0.004, Vec3::ZERO));
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.03, 0.06, THICK));
    let mut full = Water::live();
    full.fill(deep(0.03, 0.03), Vec3::ZERO, &world, &flat);
    [shut, full]
}

fn bits<'a>(of: impl IntoIterator<Item = &'a Vec3>) -> Vec<u32> {
    let each = of.into_iter().flat_map(Vec3::to_array);
    each.map(f32::to_bits).collect()
}

fn ends(place: &dyn Fn(&mut World) -> Thing, water: Option<Water>, dt: f32) -> Vec<u32> {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.03, 0.06, THICK));
    let id = place(&mut world);
    let mut water = water.unwrap_or_default();
    for _ in 0..4 {
        pass((&mut world, &mut water), &flat, dt, 1);
        assert!(water.touches().iter().all(|own| own.on != Some(id)));
    }
    match id {
        Thing::Piece(id) => {
            let own = world.piece(id).unwrap();
            assert!(own.spin.length() > 20.0, "{}", own.spin);
            let (at, turn) = own.place();
            bits(&[at, own.velocity, own.spin, turn.xyz()])
        }
        Thing::Soft(id) => {
            let own = world.soft(id).unwrap();
            let skin: Vec<Vec3> = own.skin().map(|own| own.0).collect();
            bits(&skin)
        }
    }
}

#[test]
fn a_hard_thing_beside_the_water_that_stays_dry_spins_on_as_without_any() {
    let forms: [Shape; 3] = [orb(0.01), cube(0.008), drum(0.004, 0.012)];
    for form in forms {
        for spin in [30.0, 150.0, 287.91, 600.0] {
            for dt in [1.0 / 120.0, TICK, 1.0 / 24.0] {
                let place = |world: &mut World| {
                    let mut own = free(dense(form, 700.0), NEAR);
                    own.spin = Vec3::new(0.6, 0.8, 0.0) * spin;
                    own.velocity = Vec3::Y * 0.5;
                    world.add(own).into()
                };
                let dry = ends(&place, None, dt);
                for water in poured() {
                    assert_eq!(ends(&place, Some(water), dt), dry, "{form:?} {spin} {dt}");
                }
            }
        }
    }
}

#[test]
fn a_soft_thing_beside_the_water_that_stays_dry_goes_on_as_without_any() {
    let softs: [Soft; 2] = [leaf(0.04, 0.02, 0.001, 4), sheet(0.015)];
    for soft in softs {
        for dt in [1.0 / 120.0, TICK, 1.0 / 24.0] {
            let place = |world: &mut World| {
                let mut own = soft.clone().placed(NEAR + Vec3::X * 0.03, Quat::IDENTITY);
                own.throw(Vec3::Y * 0.8, Vec3::new(3.0, 20.0, 9.0));
                world.add_soft(own).into()
            };
            let dry = ends(&place, None, dt);
            for water in poured() {
                assert_eq!(ends(&place, Some(water), dt), dry, "{dt}");
            }
        }
    }
}
