use crate::saved_before::{BASE_FLOOR, Id, Own, RATES, things};
use crate::thick::{dough, part, places};
use crate::water::{BASE, THICK, cup, deep};
use crate::{block, cube, dense, slice, swings};
use loom_physics::{
    Drops, JointId, Kind, Part, Piece, PieceId, Quat, SeamId, Soft, Thick, Thing, Vec2, Vec3,
    Water, World,
};

const HALF: f32 = 0.025;
const CUP: Vec3 = Vec3::new(0.3, THICK, 0.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Was {
    Lay,
    Swam,
    Wet,
    Damp,
    Slept,
    Bore,
    Went,
    Hung,
}

const WERE: [Was; 8] = [
    Was::Lay,
    Was::Swam,
    Was::Wet,
    Was::Damp,
    Was::Slept,
    Was::Bore,
    Was::Went,
    Was::Hung,
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Up,
    Here,
    Beside,
    Aside,
    Dough,
    Water,
}

const PLACES: [To; 6] = [
    To::Up,
    To::Here,
    To::Beside,
    To::Aside,
    To::Dough,
    To::Water,
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Put,
    New,
    Copy,
}

const WAYS: [Way; 3] = [Way::Put, Way::New, Way::Copy];

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Before,
    Within,
    Twice,
}

const WHENS: [When; 3] = [When::Before, When::Within, When::Twice];

#[derive(Clone, Copy, Debug)]
enum Tie {
    Joint(JointId),
    Seam(SeamId),
}

#[derive(Clone)]
struct All {
    world: World,
    water: Water,
    drops: Drops,
    thick: Thick,
    id: Id,
    tie: Option<Tie>,
    copy: Own,
}

fn floor(_: Vec2) -> f32 {
    BASE_FLOOR
}

fn again<T: serde::Serialize + serde::de::DeserializeOwned>(own: &T) -> T {
    serde_json::from_str(&serde_json::to_string(own).unwrap()).unwrap()
}

fn middle(own: &Own) -> Vec3 {
    match own {
        Own::Hard(own) => own.centre(),
        Own::Soft(own) => own.centre(),
    }
}

type Told = Vec<(&'static str, Vec<f32>)>;

fn flat(own: &[f32], places: impl IntoIterator<Item = Vec3>) -> Vec<f32> {
    let places = places.into_iter().flat_map(|own| own.to_array());
    own.iter().copied().chain(places).collect()
}

fn throws(world: &mut World, id: Id, speed: Vec3, spin: Vec3) {
    match id {
        Id::Hard(id) => {
            let own = world.piece_mut(id).unwrap();
            (own.velocity, own.spin) = (speed, spin);
        }
        Id::Soft(id) => world.soft_mut(id).unwrap().throw(speed, spin),
    }
}

impl All {
    fn new(own: &Own, was: Was, dt: f32) -> Self {
        let mut world = World::default();
        let mut water = Water::live();
        let mut thick = Thick::live(dough());
        let low = Vec3::Y * BASE_FLOOR;
        let lump = part(Vec3::new(0.05, 0.02, 0.05), low + Vec3::Y * 0.02);
        thick.fill(lump, Vec3::ZERO, &world, &floor);
        world.add(cup(Kind::Fixed, 0.04, 0.08, THICK).placed(low + CUP, Quat::IDENTITY));
        let form = deep(0.04, 0.05);
        let form = Part {
            at: form.at + low + CUP - Vec3::Y * BASE,
            ..form
        };
        water.fill(form, Vec3::ZERO, &world, &floor);
        let mut at = low + Vec3::new(-0.3, HALF + 0.001, 0.0);
        match was {
            Was::Lay | Was::Damp => at = low + Vec3::Y * (0.041 + HALF),
            Was::Swam => at = low + CUP + Vec3::Y * (0.051 + HALF),
            Was::Went | Was::Hung => at.y += 0.3,
            Was::Wet | Was::Slept | Was::Bore => {}
        }
        let id = own.at(at).enters(&mut world);
        let mut all = Self {
            world,
            water,
            drops: Drops::default(),
            thick,
            id,
            tie: None,
            copy: own.clone(),
        };
        let mut left = all.begins(was, at);
        while left > dt * 0.5 {
            if matches!(was, Was::Wet | Was::Damp) && left < 0.1 && all.drops.beads().count() == 0 {
                for x in [-0.01, 0.0, 0.01] {
                    let at = middle(&Own::of(id, &all.world)) + Vec3::new(x, HALF + 0.004, 0.0);
                    all.drops.add(at, 0.001, Vec3::ZERO).unwrap();
                }
            }
            all.goes(dt);
            left -= dt;
        }
        all.copy = Own::of(id, &all.world);
        all.goes(dt);
        all
    }

    fn begins(&mut self, was: Was, at: Vec3) -> f32 {
        let id = self.id;
        let mut lasts = 0.6;
        match was {
            Was::Bore => {
                let over = Piece::new(Kind::Free, [dense(cube(0.015), 300.0)]);
                let up = at + Vec3::Y * (HALF + 0.017);
                self.world.add(over.placed(up, Quat::IDENTITY));
                lasts = 1.5;
            }
            Was::Slept => lasts = 1.5,
            Was::Went => {
                let (speed, spin) = (Vec3::new(0.4, 1.0, 0.2), Vec3::new(1.0, 7.0, 3.0));
                throws(&mut self.world, id, speed, spin);
                lasts = 0.1;
            }
            Was::Hung => {
                let nail = Piece::new(Kind::Fixed, [cube(0.01)]);
                let up = at + Vec3::Y * (HALF + 0.01);
                let nail = self.world.add(nail.placed(up, Quat::IDENTITY));
                self.tie = match id {
                    Id::Hard(id) => {
                        let hold = swings(1.0, 1.0, 0.0);
                        let tie = self.world.join([nail, id], up, Vec3::Y, hold);
                        tie.map(Tie::Joint)
                    }
                    Id::Soft(id) => self.world.sew(nail, id, up).map(Tie::Seam),
                };
            }
            Was::Lay | Was::Swam | Was::Wet | Was::Damp => {}
        }
        lasts
    }

    fn follows(&mut self, dt: f32) {
        self.water.step(dt, &mut self.world, &floor);
        self.thick.step(dt, &mut self.world, &floor);
        self.drops.step(dt, &self.world, &floor);
        self.drops.push(&mut self.world);
    }

    fn goes(&mut self, dt: f32) {
        self.world.step(dt, &floor);
        self.follows(dt);
    }

    fn acts(&mut self, own: &Own, (way, to, goes): (Way, To, bool), anew: bool) -> Vec3 {
        let world = &mut self.world;
        let from = middle(&Own::of(self.id, world));
        let to = match to {
            To::Up => from + Vec3::Y * 0.12,
            To::Here => from,
            To::Beside => from + Vec3::X * 0.02,
            To::Aside => Vec3::new(0.0, BASE_FLOOR + HALF, 0.3),
            To::Dough => Vec3::new(0.01, BASE_FLOOR + 0.04 + HALF, 0.0),
            To::Water => CUP + Vec3::Y * (BASE_FLOOR + 0.04 + HALF),
        };
        let new = match way {
            Way::Put => None,
            Way::New => Some(own.at(to)),
            Way::Copy => Some(self.copy.at(to)),
        };
        match self.tie.take() {
            Some(Tie::Joint(id)) => drop(world.unjoin(id)),
            Some(Tie::Seam(id)) => drop(world.unsew(id)),
            None => {}
        }
        if anew {
            let old = match self.id {
                Id::Hard(id) => Own::from(world.remove(id).unwrap()),
                Id::Soft(id) => Own::from(world.remove_soft(id).unwrap()),
            };
            self.id = new.unwrap_or_else(|| old.at(to)).enters(world);
        } else if let Some(new) = new {
            new.replaces(self.id, world);
        } else {
            self.id.is_put(world, to);
        }
        if goes {
            let (speed, spin) = (Vec3::new(0.5, -0.3, 0.2), Vec3::new(2.0, 5.0, -1.0));
            throws(&mut self.world, self.id, speed, spin);
            if let Id::Hard(id) = self.id {
                self.world
                    .press(id, Vec3::new(0.1, 0.2, 0.0), to + Vec3::X * 0.01);
            }
        }
        to
    }

    fn is_saved(&mut self) {
        self.world = again(&self.world);
        self.water = again(&self.water);
        self.drops = again(&self.drops);
        self.thick = again(&self.thick);
    }

    fn slot(&self, on: Option<Thing>) -> f32 {
        let hard = self.world.pieces().map(|own| Thing::from(own.0));
        let all: Vec<Thing> = hard
            .chain(self.world.softs().map(|own| own.0.into()))
            .collect();
        let at = on.map(|on| all.iter().position(|own| *own == on));
        match at {
            None => -1.0,
            Some(None) => -2.0,
            Some(Some(at)) => f32::from(u8::try_from(at).unwrap()),
        }
    }

    fn told_of_world(&self) -> Told {
        let hard = || self.world.pieces().map(|own| own.1);
        let soft = || self.world.softs().map(|own| own.1);
        let goes = hard().flat_map(|own| flat(&[], [own.centre(), own.velocity, own.spin]));
        let turns = hard().flat_map(|own| own.place().1.to_array());
        let places = soft().flat_map(|own| own.skin().flat_map(|own| own.0.to_array()));
        let sleeps = hard().map(Piece::asleep).chain(soft().map(Soft::asleep));
        let sleeps = sleeps.map(|own| f32::from(u8::from(own)));
        let knocks = self.world.knocks().iter().flat_map(|own| {
            let on = [Some(own.piece), own.other].map(|own| self.slot(own.map(Thing::from)));
            flat(&[on[0], on[1], own.speed, own.impulse], [own.at])
        });
        let presses = self
            .world
            .presses()
            .iter()
            .flat_map(|own| flat(&[self.slot(own.other), own.force, own.impulse], [own.at]));
        vec![
            ("hard", goes.collect()),
            ("turns", turns.collect()),
            ("soft", places.collect()),
            ("asleep", sleeps.collect()),
            ("knocks", knocks.collect()),
            ("presses", presses.collect()),
        ]
    }

    fn told(&self) -> Told {
        let touches = self.water.touches().iter();
        let touches = touches.flat_map(|own| flat(&[self.slot(own.on), own.area], [own.at]));
        let splashes = self
            .water
            .splashes()
            .iter()
            .flat_map(|own| flat(&[self.slot(own.on), own.speed, own.impulse], [own.at]));
        let beads = self.drops.beads();
        let beads =
            beads.flat_map(|own| flat(&[self.slot(own.on), own.wide], [own.at, own.velocity]));
        let landings = self
            .drops
            .landings()
            .iter()
            .flat_map(|own| flat(&[self.slot(own.on), own.speed, own.impulse], [own.at]));
        let loads = self.thick.loads().iter();
        let loads = loads.flat_map(|own| flat(&[self.slot(own.on), own.area], [own.at, own.push]));
        let mut all = self.told_of_world();
        all.extend([
            ("touches", touches.collect()),
            ("splashes", splashes.collect()),
            ("beads", beads.collect()),
            ("landings", landings.collect()),
            ("loads", loads.collect()),
            ("dough", flat(&[], places(&self.thick))),
            ("rests", vec![f32::from(u8::from(self.thick.asleep()))]),
        ]);
        all
    }

    fn after(
        &self,
        own: &Own,
        (act, when, saved): ((Way, To, bool), When, bool),
        dt: f32,
        anew: bool,
    ) -> Vec<Told> {
        let mut all = self.clone();
        if when == When::Twice {
            all.acts(own, act, anew);
        }
        if when != When::Before {
            all.world.step(dt, &floor);
        }
        all.acts(own, act, anew);
        if saved {
            all.is_saved();
        }
        if when == When::Before {
            all.goes(dt);
        } else {
            all.follows(dt);
        }
        let mut told = vec![all.told()];
        told[0].retain(|own| when == When::Before || own.0 != "knocks");
        for _ in 0..5 {
            all.goes(dt);
            told.push(all.told());
        }
        told
    }
}

fn apart(one: &[Told], other: &[Told]) -> Option<String> {
    let steps = one.iter().zip(other).enumerate();
    let each = steps.flat_map(|(step, (one, other))| {
        let each = one.iter().zip(other);
        each.map(move |((name, one), (_, other))| (step, *name, one, other))
    });
    let mut wrong = each.filter_map(|(step, name, one, other)| {
        let off = one.iter().zip(other).map(|(a, b)| (a - b).abs());
        let off = off.fold(0.0, f32::max);
        let told = || {
            format!(
                "step {step}, {name}: {} for {}, {off:e}",
                one.len(),
                other.len()
            )
        };
        (one.len() != other.len() || off > 0.0).then(told)
    });
    wrong.next()
}

fn all_things() -> Vec<(&'static str, Own)> {
    let slices = [0.0, 0.5, 1.0].map(|at| slice(Vec3::X * at * 0.05, 0.05, 0.002));
    let strip = Soft::bendy(slices, Vec3::Z, 500.0, 4);
    let slab = Piece::new(
        Kind::Free,
        [dense(block(Vec3::new(0.04, HALF, 0.02)), 900.0)],
    );
    let mut all = things().to_vec();
    all.push(("strip", strip.into()));
    all.push(("slab", slab.into()));
    all
}

const TURNS: usize = 5;

fn acts() -> Vec<((Way, To, bool), When, bool)> {
    let each = PLACES.into_iter().flat_map(|to| WAYS.map(|way| (way, to)));
    let each = each.flat_map(|(way, to)| [false, true].map(|goes| (way, to, goes)));
    let each = each.flat_map(|act| WHENS.map(|when| (act, when)));
    let each = each.flat_map(|(act, when)| [false, true].map(|saved| (act, when, saved)));
    each.collect()
}

fn differs(start: &All, own: &Own, act: ((Way, To, bool), When, bool), dt: f32) -> Option<String> {
    let [one, other] = [false, true].map(|anew| start.after(own, act, dt, anew));
    apart(&one, &other)
}

fn is_as_if_added(at: usize) {
    let (name, own) = &all_things()[at];
    let (acts, mut wrong) = (acts(), Vec::new());
    for (nth, was) in (at * WERE.len()..).zip(WERE) {
        let dt = RATES[nth % RATES.len()];
        let start = All::new(own, was, dt);
        for turn in 0..TURNS {
            let act = acts[(nth * 31 + turn * 47) % acts.len()];
            if let Some(told) = differs(&start, own, act, dt) {
                wrong.push(format!("{name} {was:?} at {dt}, {act:?}: {told}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_free_thing_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(0);
}

#[test]
fn a_moved_thing_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(1);
}

#[test]
fn a_stuffed_thing_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(2);
}

#[test]
fn a_cloth_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(3);
}

#[test]
fn a_leaf_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(4);
}

#[test]
fn a_strip_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(5);
}

#[test]
fn a_slab_put_or_swapped_is_as_if_added_there() {
    is_as_if_added(6);
}

#[test]
fn a_cloth_put_on_dough_on_both_sides_of_a_step_is_pushed_out_to_its_own_side() {
    let own = &things()[3].1;
    let dt = RATES[0];
    let start = All::new(own, Was::Lay, dt);
    for to in [To::Here, To::Beside] {
        for way in WAYS {
            let act = ((way, to, false), When::Twice, false);
            assert_eq!(differs(&start, own, act, dt), None, "{way:?} {to:?}");
        }
    }
}

fn told_of(own: &Own) -> Vec<Vec3> {
    match own {
        Own::Hard(own) => vec![own.centre(), own.velocity, own.spin],
        Own::Soft(own) => own.skin().map(|own| own.0).collect(),
    }
}

#[test]
fn what_is_put_or_swapped_goes_on_as_in_a_world_where_it_never_was_elsewhere() {
    for (nth, (name, own)) in all_things().iter().enumerate() {
        for (more, was) in [Was::Lay, Was::Swam, Was::Slept].into_iter().enumerate() {
            let dt = RATES[(nth + more) % RATES.len()];
            let start = All::new(own, was, dt);
            for (to, ticks) in [(To::Up, 2), (To::Aside, 6)] {
                for way in WAYS {
                    let mut all = start.clone();
                    let at = all.acts(own, (way, to, false), false);
                    let there = Own::of(all.id, &all.world);
                    let mut world = World::default();
                    let id = own.at(at).enters(&mut world);
                    if let (Id::Hard(id), Own::Hard(there)) = (id, there) {
                        let new = world.piece_mut(id).unwrap();
                        (new.velocity, new.spin) = (there.velocity, there.spin);
                    }
                    for tick in 0..ticks {
                        all.world.step(dt, &floor);
                        world.step(dt, &floor);
                        let both = [
                            told_of(&Own::of(all.id, &all.world)),
                            told_of(&Own::of(id, &world)),
                        ];
                        let told = format!("{name} {was:?} {to:?} {way:?} at {dt}, {tick}");
                        assert_eq!(both[0], both[1], "{told}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_cloth_put_away_from_under_dough_is_no_heavier_than_a_new_one() {
    let own = &things()[3].1;
    let low = Vec3::Y * (BASE_FLOOR + 0.002);
    let to = low + Vec3::X * 0.3;
    for dt in RATES {
        let mut world = World::default();
        let id = own.at(low).enters(&mut world);
        let mut thick = Thick::live(dough());
        let lump = part(Vec3::new(0.02, 0.02, 0.02), low + Vec3::Y * 0.022);
        thick.fill(lump, Vec3::ZERO, &world, &floor);
        for _ in 0..12 {
            world.step(dt, &floor);
            thick.step(dt, &mut world, &floor);
        }
        let mut other = World::default();
        let new = own.at(to).enters(&mut other);
        id.is_put(&mut world, to);
        for tick in 0..6 {
            world.step(dt, &floor);
            other.step(dt, &floor);
            let both =
                [(id, &world), (new, &other)].map(|(id, world)| told_of(&Own::of(id, world)));
            assert_eq!(both[0], both[1], "at {dt}, {tick}");
        }
    }
}

#[test]
fn what_sleeps_on_a_shelf_falls_once_that_is_swapped_for_one_elsewhere() {
    let shelf = |kind| Piece::new(kind, [block(Vec3::new(0.2, 0.02, 0.2))]);
    let own = Piece::new(Kind::Free, [dense(cube(0.05), 500.0)]);
    let dt = RATES[1];
    for kind in [Kind::Fixed, Kind::Moved] {
        for within in [false, true] {
            let mut world = World::default();
            let under = world.add(shelf(kind).placed(Vec3::Y, Quat::IDENTITY));
            let on = world.add(own.clone().placed(Vec3::Y * 1.07, Quat::IDENTITY));
            for _ in 0..90 {
                world.step(dt, &floor);
            }
            assert!(world.piece(on).unwrap().asleep(), "{kind:?}: it sleeps");
            *world.piece_mut(under).unwrap() = shelf(kind).placed(Vec3::X, Quat::IDENTITY);
            if within {
                Thick::live(dough()).step(dt, &mut world, &floor);
            }
            world.step(dt, &floor);
            let falls = world.piece(on).unwrap().velocity.y;
            assert!(falls < -9.0 * dt, "{kind:?} {within}: {falls}");
        }
    }
}

fn bears(all: &All) -> bool {
    let on = Some(Thing::from(all.id));
    let dough = all.thick.loads().iter().any(|own| own.on == on);
    dough || all.water.touches().iter().any(|own| own.on == on)
}

fn own_piece(all: &All) -> &Piece {
    let Id::Hard(id) = all.id else { unreachable!() };
    all.world.piece(id).unwrap()
}

#[test]
fn what_bore_a_block_neither_drops_nor_holds_it_once_it_is_lifted_clear() {
    let block = Own::from(Piece::new(Kind::Free, [dense(cube(0.03), 500.0)]));
    for dt in RATES {
        for was in [Was::Lay, Was::Swam] {
            let start = All::new(&block, was, dt);
            assert!(bears(&start), "{was:?} at {dt}: it is borne");
            for way in WAYS {
                let told = format!("{was:?} {way:?} at {dt}");
                let mut all = start.clone();
                all.world.step(dt, &floor);
                all.acts(&block, (way, To::Up, false), false);
                let (at, speed) = (own_piece(&all).centre(), own_piece(&all).velocity);
                all.follows(dt);
                assert!(!bears(&all), "{told}: nothing touches it");
                assert_eq!(own_piece(&all).centre(), at, "{told}: it stays");
                assert_eq!(own_piece(&all).velocity, speed, "{told}: as fast");
                let mut all = start.clone();
                all.acts(&block, (way, To::Up, false), false);
                let speed = own_piece(&all).velocity.y;
                all.goes(dt);
                let gains = own_piece(&all).velocity.y - speed;
                let falls = all.world.gravity.y * dt;
                assert!((gains / falls - 1.0).abs() < 0.01, "{told}: {gains}");
            }
        }
    }
}

#[test]
fn a_block_swapped_for_a_copy_that_slept_wakes_and_so_does_what_sleeps_on_it() {
    let block = &things()[0].1;
    let dt = RATES[1];
    let mut all = All::new(block, Was::Bore, dt);
    let sleep = |all: &All| all.world.pieces().filter(|own| own.1.asleep()).count();
    assert_eq!(sleep(&all), 2, "both sleep");
    all.copy = Own::of(all.id, &all.world);
    all.acts(block, (Way::Copy, To::Up, false), false);
    all.world.step(dt, &floor);
    assert_eq!(sleep(&all), 0);
    let falls = |own: &Piece| own.velocity.y < 0.5 * all.world.gravity.y * dt;
    let free = all.world.pieces().filter(|own| own.1.kind == Kind::Free);
    assert!(free.map(|own| own.1).all(falls));
}

#[test]
fn a_block_put_is_pressed_by_what_was_asked_after_that_alone() {
    let block = Piece::new(Kind::Free, [dense(cube(0.03), 500.0)]);
    let dt = RATES[1];
    let push = Vec3::X * block.mass() * 6.0;
    let at = Vec3::Y * 2.0;
    let after = |act: &dyn Fn(&mut World, PieceId)| {
        let mut world = World::default();
        let id = world.add(block.clone().placed(Vec3::Y, Quat::IDENTITY));
        world.step(dt, &floor);
        act(&mut world, id);
        world.step(dt, &floor);
        world.piece(id).unwrap().velocity.x / (6.0 * dt)
    };
    let near = |told: f32, whole: f32| (told - whole).abs() < 0.01;
    let before = after(&|world, id| {
        world.press(id, push, world.piece(id).unwrap().centre());
        world.put(id, at, Quat::IDENTITY);
    });
    assert!(near(before, 0.0), "pressed, then put: {before}");
    let put = after(&|world, id| {
        world.piece_mut(id).unwrap().drag = 0.0;
        world.put(id, at, Quat::IDENTITY);
        world.press(id, push, at);
    });
    assert!(near(put, 1.0), "put, then pressed: {put}");
    let swapped = after(&|world, id| {
        *world.piece_mut(id).unwrap() = block.clone().placed(at, Quat::IDENTITY);
        world.press(id, push, at);
    });
    assert!(near(swapped, 1.0), "swapped, then pressed: {swapped}");
    let twice = after(&|world, id| {
        world.press(id, push, world.piece(id).unwrap().centre());
        *world.piece_mut(id).unwrap() = block.clone().placed(at, Quat::IDENTITY);
        world.press(id, push, at);
        world.press(id, push, at);
    });
    assert!(near(twice, 2.0), "swapped, then pressed twice: {twice}");
}
