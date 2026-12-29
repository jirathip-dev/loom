use crate::drops::{dropped, hover, only, pass_over, still};
use crate::{block, cube, fixed};
use loom_physics::{Drops, Kind, Part, Piece, Quat, Rain, Shape, Thing, Vec2, Vec3, World};

fn trough() -> World {
    let mut world = World::default();
    let sides = [1.0, -1.0].map(|side: f32| Part {
        at: Vec3::new(side * 0.05, 0.05, 0.0),
        turn: Quat::from_rotation_z(side * 0.8),
        ..Part::from(block(Vec3::new(0.08, 0.005, 0.08)))
    });
    world.add(Piece::new(Kind::Fixed, sides).placed(Vec3::Y, Quat::IDENTITY));
    world
}

fn corner() -> World {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(0.1, 0.01, 0.1)), Vec3::Y));
    let ball = Shape::Ball { radius: 0.04 };
    world.add(fixed(ball, Vec3::new(0.03, 1.05, 0.0)));
    world.add(fixed(cube(0.03), Vec3::new(-0.05, 1.04, 0.0)));
    let rod = Shape::Capsule {
        half: 0.08,
        radius: 0.005,
    };
    let lying = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    world.add(Piece::new(Kind::Fixed, [rod]).placed(Vec3::new(0.0, 1.015, 0.06), lying));
    world
}

fn lying(drops: &Drops) -> Vec<(u32, Vec3, Vec3)> {
    let lies = drops.beads().filter(|bead| bead.normal.is_some());
    lies.map(|bead| (bead.name, bead.at, bead.velocity))
        .collect()
}

#[test]
fn after_the_rain_all_comes_to_lie() {
    let bowl = |at: Vec2| at.length_squared() * 2.0;
    let none = |_: Vec2| f32::NAN;
    let scenes: [(World, &dyn Fn(Vec2) -> f32); 3] = [
        (trough(), &none),
        (corner(), &none),
        (World::default(), &bowl),
    ];
    for (i, (world, ground)) in scenes.into_iter().enumerate() {
        for rough in [false, true] {
            let mut drops = still();
            drops.rough = rough;
            let mut rain = Rain::new(Vec3::Y * 1.3, Vec2::splat(0.08), 150.0, [0.001, 0.002]);
            rain.velocity = Vec3::NEG_Y;
            drops.rain.push(rain);
            pass_over(&mut drops, &world, 240, ground);
            let fast = drops.beads().filter(|bead| bead.normal.is_some());
            let fast = fast.map(|bead| bead.velocity.length()).fold(0.0, f32::max);
            assert!(fast < 3.0, "{i} {rough}: {fast} m/s");
            drops.rain.clear();
            pass_over(&mut drops, &world, 900, ground);
            let before: Vec<_> = lying(&drops);
            let landings = pass_over(&mut drops, &world, 30, ground).len();
            let after = lying(&drops);
            assert_eq!(landings, 0, "{i} {rough}");
            assert!(after.len() > 100, "{i} {rough}");
            let mut runs = 0;
            for (name, at, speed) in &after {
                let was = before.iter().find(|own| own.0 == *name);
                let gone = was.map_or(1.0, |own| own.1.distance(*at));
                assert!(gone < 3e-3, "{i} {rough}: {name} went {gone} to {at}");
                assert!(speed.length() < 0.02, "{i} {rough}: {name} at {speed}");
                runs += usize::from(gone > 1e-5);
            }
            assert!(runs * 8 < after.len(), "{i} {rough}: {runs} still move");
        }
    }
}

#[test]
fn a_drop_in_a_groove_runs_along_it_and_one_in_a_level_groove_stops() {
    for (tilt, runs) in [(0.0, false), (0.5, true)] {
        let mut world = World::default();
        let sides = [1.0, -1.0].map(|side: f32| Part {
            at: Vec3::new(side * 0.05, 0.05, 0.0),
            turn: Quat::from_rotation_z(side * 0.8),
            ..Part::from(block(Vec3::new(0.08, 0.005, 0.3)))
        });
        let turn = Quat::from_rotation_x(tilt);
        world.add(Piece::new(Kind::Fixed, sides).placed(Vec3::Y, turn));
        let from = Vec3::Y + turn * Vec3::new(0.02, 0.04, -0.2);
        let mut drops = dropped(from, 0.003, Vec3::ZERO);
        hover(&mut drops, &world, 60);
        let middle = only(&drops).at;
        hover(&mut drops, &world, 15);
        let bead = only(&drops);
        let gone = bead.at.distance(middle);
        assert!(bead.at.x.abs() < 1e-3, "{bead:?}");
        if runs {
            assert!(gone > 0.01, "{gone}");
            assert!(
                (bead.velocity.length() / (gone * 4.0) - 1.0).abs() < 0.3,
                "{bead:?} {gone}"
            );
        } else {
            assert!(
                gone < 1e-6 && bead.velocity == Vec3::ZERO,
                "{gone} {bead:?}"
            );
        }
    }
}

#[test]
fn nothing_lands_twice_unless_it_drips() {
    for shape in [
        Shape::Ball { radius: 0.03 },
        Shape::Capsule {
            half: 0.05,
            radius: 0.01,
        },
        Shape::Drum {
            half: 0.05,
            radius: 0.03,
        },
        cube(0.03),
    ] {
        for i in 0..12_u16 {
            let mut world = World::default();
            let turn = Quat::from_rotation_x(f32::from(i) * 0.3);
            let id = world.add(Piece::new(Kind::Fixed, [shape]).placed(Vec3::Y, turn));
            for radius in [0.0008, 0.002, 0.003] {
                let from = Vec3::new(0.003, 1.08, 0.002);
                let mut drops = dropped(from, radius, Vec3::ZERO);
                drops.liquid.tension = 0.2;
                let landings = hover(&mut drops, &world, 240);
                let on: Vec<_> = landings.iter().map(|own| (own.on, own.speed)).collect();
                assert_eq!(on.len(), 1, "{shape:?} {i} {radius}: {on:?}");
                assert_eq!(on[0].0, Some(Thing::Piece(id)));
            }
        }
    }
}
