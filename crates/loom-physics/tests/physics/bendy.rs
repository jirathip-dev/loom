use crate::{TICK, flat, run};
use loom_physics::{Bound, Quat, Slice, Soft, SoftId, Vec2, Vec3, World};
use std::f32::consts::{FRAC_PI_2, PI};

pub(crate) const EAR: f32 = 0.24;
pub(crate) const BLADE: f32 = 0.3;

pub(crate) fn tapered(long: f32, sizes: [(f32, f32); 3], density: f32, links: u8) -> Soft {
    let slices = sizes.into_iter().zip([0.0, 0.5, 1.0]);
    let slices = slices.map(|((wide, thick), share)| Slice {
        at: Vec3::Y * (long * share),
        wide,
        thick,
    });
    Soft::bendy(slices, Vec3::X, density, links)
}

fn ear_of(density: f32) -> Soft {
    let sizes = [(0.05, 0.014), (0.08, 0.012), (0.03, 0.008)];
    let mut ear = tapered(EAR, sizes, density, 8);
    ear.firmness = 4e5;
    ear
}

fn blade_of(density: f32) -> Soft {
    let sizes = [(0.006, 6e-4), (0.005, 5e-4), (0.001, 2e-4)];
    let mut blade = tapered(BLADE, sizes, density, 6);
    blade.firmness = 5e9;
    blade
}

pub(crate) fn ear() -> Soft {
    ear_of(100.0)
}

pub(crate) fn blade() -> Soft {
    blade_of(700.0)
}

pub(crate) fn both() -> [(&'static str, Soft, f32); 2] {
    [("an ear", ear(), EAR), ("a blade", blade(), BLADE)]
}

pub(crate) fn both_heavier(times: f32) -> [(&'static str, Soft, f32); 2] {
    [
        ("an ear", ear_of(100.0 * times), EAR),
        ("a blade", blade_of(700.0 * times), BLADE),
    ]
}

pub(crate) fn planted(soft: Soft, long: f32) -> (World, SoftId, Bound) {
    let mut world = World::default();
    let tip = soft.bind(Vec3::Y * long);
    let id = world.add_soft(soft.held(Vec3::ZERO));
    run(&mut world, 240, &flat);
    assert!(world.soft(id).unwrap().asleep(), "it never stood still");
    (world, id, tip)
}

pub(crate) fn at(world: &World, id: SoftId, on: &Bound) -> Vec3 {
    world.soft(id).unwrap().at(on)
}

pub(crate) fn low(soft: &Soft) -> f32 {
    let skin = soft.skin().map(|(at, _)| at.y);
    skin.fold(f32::MAX, f32::min)
}

fn drift(world: &mut World, (id, marks): (SoftId, &[Bound]), ticks: u16) {
    let places = |world: &World| -> Vec<Vec3> {
        let soft = world.soft(id).unwrap();
        marks.iter().map(|mark| soft.at(mark)).collect()
    };
    let start = world.soft(id).unwrap().velocity() * TICK;
    let mut before: Vec<Vec3> = places(world).iter().map(|at| *at - start).collect();
    for _ in 0..ticks {
        let now = places(world);
        let flow = |at: Vec3| {
            let each = now.iter().zip(&before);
            let far = |now: &Vec3| now.distance_squared(at);
            let near = each.min_by(|a, b| far(a.0).total_cmp(&far(b.0)));
            near.map_or(Vec3::ZERO, |(now, before)| (*now - *before) / TICK)
        };
        world.blow(id, &flow);
        run(world, 1, &none);
        before = now;
    }
}

fn middles(soft: &Soft, long: f32) -> Vec<Bound> {
    let each = (0..=24_u8).map(|i| Vec3::Y * (long * f32::from(i) / 24.0));
    each.map(|at| soft.bind(at)).collect()
}

fn none(_: Vec2) -> f32 {
    f32::NAN
}

struct Bar {
    long: f32,
    wide: f32,
    thick: f32,
    density: f32,
    firmness: f32,
}

const BAR: Bar = Bar {
    long: 0.4,
    wide: 0.02,
    thick: 0.01,
    density: 500.0,
    firmness: 3e8,
};

impl Bar {
    fn soft(&self, links: u8) -> Soft {
        let slices = [0.0, self.long].map(|x| Slice {
            at: Vec3::X * x,
            wide: self.wide,
            thick: self.thick,
        });
        let mut soft = Soft::bendy(slices, Vec3::Z, self.density, links);
        (soft.firmness, soft.drag) = (self.firmness, 0.0);
        soft.held(Vec3::ZERO)
    }

    fn stiff(&self) -> f32 {
        self.firmness * self.thick * self.thick / 16.0 / self.density
    }
}

fn droop(soft: Soft, long: f32, dt: f32) -> f32 {
    let mut world = World::default();
    let tip = soft.bind(Vec3::X * long);
    let id = world.add_soft(soft);
    for _ in 0..600 {
        world.step(dt, &none);
    }
    assert!(world.soft(id).unwrap().asleep());
    -at(&world, id, &tip).y
}

#[test]
fn it_hangs_as_far_as_a_beam_of_its_size_does_however_finely_it_is_cut() {
    let far = 9.81 * BAR.long.powi(4) / (8.0 * BAR.stiff());
    for links in [2, 3, 8, 24, 64] {
        for dt in [TICK, 0.004, 0.05] {
            let mut soft = BAR.soft(links);
            soft.damping = 20.0;
            let hangs = droop(soft, BAR.long, dt);
            let off = (hangs / far - 1.0).abs();
            assert!(off < 0.03, "{links} links, {dt} s: {hangs} for {far}");
        }
    }
}

#[test]
fn it_bends_less_along_its_width_and_when_it_is_firmer() {
    let flat = droop(BAR.soft(6), BAR.long, TICK);
    let edge = BAR.soft(6);
    let edge = edge.placed(Vec3::ZERO, Quat::from_rotation_x(FRAC_PI_2));
    let edge = droop(edge, BAR.long, TICK);
    assert!((edge / flat - 0.25).abs() < 0.02, "{edge} {flat}");
    let mut firm = BAR.soft(6);
    firm.firmness *= 3.0;
    let firm = droop(firm, BAR.long, TICK);
    assert!((firm / flat - 1.0 / 3.0).abs() < 0.02, "{firm} {flat}");
}

fn swings(links: u8, damping: f32, dt: f32) -> Vec<(f32, f32)> {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut soft = BAR.soft(links);
    soft.damping = damping;
    soft.throw(Vec3::ZERO, Vec3::Z * 3.0);
    let tip = soft.bind(Vec3::X * BAR.long);
    let id = world.add_soft(soft);
    let (mut last, mut high, mut found) = (0.0_f32, 0.0_f32, Vec::new());
    for tick in 0..600_u16 {
        world.step(dt, &none);
        let y = at(&world, id, &tip).y;
        high = high.max(y);
        if last < 0.0 && y >= 0.0 {
            found.push(((f32::from(tick) - y / (y - last)) * dt, high));
            high = 0.0;
        }
        last = y;
    }
    found
}

#[test]
fn it_swings_as_fast_as_a_beam_or_as_much_slower_as_it_is_told_to_with_few_links() {
    let beats = 3.516 / (2.0 * PI) * (BAR.stiff() / BAR.long.powi(4)).sqrt();
    let few = [
        (2, 0.004, 0.12),
        (2, TICK, 0.12),
        (3, 0.004, 0.06),
        (3, TICK, 0.06),
    ];
    let more = [4, 5, 8, 12, 24, 64].into_iter();
    let more = more.flat_map(|links| {
        let each = [(0.004, 0.05), (TICK, 0.05), (0.05, 0.08)];
        each.map(|(dt, most)| (links, dt, most))
    });
    for (links, dt, most) in few.into_iter().chain(more) {
        let found = swings(links, 0.0, dt);
        let (first, last) = (found[0], found[found.len() - 1]);
        let count = f32::from(u8::try_from(found.len() - 1).unwrap());
        let beat = count / (last.0 - first.0);
        let off = 1.0 - beat / beats;
        let which = format!("{links} links, {dt} s: {beat} for {beats}");
        assert!(count > 1.0 && (-0.001..most).contains(&off), "{which}");
    }
}

#[test]
fn it_comes_to_rest_as_soon_as_it_is_told() {
    let left = |damping: f32| {
        let found = swings(12, damping, 0.004);
        found[4].1 / found[1].1
    };
    let (long, short) = (left(1.0), left(6.0));
    assert!(short < long * 0.5, "{short} {long}");
    assert!(long < 1.0, "it swings further each time: {long}");
}

#[test]
fn what_is_held_in_two_places_sags_between_them_and_falls_once_let_go() {
    for (name, soft, long) in both() {
        let turn = Quat::from_rotation_z(-FRAC_PI_2);
        let (middle, ends) = (soft.bind(Vec3::Y * long * 0.5), [0.0, long]);
        let marks = ends.map(|y| soft.bind(Vec3::Y * y));
        let mut soft = soft.placed(Vec3::Y, turn);
        for y in ends {
            soft.hold(Vec3::Y * y);
        }
        let mut world = World::default();
        let id = world.add_soft(soft);
        run(&mut world, 300, &flat);
        assert!(world.soft(id).unwrap().asleep(), "{name} still moves");
        for (mark, y) in marks.iter().zip(ends) {
            let far = at(&world, id, mark).distance(Vec3::new(y, 1.0, 0.0));
            assert!(far < 1e-6, "{name} was held and went {far}");
        }
        let sag = 1.0 - at(&world, id, &middle).y;
        assert!(sag > 1e-5 && sag < long * 0.3, "{name} sags {sag}");
        world.soft_mut(id).unwrap().let_go();
        run(&mut world, 400, &flat);
        let soft = world.soft(id).unwrap();
        assert!(soft.asleep() && soft.centre().y < 0.03, "{name}");
    }
}

#[test]
fn free_in_air_that_goes_with_it_it_keeps_its_speed_and_its_spin() {
    for (name, mut soft, long) in both() {
        soft.drag = 0.0;
        let marks = middles(&soft, long);
        let mut soft = soft.placed(Vec3::Y * 9.0, Quat::from_rotation_x(0.7));
        soft.throw(Vec3::new(1.0, 0.5, -2.0), Vec3::new(2.0, 1.0, 4.0));
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(soft);
        let carried = |world: &World| {
            let soft = world.soft(id).unwrap();
            let (at, turn) = soft.place();
            (soft.velocity(), at, turn, soft.energy())
        };
        drift(&mut world, (id, &marks), 60);
        let before = carried(&world);
        drift(&mut world, (id, &marks), 120);
        let after = carried(&world);
        assert!(before.0.distance(after.0) < 1e-3, "{name} {}", after.0);
        assert!(after.3 < before.3 * 1.001, "{name} gains energy");
        assert!(after.3 > before.3 * 0.9, "{name} stops by itself");
    }
}

#[test]
fn from_the_softest_to_the_firmest_it_gains_no_energy_and_lies_still() {
    for firmness in [1e3, 1e6, 1e10] {
        for dt in [TICK, 0.05, 0.004] {
            for (name, mut soft, _) in both() {
                soft.firmness = firmness;
                soft = soft.placed(Vec3::Y * 0.4, Quat::from_rotation_z(0.6));
                let mut world = World::default();
                let id = world.add_soft(soft);
                let whole = |world: &World| {
                    let soft = world.soft(id).unwrap();
                    soft.energy() + soft.mass() * 9.81 * soft.centre().y
                };
                let most = whole(&world);
                let mut left = 12.0;
                while left > 0.0 && !world.soft(id).unwrap().asleep() {
                    world.step(dt, &flat);
                    left -= dt;
                    let now = whole(&world);
                    assert!(
                        now < most * 1.02,
                        "{name} {firmness} {dt}: {most} became {now}"
                    );
                }
                let soft = world.soft(id).unwrap();
                assert!(soft.asleep(), "{name} {firmness} {dt}");
                assert!(low(soft) > -0.004, "{name} {firmness} {dt}: {}", low(soft));
            }
        }
    }
}

#[test]
fn it_does_not_stop_on_its_way_back_however_much_it_is_damped() {
    for damping in [1.0, 10.0, 60.0] {
        for (name, mut soft, long) in both() {
            soft.damping = damping;
            let (mut world, id, tip) = planted(soft, long);
            let rest = at(&world, id, &tip);
            let shove = Vec3::Z * 4.0;
            for _ in 0..90 {
                world.blow(id, &|_| shove);
                run(&mut world, 1, &flat);
            }
            assert!(at(&world, id, &tip).distance(rest) > long * 0.1);
            run(&mut world, 1500, &flat);
            let far = at(&world, id, &tip).distance(rest);
            assert!(world.soft(id).unwrap().asleep(), "{name} {damping}");
            assert!(far < long * 0.03, "{name} {damping}: {far} from its rest");
        }
    }
}

#[test]
fn a_curl_a_ring_or_no_line_at_all_is_still_a_thing() {
    let slice = |at: Vec3| Slice {
        at,
        wide: 0.01,
        thick: 0.004,
    };
    let ring = (0..24_u8).map(|i| {
        let turn = f32::from(i) * 0.26;
        slice(Vec3::new(turn.sin(), turn.cos(), 0.0) * 0.1)
    });
    let bad = Slice {
        at: Vec3::NAN,
        wide: f32::NAN,
        thick: -1.0,
    };
    let odd = [
        Soft::bendy(ring, Vec3::Z, 300.0, 16),
        Soft::bendy([slice(Vec3::ZERO); 3], Vec3::ZERO, f32::NAN, 0),
        Soft::bendy([], Vec3::NAN, 1e30, 255),
        Soft::bendy([bad, slice(Vec3::X * 1e5), bad], Vec3::Y, 0.0, 9),
    ];
    for (which, soft) in odd.into_iter().enumerate() {
        let mut world = World::default();
        let id = world.add_soft(soft.placed(Vec3::Y * 0.3, Quat::IDENTITY));
        run(&mut world, 60, &flat);
        let soft = world.soft(id).unwrap();
        assert!(soft.centre().is_finite(), "{which}");
        assert!(soft.energy().is_finite() && soft.mass() > 0.0, "{which}");
    }
}
