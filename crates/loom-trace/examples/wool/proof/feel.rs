use std::collections::{BTreeMap, BTreeSet};

use loom_audio::{Contact, MaterialId, Mixer, Play, Touch, Touches, materials};
use loom_physics::{Landing, Outline, Splash, Vec3};
use loom_render::{Gap, Level, Mat4, Posed, Touchable, touch};
use loom_streams::Seed;

use super::cast::Cast;
use super::form::Form;

const RATE: u32 = 48_000;
const VOICES: usize = 96;
pub(crate) const SEED: u64 = 298;
const LOUD: f32 = 3.0;
const FAR: f32 = 12.0;

const PARTS_AT: f32 = 0.0015;
const RESTS_AT: f32 = 0.0005;
const SLIDES: f32 = 0.025;
const CLOSES: f32 = 0.012;
const STIFF: f32 = 1500.0;
const TIPS: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Thing {
    Toy(usize),
    Ear(usize),
    Leaf,
    Sheet,
    Hard,
    Ground,
}

#[derive(Clone, Debug)]
struct Felt {
    thing: Thing,
    form: Touchable,
    weight: f32,
}

#[derive(Clone, Copy, Debug)]
struct Met {
    at: Vec3,
    push: f32,
}

type Near = (Met, [f32; 2], bool);

#[derive(Debug)]
pub(crate) struct Feel {
    all: Vec<Felt>,
    before: Vec<Posed>,
    met: BTreeMap<(Thing, Thing), Met>,
    pub every: BTreeSet<(Thing, Thing)>,
    level: Level,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Told {
    contact: Contact,
    pub between: [Thing; 2],
    at: Vec3,
    push: [f32; 2],
}

pub(crate) fn touchable(form: &Form) -> Touchable {
    let own = Touchable::skinned(&form.vertices, &form.skins, &form.indices);
    match &form.fibres {
        Some(fibres) => own.with_coat(&fibres.coat, &[]),
        None => own,
    }
}

impl Feel {
    pub(crate) fn new(
        softs: impl Iterator<Item = (Thing, f32, Touchable)>,
        (hard, heavy): (Outline, f32),
        ground: Touchable,
        level: Level,
    ) -> Self {
        let felt = |(thing, weight, form)| Felt {
            thing,
            form,
            weight,
        };
        let hard = Touchable::hull(&hard.points, &hard.triangles, hard.round);
        let more = [(Thing::Hard, heavy, hard), (Thing::Ground, 1e3, ground)];
        Self {
            all: softs.chain(more).map(felt).collect(),
            before: Vec::new(),
            met: BTreeMap::new(),
            every: BTreeSet::new(),
            level,
        }
    }

    fn posed(&self, palettes: &[Vec<Mat4>], hard: Mat4, secs: f32) -> Option<Vec<Posed>> {
        let still = Vec::new();
        let last = self.before.iter().map(Some).chain(std::iter::repeat(None));
        let bones = palettes.iter().chain(std::iter::repeat(&still));
        let posed = self.all.iter().zip(bones).zip(last);
        let posed = posed.map(|((own, palette), before)| {
            let place = if own.thing == Thing::Hard {
                hard
            } else {
                Mat4::IDENTITY
            };
            let now = own.form.pose(place, palette)?;
            Some(before.map_or(now.clone(), |before| now.after(before, secs)))
        });
        posed.collect()
    }

    pub(crate) fn look(&mut self, palettes: &[Vec<Mat4>], hard: Mat4, secs: f32) -> Vec<Told> {
        let Some(now) = self.posed(palettes, hard, secs) else {
            return Vec::new();
        };
        let mut told = Vec::new();
        let mut met = BTreeMap::new();
        let each = || self.all.iter().zip(&now);
        for (nth, (one, own)) in each().enumerate() {
            for (other, there) in each().skip(nth + 1) {
                if grown_on(one.thing, other.thing) {
                    continue;
                }
                let pair = (one.thing, other.thing);
                let was = self.met.get(&pair).copied();
                let near = self.pair([own, there], was.is_some());
                let weight = one.weight * other.weight / (one.weight + other.weight);
                told.extend(became(pair, (was, near), weight));
                met.extend(near.map(|(now, ..)| (pair, now)));
            }
        }
        self.every.extend(met.keys());
        self.met = met;
        self.before = now;
        told
    }

    pub(crate) fn spots(&self, thing: Thing) -> Vec<Vec3> {
        let own = self.met.iter().filter(|((one, other), _)| {
            (*one == thing || *other == thing) && *other != Thing::Ground
        });
        own.map(|(_, met)| met.at).collect()
    }

    fn pair(&self, both: [&Posed; 2], were: bool) -> Option<Near> {
        let reach = if were { PARTS_AT } else { 0.0 };
        let [one, other] = both;
        let found = touch(one, other, reach, self.level)?;
        let outer = found.tips.unwrap_or(found.skin);
        if outer.gap > reach {
            return None;
        }
        let rests = found.skin.gap <= RESTS_AT;
        let own: Gap = if rests { found.skin } else { outer };
        let [at, there] = own.spots;
        let (at, there) = (one.at(at)?, other.at(there)?);
        let goes = there.moves - at.moves;
        let closes = -goes.dot(own.way);
        let slides = (goes + own.way * closes).length();
        let push = if rests {
            TIPS - own.gap.min(0.0) * STIFF
        } else {
            TIPS
        };
        let [here, _] = own.at;
        Some((Met { at: here, push }, [closes.max(0.0), slides], rests))
    }
}

fn became(
    (one, other): (Thing, Thing),
    (was, near): (Option<Met>, Option<Near>),
    weight: f32,
) -> Vec<Told> {
    let tell = |contact, at, push| Told {
        contact,
        between: [one, other],
        at,
        push,
    };
    match (was, near) {
        (None, Some((now, [closes, slides], _))) => {
            let speed = closes.max(slides * 0.3);
            vec![tell(Contact::Knocked, now.at, [speed, speed * weight])]
        }
        (Some(_), Some((now, [closes, slides], rests))) => {
            let brushed =
                (slides > SLIDES).then(|| tell(Contact::Brushed, now.at, [slides, now.push]));
            let pressed = (rests && closes > CLOSES)
                .then(|| tell(Contact::Pressed, now.at, [closes, now.push]));
            brushed.into_iter().chain(pressed).collect()
        }
        (Some(was), None) => vec![tell(Contact::LetGo, was.at, [0.1, was.push.min(1.0)])],
        (None, None) => Vec::new(),
    }
}

fn grown_on(one: Thing, other: Thing) -> bool {
    match (one, other) {
        (Thing::Toy(who), Thing::Ear(ear)) | (Thing::Ear(ear), Thing::Toy(who)) => ear % 2 == who,
        (Thing::Ear(one), Thing::Ear(other)) => one % 2 == other % 2,
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Voices {
    pub mixer: Mixer,
    touches: Touches,
    toys: [MaterialId; 2],
    leaf: MaterialId,
    sheet: MaterialId,
    hard: MaterialId,
    moss: MaterialId,
    water: MaterialId,
}

impl Voices {
    pub(crate) fn new(cast: &Cast, rate: Option<u32>) -> Option<Self> {
        let mut mixer = Mixer::new(rate.unwrap_or(RATE), VOICES, Seed(SEED));
        let mut touches = Touches::new(Seed(SEED));
        (touches.volume, touches.far) = (LOUD, FAR);
        let mut add = |own| touches.add(&mut mixer, own);
        let [one, other] = &cast.toys;
        Some(Self {
            toys: [add(&one.sounds)?, add(&other.sounds)?],
            leaf: add(&materials::LEAF)?,
            sheet: add(&materials::CLOTH)?,
            hard: add(&cast.hard.sounds)?,
            moss: add(&materials::PLUSH)?,
            water: add(&materials::WATER)?,
            mixer,
            touches,
        })
    }

    fn of(&self, thing: Thing) -> MaterialId {
        match thing {
            Thing::Toy(who) | Thing::Ear(who) => {
                let [one, other] = self.toys;
                if who % 2 == 0 { one } else { other }
            }
            Thing::Leaf => self.leaf,
            Thing::Sheet => self.sheet,
            Thing::Hard => self.hard,
            Thing::Ground => self.moss,
        }
    }

    pub(crate) fn heard(&mut self, secs: f32, told: &[Told], wet: &Wets) -> Vec<Play> {
        let dry = told.iter().map(|own| {
            let between = own.between.map(|thing| self.of(thing));
            let at = own.at.to_array();
            if own.contact == Contact::Knocked {
                Touch::knock(between, at, own.push)
            } else {
                Touch::new(own.contact, between, at, own.push)
            }
        });
        let wet = wet.drops.iter().chain(&wet.splashes).map(|own| {
            let on = own.on.map_or(self.water, |thing| self.of(thing));
            Touch::knock([self.water, on], own.at.to_array(), own.push)
        });
        let all: Vec<Touch> = dry.chain(wet).collect();
        self.touches.heard(secs, &all)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wet {
    pub on: Option<Thing>,
    pub at: Vec3,
    pub push: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Wets {
    pub drops: Vec<Wet>,
    pub splashes: Vec<Wet>,
}

impl Wet {
    pub(crate) fn drop(on: Thing, own: &Landing) -> Self {
        let (on, at) = (Some(on), own.at);
        let push = [own.speed, own.impulse];
        Self { on, at, push }
    }

    pub(crate) fn splash(on: Thing, own: &Splash) -> Self {
        let on = (!own.water).then_some(on);
        let push = [own.speed, own.impulse];
        Self {
            on,
            at: own.at,
            push,
        }
    }
}
