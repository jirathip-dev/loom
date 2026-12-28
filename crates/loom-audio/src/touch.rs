mod cells;
mod crowd;

use loom_streams::Seed;

use crate::level::{LONGEST_SECS, clean};
use crate::mixer::{slot, stream};
use crate::{BusId, Layer, Mixer, Place, Play, Recipe, SoundId, rows};
use cells::Chances;
use crowd::Crowds;

const KNOCKS_A_SECOND: f32 = 60.0;
const MOST: f32 = 1e6;
const FARTHEST: f32 = 1e9;
const HALF_FULL_WATTS: f32 = 100.0;
const FAINT: f32 = 0.003;
const SMALL: f32 = 0.3;
const CROWDS_TO_FAR: f32 = 10.0;
const MURMUR_RISE_SECS: f32 = 0.03;
const VARIES: f32 = 0.08;

/// What two surfaces do to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Contact {
    Knocked,
    Pressed,
    Brushed,
    LetGo,
}

const CONTACTS: [Contact; 4] = [
    Contact::Knocked,
    Contact::Pressed,
    Contact::Brushed,
    Contact::LetGo,
];

/// How a material sounds in each [`Contact`], and how `hard` it is: 1 for stone, near 0 for what muffles.
#[derive(Clone, Copy, Debug)]
pub struct Material<'a> {
    pub hard: f32,
    pub knocked: &'a [rows::Voice],
    pub pressed: &'a [rows::Voice],
    pub brushed: &'a [rows::Voice],
    pub let_go: &'a [rows::Voice],
}

/// A material a [`Touches`] holds, in the order added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(pub u32);

/// Whether a touch sounds as its materials do, not at all, or as another sound of the mixer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Says {
    #[default]
    Own,
    Silent,
    Instead(SoundId),
}

/// Two materials that meet or part at a place, how fast in metres a second and how hard in newtons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub contact: Contact,
    pub between: [MaterialId; 2],
    pub at: [f32; 3],
    pub speed: f32,
    pub force: f32,
    pub says: Says,
}

impl Touch {
    /// A touch that sounds as its materials do.
    #[must_use]
    pub const fn new(
        contact: Contact,
        between: [MaterialId; 2],
        at: [f32; 3],
        [speed, force]: [f32; 2],
    ) -> Self {
        Self {
            contact,
            between,
            at,
            speed,
            force,
            says: Says::Own,
        }
    }

    /// A knock of so many newton seconds, whatever the length of the step it was found in.
    #[must_use]
    pub const fn knock(between: [MaterialId; 2], at: [f32; 3], [speed, impulse]: [f32; 2]) -> Self {
        let force = impulse * KNOCKS_A_SECOND;
        Self::new(Contact::Knocked, between, at, [speed, force])
    }

    fn felt(&self) -> Option<Part> {
        let [speed, force] = [self.speed, self.force].map(|one| clean(one, 0.0, MOST));
        let power = speed * force;
        if loudness(power) < FAINT || !self.at.iter().all(|one| one.is_finite()) {
            return None;
        }
        let size = (force / (speed * KNOCKS_A_SECOND)).powf(1.0 / 6.0);
        Some(Part {
            at: self.at.map(|one| f64::from(one.clamp(-FARTHEST, FARTHEST))),
            spread: 0.0,
            power,
            most: power,
            pitch: (speed.powf(0.2) / size).clamp(0.5, 2.0),
            length: size.clamp(0.5, 2.0),
            seed: Seed::default(),
        })
    }

    fn blends(&self, voices: &[(SoundId, Part)]) -> bool {
        let lasts = matches!(self.contact, Contact::Pressed | Contact::Brushed);
        let small = |(_, part): &(SoundId, Part)| loudness(part.power) < SMALL;
        lasts || voices.iter().all(small)
    }
}

fn loudness(power: f32) -> f32 {
    (power / (power + HALF_FULL_WATTS)).powf(0.4)
}

#[derive(Clone, Copy, Debug)]
struct Part {
    at: [f64; 3],
    spread: f64,
    power: f32,
    most: f32,
    pitch: f32,
    length: f32,
    seed: Seed,
}

impl Part {
    fn muffled(self, share: f32) -> Self {
        Self {
            power: self.power * share * share,
            most: self.most * share * share,
            length: self.length * share.sqrt(),
            ..self
        }
    }

    fn join(self, other: Self) -> Self {
        let power = self.power + other.power;
        let share = other.power / power;
        let mix = |one: f32, two: f32| one + (two - one) * share;
        let wide = f64::from(share);
        let middle = |one: f64, two: f64| one + (two - one) * wide;
        let [x, y, z] = self.at;
        let [to_x, to_y, to_z] = other.at;
        let between = wide * (1.0 - wide) * apart(self.at, other.at);
        Self {
            at: [middle(x, to_x), middle(y, to_y), middle(z, to_z)],
            spread: middle(self.spread, other.spread) + between,
            power,
            most: self.most.max(other.most),
            pitch: mix(self.pitch, other.pitch),
            length: mix(self.length, other.length),
            seed: self.seed,
        }
    }
}

fn apart([x, y, z]: [f64; 3], [to_x, to_y, to_z]: [f64; 3]) -> f64 {
    let ways = [to_x - x, to_y - y, to_z - z];
    ways.iter().map(|way| way * way).sum()
}

#[derive(Clone, Debug)]
struct Sound {
    id: SoundId,
    layers: Vec<Layer>,
    rate: u32,
}

impl Sound {
    fn audible(&self, length: f32) -> bool {
        let mut layers = self.layers.iter();
        layers.any(|layer| layer.audible(self.rate, length))
    }
}

#[derive(Clone, Debug)]
struct Held {
    hard: f32,
    sounds: [Sound; 4],
}

/// Turns touches into sounds to play, each from its two materials and how hard they meet, and many small ones into one.
#[derive(Clone, Debug)]
pub struct Touches {
    pub bus: BusId,
    pub volume: f32,
    pub priority: u8,
    /// How far each touch is heard in full, and how far at all, as for a [`Place`].
    pub near: f32,
    pub far: f32,
    chances: Chances,
    unheard: Chances,
    held: Vec<Held>,
    crowds: Crowds,
}

impl Touches {
    /// No materials yet; `seed` sets how each touch is a little off the one before.
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self {
            bus: BusId::MASTER,
            volume: 1.0,
            priority: 0,
            near: 1.0,
            far: 30.0,
            chances: Chances::new(seed),
            unheard: Chances::new(Seed(stream(seed, "unheard").bits())),
            held: Vec::new(),
            crowds: Crowds::default(),
        }
    }

    /// Gives the mixer a material's sounds. The plays of [`Self::heard`] are for this mixer or a copy of it.
    pub fn add(&mut self, mixer: &mut Mixer, material: &Material) -> Option<MaterialId> {
        let id = MaterialId(u32::try_from(self.held.len()).ok()?);
        let mut sound = |rows| {
            let layers = rows::layers(rows);
            let recipe = Recipe { layers };
            let id = mixer.add_recipe(&recipe)?;
            let (layers, rate) = (recipe.kept().to_vec(), mixer.rate());
            Some(Sound { id, layers, rate })
        };
        let sounds = [
            sound(material.knocked)?,
            sound(material.pressed)?,
            sound(material.brushed)?,
            sound(material.let_go)?,
        ];
        let hard = clean(material.hard, 0.01, 1.0);
        self.held.push(Held { hard, sounds });
        Some(id)
    }

    /// What to play now for the touches of the last `secs`. Call it every tick, without touches too: a soft sound of many may still be due.
    pub fn heard(&mut self, secs: f32, touches: &[Touch]) -> Vec<Play> {
        let secs = clean(secs, 0.0, LONGEST_SECS);
        let reach = clean(self.far, 0.0, FARTHEST) / CROWDS_TO_FAR;
        let mut plays = Vec::new();
        self.chances.pass(secs);
        self.unheard.pass(secs);
        self.crowds.pass(secs, reach);
        for touch in touches {
            let Some(part) = touch.felt() else {
                continue;
            };
            let voices = self.varied(touch, part, reach);
            if voices.is_empty() {
                continue;
            }
            match touch.says {
                Says::Silent => {}
                Says::Own if touch.blends(&voices) => {
                    self.crowds.join(touch.contact, part.at, voices);
                }
                Says::Own | Says::Instead(_) => {
                    plays.extend(voices.into_iter().filter_map(|voice| self.alone(voice)));
                }
            }
        }
        let told = self.crowds.tell();
        plays.extend(told.few.into_iter().filter_map(|voice| self.alone(voice)));
        plays.extend(told.many.into_iter().filter_map(|voice| self.soft(voice)));
        plays
    }

    fn varied(&mut self, touch: &Touch, part: Part, reach: f32) -> Vec<(SoundId, Part)> {
        let mut voices = self.voices(touch, part);
        let chances = if voices.is_empty() {
            &mut self.unheard
        } else {
            &mut self.chances
        };
        let chance = chances.near(part.at, reach);
        let vary = 1.0 + VARIES * (chance.unit() - 0.5);
        let seeds = [(); 2].map(|()| Seed(chance.bits()));
        if let Says::Instead(sound) = touch.says {
            voices = vec![(sound, part)];
        }
        for ((_, part), seed) in voices.iter_mut().zip(seeds) {
            part.pitch *= vary;
            part.seed = seed;
        }
        voices
    }

    fn voices(&self, touch: &Touch, part: Part) -> Vec<(SoundId, Part)> {
        let sound = |id: MaterialId| of(touch.contact, &self.held.get(slot(id.0)?)?.sounds);
        self.each(touch, part)
            .filter_map(|(id, part)| Some((sound(id)?, part)))
            .filter(|(sound, part)| sound.audible(part.length))
            .map(|(sound, part)| (sound.id, part))
            .collect()
    }

    fn shares(&self, touch: &Touch) -> Option<[(MaterialId, f32); 2]> {
        let [one, other] = touch.between;
        let hard = |id: MaterialId| Some(self.held.get(slot(id.0)?)?.hard);
        let (hard_one, hard_other) = (hard(one)?, hard(other)?);
        let soft = hard_one.min(hard_other);
        let second = if one == other { 0.0 } else { soft / hard_other };
        Some([(one, soft / hard_one), (other, second)])
    }

    fn each(&self, touch: &Touch, part: Part) -> impl Iterator<Item = (MaterialId, Part)> + use<> {
        let shares = self.shares(touch).into_iter().flatten();
        shares
            .map(move |(id, share)| (id, part.muffled(share)))
            .filter(|(_, part)| loudness(part.power) >= FAINT)
    }

    fn soft(&self, (sound, part): (SoundId, Part)) -> Option<Play> {
        Some(Play {
            volume: self.volume * loudness(part.power).min(loudness(part.most).max(SMALL)),
            fade_in: MURMUR_RISE_SECS,
            length: part.length.max(1.0) * 2.0,
            ..self.alone((sound, part))?
        })
    }

    fn alone(&self, (sound, part): (SoundId, Part)) -> Option<Play> {
        let place = Place::of_many(part.at, part.spread, [self.near, self.far])?;
        Some(Play {
            bus: self.bus,
            volume: self.volume * loudness(part.power),
            pitch: part.pitch,
            length: part.length,
            priority: self.priority,
            place: Some(place),
            seed: Some(part.seed),
            ..Play::new(sound)
        })
    }
}

fn of<T>(contact: Contact, each: impl IntoIterator<Item = T>) -> Option<T> {
    let mut each = CONTACTS.into_iter().zip(each);
    each.find_map(|(kind, one)| (kind == contact).then_some(one))
}

#[cfg(test)]
mod tests;
