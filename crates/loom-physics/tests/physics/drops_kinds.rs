use crate::drops::{DROP, NONE, still, way};
use crate::drops_kept::bits;
use crate::drops_soft::{leaf, sheet, stuffed};
use crate::{TICK, block, cube, flat, free, orb, slice};
use loom_physics::{
    Bead, Drops, Kind, Landing, Piece, PieceId, Quat, Rain, Soft, SoftId, Thing, Vec2, Vec3, World,
};

struct Yard {
    world: World,
    board: PieceId,
    pillow: SoftId,
    ticks: u16,
}

impl Yard {
    fn new() -> Self {
        let mut world = World::default();
        let plank = Piece::new(Kind::Moved, [block(Vec3::new(0.1, 0.01, 0.1))]);
        let board = world.add(plank.placed(Vec3::new(-0.3, 0.5, 0.0), Quat::IDENTITY));
        let pillow = world.add_soft(stuffed(block(Vec3::new(0.1, 0.04, 0.1)), 0.05));
        let cloth = sheet(0.1).held(Vec3::new(-0.1, 0.0, -0.1));
        let cloth = cloth.held(Vec3::new(0.1, 0.0, -0.1));
        world.add_soft(cloth.placed(Vec3::new(0.3, 0.5, 0.0), Quat::IDENTITY));
        for z in [-0.08, 0.0, 0.08] {
            let blade = leaf(0.15, 0.03, 0.0006, 5);
            world.add_soft(blade.placed(Vec3::new(-0.15, 0.7, z), Quat::from_rotation_z(0.3)));
        }
        world.add(free(cube(0.03), Vec3::new(0.0, 0.03, 0.2)));
        Self {
            world,
            board,
            pillow,
            ticks: 0,
        }
    }

    fn step(&mut self, drops: &mut Drops) {
        let time = f32::from(self.ticks) * TICK;
        self.ticks += 1;
        let turn = Quat::from_rotation_z((time * 5.0).sin() * 0.3);
        let aside = Vec3::X * (time * 3.0).sin() * 0.05;
        let at = Vec3::new(-0.3, 0.5, 0.0) + aside;
        self.world.carry(self.board, at, turn, TICK);
        let at = Vec3::Y * 0.5 + aside;
        self.world.lead(self.pillow, &|own| at + turn * own, 0.0);
        self.world.step(TICK, &flat);
        drops.step(TICK, &self.world, &flat);
        drops.push(&mut self.world);
    }
}

fn rained(live: bool, rate: f32) -> Drops {
    let mut drops = if live {
        Drops::live()
    } else {
        Drops::default()
    };
    let mut rain = Rain::new(Vec3::Y * 1.2, Vec2::new(0.45, 0.15), rate, [0.0006, 0.002]);
    rain.velocity = Vec3::NEG_Y * 6.0;
    drops.rain.push(rain);
    drops
}

#[test]
fn over_all_kinds_the_same_calls_give_the_same_bits_and_a_saved_one_goes_on() {
    for live in [false, true] {
        let mut ones = [
            (Yard::new(), rained(live, 200.0)),
            (Yard::new(), rained(live, 200.0)),
        ];
        let mut on = Vec::new();
        for tick in 0..90 {
            for (yard, drops) in &mut ones {
                yard.step(drops);
            }
            let [(_, one), (yard, other)] = &mut ones;
            assert_eq!(one.frame(), other.frame(), "{live} {tick}");
            on.extend(one.landings().iter().filter_map(|landing| landing.on));
            if tick % 20 == 7 {
                *other = serde_json::from_str(&bits(other)).unwrap();
                let world = serde_json::to_string(&yard.world).unwrap();
                yard.world = serde_json::from_str(&world).unwrap();
            }
        }
        let [(yard, one), (other_yard, other)] = &ones;
        assert_eq!(bits(one), bits(other));
        assert_eq!(
            serde_json::to_string(&yard.world).unwrap(),
            serde_json::to_string(&other_yard.world).unwrap()
        );
        for (id, _) in yard.world.softs() {
            assert!(on.contains(&Thing::Soft(id)), "{live} {id:?} got wet");
        }
        assert!(on.contains(&Thing::Piece(yard.board)));
    }
}

#[test]
fn a_live_frame_keeps_to_its_limit_over_all_kinds_and_a_film_reads_its_frames_again() {
    let mut yard = Yard::new();
    let mut drops = rained(true, 1500.0);
    drops.most = 300;
    drops.dries = 0.0;
    let mut landed = 0;
    for tick in 0..240 {
        yard.step(&mut drops);
        let count = drops.beads().count();
        assert!(count <= 300, "{tick} {count}");
        let frame = drops.frame();
        let saved = serde_json::to_string(&frame).unwrap();
        assert_eq!(frame, serde_json::from_str(&saved).unwrap());
        if tick > 120 {
            assert!(count > 200, "{tick} {count}");
            landed += frame.landings.len();
        }
    }
    assert!(landed > 120, "{landed}");
}

fn told(soft: Soft, drop: (Vec3, f32, f32)) -> (Vec<Landing>, Vec<Bead>, SoftId) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(soft);
    let (at, radius, speed) = drop;
    let mut drops = still();
    drops.add(at, radius, Vec3::NEG_Y * speed);
    let mut landings = Vec::new();
    for _ in 0..8 {
        world.step(TICK, &NONE);
        drops.step(TICK, &world, &NONE);
        landings.extend_from_slice(drops.landings());
    }
    (landings, drops.beads().collect(), id)
}

#[test]
fn a_fast_drop_bursts_on_soft_and_thin_things_and_a_slow_one_does_not() {
    let pillow = || stuffed(block(Vec3::new(0.1, 0.04, 0.1)), 0.05);
    let things: [(&dyn Fn() -> Soft, f32, f32); 3] = [
        (&pillow, 0.0, 0.04),
        (&|| sheet(0.1), 0.0, 0.0005),
        (&|| leaf(0.1, 0.1, 0.001, 4), 0.05, 0.0005),
    ];
    for (i, (soft, x, high)) in things.into_iter().enumerate() {
        for (speed, bursts) in [(0.2, false), (7.0, true)] {
            let from = Vec3::new(x, high + 0.01, 0.003);
            let (landings, beads, id) = told(soft(), (from, 0.002, speed));
            let first = landings[0];
            let what = format!("{i} {speed} {first:?} {}", beads.len());
            assert_eq!(first.on, Some(Thing::Soft(id)), "{what}");
            assert_eq!(first.burst > 0.0, bursts, "{what}");
            assert_eq!(beads.len() > 4, bursts, "{what}");
            assert!((first.speed - speed).abs() < 0.02 * speed, "{what}");
            let mass = 4.0 / 3.0 * std::f32::consts::PI * 8e-9 * 1000.0;
            assert!(
                (first.impulse / (mass * speed) - 1.0).abs() < 0.03,
                "{what}"
            );
        }
    }
}

#[test]
fn drops_run_down_a_leaning_leaf_a_cloth_and_a_board_that_goes_and_drip_from_the_end() {
    for (i, lean) in [(0, 0.9_f32), (1, 0.9), (2, 0.9)] {
        let turn = Quat::from_rotation_z(-lean);
        let mut world = World::default();
        let board = Piece::new(Kind::Moved, [block(Vec3::new(0.05, 0.001, 0.05))]);
        let long = Vec3::X * 0.05;
        let pose = |tick: u16| Vec3::new(0.0, 0.5, f32::from(tick) * TICK * 0.3);
        let (piece, soft) = match i {
            0 => (Some(world.add(board.placed(pose(0), turn))), None),
            1 => (None, Some(world.add_soft(sheet(0.05)))),
            _ => (None, Some(world.add_soft(leaf(0.1, 0.1, 0.002, 5)))),
        };
        let mut drops = still();
        let from = if i == 2 { long * 2.0 } else { long };
        for z in [-0.02, 0.0, 0.02] {
            let at = pose(0) + turn * (Vec3::new(-0.02, 0.006, z));
            drops.add(at, 0.003, Vec3::Z * 0.3);
        }
        let mut dripped = Vec::new();
        let mut ran = 0;
        for tick in 0..240 {
            let at = pose(tick);
            if let Some(id) = piece {
                world.carry(id, at, turn, TICK);
            }
            if let Some(id) = soft {
                let back = if i == 2 { long } else { Vec3::ZERO };
                world.lead(id, &|own| at + turn * (own - back), 0.0);
            }
            world.step(TICK, &NONE);
            drops.step(TICK, &world, &NONE);
            let end = at + turn * (from - if i == 2 { long } else { Vec3::ZERO });
            for bead in drops.beads() {
                if bead.on.is_some() {
                    ran += 1;
                    let off = (bead.at - at).dot(turn * Vec3::Y).abs();
                    assert!(off < 0.0065, "{i} {tick} {off} {bead:?}");
                } else if bead.at.y < end.y - 0.004 && !dripped.contains(&bead.name) {
                    dripped.push(bead.name);
                    let off = (bead.at - end) * Vec3::X;
                    assert!(off.length() < 0.02, "{i} {tick} {bead:?} {end}");
                }
            }
        }
        assert!(ran > 20 && !dripped.is_empty(), "{i} {ran} {dripped:?}");
    }
}

#[test]
fn no_drop_gets_through_a_soft_thing_that_is_swung_at_it() {
    let tapered = |links| {
        let at = |x: f32, wide, thick| slice(Vec3::X * x, wide, thick);
        let slices = [
            at(-0.1, 0.1, 0.004),
            at(0.0, 0.08, 0.002),
            at(0.1, 0.06, 0.0004),
        ];
        Soft::bendy(slices, Vec3::Z, 500.0, links)
    };
    let mut landed = 0;
    for i in 0..60_u16 {
        let soft = match i % 5 {
            0 => tapered(2),
            1 => tapered(12),
            2 => sheet(0.08),
            3 => stuffed(orb(0.04), 0.03),
            _ => stuffed(block(Vec3::new(0.08, 0.02, 0.08)), 0.04),
        };
        let fast = [1.0, 6.0, 25.0][usize::from(i / 5 % 3)];
        let spin = way(i + 7) * [0.0, 4.0][usize::from(i / 15 % 2)];
        let flush = Quat::from_rotation_arc(Vec3::Y, way(i));
        let goes = way(i) * fast;
        let meet = 0.031;
        let pose = |time: f32| {
            let turn = Quat::from_scaled_axis(spin * (time - meet)) * flush;
            move |own: Vec3| goes * (time - meet) + turn * own
        };
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(soft);
        let mut drops = still();
        drops.rough = i % 2 == 0;
        let time = |tick: u16| f32::from(tick) * TICK;
        world.lead(id, &pose(-TICK), 0.0);
        world.step(TICK, &NONE);
        drops.add(way(i) * 0.002, DROP, Vec3::ZERO);
        for tick in 0..6 {
            world.lead(id, &pose(time(tick)), 0.0);
            world.step(TICK, &NONE);
            drops.step(TICK, &world, &NONE);
            if let Some(landing) = drops.landings().first() {
                assert_eq!(landing.on, Some(Thing::Soft(id)));
                assert!(landing.speed <= fast * 1.1 + 1.0, "{i}: {landing:?}");
                landed += 1;
                break;
            }
        }
    }
    assert_eq!(landed, 60);
}

#[test]
fn a_soft_thing_that_stops_short_throws_its_drops_on() {
    for (i, soft) in [sheet(0.1), stuffed(block(Vec3::new(0.1, 0.02, 0.1)), 0.05)]
        .into_iter()
        .enumerate()
    {
        let mut world = World::default();
        let id = world.add_soft(soft);
        let mut drops = still();
        drops.add(Vec3::new(-0.05, 0.025, 0.0), DROP, Vec3::X);
        let mut marks = Vec::new();
        for tick in 0..60_u16 {
            let x = f32::from(tick.min(30)) * TICK;
            world.lead(id, &|own| own + Vec3::X * x, 0.0);
            world.step(TICK, &NONE);
            drops.step(TICK, &world, &NONE);
            marks.push(crate::drops::only(&drops).at.x - x);
        }
        let [before, stops, last] = [20, 30, 59].map(|tick: usize| marks[tick]);
        assert!((stops - before).abs() < 2e-3, "{i}: {before} {stops}");
        assert!(last - stops > 0.005, "{i}: {stops} {last}");
    }
}

#[test]
fn what_a_stem_is_made_of_may_change_and_a_saved_one_sees_the_same() {
    let mut world = World::default();
    let soft = leaf(0.1, 0.02, 0.02, 3).placed(Vec3::Y, Quat::IDENTITY);
    let id = world.add_soft(soft);
    let mut drops = still();
    drops.add(Vec3::new(0.05, 1.012, 0.004), DROP, Vec3::ZERO);
    drops.step(TICK, &world, &NONE);
    world.soft_mut(id).unwrap().rough = true;
    let mut saved: Drops = serde_json::from_str(&bits(&drops)).unwrap();
    for _ in 0..20 {
        drops.step(TICK, &world, &NONE);
        saved.step(TICK, &world, &NONE);
        assert_eq!(drops.frame(), saved.frame());
    }
}
