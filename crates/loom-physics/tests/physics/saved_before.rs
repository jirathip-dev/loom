use crate::drops_soft::{leaf, stuffed};
use crate::water::{BASE, THICK, cup, deep, pass};
use crate::{TICK, cube, dense, orb};
use loom_physics::{
    Cloth, Drops, Kind, Panel, Piece, PieceId, Quat, Soft, SoftId, Thing, Vec2, Vec3, Water, World,
};
use serde_json::Value;
use std::ops::Range;

pub(crate) const RATES: [f32; 3] = [1.0 / 24.0, TICK, 1.0 / 144.0];
pub(crate) const SIDE: Vec3 = Vec3::new(-0.15, BASE + 0.015, 0.0);
pub(crate) const FAR: Vec3 = Vec3::new(0.15, BASE + 0.015, 0.0);
pub(crate) const BASE_FLOOR: f32 = BASE - THICK;
const OLD: [u32; 2] = [0, 1];

pub(crate) type Scene = (World, Water, Drops);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Id {
    Hard(PieceId),
    Soft(SoftId),
}

impl Id {
    pub(crate) fn is_put(self, world: &mut World, at: Vec3) {
        match self {
            Self::Hard(id) => world.put(id, at, Quat::IDENTITY),
            Self::Soft(id) => world.soft_mut(id).unwrap().put(at, Quat::IDENTITY),
        }
    }
}

impl From<Id> for Thing {
    fn from(own: Id) -> Self {
        match own {
            Id::Hard(id) => id.into(),
            Id::Soft(id) => id.into(),
        }
    }
}

#[derive(Clone)]
pub(crate) enum Own {
    Hard(Box<Piece>),
    Soft(Box<Soft>),
}

impl From<Piece> for Own {
    fn from(own: Piece) -> Self {
        Self::Hard(own.into())
    }
}

impl From<Soft> for Own {
    fn from(own: Soft) -> Self {
        Self::Soft(own.into())
    }
}

impl Own {
    pub(crate) fn at(&self, at: Vec3) -> Self {
        match self.clone() {
            Self::Hard(own) => own.placed(at, Quat::IDENTITY).into(),
            Self::Soft(own) => own.placed(at, Quat::IDENTITY).into(),
        }
    }

    pub(crate) fn enters(self, world: &mut World) -> Id {
        match self {
            Self::Hard(own) => Id::Hard(world.add(*own)),
            Self::Soft(own) => Id::Soft(world.add_soft(*own)),
        }
    }

    pub(crate) fn replaces(self, id: Id, world: &mut World) {
        match (self, id) {
            (Self::Hard(own), Id::Hard(id)) => *world.piece_mut(id).unwrap() = *own,
            (Self::Soft(own), Id::Soft(id)) => *world.soft_mut(id).unwrap() = *own,
            _ => unreachable!(),
        }
    }

    pub(crate) fn of(id: Id, world: &World) -> Self {
        match id {
            Id::Hard(id) => world.piece(id).unwrap().clone().into(),
            Id::Soft(id) => world.soft(id).unwrap().clone().into(),
        }
    }

    fn leaves(id: Id, world: &mut World) -> Self {
        match id {
            Id::Hard(id) => world.remove(id).unwrap().into(),
            Id::Soft(id) => world.remove_soft(id).unwrap().into(),
        }
    }
}

fn floor(_: Vec2) -> f32 {
    BASE_FLOOR
}

pub(crate) fn things() -> [(&'static str, Own); 5] {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.025, 0.0, z * 0.025));
    let of = Cloth {
        grain: 0.01,
        ..Cloth::default()
    };
    let hard = |kind| Piece::new(kind, [dense(cube(0.025), 500.0)]).into();
    [
        ("free", hard(Kind::Free)),
        ("moved", hard(Kind::Moved)),
        ("stuffed", stuffed(orb(0.025), 0.015).into()),
        ("cloth", Soft::cloth([Panel::Four(corners)], of).into()),
        ("leaf", leaf(0.05, 0.05, 0.001, 4).into()),
    ]
}

pub(crate) fn filled(kind: Kind) -> (Scene, PieceId) {
    let mut world = World::default();
    let id = world.add(cup(kind, 0.03, 0.1, THICK));
    let mut water = Water::live();
    water.fill(deep(0.03, 0.03), Vec3::ZERO, &world, &floor);
    ((world, water, Drops::default()), id)
}

fn beside(own: &Own, dt: f32) -> (Scene, [Id; 2]) {
    let (mut scene, _) = filled(Kind::Fixed);
    let ids = [SIDE, FAR + Vec3::X * 0.3].map(|at| own.at(at).enters(&mut scene.0));
    for _ in 0..4 {
        goes(&mut scene, dt);
    }
    (scene, ids)
}

fn goes((world, water, drops): &mut Scene, dt: f32) {
    pass((world, water), &floor, dt, 1);
    drops.step(dt, world, &floor);
}

fn numbers(saved: &mut Value, to: u32) {
    for kind in ["pieces", "softs"] {
        for own in saved["before"][kind].as_array_mut().unwrap() {
            own[1] = to.into();
        }
    }
}

pub(crate) fn as_before((world, water, drops): &Scene, to: u32) -> Scene {
    let mut world = serde_json::to_value(world).unwrap();
    let without = |own: &mut Value, names: &[&str]| {
        let own = own.as_object_mut().unwrap();
        for name in names {
            own.remove(*name).unwrap();
        }
    };
    without(&mut world, &["puts", "came", "lent", "bedded"]);
    for own in world["pieces"].as_array_mut().unwrap() {
        without(own, &["turned"]);
        own["puts"] = to.into();
    }
    for own in world["softs"]["each"].as_array_mut().unwrap() {
        without(own, &["laden"]);
        own["puts"] = to.into();
    }
    let [mut water, mut drops] = [serde_json::to_value(water), serde_json::to_value(drops)]
        .map(|own| own.expect("it is saved"));
    without(&mut drops, &["beds"]);
    numbers(&mut water, to);
    numbers(&mut drops, to);
    let world = serde_json::from_str(&world.to_string()).unwrap();
    let water = serde_json::from_str(&water.to_string()).unwrap();
    (
        world,
        water,
        serde_json::from_str(&drops.to_string()).unwrap(),
    )
}

type Act = fn(&mut World, [Id; 2], &Own);

const ACTS: [(&str, Act); 9] = [
    ("goes on", |_, _, _| {}),
    ("is put", |world, [id, _], _| id.is_put(world, FAR)),
    ("is put twice", |world, [id, _], _| {
        id.is_put(world, Vec3::Y);
        id.is_put(world, FAR);
    }),
    ("is put after others", |world, [id, other], own| {
        own.at(Vec3::Y * 2.0).enters(world);
        other.is_put(world, Vec3::Y);
        id.is_put(world, FAR);
    }),
    ("is swapped for a new one", |world, [id, _], own| {
        own.at(FAR).replaces(id, world);
    }),
    (
        "is swapped for one like another",
        |world, [id, other], _| {
            Own::of(other, world).replaces(id, world);
        },
    ),
    ("is swapped for one taken out", |world, [id, other], _| {
        Own::leaves(other, world).replaces(id, world);
    }),
    ("is taken out", |world, [id, _], _| {
        Own::leaves(id, world);
    }),
    ("is taken out and another put in", |world, [id, _], own| {
        Own::leaves(id, world);
        own.at(FAR).enters(world);
    }),
];

fn told((world, water, drops): &Scene) -> String {
    let places: Vec<_> = world.pieces().map(|(_, own)| own.place()).collect();
    let softs: Vec<_> = world.softs().map(|(_, own)| own.centre()).collect();
    let frames = (water.frame(), drops.frame());
    format!("{places:?} {softs:?} {frames:?}")
}

fn acts(scene: &Scene, ids: [Id; 2], own: &Own, dt: f32, act: Act) -> (String, usize) {
    let mut scene = scene.clone();
    for x in [-0.09, -0.07, 0.07, 0.09] {
        let at = Vec3::new(x, BASE + 0.03, 0.0);
        scene.2.add(at, 0.001, Vec3::ZERO).unwrap();
    }
    act(&mut scene.0, ids, own);
    let ids = ids.map(Thing::from);
    let on = |own: Option<Thing>| own.is_some_and(|on| ids.contains(&on));
    let mut hits = 0;
    for _ in 0..3 {
        goes(&mut scene, dt);
        let (_, water, drops) = &scene;
        hits += water.touches().iter().filter(|own| on(own.on)).count();
        hits += drops.landings().iter().filter(|own| on(own.on)).count();
    }
    (told(&scene), hits)
}

fn meets_nothing(kinds: Range<usize>) {
    for (name, own) in &things()[kinds] {
        for dt in RATES {
            let (now, ids) = beside(own, dt);
            let old = OLD.map(|number| (number, as_before(&now, number)));
            for (what, act) in ACTS {
                let (goes, hits) = acts(&now, ids, own, dt, act);
                assert_eq!(hits, 0, "{name} {what} at {dt}: it was met");
                for (number, old) in &old {
                    let told = format!("{name} {what} at {dt}, saved as {number}");
                    let (again, hits) = acts(old, ids, own, dt, act);
                    assert_eq!(hits, 0, "{told}: it was met");
                    assert!(goes == again, "{told}: it is not as it was");
                }
            }
        }
    }
}

#[test]
fn whatever_first_happens_to_a_hard_thing_in_an_older_save_meets_no_water_on_the_way() {
    meets_nothing(0..2);
}

#[test]
fn whatever_first_happens_to_a_soft_thing_in_an_older_save_meets_no_water_on_the_way() {
    meets_nothing(2..5);
}

fn goes_on(mut scene: Scene, dt: f32, name: &str, lead: impl Fn(&mut World, f32)) {
    let mut at = 0.0;
    let on = |scene: &mut Scene, ticks: usize, mut at: f32| {
        for _ in 0..ticks {
            at += dt;
            lead(&mut scene.0, at);
            goes(scene, dt);
        }
        at
    };
    for ticks in [1, 2, 4] {
        at = on(&mut scene, ticks, at);
        let old = OLD.map(|number| (number, as_before(&scene, number)));
        let mut now = scene.clone();
        on(&mut now, 2, at);
        for (number, mut old) in old {
            on(&mut old, 2, at);
            let same = told(&now) == told(&old);
            assert!(same, "{name} at {dt} after {at}, saved as {number}");
        }
    }
}

#[test]
fn what_falls_in_as_an_older_save_was_made_goes_on_as_if_it_had_not_stopped() {
    for (name, own) in things() {
        for dt in RATES {
            let (mut scene, _) = beside(&own, dt);
            own.at(Vec3::Y * (BASE + 0.08)).enters(&mut scene.0);
            goes_on(scene, dt, name, |_, _| {});
        }
    }
}

#[test]
fn a_cup_that_is_carried_as_an_older_save_was_made_goes_on_as_if_it_had_not_stopped() {
    for dt in RATES {
        let (scene, id) = filled(Kind::Moved);
        goes_on(scene, dt, "cup", |world, at| {
            world.carry(id, Vec3::new(at, BASE, 0.0), Quat::IDENTITY, dt);
        });
    }
}
