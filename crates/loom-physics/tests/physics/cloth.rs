use crate::{TICK, after, flat, run, weightless, with_soft};
use loom_physics::{Cloth, Quat, Soft, SoftId, Vec3, World};

pub(crate) fn sheet(wide: f32, long: f32, of: Cloth) -> Soft {
    let corners = [(0.0, 0.0), (wide, 0.0), (wide, long), (0.0, long)];
    Soft::cloth([corners.map(|(x, z)| Vec3::new(x, 0.0, z))], of)
}

pub(crate) fn grained(grain: f32) -> Cloth {
    Cloth {
        grain,
        ..Cloth::default()
    }
}

pub(crate) const fn woven([thick, weight, bend, grain]: [f32; 4]) -> Cloth {
    Cloth {
        thick,
        weight,
        bend,
        grain,
    }
}

pub(crate) fn coarse() -> Cloth {
    grained(0.1)
}

pub(crate) fn strain(now: &Soft, rest: &Soft) -> [f32; 2] {
    let long = |soft: &Soft, a: u32, b: u32| {
        let at = |node: u32| soft.places()[usize::try_from(node).unwrap()];
        at(a).distance(at(b))
    };
    let sides = now.faces().iter();
    let sides = sides.flat_map(|[a, b, c]| [[*a, *b], [*b, *c], [*c, *a]]);
    sides.fold([0.0_f32; 2], |[least, most], [a, b]| {
        let by = long(now, a, b) / long(rest, a, b) - 1.0;
        [least.min(by), most.max(by)]
    })
}

pub(crate) fn lowest(soft: &Soft) -> f32 {
    let each = soft.places().iter().map(|at| at.y);
    each.fold(f32::MAX, f32::min)
}

pub(crate) fn hung(of: Cloth) -> (World, SoftId, Soft) {
    let soft = sheet(1.0, 1.0, of).held(Vec3::ZERO).held(Vec3::X);
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(Vec3::Y * 2.0, Quat::IDENTITY));
    (world, id, soft)
}

#[test]
fn it_weighs_what_it_is_told_and_the_ground_bears_it() {
    let soft = sheet(1.5, 0.8, woven([0.001, 0.4, 5e-5, 0.1]));
    let mass = 1.5 * 0.8 * 0.4;
    assert!((soft.mass() / mass - 1.0).abs() < 0.001, "{}", soft.mass());
    let (mut world, id) = with_soft(
        World::default(),
        soft.placed(Vec3::Y * 0.05, Quat::IDENTITY),
    );
    run(&mut world, 20, &flat);
    let mut borne = 0.0;
    for _ in 0..10 {
        run(&mut world, 1, &flat);
        let each = world.presses().iter();
        let each = each.filter(|press| press.soft == id && press.other.is_none());
        borne += each.map(|press| press.force).sum::<f32>() / 10.0;
    }
    let load = mass * 9.81;
    assert!((borne / load - 1.0).abs() < 0.05, "{borne} N for {load}");
}

#[test]
fn it_hangs_as_long_as_it_is_from_where_it_is_pinned_and_sleeps() {
    let (mut world, id, rest) = hung(coarse());
    let soft = after(&mut world, 600, id);
    for corner in [Vec3::ZERO, Vec3::X] {
        let pin = corner + Vec3::Y * 2.0;
        assert!(soft.places().iter().any(|at| at.distance(pin) < 1e-5));
    }
    let long = 2.0 - lowest(soft);
    assert!(long > 0.97 && long < 1.05, "it hangs {long} m down");
    let [least, most] = strain(soft, &rest);
    assert!(least > -0.03 && most < 0.03, "{least} to {most}");
    assert!(soft.asleep());
}

#[test]
fn where_it_hangs_depends_on_neither_the_step_nor_its_parts() {
    let ends = [
        (1.0 / 60.0, 4),
        (1.0 / 30.0, 4),
        (1.0 / 120.0, 4),
        (1.0 / 60.0, 1),
        (1.0 / 60.0, 8),
    ];
    let ends = ends.map(|(dt, parts)| {
        let (mut world, id, _) = hung(coarse());
        world.substeps = parts;
        let mut gone = 0.0;
        while gone < 6.0 {
            world.step(dt, &flat);
            gone += dt;
        }
        world.soft(id).unwrap().places().to_vec()
    });
    let [first, others @ ..] = ends;
    for (at, other) in others.iter().enumerate() {
        let off = first.iter().zip(other).map(|(a, b)| a.distance(*b));
        let off = off.fold(0.0, f32::max);
        assert!(off < 0.04, "way {at} ends {off} m off");
    }
}

fn droop(bend: f32, grain: f32) -> f32 {
    let of = Cloth {
        bend,
        grain,
        ..Cloth::default()
    };
    let mut soft = sheet(0.1, 0.25, of);
    let clamped = soft.places().iter().copied().filter(|at| at.z < 0.051);
    let clamped: Vec<Vec3> = clamped.collect();
    for at in clamped {
        soft.hold(at);
    }
    let (mut world, id) = with_soft(World::default(), soft.placed(Vec3::Y, Quat::IDENTITY));
    run(&mut world, 240, &flat);
    1.0 - lowest(world.soft(id).unwrap())
}

#[test]
fn it_bends_as_a_strip_of_its_stiffness_does() {
    let load = 0.15 * 9.81;
    for grain in [0.05, 0.025] {
        let [soft, stiff] = [0.005_f32, 0.02].map(|bend| {
            let beam = load * 0.2_f32.powi(4) / (8.0 * bend);
            let droop = droop(bend, grain);
            let share = droop / beam;
            assert!(share > 0.5 && share < 2.0, "{droop} m for {beam}");
            droop
        });
        assert!((soft / stiff - 4.0).abs() < 0.5, "{soft} for {stiff}");
    }
}

fn tent(bend: f32) -> f32 {
    let side = |x: f32| {
        [
            Vec3::ZERO,
            Vec3::new(x, -0.2, 0.0),
            Vec3::new(x, -0.2, 0.3),
            Vec3::Z * 0.3,
        ]
    };
    let of = Cloth {
        bend,
        ..Cloth::default()
    };
    let mut soft = Soft::cloth([-0.2, 0.2].map(side), of);
    let ridge = soft.places().iter().copied().filter(|at| at.y > -0.001);
    for at in ridge.collect::<Vec<Vec3>>() {
        soft.hold(at);
    }
    let (mut world, id) = with_soft(World::default(), soft.placed(Vec3::Y * 0.5, Quat::IDENTITY));
    run(&mut world, 240, &flat);
    let ends = world.soft(id).unwrap().places().iter().map(|at| at.x);
    let [low, high] = ends.fold([0.0_f32; 2], |[low, high], x| [low.min(x), high.max(x)]);
    high - low
}

#[test]
fn it_keeps_the_fold_it_is_made_with_if_it_is_stiff() {
    let [limp, stiff] = [1e-6, 0.5].map(tent);
    assert!(
        stiff > 0.36 && stiff < 0.42,
        "stiff, it stands {stiff} wide"
    );
    assert!(limp < 0.2, "limp, it stands {limp} wide");
}

#[test]
fn what_is_made_bent_does_not_spin_by_itself() {
    let side = |x: f32| {
        [
            Vec3::ZERO,
            Vec3::new(x, -0.2, 0.0),
            Vec3::new(x * 0.7, -0.2, 0.3),
            Vec3::Z * 0.3,
        ]
    };
    let of = woven([0.001, 20.0, 2.0, 0.05]);
    let soft = Soft::cloth([-0.2, 0.2].map(side), of).placed(Vec3::Y, Quat::IDENTITY);
    let rest = soft.places().to_vec();
    let (mut world, id) = with_soft(weightless(), soft);
    let middle =
        |all: &[Vec3]| all.iter().sum::<Vec3>() / f32::from(u16::try_from(all.len()).unwrap());
    let off = |world: &World| {
        let now = world.soft(id).unwrap().places();
        let by = middle(now) - middle(&rest);
        let each = now.iter().zip(&rest);
        each.map(|(now, rest)| (*now - by).distance(*rest))
            .fold(0.0, f32::max)
    };
    for _ in 0..3 {
        let flatter = Vec3::new(1.2, 0.5, 1.0);
        world.lead(id, &|at| at * flatter + Vec3::Y, 0.0);
        run(&mut world, 1, &flat);
    }
    assert!(off(&world) > 0.05, "pressed by {}", off(&world));
    run(&mut world, 360, &flat);
    assert!(
        off(&world) < 0.03,
        "it turned or gave way by {}",
        off(&world)
    );
}

#[test]
fn it_streams_in_the_wind_and_hangs_once_that_is_gone() {
    let corners = [
        Vec3::ZERO,
        Vec3::X * 0.9,
        Vec3::new(0.9, 0.6, 0.0),
        Vec3::Y * 0.6,
    ];
    let mut soft = Soft::cloth([corners], coarse());
    for up in 0..7_u8 {
        soft.hold(Vec3::Y * (f32::from(up) * 0.1));
    }
    let (mut world, id) = with_soft(
        World::default(),
        soft.clone().placed(Vec3::Y, Quat::IDENTITY),
    );
    let out = |world: &World| world.soft(id).unwrap().centre();
    for tick in 0..240 {
        let nudge = if tick < 20 { 1.0 } else { 0.0 };
        world.blow(id, &|_| Vec3::Z * nudge);
        run(&mut world, 1, &flat);
    }
    assert!(out(&world).x < 0.35, "slack at {}", out(&world));
    let mut most = 0.0_f32;
    for _ in 0..240 {
        world.blow(id, &|at| Vec3::new(1.0, 0.0, 6.0 + at.y));
        world.step(TICK, &flat);
        let [_, by] = strain(world.soft(id).unwrap(), &soft);
        most = most.max(by);
    }
    assert!(out(&world).z > 0.3, "blown to {}", out(&world));
    assert!(most < 0.1, "stretched by {most}");
    run(&mut world, 360, &flat);
    assert!(out(&world).z.abs() < 0.15, "left at {}", out(&world));
}
