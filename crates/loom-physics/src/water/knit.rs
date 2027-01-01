use crate::soft::Bond;
use glam::{DMat3, DVec3, Vec3};
use std::ops::Range;

const FIRMEST: f32 = 4000.0;
const TURNS: u8 = 10;
const NEAR: f32 = 1e-4;
const GIVES: f32 = 0.5;

/// Lets what is soft give by half as much as its places are moved apart, and go the rest as a whole; what is held stays.
pub fn even(at: &[Vec3], masses: &[Option<f32>], of: &mut [Vec3]) {
    let each = || {
        let own = at.iter().zip(masses);
        own.map(|(at, mass)| (*at, mass.unwrap_or(0.0)))
    };
    let all: f32 = each().map(|own| own.1).sum();
    if all <= 0.0 {
        return;
    }
    let mean = |by: &mut dyn Iterator<Item = Vec3>| by.sum::<Vec3>() / all;
    let middle = mean(&mut each().map(|(at, mass)| at * mass));
    let goes = mean(&mut each().zip(&*of).map(|((_, mass), of)| *of * mass));
    let (mut turns, mut lies) = (DVec3::ZERO, DMat3::ZERO);
    for ((at, mass), of) in each().zip(&*of) {
        let arm = (at - middle).as_dvec3();
        let mass = f64::from(mass);
        turns += arm.cross((*of - goes).as_dvec3()) * mass;
        let round = DMat3::from_cols(arm * arm.x, arm * arm.y, arm * arm.z);
        lies += (DMat3::from_diagonal(DVec3::splat(arm.length_squared())) - round) * mass;
    }
    let turn = if lies.determinant() > 0.0 {
        (lies.inverse() * turns).as_vec3()
    } else {
        Vec3::ZERO
    };
    for ((at, mass), of) in at.iter().zip(masses).zip(of) {
        if mass.is_some() && turn.is_finite() {
            let whole = goes + turn.cross(*at - middle);
            *of = whole + (*of - whole) * GIVES;
        }
    }
}

/// A push on a soft thing: on which of its places, which way, and how far what pushes there is to go, in grains.
#[derive(Clone, Debug)]
pub struct Push {
    pub on: Range<usize>,
    pub out: Vec3,
    pub ask: f32,
    /// How many grains what pushes weighs.
    pub firm: f32,
}

#[derive(Clone, Copy)]
struct Tie {
    ends: [usize; 2],
    pull: Vec3,
    gap: f32,
}

impl Tie {
    fn far(&self, of: &[Vec3]) -> f32 {
        let [one, other] = self.ends;
        (at(of, one) - at(of, other)).dot(self.pull)
    }

    fn add(&self, to: &mut [Vec3], by: f32) {
        let [one, other] = self.ends;
        let by = self.pull * by;
        add(to, one, by);
        add(to, other, -by);
    }
}

#[derive(Clone, Copy)]
struct Fold {
    end: usize,
    way: Option<Vec3>,
    gap: Vec3,
}

#[derive(Default)]
struct Bonds {
    ties: Vec<Tie>,
    folds: Vec<Fold>,
    parts: Vec<(usize, f32)>,
}

impl Bonds {
    fn push(&mut self, bond: &Bond, root: f32) {
        let mut each = bond.each();
        let first = [each.next(), each.next(), each.next()];
        if let ([Some((one, a)), Some((other, b)), None], Some(way)) = (first, bond.way)
            && a + b == 0.0
        {
            let pull = way * (root * a);
            self.ties.push(Tie {
                ends: [one, other],
                pull,
                gap: bond.gap.dot(way) * root,
            });
            return;
        }
        let parts = bond.each().map(|(node, share)| (node, share * root));
        self.parts.extend(parts);
        self.folds.push(Fold {
            end: self.parts.len(),
            way: bond.way,
            gap: bond.gap * root,
        });
    }

    fn folds(&self) -> impl Iterator<Item = (&Fold, &[(usize, f32)])> {
        let mut from = 0;
        self.folds.iter().map(move |fold| {
            let parts = self.parts.get(from..fold.end).unwrap_or_default();
            from = fold.end;
            (fold, parts)
        })
    }
}

fn moved(of: &[Vec3], way: Option<Vec3>, parts: &[(usize, f32)]) -> Vec3 {
    let far: Vec3 = parts
        .iter()
        .map(|(node, share)| at(of, *node) * share)
        .sum();
    way.map_or(far, |way| way * far.dot(way))
}

/// What a soft thing resists by how heavy its places are and by how they hold together.
#[derive(Default)]
pub struct Knit {
    own: Vec<Option<f32>>,
    bonds: Bonds,
    firm: f32,
    grain: f32,
}

fn add(to: &mut [Vec3], node: usize, by: Vec3) {
    if let Some(own) = to.get_mut(node) {
        *own += by;
    }
}

fn at(of: &[Vec3], node: usize) -> Vec3 {
    of.get(node).copied().unwrap_or(Vec3::ZERO)
}

fn dot(one: &[Vec3], other: &[Vec3]) -> f32 {
    one.iter().zip(other).map(|(a, b)| a.dot(*b)).sum()
}

impl Knit {
    /// From the kilograms of each place that is not held and what holds them together, for grains of `mass` kilograms, `grain` metres wide, that push for `dt` seconds.
    pub fn new(masses: &[Option<f32>], bonds: &[Bond], [mass, grain, dt]: [f32; 3]) -> Self {
        let own = masses.iter().map(|own| own.map(|own| own / mass));
        let mut knit = Self {
            own: own.collect(),
            bonds: Bonds::default(),
            firm: dt * dt / mass,
            grain,
        };
        knit.bind(bonds);
        knit
    }

    /// Lets one of its places give way to nothing from now on.
    pub fn stop(&mut self, node: usize) {
        if let Some(own) = self.own.get_mut(node) {
            *own = None;
        }
    }

    /// Has it held together by others.
    pub fn bind(&mut self, bonds: &[Bond]) {
        let mut all = Bonds::default();
        for bond in bonds {
            let light = bond.each().filter_map(|(node, share)| {
                let own = self.own.get(node).copied().flatten()?;
                Some(share * share / own)
            });
            let light: f32 = light.sum();
            if light > 0.0 {
                let firm = (bond.firm * self.firm).min(FIRMEST / light);
                let mut own = *bond;
                own.gap /= self.grain;
                all.push(&own, firm.sqrt());
            }
        }
        self.bonds = all;
    }

    fn times(&self, of: &[Vec3], (pushes, nodes): (&[Push], &[(usize, f32)]), out: &mut [Vec3]) {
        for ((out, own), of) in out.iter_mut().zip(&self.own).zip(of) {
            *out = *of * own.unwrap_or(1.0);
        }
        for same in pushes.chunk_by(|one, other| one.on == other.on) {
            let on = same.first().and_then(|push| nodes.get(push.on.clone()));
            let on = on.unwrap_or_default();
            let far: Vec3 = on.iter().map(|(node, share)| at(of, *node) * *share).sum();
            let by = same
                .iter()
                .map(|push| push.out * (far.dot(push.out) * push.firm));
            let by: Vec3 = by.sum();
            for (node, share) in on {
                add(out, *node, by * *share);
            }
        }
        for tie in &self.bonds.ties {
            tie.add(out, tie.far(of));
        }
        for (fold, parts) in self.bonds.folds() {
            let far = moved(of, fold.way, parts);
            for (node, share) in parts {
                add(out, *node, far * *share);
            }
        }
        self.hold(out);
    }

    fn hold(&self, of: &mut [Vec3]) {
        for (of, own) in of.iter_mut().zip(&self.own) {
            if own.is_none() {
                *of = Vec3::ZERO;
            }
        }
    }

    fn lacks(&self, pushes: &[Push], nodes: &[(usize, f32)]) -> (Vec<Vec3>, Vec<f32>) {
        let mut left = vec![Vec3::ZERO; self.own.len()];
        let mut stiff: Vec<f32> = self.own.iter().map(|own| own.unwrap_or(1.0)).collect();
        for push in pushes {
            for (node, share) in nodes.get(push.on.clone()).unwrap_or_default() {
                add(&mut left, *node, -push.out * (push.ask * share * push.firm));
                if let Some(stiff) = stiff.get_mut(*node) {
                    *stiff += share * share * push.firm / 3.0;
                }
            }
        }
        let mut stiffer = |node: usize, by: f32| {
            if let Some(stiff) = stiff.get_mut(node) {
                *stiff += by;
            }
        };
        for tie in &self.bonds.ties {
            tie.add(&mut left, -tie.gap);
            for node in tie.ends {
                stiffer(node, tie.pull.length_squared() / 3.0);
            }
        }
        for (fold, parts) in self.bonds.folds() {
            let part = if fold.way.is_some() { 1.0 / 3.0 } else { 1.0 };
            for (node, share) in parts {
                add(&mut left, *node, -fold.gap * *share);
                stiffer(*node, share * share * part);
            }
        }
        self.hold(&mut left);
        (left, stiff)
    }

    /// Lets all go on as fast as `speeds` have it for a while: `by` makes grains of a speed.
    pub fn goes(&mut self, speeds: &[Vec3], by: f32) {
        for tie in &mut self.bonds.ties {
            tie.gap += tie.far(speeds) * by;
        }
        let far = self.bonds.folds();
        let far = far.map(|(fold, parts)| moved(speeds, fold.way, parts) * by);
        let far: Vec<Vec3> = far.collect();
        for (fold, far) in self.bonds.folds.iter_mut().zip(far) {
            fold.gap += far;
        }
    }

    /// How far each place goes for all pushes at once, where each grain that pushes weighs one and goes the rest of its way itself, in grains.
    pub fn gives(&mut self, pushes: &[Push], nodes: &[(usize, f32)]) -> Vec<Vec3> {
        let (mut left, stiff) = self.lacks(pushes, nodes);
        let count = self.own.len();
        let mut gone = vec![Vec3::ZERO; count];
        let eased = |left: &[Vec3]| -> Vec<Vec3> {
            let each = left.iter().zip(&stiff);
            each.map(|(left, stiff)| *left / *stiff).collect()
        };
        let mut goes = eased(&left);
        let mut size = dot(&left, &goes);
        let enough = size * NEAR;
        let mut asked = vec![Vec3::ZERO; count];
        for _ in 0..TURNS {
            if size <= enough || size <= 0.0 {
                break;
            }
            self.times(&goes, (pushes, nodes), &mut asked);
            let firm = dot(&goes, &asked);
            if firm <= 0.0 || !firm.is_finite() {
                break;
            }
            let by = size / firm;
            for ((gone, left), (goes, asked)) in
                gone.iter_mut().zip(&mut left).zip(goes.iter().zip(&asked))
            {
                *gone += *goes * by;
                *left -= *asked * by;
            }
            let next = eased(&left);
            let was = std::mem::replace(&mut size, dot(&left, &next));
            let keeps = size / was;
            for (goes, next) in goes.iter_mut().zip(next) {
                *goes = next + *goes * keeps;
            }
        }
        self.goes(&gone, 1.0);
        gone
    }
}
