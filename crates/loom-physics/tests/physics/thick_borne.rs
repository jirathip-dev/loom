use crate::thick::{RATES, dough, part, pass, places, rests};
use crate::thick_creeps::{HALF, HIGH, bendy, cloth, cushion};
use crate::{block, flat};
use loom_physics::{Kind, Part, Piece, Quat, Soft, Thick, Thing, Vec2, Vec3, World};

const ASIDE: Vec3 = Vec3::new(0.9, HIGH, 0.0);

#[derive(Clone, Copy)]
enum Bears {
    Hard(Kind),
    Soft(fn(f32) -> Soft),
}

#[derive(Clone, Copy, PartialEq)]
enum Due {
    Sleeps,
    Wakes,
    Falls,
}

type Change = fn(&mut World, Thing, Bears);

#[derive(Clone)]
struct Stand {
    world: World,
    thick: Thick,
    bears: Bears,
    on: Thing,
    under: Option<Thing>,
}

fn board(kind: Kind, half: Vec3) -> Piece {
    Piece::new(kind, [block(half)])
}

fn tilt() -> Quat {
    Quat::from_rotation_z(0.1)
}

fn hold(world: &mut World, on: Thing, dt: f32) {
    match on {
        Thing::Piece(id) => {
            let moved = |own: &Piece| own.kind == Kind::Moved;
            if world.piece(id).is_some_and(moved) {
                world.carry(id, Vec3::Y * HIGH, Quat::IDENTITY, dt);
            }
        }
        Thing::Soft(id) => world.lead(id, &|at| at + Vec3::Y * HIGH, 0.0),
    }
}

fn swap(world: &mut World, on: Thing, bears: Bears, (fine, at, turn): (f32, Vec3, Quat)) {
    match (on, bears) {
        (Thing::Piece(id), Bears::Hard(kind)) => {
            let half = HALF * Vec3::new(1.0, fine, 1.0);
            *world.piece_mut(id).unwrap() = board(kind, half).placed(at, turn);
        }
        (Thing::Soft(id), Bears::Soft(make)) => {
            *world.soft_mut(id).unwrap() = make(fine).placed(at, turn);
        }
        _ => unreachable!(),
    }
}

fn put(world: &mut World, on: Thing, at: Vec3, turn: Quat) {
    match on {
        Thing::Piece(id) => world.put(id, at, turn),
        Thing::Soft(id) => world.soft_mut(id).unwrap().put(at, turn),
    }
}

const CHANGES: [(&str, Due, bool, Change); 12] = [
    ("nothing", Due::Sleeps, true, |_, _, _| {}),
    ("removed", Due::Falls, false, |world, on, _| match on {
        Thing::Piece(id) => drop(world.remove(id).unwrap()),
        Thing::Soft(id) => drop(world.remove_soft(id).unwrap()),
    }),
    ("put aside", Due::Falls, false, |world, on, _| {
        put(world, on, ASIDE, Quat::IDENTITY);
    }),
    ("put where it is", Due::Wakes, true, |world, on, _| {
        put(world, on, Vec3::Y * HIGH, Quat::IDENTITY);
    }),
    ("turned", Due::Wakes, false, |world, on, _| {
        put(world, on, Vec3::Y * HIGH, tilt());
    }),
    ("swapped, aside", Due::Falls, false, |world, on, bears| {
        swap(world, on, bears, (1.0, ASIDE, Quat::IDENTITY));
    }),
    ("swapped, turned", Due::Wakes, false, |world, on, bears| {
        swap(world, on, bears, (1.0, Vec3::Y * HIGH, tilt()));
    }),
    ("swapped, lower", Due::Wakes, false, |world, on, bears| {
        swap(
            world,
            on,
            bears,
            (1.0, Vec3::Y * (HIGH - 0.02), Quat::IDENTITY),
        );
    }),
    ("finer, aside", Due::Falls, false, |world, on, bears| {
        swap(world, on, bears, (0.5, ASIDE, Quat::IDENTITY));
    }),
    ("finer", Due::Wakes, true, |world, on, bears| {
        swap(world, on, bears, (0.5, Vec3::Y * HIGH, Quat::IDENTITY));
    }),
    ("slick", Due::Wakes, true, |world, on, _| match on {
        Thing::Piece(id) => world.piece_mut(id).unwrap().surface.friction = 0.0,
        Thing::Soft(id) => world.soft_mut(id).unwrap().surface.friction = 0.0,
    }),
    (
        "of another kind",
        Due::Wakes,
        true,
        |world, on, _| match on {
            Thing::Piece(id) => {
                let own = world.piece_mut(id).unwrap();
                own.kind = if own.kind == Kind::Fixed {
                    Kind::Moved
                } else {
                    Kind::Fixed
                };
            }
            Thing::Soft(id) => world.soft_mut(id).unwrap().rough = true,
        },
    ),
];

impl Stand {
    fn new(bears: Bears, dt: f32, told: &str) -> Self {
        let mut world = World::default();
        let at = Vec3::Y * HIGH;
        let (on, up) = match bears {
            Bears::Hard(kind) => {
                let own = board(kind, HALF).placed(at, Quat::IDENTITY);
                (world.add(own).into(), HALF.y)
            }
            Bears::Soft(make) => {
                let own = make(1.0).placed(at, Quat::IDENTITY);
                let top = own.skin().map(|(at, _)| at.y - HIGH).fold(0.0, f32::max);
                (world.add_soft(own).into(), top)
            }
        };
        let under = matches!(bears, Bears::Hard(Kind::Free)).then(|| {
            let low = Vec3::Y * (HIGH - 2.0 * HALF.y);
            let own = board(Kind::Fixed, HALF).placed(low, Quat::IDENTITY);
            world.add(own).into()
        });
        let mut own = Self {
            world,
            thick: Thick::live(dough()),
            bears,
            on,
            under,
        };
        hold(&mut own.world, on, dt);
        let form = part(Vec3::splat(0.04), Vec3::Y * (HIGH + up + 0.045));
        assert!(own.thick.fill(form, Vec3::ZERO, &own.world, &flat) > 0.0);
        let mut left = 8.0;
        while left > 0.0 && !own.thick.asleep() {
            own.pass(true, dt);
            left -= dt;
        }
        for _ in [0; 3] {
            own.pass(true, dt);
        }
        assert!(own.thick.asleep(), "{told}: it still moves");
        own
    }

    fn pass(&mut self, held: bool, dt: f32) {
        if held {
            hold(&mut self.world, self.on, dt);
        }
        pass((&mut self.world, &mut self.thick), &flat, dt, dt);
    }

    fn reread(&self) -> Self {
        let saved = serde_json::to_string(&(&self.world, &self.thick)).unwrap();
        let (world, thick) = serde_json::from_str(&saved).unwrap();
        Self {
            world,
            thick,
            ..*self
        }
    }

    fn high(&self) -> f32 {
        let all = places(&self.thick);
        all.iter().map(|at| at.y).fold(f32::INFINITY, f32::min)
    }

    fn changed(mut self, (due, held, change): (Due, bool, Change), dt: f32, told: &str) {
        let was = self.high();
        change(&mut self.world, self.on, self.bears);
        let mut woken = self.clone();
        woken.thick.wake();
        self.pass(held, dt);
        woken.pass(held, dt);
        if due == Due::Sleeps {
            assert!(self.thick.asleep(), "{told}: it woke");
            return;
        }
        assert!(!self.thick.asleep(), "{told}: it sleeps on");
        let [own, other] = [&self, &woken].map(|own| serde_json::to_string(&own.thick).unwrap());
        assert_eq!(
            own, other,
            "{told}: it goes otherwise than if woken by hand"
        );
        if due == Due::Falls {
            let mut took = 0.0;
            while took < 0.4 {
                self.pass(held, dt);
                took += dt;
            }
            let fell = was - self.high();
            let least = if self.under.is_some() { 0.09 } else { 0.25 };
            assert!(fell > least, "{told}: it fell by {fell}");
            let all = places(&self.thick);
            let far = all.iter().map(|at| at.x.hypot(at.z)).fold(0.0, f32::max);
            assert!(far < 0.15, "{told}: it was flung {far} aside");
            let on = Some(self.on);
            let loads = self.thick.loads();
            assert!(!loads.is_empty(), "{told}: it lies on nothing");
            assert!(loads.iter().all(|load| load.on != on), "{told}: stale");
        }
    }
}

fn wakes_on_any(name: &str, bears: Bears) {
    for dt in RATES {
        let stand = Stand::new(bears, dt, &format!("{name} {dt}"));
        for (what, due, held, change) in CHANGES {
            for (saved, own) in [("", stand.clone()), (", saved", stand.reread())] {
                let told = format!("{name} {dt}: {what}{saved}");
                own.changed((due, held, change), dt, &told);
            }
        }
    }
}

#[test]
fn it_wakes_on_any_change_of_a_fixed_thing_under_it() {
    wakes_on_any("fixed", Bears::Hard(Kind::Fixed));
}

#[test]
fn it_wakes_on_any_change_of_a_carried_thing_under_it() {
    wakes_on_any("carried", Bears::Hard(Kind::Moved));
}

#[test]
fn it_wakes_on_any_change_of_a_free_thing_under_it() {
    wakes_on_any("free", Bears::Hard(Kind::Free));
}

#[test]
fn it_wakes_on_any_change_of_a_stuffed_thing_under_it() {
    wakes_on_any("stuffed", Bears::Soft(cushion));
}

#[test]
fn it_wakes_on_any_change_of_a_cloth_under_it() {
    wakes_on_any("cloth", Bears::Soft(cloth));
}

#[test]
fn it_wakes_on_any_change_of_a_bendy_thing_under_it() {
    wakes_on_any("bendy", Bears::Soft(bendy));
}

#[test]
fn it_goes_to_the_new_ground_once_it_is_woken_for_that() {
    for dt in RATES {
        for by in [-0.1_f32, 0.02] {
            let told = format!("{dt} {by}");
            let mut world = World::default();
            let mut thick = Thick::live(dough());
            let form: Part = part(Vec3::splat(0.04), Vec3::Y * 0.045);
            assert!(thick.fill(form, Vec3::ZERO, &world, &flat) > 0.0);
            rests((&mut world, &mut thick), dt, 6.0, &told);
            let low = |thick: &Thick| {
                let all = places(thick);
                all.iter().map(|at| at.y).fold(f32::INFINITY, f32::min)
            };
            let was = low(&thick);
            let ground = |_: Vec2| by;
            thick.wake();
            pass((&mut world, &mut thick), &ground, dt, 1.0);
            let went = low(&thick) - was;
            assert!((went - by).abs() < 5e-3, "{told}: {went}");
        }
    }
}
