use crate::saved_before::{BASE_FLOOR, Id, Own, RATES, filled, things};
use crate::thick::{dough, part};
use crate::water::BASE;
use crate::{block, cube, dense};
use loom_physics::{Drops, Kind, Piece, Quat, Surface, Thick, Thing, Vec2, Vec3, Water, World};

const ROUND: f32 = std::f32::consts::TAU;
const LOW: f32 = BASE_FLOOR + 0.03;
const HIGH: f32 = BASE + 0.03;

#[derive(Clone, Copy, Debug)]
enum Way {
    Put,
    New,
    Seen,
    Added,
}

const WAYS: [Way; 4] = [Way::Put, Way::New, Way::Seen, Way::Added];

#[derive(Clone, Copy, Debug)]
enum What {
    Water,
    Drops,
    Thick,
    Both,
}

const WHATS: [What; 4] = [What::Water, What::Drops, What::Thick, What::Both];

#[derive(Clone, Copy, Debug)]
struct Goes {
    to: Vec3,
    speed: Vec3,
    spin: Vec3,
}

#[derive(Clone)]
struct Scene {
    world: World,
    water: Water,
    drops: Drops,
    thick: Thick,
    what: What,
    id: Id,
}

fn floor(_: Vec2) -> f32 {
    BASE_FLOOR
}

fn goes(world: &mut World, id: Id, how: Goes) {
    match id {
        Id::Hard(id) => {
            let own = world.piece_mut(id).unwrap();
            (own.velocity, own.spin) = (how.speed, how.spin);
        }
        Id::Soft(id) => world.soft_mut(id).unwrap().throw(how.speed, how.spin),
    }
}

fn stands(own: &Own) -> (Vec3, Quat) {
    match own {
        Own::Hard(own) => own.place(),
        Own::Soft(own) => (own.centre(), Quat::IDENTITY),
    }
}

fn seen(own: &Own, how: Goes, dt: f32) -> Own {
    let ends = |(at, turn): (Vec3, Quat)| {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = own.at(at).enters(&mut world);
        if let Id::Hard(id) = id {
            world.put(id, at, turn);
        }
        goes(&mut world, id, how);
        world.step(dt, &|_| f32::NAN);
        Own::of(id, &world)
    };
    let (at, turn) = stands(&ends((how.to, Quat::IDENTITY)));
    let own = ends((how.to * 2.0 - at, turn.inverse()));
    let off = stands(&own).0.distance(how.to);
    assert!(off < 1e-3, "{how:?}: it came to {off} from there");
    own
}

impl Scene {
    fn new(own: &Own, at: Vec3, what: What, dt: f32) -> Self {
        let ((mut world, mut water, _), cup) = filled(Kind::Fixed);
        let mut thick = Thick::live(dough());
        if matches!(what, What::Thick) {
            world.remove(cup);
            water.clear(&mut world);
            let middle = Vec3::Y * LOW;
            thick.fill(
                part(Vec3::new(0.02, 0.03, 0.02), middle),
                Vec3::ZERO,
                &world,
                &floor,
            );
        }
        let id = own.at(at).enters(&mut world);
        let mut all = Self {
            world,
            water,
            drops: Drops::default(),
            thick,
            what,
            id,
        };
        for _ in 0..4 {
            all.world.step(dt, &floor);
            all.follows(dt);
        }
        if matches!(what, What::Drops | What::Both) {
            all.drips();
        }
        all
    }

    fn drips(&mut self) {
        for x in [-2.0, -1.0, 0.0, 1.0, 2.0] {
            let at = Vec3::new(x * 0.012, HIGH + 0.006, 0.0);
            self.drops.add(at, 0.001, Vec3::ZERO).unwrap();
        }
    }

    fn follows(&mut self, dt: f32) {
        match self.what {
            What::Water => self.water.step(dt, &mut self.world, &floor),
            What::Drops => self.drops.step(dt, &self.world, &floor),
            What::Thick => self.thick.step(dt, &mut self.world, &floor),
            What::Both => {
                self.water.step(dt, &mut self.world, &floor);
                self.drops.step(dt, &self.world, &floor);
            }
        }
    }

    fn hits(&self) -> usize {
        let on = |own: Option<Thing>| own == Some(self.id.into());
        let hits = self.water.touches().iter().filter(|own| on(own.on)).count();
        let hits = hits
            + self
                .drops
                .landings()
                .iter()
                .filter(|own| on(own.on))
                .count();
        hits + self.thick.loads().iter().filter(|own| on(own.on)).count()
    }

    fn acts(&mut self, way: Way, own: &Own, how: Goes, dt: f32) {
        let world = &mut self.world;
        match way {
            Way::Put => self.id.is_put(world, how.to),
            Way::New => own.at(how.to).replaces(self.id, world),
            Way::Seen => seen(own, how, dt).replaces(self.id, world),
            Way::Added => {
                match self.id {
                    Id::Hard(id) => drop(world.remove(id)),
                    Id::Soft(id) => drop(world.remove_soft(id)),
                }
                self.id = own.at(how.to).enters(world);
            }
        }
        goes(world, self.id, how);
    }
}

fn place(id: Id, world: &World) -> String {
    match id {
        Id::Hard(id) => format!("{:?}", world.piece(id).unwrap().place()),
        Id::Soft(id) => format!("{:?}", world.soft(id).unwrap().centre()),
    }
}

fn met_on_no_way(name: &str, own: &Own, how: Goes, dt: f32) -> Vec<String> {
    let mut wrong = Vec::new();
    let far = Vec3::new(0.6, how.to.y, 0.0);
    for what in WHATS {
        let start = Scene::new(own, far, what, dt);
        for way in WAYS {
            let mut all = start.clone();
            all.world.step(dt, &floor);
            all.acts(way, own, how, dt);
            let was = place(all.id, &all.world);
            all.follows(dt);
            let (hits, now) = (all.hits(), place(all.id, &all.world));
            if hits > 0 || was != now {
                let told = format!("{name} {way:?} by {what:?} at {dt}, {how:?}");
                wrong.push(format!(
                    "{told}: it met {hits} and went from {was} to {now}"
                ));
            }
        }
    }
    wrong
}

fn passes() -> impl Iterator<Item = (f32, Goes)> {
    let to = Vec3::new(0.08, HIGH, 0.0);
    RATES.into_iter().flat_map(move |dt| {
        [0.1, 0.2].map(|by| {
            let (speed, spin) = (Vec3::X * by / dt, Vec3::ZERO);
            (dt, Goes { to, speed, spin })
        })
    })
}

#[test]
fn what_is_put_or_swapped_after_the_step_and_goes_away_from_matter_has_not_come_through_it() {
    let mut wrong = Vec::new();
    for (name, own) in things() {
        for (dt, how) in passes() {
            wrong.extend(met_on_no_way(name, &own, how, dt));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn bars() -> [(&'static str, Own); 2] {
    let bar = dense(block(Vec3::new(0.01, 0.01, 0.12)), 500.0);
    [("free", Kind::Free), ("moved", Kind::Moved)]
        .map(|(name, kind)| (name, Piece::new(kind, [bar]).into()))
}

#[test]
fn what_is_put_or_swapped_after_the_step_and_spins_has_not_gone_round_through_matter() {
    let mut wrong = Vec::new();
    let to = Vec3::new(0.07, HIGH, 0.0);
    for (name, own) in bars() {
        for dt in RATES {
            for turns in [-0.25, 0.25, 0.5, 0.9, 1.0] {
                let spin = Vec3::Y * (turns * ROUND / dt);
                let speed = Vec3::ZERO;
                wrong.extend(met_on_no_way(name, &own, Goes { to, speed, spin }, dt));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_is_swapped_where_it_stands_for_one_that_goes_has_not_come_through_matter() {
    let to = Vec3::new(0.08, HIGH, 0.0);
    for (name, own) in &things()[1..] {
        for dt in RATES {
            let (speed, spin) = (Vec3::X * 0.2 / dt, Vec3::ZERO);
            for what in WHATS {
                let mut all = Scene::new(own, to, what, dt);
                all.world.gravity = Vec3::ZERO;
                all.id.is_put(&mut all.world, to);
                all.world.step(dt, &floor);
                all.follows(dt);
                all.world.step(dt, &floor);
                let mut other = World::default();
                let there = Own::of(all.id, &all.world);
                let id = there.enters(&mut other);
                goes(&mut other, id, Goes { to, speed, spin });
                Own::of(id, &other).replaces(all.id, &mut all.world);
                all.follows(dt);
                assert_eq!(all.hits(), 0, "{name} by {what:?} at {dt}");
            }
        }
    }
}

#[test]
fn what_truly_goes_that_way_in_the_step_is_met() {
    let to = Vec3::new(0.08, HIGH, 0.0);
    let moved = |own: &Own, at: Vec3, how: Goes, what: What, dt: f32| {
        let mut all = Scene::new(own, at, what, dt);
        let cup = all.world.pieces().next().unwrap().0;
        all.world.remove(cup);
        all.world.gravity = Vec3::ZERO;
        goes(&mut all.world, all.id, how);
        all.world.step(dt, &|_| f32::NAN);
        all.follows(dt);
        all.hits()
    };
    let dt = RATES[1];
    let own = &things()[1].1;
    for what in [What::Water, What::Drops] {
        let (speed, spin) = (Vec3::X * 0.2 / dt, Vec3::ZERO);
        let hits = moved(own, to - Vec3::X * 0.2, Goes { to, speed, spin }, what, dt);
        assert!(hits > 0, "{what:?}");
        let (speed, spin) = (Vec3::ZERO, Vec3::Y * ROUND / dt);
        let at = to - Vec3::X * 0.01;
        let hits = moved(&bars()[1].1, at, Goes { to, speed, spin }, what, dt);
        assert!(hits > 0, "{what:?}");
    }
}

#[test]
fn what_was_put_and_went_through_drops_is_not_there_again_if_they_are_stepped_twice() {
    let to = Vec3::new(0.08, HIGH, 0.0);
    let from = to - Vec3::X * 0.2;
    for (name, own) in &things()[1..3] {
        for dt in RATES {
            let mut all = Scene::new(own, Vec3::new(0.6, HIGH, 0.0), What::Drops, dt);
            let cup = all.world.pieces().next().unwrap().0;
            all.world.remove(cup);
            all.world.gravity = Vec3::ZERO;
            all.id.is_put(&mut all.world, from);
            let (speed, spin) = (Vec3::X * 0.2 / dt, Vec3::ZERO);
            goes(&mut all.world, all.id, Goes { to, speed, spin });
            all.world.step(dt, &|_| f32::NAN);
            all.follows(dt);
            assert!(all.hits() > 0, "{name} at {dt}: it went through them");
            all.drops.clear();
            all.drips();
            all.follows(dt);
            assert_eq!(all.hits(), 0, "{name} at {dt}: it went nowhere since");
        }
    }
}

#[test]
fn what_is_put_or_swapped_before_the_step_and_bounces_in_it_has_not_come_through_what_it_hit() {
    let bounces = Surface {
        bounce: 1.0,
        friction: 0.0,
        rolling: 0.0,
    };
    let own = Piece::new(Kind::Free, [dense(cube(0.025), 500.0)]);
    let own = Own::from(own.with_surface(bounces));
    let wall = Piece::new(Kind::Fixed, [block(Vec3::new(0.01, 0.2, 0.2))]);
    let wall = wall.with_surface(bounces);
    let to = Vec3::new(0.12, HIGH, 0.0);
    for dt in RATES {
        let speed = Vec3::NEG_X * 0.2 / dt;
        let spin = Vec3::ZERO;
        let how = Goes { to, speed, spin };
        for what in WHATS {
            let start = Scene::new(&own, Vec3::new(0.6, to.y, 0.0), what, dt);
            for way in WAYS {
                let mut all = start.clone();
                let at = Vec3::new(0.055, BASE, 0.0);
                all.world.add(wall.clone().placed(at, Quat::IDENTITY));
                all.acts(way, &own, how, dt);
                all.world.step(dt, &floor);
                let told = format!("{way:?} by {what:?} at {dt}");
                let Id::Hard(id) = all.id else { unreachable!() };
                let speed = all.world.piece(id).unwrap().velocity.x;
                assert!(speed > 0.0, "{told}: it bounces, {speed}");
                all.follows(dt);
                assert_eq!(all.hits(), 0, "{told}");
            }
        }
    }
}
