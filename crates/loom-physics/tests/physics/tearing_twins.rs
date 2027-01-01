use crate::cloth::{grained, sheet};
use crate::cloth_cross::crosses;
use crate::cloth_sure::pinned;
use crate::saved_before::RATES;
use crate::stuffed_turned::saved;
use crate::weightless;
use loom_physics::{Quat, Soft, SoftId, Tearing, Vec3, World};

pub(crate) const WIDE: f32 = 0.2;
pub(crate) const OVER: f32 = 0.02;
pub(crate) const UP: f32 = 0.03;
const SHIFT: f32 = 0.25;

fn rule(x: f32) -> Tearing {
    let ends = [0.0, WIDE].map(|z| Vec3::new(x, 0.0, z));
    let mut rule = Tearing::new(1.0).along(ends, 0.05);
    rule.speed = 20.0;
    rule
}

fn middle(soft: &Soft) -> f32 {
    let at = soft.places().iter().map(|at| at.x);
    let [low, high] = at.fold([f32::MAX, f32::MIN], |[low, high], x| {
        [low.min(x), high.max(x)]
    });
    f32::midpoint(low, high)
}

pub(crate) fn tear(world: &mut World, id: SoftId, x: f32, dt: f32) -> [SoftId; 2] {
    world.soft_mut(id).unwrap().set_tearing(Some(rule(x)));
    for _ in 0..200 {
        let pull = |at: Vec3| Vec3::new(x + (at.x - x) * 1.25, at.y, at.z);
        world.lead(id, &pull, 0.0);
        world.step(dt, &|_| f32::NEG_INFINITY);
        let Some(tear) = world.tears().iter().find(|own| own.pieces.len() == 2) else {
            continue;
        };
        let mut both = [tear.pieces[0], tear.pieces[1]];
        both.sort_by(|a, b| {
            let at = |id: &SoftId| middle(world.soft(*id).unwrap());
            at(a).total_cmp(&at(b))
        });
        return both;
    }
    panic!("it did not come apart at {dt}");
}

pub(crate) fn pair_met(world: &World, [one, other]: [SoftId; 2]) -> bool {
    world.presses().iter().any(|press| {
        let both = [Some(press.soft.into()), press.other];
        both.contains(&Some(one.into())) && both.contains(&Some(other.into()))
    })
}

#[derive(Clone, Copy, Debug)]
struct Fall {
    speed: f32,
    turn: f32,
    upper_first: bool,
}

fn falls() -> impl Iterator<Item = Fall> {
    let each = [(0.0, 0.0), (0.0, 0.1), (3.0, 0.0), (8.0, 0.1)];
    let each = each.into_iter().flat_map(|own| [(own, false), (own, true)]);
    each.map(|((speed, turn), upper_first)| Fall {
        speed,
        turn,
        upper_first,
    })
}

type Put<'a> = (&'a Soft, f32);

fn lands(mut world: World, lower: &Soft, (upper, from): Put, (fall, dt): (Fall, f32)) -> usize {
    let mut lower = pinned(lower.clone().placed(Vec3::ZERO, Quat::IDENTITY));
    lower.set_tearing(None);
    let turn = Quat::from_rotation_y(fall.turn);
    let at = Vec3::new(-OVER, UP, 0.0) - turn * (Vec3::X * from);
    let mut upper = upper.clone().placed(at, turn);
    upper.set_tearing(None);
    upper.throw(Vec3::NEG_Y * fall.speed, Vec3::ZERO);
    let both = if fall.upper_first {
        let upper = world.add_soft(upper);
        [world.add_soft(lower), upper]
    } else {
        [world.add_soft(lower), world.add_soft(upper)]
    };
    let mut met = None;
    for step in 0..40 {
        world.step(dt, &|_| f32::NEG_INFINITY);
        met = met.or_else(|| pair_met(&world, both).then_some(step));
        let [lower, upper] = both.map(|id| world.soft(id).unwrap());
        assert!(
            !crosses(lower, upper),
            "through at {step}, {fall:?} at {dt}"
        );
    }
    met.unwrap_or_else(|| panic!("nothing met, {fall:?} at {dt}"))
}

fn shifted(grain: f32) -> Soft {
    let corners = [(0.0, 0.0), (WIDE, 0.0), (WIDE, WIDE), (0.0, WIDE)];
    let corners = corners.map(|(x, z)| Vec3::new(x + SHIFT, 0.0, z));
    Soft::cloth([corners], grained(grain))
}

fn parted(world: &mut World, soft: Soft, x: f32, dt: f32) -> [Soft; 2] {
    let id = world.add_soft(soft);
    tear(world, id, x, dt).map(|id| world.remove_soft(id).unwrap())
}

#[test]
fn a_torn_cloth_lands_on_a_torn_one_of_the_same_form_as_on_any_other() {
    let mid = WIDE * 0.5;
    for dt in RATES {
        for grain in [0.05, 0.025] {
            let soft = sheet(WIDE, WIDE, grained(grain));
            let mut world = World::default();
            let [lower, _] = parted(&mut world, soft.clone(), mid, dt);
            let [_, upper] = parted(&mut world, soft.clone(), mid, dt);
            let [_, far] = parted(&mut world, shifted(grain), SHIFT + mid, dt);
            let [_, alike] = parted(&mut World::default(), soft.clone(), mid, dt);
            let mut other = World::default();
            other.add_soft(soft.clone().placed(Vec3::Y * 9.0, Quat::IDENTITY));
            let [_, elsewhere] = parted(&mut other, soft, mid, dt);
            for fall in falls() {
                let way = (fall, dt);
                let wanted = lands(world.clone(), &lower, (&far, SHIFT), way);
                for upper in [&upper, &alike, &elsewhere] {
                    let met = lands(world.clone(), &lower, (upper, 0.0), way);
                    assert_eq!(met, wanted, "{fall:?}, {grain} at {dt}");
                }
                let kept = saved(&world);
                let [lower, upper] = [&lower, &upper].map(|own| {
                    let bytes = serde_json::to_vec(own).unwrap();
                    serde_json::from_slice::<Soft>(&bytes).unwrap()
                });
                assert_eq!(lands(kept, &lower, (&upper, 0.0), way), wanted);
            }
        }
    }
}

fn lies_as_it_was(mut world: World, parts: &[SoftId], told: &str) {
    for id in parts {
        world.soft_mut(*id).unwrap().put(Vec3::ZERO, Quat::IDENTITY);
    }
    for _ in 0..8 {
        world.step(RATES[1], &|_| f32::NEG_INFINITY);
        assert_eq!(world.presses(), [], "{told}");
        for id in parts {
            let fast = world.soft(*id).unwrap().energy();
            assert!(fast < 1e-12, "{told}: thrown with {fast}");
        }
    }
}

fn quarters(world: &mut World, soft: &Soft, dt: f32) -> Vec<SoftId> {
    let id = world.add_soft(soft.clone());
    let halves = tear(world, id, WIDE * 0.5, dt);
    let xs = [WIDE * 0.25, WIDE * 0.75];
    let each = halves.into_iter().zip(xs);
    each.flat_map(|(id, x)| tear(world, id, x, dt)).collect()
}

#[test]
fn the_lips_of_one_cloth_lie_in_each_other_after_more_tears_a_save_and_a_copy() {
    for dt in RATES {
        for grain in [0.05, 0.025] {
            let mut world = weightless();
            let soft = sheet(WIDE, WIDE, grained(grain));
            let parts = quarters(&mut world, &soft, dt);
            let told = |how: &str| format!("{how}, {grain} at {dt}");
            lies_as_it_was(world.clone(), &parts, &told("torn"));
            lies_as_it_was(saved(&world), &parts, &told("saved"));
            let own: Vec<Soft> = parts
                .iter()
                .map(|id| world.soft(*id).unwrap().clone())
                .collect();
            let mut back = world.clone();
            for id in &parts {
                back.remove_soft(*id).unwrap();
            }
            let again: Vec<SoftId> = own.iter().map(|own| back.add_soft(own.clone())).collect();
            lies_as_it_was(back, &again, &told("put back"));
            let far = Vec3::X * 5.0;
            for id in &parts {
                world.soft_mut(*id).unwrap().put(far, Quat::IDENTITY);
            }
            let copies: Vec<SoftId> = own.iter().map(|own| world.add_soft(own.clone())).collect();
            lies_as_it_was(world, &copies, &told("copied"));
        }
    }
}

#[test]
fn a_copy_of_a_torn_part_lands_on_what_the_first_was_torn_from() {
    for dt in RATES {
        for grain in [0.05, 0.025] {
            let mut world = World::default();
            let id = world.add_soft(sheet(WIDE, WIDE, grained(grain)));
            let [lower, upper] = tear(&mut world, id, WIDE * 0.5, dt);
            let [lower, copy] = [lower, upper].map(|id| world.soft(id).unwrap().clone());
            let [_, far] = parted(&mut world, shifted(grain), SHIFT + WIDE * 0.5, dt);
            for (id, x) in [(id, 5.0), (upper, 7.0)] {
                let own = world.soft_mut(id).unwrap();
                own.put(Vec3::X * x, Quat::IDENTITY);
            }
            for fall in falls() {
                let way = (fall, dt);
                let wanted = lands(world.clone(), &lower, (&far, SHIFT), way);
                let mut alone = world.clone();
                alone.remove_soft(id).unwrap();
                let met = lands(alone, &lower, (&copy, 0.0), way);
                assert_eq!(met, wanted, "{fall:?}, {grain} at {dt}");
            }
        }
    }
}
