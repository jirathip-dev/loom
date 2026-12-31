use crate::saved_before::{Id, Own, RATES, things};
use crate::{TICK, flat};
use loom_physics::{Bead, Drops, Quat, Vec3, World};

const HALF: f32 = 0.025;

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Before,
    Within,
}

#[derive(Clone)]
struct Wet {
    world: World,
    drops: Drops,
    id: Id,
}

fn middle(own: &Own) -> Vec3 {
    match own {
        Own::Hard(own) => own.centre(),
        Own::Soft(own) => own.centre(),
    }
}

fn throws(world: &mut World, id: Id) {
    let (speed, spin) = (Vec3::new(0.5, -0.3, 0.2), Vec3::new(2.0, 5.0, -1.0));
    match id {
        Id::Hard(id) => {
            let own = world.piece_mut(id).unwrap();
            (own.velocity, own.spin) = (speed, spin);
        }
        Id::Soft(id) => world.soft_mut(id).unwrap().throw(speed, spin),
    }
}

impl Wet {
    fn new(own: &Own, dt: f32) -> Self {
        let mut world = World::default();
        let id = own.at(Vec3::Y * (HALF + 0.001)).enters(&mut world);
        let drops = Drops::default();
        let mut all = Self { world, drops, id };
        all.goes(dt, 0.5);
        for x in [-0.01, 0.0, 0.01] {
            let over = Vec3::new(x, HALF + 0.004, 0.0);
            let at = middle(&Own::of(id, &all.world)) + over;
            all.drops.add(at, 0.001, Vec3::ZERO).unwrap();
        }
        all.goes(dt, 0.1);
        let lie = all.drops.beads().filter(|own| own.on == Some(id.into()));
        assert_eq!(lie.count(), 3, "they lie on it");
        all
    }

    fn goes(&mut self, dt: f32, seconds: f32) {
        let mut left = seconds;
        while left > dt * 0.5 {
            self.world.step(dt, &flat);
            self.drops.step(dt, &self.world, &flat);
            left -= dt;
        }
    }

    fn without_beds(&self) -> Self {
        let mut saved = serde_json::to_value(&self.drops).unwrap();
        saved.as_object_mut().unwrap().remove("beds").unwrap();
        Self {
            drops: serde_json::from_value(saved).unwrap(),
            ..self.clone()
        }
    }

    fn told(&self) -> Vec<(Vec3, Vec3, bool)> {
        let on = Some(self.id.into());
        let told = |own: Bead| (own.at, own.velocity, own.on == on);
        self.drops.beads().map(told).collect()
    }

    fn after(
        &self,
        own: &Own,
        (put, thrown, when): (bool, bool, When),
        dt: f32,
        anew: bool,
    ) -> Vec<Vec<(Vec3, Vec3, bool)>> {
        let mut all = self.clone();
        if when == When::Within {
            all.world.step(dt, &flat);
        }
        let old = Own::of(all.id, &all.world);
        let at = middle(&old);
        let new = if put { old.at(at) } else { own.at(at) };
        match (anew, put) {
            (true, _) => {
                match all.id {
                    Id::Hard(id) => drop(all.world.remove(id)),
                    Id::Soft(id) => drop(all.world.remove_soft(id)),
                }
                all.id = new.enters(&mut all.world);
            }
            (false, true) => all.id.is_put(&mut all.world, at),
            (false, false) => new.replaces(all.id, &mut all.world),
        }
        if thrown {
            throws(&mut all.world, all.id);
        }
        if when == When::Before {
            all.world.step(dt, &flat);
        }
        all.drops.step(dt, &all.world, &flat);
        let mut told = vec![all.told()];
        for _ in 0..4 {
            all.goes(dt, dt);
            told.push(all.told());
        }
        told
    }
}

#[test]
fn drops_are_let_go_by_what_is_put_or_swapped_under_them_as_by_what_is_taken_out() {
    for (name, own) in &things()[..4] {
        for dt in RATES {
            let start = Wet::new(own, dt);
            for (saved, start) in [(false, start.clone()), (true, start.without_beds())] {
                for put in [false, true] {
                    for thrown in [false, true] {
                        for when in [When::Before, When::Within] {
                            let act = (put, thrown, when);
                            let [one, other] =
                                [false, true].map(|anew| start.after(own, act, dt, anew));
                            assert_eq!(one, other, "{name} at {dt}, {act:?}, older save {saved}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn drops_saved_before_it_was_known_what_they_lie_on_go_along_with_that() {
    let own = &things()[1].1;
    let mut start = Wet::new(own, TICK);
    let Id::Hard(id) = start.id else {
        unreachable!()
    };
    let at = start.world.piece(id).unwrap().centre();
    let to = at + Vec3::X * 0.01;
    start.world.carry(id, to, Quat::IDENTITY, TICK);
    let ends = [start.clone(), start.without_beds()].map(|mut all| {
        all.goes(TICK, TICK);
        all.told()
    });
    assert_eq!(ends[0], ends[1]);
    assert!(ends[0].iter().all(|own| own.2), "they lie on it still");
}
