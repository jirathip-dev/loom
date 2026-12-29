use crate::cloth::{coarse, sheet};
use crate::cloth_sure::pinned;
use crate::{TICK, cube, flat, free, run};
use loom_physics::{Cloth, Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Thing, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;
const TOP: f32 = 0.5;

fn lies(rough: bool, thing: &str) -> (World, SoftId, Thing) {
    let mut world = World::default();
    let mut soft = pinned(sheet(1.0, 1.0, coarse()));
    soft.rough = rough;
    let id = world.add_soft(soft.placed(Vec3::Y * TOP, Quat::IDENTITY));
    let at = Vec3::new(0.43, TOP + 0.003, 0.43);
    let stick = [0.0, 0.1].map(|x| Slice {
        at: Vec3::X * x,
        wide: 0.01,
        thick: 0.01,
    });
    let limp = |soft: Soft, up: f32| soft.placed(at + Vec3::Y * up, Quat::IDENTITY);
    let fine = Cloth {
        grain: 0.03,
        ..Cloth::default()
    };
    let radius = 0.03;
    let thing = match thing {
        "a patch" => world
            .add_soft(limp(sheet(0.12, 0.12, coarse()), 0.0))
            .into(),
        "a fine patch" => world.add_soft(limp(sheet(0.12, 0.12, fine), 0.0)).into(),
        "a strip" => world.add_soft(limp(sheet(0.2, 0.01, fine), 0.0)).into(),
        "a ball" => world
            .add(free(Shape::Ball { radius }, at + Vec3::Y * radius))
            .into(),
        "a crate" => world.add(free(cube(radius), at + Vec3::Y * radius)).into(),
        "a stuffed ball" => {
            let ball = Soft::stuffed([Shape::Ball { radius }], 0.03);
            world.add_soft(limp(ball, radius)).into()
        }
        _ => world
            .add_soft(limp(Soft::bendy(stick, Vec3::Z, 500.0, 1), 0.005))
            .into(),
    };
    (world, id, thing)
}

const THINGS: [&str; 7] = [
    "a patch",
    "a fine patch",
    "a strip",
    "a ball",
    "a crate",
    "a stuffed ball",
    "a stick",
];

fn middle(world: &World, thing: Thing) -> f32 {
    match thing {
        Thing::Piece(id) => world.piece(id).unwrap().centre().y,
        Thing::Soft(id) => world.soft(id).unwrap().centre().y,
    }
}

fn news(world: &mut World, (id, thing): (SoftId, Thing), ticks: u16) -> (usize, f32) {
    let (mut told, mut high) = (0, f32::MIN);
    for _ in 0..ticks {
        run(world, 1, &|_| NOWHERE);
        high = high.max(middle(world, thing));
        let own = world.presses().iter().filter(|press| {
            let same = [Some(Thing::Soft(press.soft)), press.other];
            press.new && same.contains(&Some(id.into())) && same.contains(&Some(thing))
        });
        told += own.count();
    }
    (told, high)
}

fn throw(world: &mut World, thing: Thing, speed: f32) {
    match thing {
        Thing::Piece(id) => world.piece_mut(id).unwrap().velocity = Vec3::Y * speed,
        Thing::Soft(id) => {
            let soft = world.soft_mut(id).unwrap();
            soft.throw(Vec3::Y * speed, Vec3::ZERO);
        }
    }
}

#[test]
fn what_lifts_by_less_than_two_centimetres_and_comes_back_is_not_new() {
    let mut wrong = Vec::new();
    for rough in [false, true] {
        for name in THINGS {
            let (mut world, id, thing) = lies(rough, name);
            let (told, _) = news(&mut world, (id, thing), 60);
            assert_eq!(told, 1, "{name}, rough {rough}: first told");
            let rest = middle(&world, thing);
            for speed in [0.1, 0.25, 0.4, 0.5] {
                throw(&mut world, thing, speed);
                let (told, high) = news(&mut world, (id, thing), 40);
                let up = high - rest;
                assert!(up < 0.018, "{name}, rough {rough}: up by {up}");
                if told != 0 {
                    wrong.push(format!("{name}, rough {rough}: new {told}, up by {up}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_lifts_by_more_and_comes_back_is_new_once() {
    for rough in [false, true] {
        for name in THINGS {
            let (mut world, id, thing) = lies(rough, name);
            news(&mut world, (id, thing), 60);
            let rest = middle(&world, thing);
            for speed in [1.0, 2.0] {
                throw(&mut world, thing, speed);
                let (told, high) = news(&mut world, (id, thing), 60);
                let up = high - rest;
                assert!(up > 0.03, "{name}, rough {rough}: up by {up}");
                assert_eq!(told, 1, "{name}, rough {rough}: up by {up}");
            }
        }
    }
}

#[test]
fn one_that_takes_the_place_of_another_is_new() {
    let (mut world, id, thing) = lies(false, "a patch");
    assert_eq!(news(&mut world, (id, thing), 60).0, 1);
    let Thing::Soft(patch) = thing else {
        panic!("a patch is a soft thing");
    };
    let patch = world.remove_soft(patch).unwrap();
    let next = world.add_soft(patch);
    assert_eq!(news(&mut world, (id, next.into()), 30).0, 1);
    let under = world.remove_soft(id).unwrap();
    let under = world.add_soft(under);
    assert_eq!(news(&mut world, (under, next.into()), 30).0, 1);
}

#[test]
fn what_left_while_the_other_slept_is_new_when_it_is_back() {
    let radius = 0.1;
    let pillow = Soft::stuffed([Shape::Ball { radius }], 0.1);
    let mut patch = sheet(0.2, 0.2, coarse());
    patch.surface.friction = 1.0;
    let from = Vec3::new(-0.1, 0.0, -0.1);
    for (name, soft, at, start) in [
        (
            "a pillow",
            pillow,
            Vec3::Y * radius,
            Vec3::new(0.2, 0.1, 0.0),
        ),
        ("a patch", patch, from + Vec3::Y * 0.002, Vec3::Y * 0.11),
    ] {
        let mut world = World::default();
        let id = world.add_soft(soft.placed(at, Quat::IDENTITY));
        let block = Piece::new(Kind::Moved, [cube(0.1)]);
        let block = world.add(block.placed(start * 2.0, Quat::IDENTITY));
        let way = start.normalize();
        let near = if name == "a patch" { 0.1015 } else { 0.198 };
        let mut told = Vec::new();
        let mut go = |world: &mut World, to: f32, ticks: u16| {
            let from = world.piece(block).unwrap().centre().dot(way);
            let side = world.piece(block).unwrap().centre().reject_from(way);
            for tick in 1..=ticks {
                let far = from + (to - from) * f32::from(tick) / f32::from(ticks);
                world.carry(block, side + way * far, Quat::IDENTITY, TICK);
                run(world, 1, &flat);
                let own = world.presses().iter();
                let own = own.filter(|press| press.new && press.other == Some(block.into()));
                told.push(own.count());
            }
            told.drain(..).sum::<usize>()
        };
        assert_eq!(go(&mut world, near, 60), 1, "{name}: it comes");
        assert_eq!(go(&mut world, near, 400), 0, "{name}: it stays");
        assert_eq!(go(&mut world, near + 0.1, 60), 0, "{name}: it leaves");
        assert!(world.soft(id).unwrap().asleep(), "{name} is awake");
        assert_eq!(go(&mut world, near, 60), 1, "{name}: it is back");
    }
}
