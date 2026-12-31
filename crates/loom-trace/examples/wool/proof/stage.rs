use std::sync::Arc;

use loom_physics::{
    Drops, Kind, Part, Piece, PieceId, Quat, Rain, Shape, Skin, Soft, Vec2, Vec3, Water, Wetness,
    World,
};
use loom_render::{Level, Mat4, Worn};

use super::cast::{Cast, Hard, Lump, Toy, moss};
use super::feel::{Feel, Thing, Told, Wet, Wets};
use super::form::Form;
use super::made::{Made, Soften, felt, ground, held, placed, thing_of, wet_by};
use super::script::{BEFORE, RAIN, ROLLS, SPLASH, mien};
use super::{face, form};
use crate::number::real;

const GIVES: f32 = 0.035;
const EAR_GIVES: f32 = 0.05;
const LEAF_GIVES: f32 = 0.07;
const STEP: f32 = 0.012;
const STEPS: usize = 64;
const PUDDLES: usize = 160;
const STAINS: usize = 170;
const PRESSES: f32 = 0.02;
const SPLASHED: f32 = 0.021;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Detail {
    pub live: bool,
    /// Steps a second, and how many of them go by from one look for touches to the next.
    pub rate: u32,
    pub looks: u32,
    pub cell: f32,
    pub level: Level,
    pub joints: u32,
}

impl Detail {
    pub(crate) const FILM: Self = Self {
        live: false,
        rate: 96,
        looks: 2,
        cell: 0.007,
        level: Level::Exact,
        joints: 15,
    };
    pub(crate) const LIVE: Self = Self {
        live: true,
        rate: 60,
        looks: 2,
        cell: 0.013,
        level: Level::LIVE,
        joints: 9,
    };
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tick {
    /// The bones of each soft thing, in the order of the stage's forms.
    pub palettes: Vec<Vec<Mat4>>,
    pub worn: Vec<Vec<Worn>>,
    pub ground: Vec<Worn>,
    pub faces: [Vec<Mat4>; 2],
    pub hard: Mat4,
    /// Each drop by its name.
    pub beads: Vec<(u32, Mat4)>,
    pub water: Water3,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Water3 {
    pub places: Vec<Vec3>,
    pub outs: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
}

impl From<Skin> for Water3 {
    fn from(own: Skin) -> Self {
        Self {
            places: own.places,
            outs: own.outs,
            faces: own.faces,
        }
    }
}

pub(crate) struct Stage {
    pub cast: Cast,
    pub forms: Arc<Vec<Form>>,
    detail: Detail,
    world: World,
    drops: Drops,
    water: Water,
    wetness: Wetness,
    softs: Vec<Soften>,
    hard: PieceId,
    steps: Vec<(Vec3, f32)>,
    ticks: u32,
    rain: [f32; 2],
    splash: f32,
    pub feel: Feel,
}

fn hard(own: &Hard) -> (Piece, Vec3, Quat) {
    let lies = if matches!(own.shape, Shape::Drum { .. }) {
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
    } else {
        Quat::IDENTITY
    };
    let round = match own.shape {
        Shape::Ball { radius } | Shape::Capsule { radius, .. } | Shape::Drum { radius, .. } => {
            radius
        }
        Shape::Block { half } => half.y,
    };
    let mut piece = Piece::new(
        Kind::Free,
        [Part {
            density: own.density,
            ..own.shape.into()
        }],
    );
    piece.surface.rolling = 0.0;
    let at = Vec3::new(own.at.x, ground(own.at) + round, own.at.y);
    (piece, at, lies)
}

impl Stage {
    pub(crate) fn new(cast: Cast, detail: Detail) -> Option<Self> {
        let mut made = Made {
            world: World::default(),
            softs: Vec::new(),
            forms: Vec::new(),
        };
        made.world.ground.friction = 0.9;
        made.toys(&cast, detail)?;
        made.leaf(&cast, detail.live);
        made.sheet(&cast, detail);
        let (piece, at, lies) = hard(&cast.hard);
        let outline = piece.outlines().next()?;
        let heavy = piece.mass();
        let hard = made.world.add(piece.placed(at, lies));
        let Made {
            world,
            softs,
            forms,
        } = made;
        let feel = felt(&world, (&softs, &forms), (outline, heavy), detail);
        Some(Self {
            wetness: wet_by(detail, &softs, hard),
            drops: if detail.live {
                Drops::live()
            } else {
                Drops::default()
            },
            water: if detail.live {
                Water::live()
            } else {
                Water::default()
            },
            cast,
            forms: Arc::new(forms),
            detail,
            world,
            softs,
            hard,
            steps: Vec::new(),
            ticks: 0,
            rain: RAIN,
            splash: SPLASH,
            feel,
        })
    }

    pub(crate) fn secs(&self) -> f32 {
        real(self.ticks) / real(self.detail.rate) - BEFORE
    }

    pub(crate) fn step(&mut self) -> (Vec<Told>, Wets) {
        let (from, dt) = (self.secs(), 1.0 / real(self.detail.rate));
        self.ticks += 1;
        let at = self.secs();
        self.lead(at);
        let passes = |when: f32| from < when && at >= when;
        if passes(ROLLS)
            && let Some(own) = self.world.piece_mut(self.hard)
        {
            own.velocity = Vec3::NEG_X * self.cast.hard.speed;
        }
        self.pour(passes);
        self.world.step(dt, &ground);
        self.water.step(dt, &mut self.world, &ground);
        self.drops.step(dt, &self.world, &ground);
        self.drops.push(&mut self.world);
        self.wetness.step(dt, &mut self.drops, &self.world, &ground);
        self.water.mix(&mut self.drops);
        self.wetness.dip(&mut self.water, &self.world, &ground);
        self.tread(at);
        let told = if self.ticks.is_multiple_of(self.detail.looks) {
            let every = dt * real(self.detail.looks);
            let hard = self.hard();
            self.feel.look(&self.palettes(), hard, every)
        } else {
            Vec::new()
        };
        (told, self.struck())
    }

    fn lead(&mut self, at: f32) {
        let sheet = self.cast.sheet;
        let turn = Quat::from_rotation_y(sheet.turn);
        for own in &self.softs {
            if own.thing == Thing::Sheet {
                let place = placed(&self.cast, 1, at);
                let worn = |own: Vec3| place(sheet.on + Vec3::Y * sheet.high + turn * own);
                self.world.lead(own.id, &worn, sheet.gives);
                continue;
            }
            if own.thing == Thing::Leaf {
                self.world.lead(own.id, &held(&self.cast, at), LEAF_GIVES);
                continue;
            }
            let (who, gives) = match own.thing {
                Thing::Toy(who) => (who, GIVES),
                Thing::Ear(ear) => (ear % 2, EAR_GIVES),
                _ => continue,
            };
            self.world.lead(own.id, &placed(&self.cast, who, at), gives);
        }
    }

    fn pour(&mut self, passes: impl Fn(f32) -> bool) {
        let [starts, ends] = self.rain;
        if passes(starts) {
            let from = Vec3::new(-0.02, 0.75, 0.03);
            let mut rain = Rain::new(from, Vec2::new(0.26, 0.09), 48.0, [0.002, 0.0034]);
            rain.velocity = Vec3::NEG_Y * 2.4;
            self.drops.rain.push(rain);
        }
        if passes(ends) {
            self.drops.rain.clear();
        }
        if passes(self.splash) {
            let over = self.hard().w_axis.truncate() + Vec3::new(-0.02, 0.24, 0.015);
            let ball = Part {
                at: over,
                ..Shape::Ball { radius: SPLASHED }.into()
            };
            self.water
                .fill(ball, Vec3::NEG_Y * 1.2, &self.world, &ground);
        }
    }

    fn tread(&mut self, at: f32) {
        let hard = self.hard().w_axis.truncate();
        let under = Vec3::new(hard.x, ground(Vec2::new(hard.x, hard.z)), hard.z);
        let last = self.steps.last().copied();
        if let Some(last) = self
            .steps
            .last_mut()
            .filter(|own| own.0.distance(under) < STEP)
        {
            last.1 = at;
        } else {
            self.steps.push((under, at));
        }
        if last.is_some() && self.steps.len() > STEPS {
            self.steps.remove(0);
        }
    }

    fn struck(&self) -> Wets {
        let drops = self.drops.landings().iter();
        let drops = drops.map(|own| Wet::drop(thing_of(&self.softs, own.on), own));
        let water = self.water.splashes().iter();
        let water = water.map(|own| Wet::splash(thing_of(&self.softs, own.on), own));
        Wets {
            drops: drops.collect(),
            splashes: water.collect(),
        }
    }

    fn hard(&self) -> Mat4 {
        let own = self.world.piece(self.hard);
        own.map_or(Mat4::IDENTITY, Piece::matrix)
    }

    fn palettes(&self) -> Vec<Vec<Mat4>> {
        let own = self.softs.iter().zip(self.forms.iter());
        let own = own.filter_map(|(own, form)| Some(form.bones.palette(self.world.soft(own.id)?)));
        own.collect()
    }

    fn pressed_on(&self, own: &Soften, form: &Form) -> Vec<Worn> {
        let Thing::Toy(who) = own.thing else {
            return Vec::new();
        };
        let toy = if who == 0 {
            &self.cast.toys[0]
        } else {
            &self.cast.toys[1]
        };
        let Some(soft) = self.world.soft(own.id) else {
            return Vec::new();
        };
        let long = toy.fibres.coat.length;
        let sheet = self.softs.iter().zip(self.forms.iter());
        let sheet = sheet.filter(|(own, _)| own.thing == Thing::Sheet);
        let sheet = sheet.filter_map(|(own, form)| Some((self.world.soft(own.id)?, form)));
        let every = self.detail.joints.div_ceil(8);
        let sheet =
            sheet.flat_map(|(soft, form)| form.bones.spots(soft, self.detail.joints, every));
        let met = self.feel.spots(own.thing).into_iter();
        let all = sheet.chain(met).map(|at| form.bones.back(soft, at));
        let all = all.map(|at| Worn {
            at,
            radius: PRESSES,
            pressed: 1.0 - form::eased(long * 0.6, long * 1.5, form::field(toy, at)),
            wet: 0.0,
        });
        all.filter(|own| own.pressed > 0.0).collect()
    }

    fn pressed(&self) -> impl Iterator<Item = Worn> {
        let radius = match self.cast.hard.shape {
            Shape::Drum { half, .. } => half,
            _ => 0.022,
        };
        let (moss, now) = (moss(), self.secs());
        let rolled = self.steps.iter().map(move |(at, when)| Worn {
            at: *at,
            radius: radius * 1.5,
            pressed: moss.risen(0.9, now - when),
            wet: 0.0,
        });
        let sat = self.cast.toys.iter().enumerate().flat_map(|(who, toy)| {
            let place = placed(&self.cast, who, 0.0);
            let low = toy.lumps().flat_map(|own| {
                [
                    own,
                    Lump {
                        from: own.to,
                        ..own
                    },
                ]
            });
            let low = low.filter(|own| own.from.y - own.radius < 0.012);
            low.map(move |own| {
                let at = place(own.from);
                Worn {
                    at: at.with_y(ground(Vec2::new(at.x, at.z))),
                    radius: own.radius * 1.25,
                    pressed: 1.0,
                    wet: 0.0,
                }
            })
        });
        rolled.chain(sat)
    }

    pub(crate) fn tick(&self) -> Tick {
        let stains = self.wetness.stains();
        let wet = |on, most| {
            let own = stains.gathered(on, most * 4).into_iter();
            let own = own.map(|own| Worn {
                at: own.at,
                radius: own.radius,
                pressed: 0.0,
                wet: own.damp.soaked.max(own.damp.film * 0.5),
            });
            let mut own: Vec<_> = own.collect();
            own.sort_by(|one, other| other.wet.total_cmp(&one.wet));
            own.truncate(most);
            own
        };
        let worn = self.softs.iter().zip(self.forms.iter()).map(|(own, form)| {
            let on = Some(own.id.into());
            let wet = wet(on, STAINS).into_iter();
            wet.chain(self.pressed_on(own, form)).collect()
        });
        let at = self.secs();
        let face = |who: usize, toy: &Toy| {
            let own = self.softs.iter().find(|own| own.thing == Thing::Toy(who));
            let soft = own.and_then(|own| self.world.soft(own.id));
            soft.map_or(Vec::new(), |soft| face::worn(toy, &mien(who, at), soft))
        };
        let [one, other] = &self.cast.toys;
        Tick {
            palettes: self.palettes(),
            worn: worn.collect(),
            ground: self.pressed().chain(wet(None, PUDDLES)).collect(),
            faces: [face(0, one), face(1, other)],
            hard: self.hard(),
            beads: self
                .drops
                .beads()
                .map(|own| (own.name, own.matrix()))
                .collect(),
            water: self.water.skin().into(),
        }
    }

    pub(crate) fn least_volume(&self) -> f32 {
        let toys = self
            .softs
            .iter()
            .filter(|own| matches!(own.thing, Thing::Toy(_)));
        let each = toys
            .filter_map(|own| self.world.soft(own.id))
            .map(Soft::volume);
        each.fold(f32::MAX, f32::min)
    }
}

#[cfg(test)]
mod tests {
    use super::{Detail, Stage};
    use crate::proof::cast::{Cast, long_limbed, round};
    use crate::proof::feel::Thing;
    use crate::proof::script::SPLASH;

    fn wettest(cast: Cast, splash: f32) -> Vec<(Thing, f32)> {
        let unfelt = Detail {
            looks: u32::MAX,
            ..Detail::LIVE
        };
        let mut stage = Stage::new(cast, unfelt).unwrap();
        (stage.rain, stage.splash) = ([f32::INFINITY; 2], splash);
        while stage.secs() < SPLASH + 0.6 {
            let (_, wet) = stage.step();
            assert!(wet.drops.is_empty() || stage.secs() > splash, "no rain");
        }
        let tick = stage.tick();
        let own = stage.softs.iter().zip(&tick.worn);
        let own = own.map(|(own, worn)| {
            let wet = worn.iter().map(|own| own.wet);
            (own.thing, wet.fold(0.0, f32::max))
        });
        own.collect()
    }

    #[test]
    fn a_splash_wets_fibres_with_no_rain() {
        for cast in [round(), long_limbed()] {
            let dry = wettest(cast.clone(), f32::INFINITY);
            assert!(dry.iter().all(|own| own.1 <= 0.0), "{dry:?}");
            let wet = wettest(cast, SPLASH);
            let toy = wet.iter().find(|own| own.0 == Thing::Toy(1)).unwrap();
            assert!(toy.1 > 0.1, "{wet:?}");
        }
    }
}
