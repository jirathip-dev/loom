use super::clear::held;
use super::comb::{Combed, Kind, MOST_TILT, Rest, Skin, Weathered};
use super::tuft::{along_skin, any_across, of_cell, of_fibre};
use super::{Fibres, Worn, shown};
use crate::scene::sanitize_time;
use crate::wind::Air;
use crate::{Posed, Root, Vertex, Wind};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// How many points make one curve, from root to tip.
pub const CURVE_POINTS: usize = 15;
/// How many roots one call grows curves from; later ones are left out.
pub const MAX_CURVES: u32 = 4_194_304;

const GATHERED: f32 = 0.97;
const GIVE: f32 = 0.6;
const LEAST_RISE: f32 = 0.1;
const STEP: f32 = 1.0 / 14.0;

type Points = [[f32; 4]; CURVE_POINTS];

/// Round fibres as plain data, in the mesh's own space at rest, for a path tracer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curves {
    /// Each point's place and half the thickness there, `CURVE_POINTS` a fibre.
    pub points: Vec<[f32; 4]>,
    /// Each fibre's linear colour, before the material's own colour and the instance's tint.
    pub colours: Vec<[f32; 3]>,
}

/// What a film's fibres stand among.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    pub worn: &'a [Worn],
    pub wind: Wind,
    /// The time of the wind's gusts, as in `Scene::with_time`.
    pub time: f32,
    /// Where the mesh stands in that wind; one without an inverse stands in none.
    pub place: Mat4,
    /// Hard parts, posed in the mesh's own space at rest.
    pub hard: &'a [Posed],
    /// The metres that fibres keep from them, as in `Fibres::keep_clear`; at 0 they still stop at them.
    pub clear: f32,
}

impl Default for Around<'_> {
    fn default() -> Self {
        Self {
            worn: &[],
            wind: Wind::default(),
            time: 0.0,
            place: Mat4::IDENTITY,
            hard: &[],
            clear: 0.0,
        }
    }
}

impl Curves {
    pub(super) fn add(&mut self, points: Points, colour: Vec3) {
        if colour.is_finite() {
            self.points.extend(points);
            self.colours.push(colour.to_array());
        }
    }
}

struct Alone {
    turn: f32,
    rise: f32,
    frizz: f32,
    sway: f32,
    fine: f32,
}

fn hand(chance: f32) -> f32 {
    if chance > 0.5 { 1.0 } else { -1.0 }
}

fn risen(share: f32) -> f32 {
    1.0 - (1.0 - share).powi(2)
}

fn drawn(half: f32, mut line: impl FnMut(f32) -> Vec3) -> Points {
    let mut slot = 0.0;
    std::array::from_fn(|_| {
        let s = slot * STEP;
        slot += 1.0;
        line(s).extend(half * (1.0 - 0.5 * s * s)).to_array()
    })
}

impl Combed {
    /// Its middle line, from the root in lengths, as `ribbon` bends it; a live one without a coil also starts a little under the skin.
    pub fn spine(&self, normal: Vec3, droop: f32, t: f32) -> Vec3 {
        let Rest {
            tilt,
            curl,
            coil,
            stands,
            ..
        } = self.rest;
        let (rise, run) = (self.rest.rise(), tilt.length());
        let ahead = self.rest.way;
        let side = normal.cross(ahead);
        if coil > 0.0 {
            let part = (t / 0.35).min(1.0);
            let wide = coil * part * part * (3.0 - 2.0 * part);
            let (sin, cos) = (TAU * (1.5 * t + self.bend)).sin_cos();
            let round = side * cos + (normal * run - ahead * rise) * sin;
            return normal * (rise * t * 0.8 * stands) + ahead * (run * t * 0.6) + round * wide;
        }
        let arch = (PI * t).sin() * curl;
        let lift = (rise * t + arch * 0.55) * stands;
        let far = t + (t * t - t) * droop;
        normal * lift + ahead * (run * far) + side * ((self.bend - 0.5) * arch * 1.3)
    }
}

impl Fibres {
    /// The film level: a round curve for each root that `Fibres::film_roots` found on `vertices`, in the tufts and the colours of the live coat.
    #[must_use]
    pub fn curves(&self, vertices: &[Vertex], roots: &[Root], around: &Around) -> Curves {
        let own = self.sanitized();
        let worn: Vec<Worn> = shown(around.worn).collect();
        let air = Air::at(around.wind.sanitized(), sanitize_time(around.time));
        let weathered = Weathered {
            worn: &worn,
            air,
            place: around.place,
        };
        let mut curves = Curves::default();
        if own.coat.length <= 0.0 {
            return curves;
        }
        let most = usize::try_from(MAX_CURVES).unwrap_or(0);
        let roots = roots.iter().filter_map(|root| root.sanitized());
        for root in roots.take(most) {
            let Some(skin) = Skin::new(vertices, &root) else {
                continue;
            };
            let combed = own.combed(root.number, &skin, &weathered);
            let points = own.curve(root.number, &skin, &combed);
            if let Some(points) = kept(&points, skin.at, around) {
                let tipped = Vec3::from(own.tip).midpoint(Vec3::ONE);
                curves.add(points, combed.colour * tipped);
            }
        }
        curves
    }

    fn curve(&self, number: u32, skin: &Skin, combed: &Combed) -> Points {
        let chances = [of_fibre(number, 79), of_fibre(number, 80)];
        let half = 0.5 * self.thick * (0.7 + 0.6 * combed.chance.z);
        match combed.kind {
            Kind::Locked if self.coat.wool > 0.0 => self.lock(skin, combed, chances, half),
            Kind::Locked => drawn(half, |s| {
                skin.at + combed.spine(skin.normal, self.droop, s) * combed.long
            }),
            kind => self.alone(skin, combed, &alone(kind, combed, chances), half),
        }
    }

    fn onward(&self, s: f32) -> f32 {
        s + (s * s - s) * self.droop
    }

    fn moved(&self, skin: &Skin, combed: &Combed, [off, by]: [Vec3; 2], s: f32) -> Vec3 {
        let up = skin.normal * off.dot(skin.normal);
        let (still, rest) = (combed.still, combed.rest);
        let higher = (rest.rise() / still.rise().max(LEAST_RISE)).min(1.2) * rest.stands;
        skin.at + up * higher + (off - up) + by * self.onward(s)
    }

    fn lock(&self, skin: &Skin, combed: &Combed, chances: [Vec3; 2], half: f32) -> Points {
        let ([own, more], lock) = (chances, combed.lock);
        let mark = of_cell(lock.cell, 911);
        let [waves, tilt, height] = of_cell(lock.cell, 912).to_array();
        let [size, twist, splay] = of_cell(lock.cell, 913).to_array();
        let (normal, coat, grown) = (skin.normal, self.coat, skin.grown);
        let stand = ((0.95 - coat.lean) / 0.4).max(0.0);
        let comb = lock.lean.normalize_or(any_across(normal));
        let flat = normal.cross(comb);
        let steep = Vec2::from_angle(stand * (0.10 + 1.05 * tilt));
        let raised = flat * steep.x + normal * steep.y;
        let over = comb.cross(raised);
        let inward = along_skin(lock.to, normal) * (coat.wool * grown);
        let middling = coat.length * (0.55 + 0.70 * size) * grown;
        let hand = hand(mark.z);
        let turn = hand * self.turn * (0.55 + 0.75 * lock.bend);
        let long = middling * (0.82 + 0.25 * own.x);
        let own_turn = turn * (0.95 + 0.10 * more.y);
        let middling = middling * 0.945;
        let wave = hand * (0.7 + 0.8 * lock.bend);
        let pitch = (twist - 0.5) * 0.45;
        let lift = stand * (0.24 + 0.18 * height);
        let round = (more.x * TAU).sin_cos();
        let far = own.z.sqrt() * self.bundle * coat.wool * grown * (0.65 + 0.7 * size);
        let by = (combed.rest.apart - combed.still.tilt) * (long * GIVE);
        let most = MOST_TILT * combed.long;
        let heading = |turn: f32, s: f32| {
            Vec2::from_angle(if waves < self.waves {
                wave * (TAU * (0.55 + 0.6 * twist) * s + 0.8).sin()
            } else {
                turn * s.powf(0.75 + 0.8 * splay)
            })
        };
        let onto = |way: Vec2| (comb * way.x + raised * way.y) * STEP;
        let (mut ring, mut middle_ring) = (Vec3::ZERO, Vec3::ZERO);
        drawn(half, |s| {
            let way = heading(own_turn, s);
            let near = (2.5 * s).min(1.0);
            let spread = 0.55 + 0.45 * (s * PI).sin() + self.open * splay * s.powi(3);
            let spread = far * near * spread;
            let outward = raised * way.x - comb * way.y;
            let bundle = (outward * round.1 + over * round.0) * spread;
            let gather = inward * (GATHERED * risen(near));
            let along = normal * (lift * risen(s)) + over * (pitch * s);
            let place = (ring + along) * long + gather + bundle;
            let middle = combed.middle + (middle_ring + along) * middling;
            let draw = (middle - place).clamp_length_max(most) * combed.rest.drawn;
            ring += onto(way);
            middle_ring += onto(heading(turn, s));
            self.moved(skin, combed, [place + draw * self.onward(s), by], s)
        })
    }

    fn alone(&self, skin: &Skin, combed: &Combed, own: &Alone, half: f32) -> Points {
        let (normal, long) = (skin.normal, combed.long);
        let comb = skin.way(combed.turn);
        let side = normal.cross(comb);
        let phase = of_cell(combed.lock.cell, 911).z;
        let by = (combed.rest.tilt - combed.still.tilt) * long;
        let [wild_ahead, wild_aside, _] = combed.chance.to_array().map(|chance| 40.0 * chance);
        let mut lie = Vec3::ZERO;
        drawn(half * own.fine, |s| {
            let up = long * own.rise * risen(s) * (1.0 - 0.25 * s);
            let wild = own.frizz * long * s.min(0.6);
            let ahead = comb * (wild * (9.0 * s + wild_ahead).sin());
            let aside = side * (wild * (8.0 * s + wild_aside).cos());
            let off = normal * up + lie + ahead + aside;
            let way = Vec2::from_angle(own.turn * s + own.sway * (TAU * (s + phase)).sin());
            lie += (comb * way.x + side * way.y) * (long * STEP);
            self.moved(skin, combed, [off, by], s)
        })
    }
}

fn alone(kind: Kind, combed: &Combed, [own, more]: [Vec3; 2]) -> Alone {
    let hand = hand(own.y);
    let rise = combed.still.rise() / 0.75;
    let mark = of_cell(combed.lock.cell, 911);
    let [turn, frizz, sway, fine] = match kind {
        Kind::Stray => {
            let sway = if mark.x > 0.5 { 1.0 } else { -1.0 };
            [0.6 + 2.4 * own.z, 0.03, sway * (0.9 + 0.7 * mark.y), 0.72]
        }
        Kind::Loose => [0.8 + 2.2 * own.z, 0.05, 0.6 * (more.y - 0.5), 0.55],
        Kind::Under | Kind::Locked => [1.0 + 2.5 * own.z, 0.03, 0.0, 1.0],
    };
    Alone {
        turn: hand * turn,
        rise,
        frizz,
        sway,
        fine,
    }
}

/// `points` shortened about their `root` beside the hard parts; none for one that keeps no length or is not all numbers.
pub fn kept(points: &Points, root: Vec3, around: &Around) -> Option<Points> {
    let place = |[x, y, z, _]: [f32; 4]| Vec3::new(x, y, z);
    let far = points.iter().map(|at| root.distance(place(*at)) + at[3]);
    let reach = far.fold(0.0, f32::max);
    let sound = |of: &Points| of.as_flattened().iter().all(|part| part.is_finite());
    if !sound(points) || !reach.is_finite() {
        return None;
    }
    let share = held(around.hard, root, around.clear, reach);
    if share >= 1.0 {
        return Some(*points);
    }
    let kept = points.map(|point| {
        let off = (place(point) - root) * share;
        let most = (share * reach - off.length()).max(share * point[3]);
        let half = (point[3] * share.sqrt()).min(most);
        (root + off).extend(half).to_array()
    });
    (share > 0.0).then_some(kept).filter(sound)
}
