use crate::thick::{RATES, dough, kinds, part, pass, places, sizes};
use crate::{block, dense, flat, slice};
use loom_physics::{Cloth, Kind, Matter, Panel, Piece, Quat, Soft, SoftId, Thick, Vec3, World};

pub(crate) const HIGH: f32 = 0.3;
pub(crate) const HALF: Vec3 = Vec3::new(0.1, 0.05, 0.1);

type Goes = Box<dyn Fn(&mut World, f32, f32)>;
type Pose = fn(Vec3, f32) -> Vec3;

pub(crate) fn cushion(fine: f32) -> Soft {
    Soft::stuffed([block(HALF)], 0.05 * fine)
}

pub(crate) fn cloth(fine: f32) -> Soft {
    let at = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = at.map(|(x, z)| Vec3::new(x, 0.0, z) * HALF.x);
    let of = Cloth {
        grain: 0.02 * fine,
        ..Cloth::default()
    };
    Soft::cloth([Panel::Four(corners)], of)
}

pub(crate) fn bendy(fine: f32) -> Soft {
    let slices = [-1.0, 0.0, 1.0].map(|at| slice(Vec3::X * at * HALF.x, 0.2, 0.02));
    let links = if fine < 1.0 { 8 } else { 4 };
    Soft::bendy(slices, Vec3::Z, 500.0, links)
}

fn straight(at: Vec3, by: f32) -> Vec3 {
    at + Vec3::Y * by
}

fn tilted(at: Vec3, by: f32) -> Vec3 {
    let edge = Vec3::new(-HALF.x, HALF.y, 0.0);
    edge + Quat::from_rotation_z(by / HALF.x) * (at - edge)
}

fn squeezed(at: Vec3, by: f32) -> Vec3 {
    at + Vec3::Y * by * (at.y / HALF.y + 1.0) * 0.5
}

fn led(world: &mut World, soft: Soft, pose: Pose) -> Goes {
    let id: SoftId = world.add_soft(soft);
    Box::new(move |world, by, _| world.lead(id, &|at| pose(at, by) + Vec3::Y * HIGH, 0.0))
}

fn carried(world: &mut World) -> Goes {
    let own = Piece::new(Kind::Moved, [block(Vec3::new(0.2, 0.05, 0.2))]);
    let id = world.add(own.placed(Vec3::Y * HIGH, Quat::IDENTITY));
    Box::new(move |world, by, dt| {
        world.carry(id, Vec3::Y * (HIGH + by), Quat::IDENTITY, dt);
    })
}

fn high(thick: &Thick) -> f32 {
    let all = places(thick).into_iter();
    let [count, sum] = all.fold([0.0, 0.0], |[count, sum], at| [count + 1.0, sum + at.y]);
    sum / count
}

fn under(thick: &Thick) -> f32 {
    sizes(thick)[0].y
}

struct Lies {
    world: World,
    thick: Thick,
    goes: Goes,
    dt: f32,
    told: fn(&Thick) -> f32,
}

impl Lies {
    fn new(matter: Matter, dt: f32, (up, on): (f32, &dyn Fn(&mut World) -> Goes)) -> Self {
        let mut world = World::default();
        let goes = on(&mut world);
        goes(&mut world, 0.0, dt);
        let mut thick = Thick::live(matter);
        let form = part(Vec3::splat(0.04), Vec3::Y * (HIGH + up + 0.045));
        assert!(thick.fill(form, Vec3::ZERO, &world, &flat) > 0.0);
        Self {
            world,
            thick,
            goes,
            dt,
            told: high,
        }
    }

    fn pass(&mut self, by: f32) {
        (self.goes)(&mut self.world, by, self.dt);
        pass((&mut self.world, &mut self.thick), &flat, self.dt, self.dt);
    }

    fn rests(&mut self, by: f32, told: &str) {
        let mut left = 6.0;
        while left > 0.0 && !self.thick.asleep() {
            self.pass(by);
            left -= self.dt;
        }
        assert!(self.thick.asleep(), "{told}: it still moves");
    }

    fn follows(&mut self, (speed, secs): (f32, f32), slack: f32, told: &str) -> bool {
        self.pass(0.0);
        self.rests(0.0, told);
        let was = (self.told)(&self.thick);
        let (mut by, mut took, mut next) = (0.0, 0.0, 0.0);
        let mut slept = false;
        while took < secs {
            by += speed * self.dt;
            took += self.dt;
            self.pass(by);
            slept |= self.thick.asleep();
            if took >= next {
                let went = (self.told)(&self.thick) - was;
                assert!((went - by).abs() < slack, "{told} {took}: {went} of {by}");
                next += 0.5;
            }
        }
        self.rests(by, told);
        let went = (self.told)(&self.thick) - was;
        assert!((went - by).abs() < slack, "{told}: {went} of {by}");
        slept
    }
}

fn goes_along(way: f32) {
    let poses: [(&str, Pose); 3] = [
        ("straight", straight),
        ("tilted", tilted),
        ("squeezed", squeezed),
    ];
    for (name, matter) in kinds() {
        for (what, pose) in poses {
            for speed in [9e-5, 3e-4, 9e-4] {
                for dt in RATES {
                    let told = format!("{name} {what} {} {dt}", speed * way);
                    let mut own = Lies::new(
                        matter,
                        dt,
                        (HALF.y, &|world| led(world, cushion(1.0), pose)),
                    );
                    let slept = own.follows((speed * way, 5.0), 1e-3, &told);
                    assert!(slept, "{told}: it was never asleep");
                }
            }
        }
    }
}

#[test]
fn it_goes_down_with_a_soft_thing_that_creeps_or_gives_way_under_it() {
    goes_along(-1.0);
}

#[test]
fn it_goes_up_with_a_soft_thing_that_creeps_or_swells_under_it() {
    goes_along(1.0);
}

fn far(way: f32) {
    for dt in RATES {
        let told = format!("{way} {dt}");
        let mut own = Lies::new(
            dough(),
            dt,
            (HALF.y, &|world| led(world, cushion(1.0), straight)),
        );
        let slept = own.follows((9e-4 * way, 20.0), 1e-3, &told);
        assert!(slept, "{told}: it was never asleep");
    }
}

#[test]
fn it_goes_down_with_a_soft_thing_for_as_long_as_that_creeps() {
    far(-1.0);
}

#[test]
fn it_goes_up_with_a_soft_thing_for_as_long_as_that_creeps() {
    far(1.0);
}

fn goes_with_platform(what: &str, up: f32, slack: f32) {
    let on = |world: &mut World| {
        let at = Vec3::Y * (HIGH + 0.1);
        if what == "board" {
            let own = Piece::new(Kind::Free, [dense(block(HALF), 500.0)]);
            world.add(own.placed(at, Quat::IDENTITY));
        }
        carried(world)
    };
    for speed in [-9e-4_f32, -9e-5, 9e-5, 9e-4] {
        for dt in RATES {
            let told = format!("{what} {speed} {dt}");
            let secs = if speed.abs() < 1e-4 { 30.0 } else { 12.0 };
            let mut own = Lies::new(dough(), dt, (up, &on));
            own.told = under;
            let slept = own.follows((speed, secs), slack, &told);
            assert!(slept || what != "platform", "{told}: it was never asleep");
        }
    }
}

#[test]
fn it_goes_along_with_a_platform_that_creeps() {
    goes_with_platform("platform", 0.05, 1e-3);
}

#[test]
fn it_goes_along_with_a_board_on_a_platform_that_creeps() {
    goes_with_platform("board", 0.15, 1.5e-3);
}

fn swapped(world: &mut World) -> Goes {
    let own = |by: f32| {
        let own = Piece::new(Kind::Fixed, [block(HALF)]);
        own.placed(Vec3::Y * (HIGH + by), Quat::IDENTITY)
    };
    let id = world.add(own(0.0));
    Box::new(move |world, by, _| *world.piece_mut(id).unwrap() = own(by))
}

fn goes_with_thin(make: fn(f32) -> Soft, up: f32) {
    for speed in [-9e-4_f32, -9e-5, 9e-5, 9e-4] {
        for dt in RATES {
            let told = format!("{speed} {dt}");
            let on = |world: &mut World| led(world, make(1.0), straight);
            let mut own = Lies::new(dough(), dt, (up, &on));
            let slept = own.follows((speed, 5.0), 1e-3, &told);
            assert!(slept, "{told}: it was never asleep");
        }
    }
}

#[test]
fn it_goes_along_with_a_cloth_that_creeps() {
    goes_with_thin(cloth, 0.001);
}

#[test]
fn it_goes_along_with_a_bendy_thing_that_creeps() {
    goes_with_thin(bendy, 0.01);
}

#[test]
fn it_goes_down_with_a_fixed_thing_that_is_swapped_for_one_a_little_lower() {
    for speed in [-9e-4, -9e-5] {
        for dt in RATES {
            let told = format!("{speed} {dt}");
            let mut own = Lies::new(dough(), dt, (HALF.y, &swapped));
            own.follows((speed, 15.0), 1e-3, &told);
        }
    }
}

#[test]
fn it_never_sleeps_on_a_fixed_thing_that_is_swapped_for_one_a_little_higher() {
    for dt in RATES {
        let mut own = Lies::new(dough(), dt, (HALF.y, &swapped));
        own.pass(0.0);
        pass((&mut own.world, &mut own.thick), &flat, dt, 3.0);
        assert!(own.thick.asleep(), "{dt}: it still moves");
        for by in [1e-5, 2e-5] {
            own.pass(by);
            assert!(!own.thick.asleep(), "{dt} {by}: it sleeps on");
        }
    }
}
