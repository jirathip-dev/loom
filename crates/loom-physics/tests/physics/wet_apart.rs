use crate::drops::{NONE, still, wet};
use crate::wet::{lasting, soak, soak_by};
use crate::{TICK, block, capsule, cube, drum, fixed, orb};
use loom_physics::{
    Cloth, Damp, Drops, Kind, Panel, Part, Piece, PieceId, Quat, Shape, Soak, Soft, Stain, Stains,
    Thing, Vec2, Vec3, Wetness, World,
};

fn thirsty(grain: f32) -> Soak {
    Soak {
        grain,
        soaks: 0.002,
        spreads: 2e-5 * (grain / 0.005) * (grain / 0.005),
        ..Soak::default()
    }
}

fn wetted(world: &World, at: Vec3, of: Soak) -> Vec<Stain> {
    let mut drops = still();
    drops.liquid.cling = 100.0;
    drops.add(at, 0.0025, Vec3::ZERO).unwrap();
    let before = wet(&drops);
    let mut wetness = lasting(of);
    soak(&mut wetness, &mut drops, world, 1500);
    let now = wet(&drops) + wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-3, "{now} of {before}");
    wetness.stains().each().to_vec()
}

fn at(shape: Shape, at: Vec3) -> Part {
    Part {
        at,
        ..Part::from(shape)
    }
}

fn piece(parts: impl IntoIterator<Item = Part>) -> World {
    let mut world = World::default();
    world.add(Piece::new(Kind::Fixed, parts));
    world
}

fn beyond(stains: &[Stain], x: f32) -> f32 {
    let far = stains.iter().filter(|own| own.at.x > x);
    far.map(|own| own.damp.soaked).fold(0.0, f32::max)
}

const SLAT: Vec3 = Vec3::new(0.02, 0.01, 0.04);

fn slats(gap: f32, low: f32) -> World {
    let half = block(SLAT);
    let side = |way: f32, y: f32| at(half, Vec3::new(way * (SLAT.x + gap * 0.5), y - SLAT.y, 0.0));
    piece([side(-1.0, 0.0), side(1.0, low)])
}

#[test]
fn water_does_not_cross_the_gap_between_two_slats() {
    for grain in [0.003, 0.005, 0.01] {
        for gap in [0.001, 0.002, 0.004, 0.007] {
            for low in [0.0, -0.002, 0.001] {
                let world = slats(gap, low);
                let from = Vec3::new(-gap * 0.5 - 0.0055, 0.003, 0.0025);
                let stains = wetted(&world, from, thirsty(grain));
                assert!(stains.len() > 2, "{grain} {gap} {low}");
                let over = beyond(&stains, gap * 0.4);
                assert_eq!(over, 0.0, "{grain} {gap} {low}: {stains:?}");
            }
        }
    }
}

#[test]
fn water_does_not_cross_the_slit_between_two_parts_of_a_cloth() {
    for gap in [0.0_f32, 0.001, 0.004] {
        let half = |way: f32| {
            let corner = |x: f32, z: f32| Vec3::new(way * (gap * 0.5 + x), 0.0, z);
            Panel::Four([
                corner(0.0, -0.05),
                corner(0.06, -0.05),
                corner(0.06, 0.05),
                corner(0.0, 0.05),
            ])
        };
        let of = Cloth {
            grain: 0.02,
            ..Cloth::default()
        };
        let mut world = crate::weightless();
        world.add_soft(Soft::cloth([half(-1.0), half(1.0)], of).placed(Vec3::Y, Quat::IDENTITY));
        world.gravity = Vec3::NEG_Y * 9.81;
        let from = Vec3::new(-gap * 0.5 - 0.0055, 1.004, 0.0025);
        let stains = wetted(&world, from, thirsty(0.005));
        let over = beyond(&stains, gap * 0.4 + 1e-4);
        assert_eq!(over > 0.1, gap == 0.0, "{gap}: {stains:?}");
    }
}

#[test]
fn water_crosses_where_parts_meet() {
    let half = block(SLAT);
    let flush = [
        at(half, Vec3::new(-0.02, -0.01, 0.0)),
        at(half, Vec3::new(0.02, -0.01, 0.0)),
    ];
    let ledge = [
        at(half, Vec3::new(-0.02, -0.01, 0.0)),
        at(half, Vec3::new(0.02, -0.0085, 0.0)),
    ];
    let lower = [
        at(half, Vec3::new(-0.02, -0.01, 0.0)),
        at(half, Vec3::new(0.02, -0.0115, 0.0)),
    ];
    let floor = at(block(Vec3::new(0.1, 0.01, 0.1)), Vec3::NEG_Y * 0.01);
    let wall = |turn: f32| {
        let turn = Quat::from_rotation_z(turn);
        Part {
            turn,
            at: turn * Vec3::new(0.005, 0.02, 0.0),
            ..Part::from(block(Vec3::new(0.005, 0.03, 0.05)))
        }
    };
    let cases = [
        ("flush", piece(flush), 0.001),
        ("ledge", piece(ledge), 0.001),
        ("lower", piece(lower), 0.001),
        ("wall", piece([floor, wall(0.0)]), -1e-4),
        ("wall that leans away", piece([floor, wall(-0.6)]), 1e-4),
        (
            "post",
            piece([floor, at(capsule(0.03, 0.01), Vec3::X * 0.01)]),
            -1e-4,
        ),
        (
            "drum",
            piece([floor, at(drum(0.03, 0.01), Vec3::X * 0.01)]),
            -1e-4,
        ),
    ];
    for (name, world, x) in cases {
        for grain in [0.003, 0.005, 0.01] {
            let stains = wetted(&world, Vec3::new(-0.0052, 0.003, 0.0), thirsty(grain));
            let up = |own: &&Stain| own.at.x > x && (own.at.y.abs() > 2e-4 || name == "flush");
            let over = stains.iter().filter(up).map(|own| own.damp.soaked);
            let over = over.fold(0.0, f32::max);
            assert!(
                over > 0.1,
                "{name} {grain}: {over} {:?} {}",
                stains.last(),
                stains.len()
            );
        }
    }
}

#[test]
fn a_wall_as_thin_as_there_is_keeps_water_on_its_side() {
    let floor = at(block(Vec3::new(0.1, 0.01, 0.1)), Vec3::NEG_Y * 0.01);
    let wall = at(
        block(Vec3::new(0.005, 0.05, 0.1)),
        Vec3::new(0.005, 0.05, 0.0),
    );
    for grain in [0.005, 0.01] {
        let world = piece([floor, wall]);
        let stains = wetted(&world, Vec3::new(-0.004, 0.003, 0.0), thirsty(grain));
        assert!(stains.iter().any(|own| own.at.y > 0.002), "{grain}");
        assert_eq!(beyond(&stains, 0.001), 0.0, "{grain}: {stains:?}");
    }
}

fn folded(turn: f32) -> Stains {
    let end = Quat::from_rotation_z(turn) * (Vec3::X * 0.06);
    let [near, far] = [-0.05, 0.05].map(|z| Vec3::Z * z);
    let panels = [
        Panel::Four([Vec3::X * -0.06 + near, near, far, Vec3::X * -0.06 + far]),
        Panel::Four([near, end + near, end + far, far]),
    ];
    let of = Cloth {
        grain: 0.02,
        ..Cloth::default()
    };
    let mut world = crate::weightless();
    world.add_soft(Soft::cloth(panels, of));
    let mut drops = still();
    drops.liquid.cling = 100.0;
    let at = Vec3::new(-0.004, 0.003, 0.0025);
    drops.add(at, 0.0025, Vec3::NEG_Y * 0.3).unwrap();
    let mut wetness = lasting(thirsty(0.005));
    soak(&mut wetness, &mut drops, &world, 1);
    world.gravity = Vec3::NEG_Y * 9.81;
    soak(&mut wetness, &mut drops, &world, 1500);
    wetness.stains()
}

#[test]
fn water_goes_over_a_fold_of_a_cloth_however_sharp_it_is() {
    for turn in [-2.4, -1.571, -0.7, 0.7, 1.571, 2.4_f32] {
        let way = Quat::from_rotation_z(turn) * Vec3::X;
        let stains = folded(turn);
        let on = |own: &&Stain| {
            let far = own.at.dot(way);
            far > 0.002 && (own.at - way * far - Vec3::Z * own.at.z).length() < 1e-4
        };
        let much = stains.each().iter().filter(on);
        let much = much.map(|own| own.damp.soaked).fold(0.0, f32::max);
        assert!(much > 0.1, "{turn}: {much}");
    }
}

fn on_outside(shape: Shape, own: &Stain) -> f32 {
    let at = own.at;
    let aside = Vec2::new(at.x, at.z).length();
    match shape {
        Shape::Ball { radius } => (at.length() - radius).abs(),
        Shape::Block { half } => (at.abs() - half).max_element().abs(),
        Shape::Drum { half, radius } => (aside - radius).max(at.y.abs() - half).abs(),
        Shape::Capsule { half, radius } => {
            let core = Vec3::Y * at.y.clamp(-half, half);
            (at.distance(core) - radius).abs()
        }
    }
}

#[test]
fn a_thing_of_another_size_has_its_stains_on_its_outside() {
    let long = |x: f32| block(Vec3::new(x, 0.1, 0.1));
    let cases = [
        (long(1.5), long(1.1), Vec3::new(1.4, 0.103, 0.0025)),
        (long(1.1), long(1.05), Vec3::new(1.08, 0.103, 0.0025)),
        (orb(0.1), cube(0.1), Vec3::Y * 0.103),
        (orb(0.1), capsule(0.05, 0.05), Vec3::Y * 0.103),
        (drum(0.1, 1.5), drum(0.1, 1.2), Vec3::new(1.4, 0.103, 0.0)),
        (drum(0.1, 0.1), capsule(0.1, 0.1), Vec3::Y * 0.103),
        (capsule(0.1, 0.05), capsule(0.05, 0.1), Vec3::Y * 0.153),
    ];
    for (was, is, from) in cases {
        let mut world = World::default();
        let id: PieceId = world.add(fixed(was, Vec3::ZERO));
        let mut drops = still();
        drops.liquid.cling = 100.0;
        drops.add(from, 0.002, Vec3::ZERO).unwrap();
        let mut wetness = lasting(Soak::default());
        soak(&mut wetness, &mut drops, &world, 200);
        drops.clear();
        let before = wetness.volume();
        assert!(before > 0.0, "{was:?}");
        *world.piece_mut(id).unwrap() = fixed(is, Vec3::ZERO);
        let mut loaded: Wetness = serde_json::from_str(&crate::wet::state(&wetness)).unwrap();
        for wetness in [&mut wetness, &mut loaded] {
            soak(wetness, &mut drops, &world, 1);
            assert!((wetness.volume() / before - 1.0).abs() < 1e-3);
            for own in wetness.stains().each() {
                let off = on_outside(is, own);
                assert!(off < 1e-5, "{was:?} {is:?}: {off} {own:?}");
            }
        }
    }
}

fn dotted(things: usize, each: u16) -> (World, Drops, Wetness) {
    let mut world = World::default();
    let mut drops = still();
    drops.liquid.cling = 100.0;
    for thing in 0..things {
        let z = (0..thing).fold(0.0, |z, _| z + 0.3);
        world.add(fixed(block(Vec3::new(0.5, 0.01, 0.1)), Vec3::Z * z));
        for place in 0..each {
            let x = f32::from(place) * 0.04 - 0.38;
            let at = Vec3::new(x + 0.0025, 0.0115, z + 0.0025);
            drops.add(at, 0.001, Vec3::ZERO).unwrap();
        }
    }
    let mut wetness = lasting(Soak::default());
    wetness.other.spreads = 0.0;
    soak(&mut wetness, &mut drops, &world, 90);
    (world, drops, wetness)
}

#[test]
fn a_limit_that_is_lowered_holds_from_the_next_step_on_and_keeps_the_water() {
    for (things, each, most) in [(1, 20, 10), (1, 20, 2), (3, 12, 9), (5, 4, 6)] {
        for live in [false, true] {
            let (world, mut drops, mut wetness) = dotted(things, each);
            wetness.rough = live;
            let count = wetness.stains().each().len();
            assert!(count >= things * usize::from(each), "{count}");
            let before = wetness.volume() + wet(&drops);
            wetness.most = most;
            for _ in 0..3 {
                soak(&mut wetness, &mut drops, &world, 1);
                let count = wetness.stains().each().len();
                assert!(count <= usize::try_from(most).unwrap(), "{count} of {most}");
                let now = wetness.volume() + wet(&drops);
                assert!((now / before - 1.0).abs() < 2e-3, "{now} of {before}");
            }
        }
    }
}

#[test]
fn a_limit_lower_than_there_are_things_leaves_each_as_few_places_as_there_can_be() {
    let (world, mut drops, mut wetness) = dotted(5, 4);
    let before = wetness.volume() + wet(&drops);
    wetness.most = 2;
    soak(&mut wetness, &mut drops, &world, 1);
    let count = wetness.stains().each().len();
    assert!((5..=10).contains(&count), "{count}");
    let now = wetness.volume() + wet(&drops);
    assert!((now / before - 1.0).abs() < 2e-3, "{now} of {before}");
}

#[test]
fn gathered_or_not_no_stain_is_left_out() {
    let stain = |at: Vec3| Stain {
        on: None::<Thing>,
        at,
        normal: Some(Vec3::Y),
        radius: 0.0065,
        damp: Damp {
            soaked: 0.5,
            film: 0.0,
        },
    };
    let pair = |x: f32| vec![stain(Vec3::X * -x), stain(Vec3::X * x)];
    let grid = |step: f32| {
        let each = (0..216_u16).map(|own| [own % 6, own / 6 % 6, own / 36].map(f32::from));
        each.map(|own| stain((Vec3::from(own) - 2.5) * step))
            .collect()
    };
    let cases: [Vec<Stain>; 6] = [
        pair(0.005),
        pair(5.0),
        pair(5000.0),
        grid(0.005),
        grid(0.3),
        vec![stain(Vec3::ONE); 9],
    ];
    for each in cases {
        let stains: Stains = each.into_iter().collect();
        for most in [1, 2, 7, 100] {
            let balls = stains.gathered(None, most);
            assert!(!balls.is_empty() && balls.len() <= most);
            for own in stains.each() {
                let near = |ball: &Stain| {
                    let far = ball.at.distance(own.at) + own.radius;
                    far <= ball.radius * 1.001
                };
                assert!(balls.iter().any(near), "{most}: {own:?} {balls:?}");
            }
        }
        assert_eq!(stains.gathered(None, 0), []);
    }
}

#[test]
fn a_drop_beside_a_gap_wets_the_slat_it_lies_on_and_not_the_other() {
    let world = slats(0.004, 0.0);
    for x in [0.0, 0.0005, 0.0015] {
        let mut drops = still();
        drops.liquid.cling = 100.0;
        let at = Vec3::new(-0.002 - x, 0.0011, 0.0025);
        drops.add(at, 0.001, Vec3::ZERO).unwrap();
        let mut wetness = lasting(Soak::default());
        soak_by((&mut wetness, &mut drops), (&world, &NONE), TICK, 200);
        let stains = wetness.stains();
        assert_ne!(stains.each(), []);
        assert_eq!(beyond(stains.each(), 0.001), 0.0, "{x}: {stains:?}");
    }
}
