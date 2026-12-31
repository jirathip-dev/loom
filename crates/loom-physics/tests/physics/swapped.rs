use crate::saved_before::{
    BASE_FLOOR, FAR, Id, Own, RATES, SIDE, Scene, as_before, filled, things,
};
use crate::thick::{dough, part};
use crate::water::BASE;
use loom_physics::{Kind, Thick, Thing, Vec2, Vec3, World};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

const OVER: f32 = 0.35;
const LEGS: usize = 6;

#[derive(Clone, Copy, Debug)]
enum Way {
    Put,
    New,
    Earlier,
    Elsewhere,
    Alone,
}

const WAYS: [Way; 5] = [Way::Put, Way::New, Way::Earlier, Way::Elsewhere, Way::Alone];

#[derive(Clone, Copy, Debug)]
enum When {
    Before,
    Within,
    Twice,
}

#[derive(Clone)]
struct All {
    scene: Scene,
    thick: Thick,
    id: Id,
    copies: [Own; 3],
}

fn floor(_: Vec2) -> f32 {
    BASE_FLOOR
}

fn again<T: Serialize + DeserializeOwned>(own: &T) -> T {
    serde_json::from_str(&serde_json::to_string(own).unwrap()).unwrap()
}

fn aged(own: &Own, to: u32) -> Own {
    let old = |mut own: Value, newer: &str| {
        own.as_object_mut().unwrap().remove(newer).unwrap();
        own["puts"] = to.into();
        own.to_string()
    };
    match own {
        Own::Hard(own) => {
            let own = old(serde_json::to_value(own).unwrap(), "turned");
            Own::Hard(serde_json::from_str(&own).unwrap())
        }
        Own::Soft(own) => {
            let own = old(serde_json::to_value(own).unwrap(), "laden");
            Own::Soft(serde_json::from_str(&own).unwrap())
        }
    }
}

fn heads(world: &mut World, id: Id, to: Vec3, dt: f32) {
    let falls = world.gravity * dt;
    match id {
        Id::Hard(id) => {
            let own = world.piece_mut(id).unwrap();
            own.velocity = (to - own.centre()) / dt - falls;
            own.spin = Vec3::ZERO;
        }
        Id::Soft(id) => {
            let own = world.soft_mut(id).unwrap();
            own.throw((to - own.centre()) / dt - falls, Vec3::ZERO);
        }
    }
}

impl All {
    fn new(own: &Own, dt: f32, old: Option<u32>, lump: bool) -> Self {
        let start = || {
            let mut scene = if lump {
                Scene::default()
            } else {
                filled(Kind::Fixed).0
            };
            let id = own.at(FAR).enters(&mut scene.0);
            let mut thick = Thick::live(dough());
            if lump {
                let at = Vec3::new(0.0, BASE_FLOOR + 0.02, 0.0);
                thick.fill(part(Vec3::splat(0.02), at), Vec3::ZERO, &scene.0, &floor);
            }
            let copies = [own.at(FAR), own.at(FAR), own.at(FAR)];
            let mut all = Self {
                scene,
                thick,
                id,
                copies,
            };
            all.goes(dt, 4);
            all
        };
        let mut all = start();
        let earlier = Own::of(all.id, &all.scene.0);
        let mut from = FAR;
        for to in [FAR + Vec3::Y * OVER, SIDE + Vec3::Y * OVER, SIDE] {
            for leg in 1..=LEGS {
                let share = f32::from(u8::try_from(leg).unwrap()) / 6.0;
                heads(&mut all.scene.0, all.id, from.lerp(to, share), dt);
                all.goes(dt, 1);
            }
            from = to;
        }
        heads(&mut all.scene.0, all.id, SIDE, dt);
        all.goes(dt, 4);
        let other = start();
        let elsewhere = Own::of(other.id, &other.scene.0);
        let copies = [earlier.clone(), elsewhere, earlier];
        all.copies = copies.map(|own| old.map_or(own.clone(), |to| aged(&own, to)));
        all.copies[2] = aged(&all.copies[2], 0);
        if let Some(to) = old {
            all.scene = as_before(&all.scene, to);
            if lump {
                all.goes(dt, 1);
            }
        }
        for x in [-0.09, -0.07, 0.07, 0.09] {
            let at = Vec3::new(x, BASE + 0.03, 0.0);
            all.scene.2.add(at, 0.001, Vec3::ZERO).unwrap();
        }
        all
    }

    fn follows(&mut self, dt: f32) {
        let (world, water, drops) = &mut self.scene;
        if self.thick.volume() > 0.0 {
            drops.step(dt, world, &floor);
            self.thick.step(dt, world, &floor);
        } else {
            water.step(dt, world, &floor);
            drops.step(dt, world, &floor);
        }
    }

    fn goes(&mut self, dt: f32, ticks: usize) {
        for _ in 0..ticks {
            self.scene.0.step(dt, &floor);
            self.follows(dt);
        }
    }

    fn acts(&mut self, way: Way, own: &Own) {
        let [earlier, elsewhere, alone] = self.copies.clone();
        let world = &mut self.scene.0;
        match way {
            Way::Put => self.id.is_put(world, FAR),
            Way::New => own.at(FAR).replaces(self.id, world),
            Way::Earlier => earlier.replaces(self.id, world),
            Way::Elsewhere => elsewhere.replaces(self.id, world),
            Way::Alone => alone.replaces(self.id, world),
        }
    }

    fn is_saved(&mut self) {
        self.scene = again(&self.scene);
        self.thick = again(&self.thick);
    }

    fn hits(&self) -> usize {
        let on = |own: Option<Thing>| own == Some(self.id.into());
        let (_, water, drops) = &self.scene;
        let hits = water.touches().iter().filter(|own| on(own.on)).count();
        let hits = hits + drops.landings().iter().filter(|own| on(own.on)).count();
        hits + self.thick.loads().iter().filter(|own| on(own.on)).count()
    }

    fn told(&self) -> String {
        let (world, water, drops) = &self.scene;
        let places: Vec<_> = world.pieces().map(|(_, own)| own.place()).collect();
        let softs: Vec<_> = world.softs().map(|(_, own)| own.centre()).collect();
        let frames = (water.frame(), drops.frame(), self.thick.frame());
        format!("{places:?} {softs:?} {frames:?}")
    }

    fn after(&self, (way, when, saved): (Way, When, bool), own: &Own, dt: f32) -> (String, usize) {
        let mut all = self.clone();
        let acts = |all: &mut Self| {
            all.acts(way, own);
            if saved {
                all.is_saved();
            }
        };
        match when {
            When::Before => {
                acts(&mut all);
                all.goes(dt, 1);
            }
            When::Within | When::Twice => {
                if matches!(when, When::Twice) {
                    all.id.is_put(&mut all.scene.0, SIDE);
                }
                all.scene.0.step(dt, &floor);
                acts(&mut all);
                all.follows(dt);
            }
        }
        let mut hits = all.hits();
        for _ in 0..2 {
            all.goes(dt, 1);
            hits += all.hits();
        }
        (all.told(), hits)
    }
}

fn has_no_way_behind_it(at: usize) {
    let (name, own) = &things()[at];
    let mut wrong = Vec::new();
    for lump in [false, true] {
        for dt in RATES {
            for old in [None, Some(0), Some(1)] {
                let all = All::new(own, dt, old, lump);
                for way in WAYS {
                    for when in [When::Before, When::Within, When::Twice] {
                        let told = format!("{name} {way:?} {when:?} at {dt}, {old:?}, {lump}");
                        let (goes, hits) = all.after((way, when, false), own, dt);
                        let (again, more) = all.after((way, when, true), own, dt);
                        if hits + more > 0 {
                            wrong.push(format!("{told}: it met {hits}, and saved {more}"));
                        }
                        if goes != again {
                            wrong.push(format!("{told}: saved it goes on otherwise"));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_free_thing_put_or_swapped_has_no_way_behind_it() {
    has_no_way_behind_it(0);
}

#[test]
fn a_moved_thing_put_or_swapped_has_no_way_behind_it() {
    has_no_way_behind_it(1);
}

#[test]
fn a_stuffed_thing_put_or_swapped_has_no_way_behind_it() {
    has_no_way_behind_it(2);
}

#[test]
fn a_cloth_put_or_swapped_has_no_way_behind_it() {
    has_no_way_behind_it(3);
}

#[test]
fn a_leaf_put_or_swapped_has_no_way_behind_it() {
    has_no_way_behind_it(4);
}
