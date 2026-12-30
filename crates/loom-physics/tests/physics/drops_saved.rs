use crate::drops::{DROP, NONE, dropped, hover, only, still};
use crate::drops_kept::{bits, stormy};
use crate::drops_soft::{leaf, stuffed};
use crate::{TICK, block, cube, flat, orb, roughly};
use loom_physics::{Cloth, Drops, Panel, Quat, Soft, SoftId, Vec3, World};

fn without(mut saved: String, name: &str, ends: [char; 2]) -> String {
    let start = format!(",\"{name}\":{}", ends[0]);
    while let Some(at) = saved.find(&start) {
        let mut deep = 0;
        let long = saved[at..].find(|own| {
            deep += i32::from(own == ends[0]) - i32::from(own == ends[1]);
            own == ends[1] && deep == 0
        });
        saved.replace_range(at..=at + long.unwrap(), "");
    }
    saved
}

fn as_before(drops: &Drops) -> Drops {
    let mut saved = bits(drops);
    for name in ["ride", "pull", "held"] {
        saved = without(saved, name, ['[', ']']);
    }
    saved = without(saved, "before", ['{', '}']).replace(",\"held\":null", "");
    for name in ["ride", "held", "before"] {
        assert!(!saved.contains(name), "{name}");
    }
    serde_json::from_str(&saved).unwrap()
}

#[test]
fn drops_saved_before_things_moved_go_on_as_if_nothing_were() {
    let empty = as_before(&Drops::default());
    assert_eq!(bits(&empty), bits(&Drops::default()));
    for live in [false, true] {
        for (dt, at) in [(TICK, 7), (1.0 / 144.0, 40), (1.0 / 25.0, 1)] {
            let (world, mut one) = stormy(live);
            for _ in 0..at {
                one.step(dt, &world, &flat);
            }
            let mut other = as_before(&one);
            assert!(one.beads().eq(other.beads()), "{live} {dt}");
            for tick in 0..12 {
                one.step(dt, &world, &flat);
                other.step(dt, &world, &flat);
                assert_eq!(one.frame(), other.frame(), "{live} {dt} {tick}");
            }
        }
    }
}

#[test]
fn a_frame_saved_before_things_moved_is_read_as_well() {
    let mut drops = dropped(Vec3::Y * 0.01, DROP, Vec3::NEG_Y * 2.0);
    drops.step(TICK, &World::default(), &flat);
    let frame = drops.frame();
    assert_eq!(frame.landings.len(), 1);
    let saved = serde_json::to_string(&frame).unwrap();
    let before = saved.replace(",\"held\":null", "");
    assert_ne!(saved, before);
    assert_eq!(frame, serde_json::from_str(&before).unwrap());
}

fn cloth(thick: f32, faces: bool) -> Soft {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.1, 0.0, z * 0.1));
    let of = Cloth {
        thick,
        grain: 0.05,
        ..Cloth::default()
    };
    let [a, b, c, d] = corners;
    if faces {
        Soft::cloth([Panel::Three([a, b, c]), Panel::Three([a, c, d])], of)
    } else {
        Soft::cloth([Panel::Four(corners)], of)
    }
}

fn lands_on(world: &World, drops: &mut Drops, high: f32) -> f32 {
    drops.clear();
    drops.add(Vec3::Y * high, 0.001, Vec3::NEG_Y).unwrap();
    hover(drops, world, 4);
    only(drops).at.y - 1.0
}

fn swapped(first: Soft, second: Soft, high: f32) -> [f32; 2] {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let put = |soft: Soft| soft.placed(Vec3::Y, Quat::IDENTITY);
    let id: SoftId = world.add_soft(put(first));
    let mut one = still();
    let mut other = still();
    lands_on(&world, &mut one, high);
    *world.soft_mut(id).unwrap() = put(second);
    let saved = serde_json::to_string(&one).unwrap();
    other.clone_from(&serde_json::from_str(&saved).unwrap());
    let told = [&mut one, &mut other].map(|drops| lands_on(&world, drops, high));
    assert_eq!(one.frame(), other.frame());
    assert_eq!(bits(&one), bits(&other));
    told
}

#[test]
fn a_soft_thing_changed_for_one_much_like_it_is_met_as_it_is_now_saved_or_not() {
    let told = swapped(cloth(0.001, false), cloth(0.004, false), 1.02);
    assert!(
        told.iter().all(|high| (high - 0.002).abs() < 1e-5),
        "{told:?}"
    );
    let told = swapped(cloth(0.004, false), cloth(0.001, true), 1.02);
    assert!(
        told.iter().all(|high| (high - 0.0005).abs() < 1e-5),
        "{told:?}"
    );
    let told = swapped(
        leaf(0.0002, 0.05, 0.01, 1),
        leaf(0.0002, 0.05, 0.02, 1),
        1.03,
    );
    assert!(
        told.iter().all(|high| (high - 0.01).abs() < 1e-4),
        "{told:?}"
    );
    let round = roughly(leaf(0.0002, 0.05, 0.02, 1), true);
    swapped(leaf(0.0002, 0.05, 0.02, 1), round, 1.03);
    let told = swapped(stuffed(cube(0.05), 0.05), stuffed(orb(0.05), 0.05), 1.07);
    assert!(
        told.iter().all(|high| (high - 0.05).abs() < 5e-4),
        "{told:?}"
    );
    let half = Vec3::new(0.05, 0.04, 0.05);
    let told = swapped(stuffed(cube(0.05), 0.05), stuffed(block(half), 0.05), 1.07);
    assert!(
        told.iter().all(|high| (high - 0.04).abs() < 1e-4),
        "{told:?}"
    );
}

#[test]
fn a_time_without_drops_is_saved_as_well() {
    let mut world = World::default();
    let mut soft = cloth(0.001, false);
    soft.throw(Vec3::Y * 2.0, Vec3::ZERO);
    let id = world.add_soft(soft);
    let mut one = dropped(Vec3::Y * 9.0, DROP, Vec3::ZERO);
    one.clear();
    for _ in 0..3 {
        world.step(TICK, &NONE);
        one.step(TICK, &world, &NONE);
    }
    let mut other: Drops = serde_json::from_str(&bits(&one)).unwrap();
    let high = world.soft(id).unwrap().centre().y + 0.01;
    for drops in [&mut one, &mut other] {
        drops.add(Vec3::Y * high, DROP, Vec3::ZERO).unwrap();
    }
    for _ in 0..3 {
        world.step(TICK, &NONE);
        one.step(TICK, &world, &NONE);
        other.step(TICK, &world, &NONE);
        assert_eq!(bits(&one), bits(&other));
    }
    assert!(only(&one).normal.is_some());
}
