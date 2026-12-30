use super::Mote;
use super::dense::{self, Dense, NEAREST, REACH};
use super::goers::{Goers, Grip};
use super::near::{self, Pairs};
use super::told::{TOUCHES, Telling};
use super::walls::{Wall, Walls};
use crate::drops::{Around, Flight, Met, Path, Rider, Side, short};
use crate::shape::at_most;
use crate::solve::FASTEST;
use crate::{Thing, World};
use glam::{DVec3, Vec3};
use std::f32::consts::PI;

const TURNS: u8 = 3;
const HITS: u8 = 4;
const KEEPS: f32 = 0.5;
const EVENS: f32 = 0.02;
const EVENED: f32 = 0.12;
const PASSES: u8 = 12;
const SWEPT: f32 = 0.3;
const BEARS: f32 = 2.0;
const PRESSED: f32 = 4.0;
const ALIKE: f32 = 0.5;
const FURTHER: f32 = 4.0;
const SPRINGS: f32 = 0.5;
const FOLLOWS: f32 = 0.5;
const OPEN: f32 = 0.7;
const DEEP: f32 = 0.6;

/// How much work was done by a thing if it may give way, and on which grain.
pub type Did = (Option<Grip>, f32);
pub type Work = (usize, Did);

/// What all of the water feels alike in one step.
pub struct Stream<'a> {
    pub around: &'a Around<'a>,
    pub world: &'a World,
    pub from: DVec3,
    pub grain: f32,
    pub h: f32,
    pub gravity: Vec3,
    /// How fast the fastest thing near it goes.
    pub fast: f32,
    /// How hard two grains draw each other, how much of its speed one shares with those beside it, the share of it a second that a wall takes, and how much of it a second one sticks with.
    pub draws: f32,
    pub thick: f32,
    pub drags: f32,
    pub sticks: f32,
}

fn beyond(far: f32) -> f32 {
    let far = (far / REACH).clamp(0.0, 1.0);
    let square = far * far;
    let sum = 0.05 - square * (1.0 / 6.0 - square * (0.25 - far * 2.0 / 15.0));
    PI * REACH * REACH * REACH * REACH * sum
}

/// The way out of the water at each grain, all in grains, which is long only at the outside of it. `sees` tells whether the one counts the other.
pub fn ways(
    at: &[Vec3],
    (pairs, walls): (&Pairs, &Walls),
    sees: impl Fn(usize, usize) -> bool,
) -> Vec<Vec3> {
    let mut ways = vec![Vec3::ZERO; at.len()];
    for (i, beside) in pairs.each() {
        let one = at.get(i).copied().unwrap_or_default();
        let mut sum = Vec3::ZERO;
        for j in beside {
            let off = one - at.get(*j).copied().unwrap_or_default();
            let way = off * (1.0 - off.length() / REACH).max(0.0);
            if sees(i, *j) {
                sum += way;
            }
            if let Some(other) = ways.get_mut(*j).filter(|_| sees(*j, i)) {
                *other -= way;
            }
        }
        if let Some(own) = ways.get_mut(i) {
            *own += sum;
        }
    }
    for ((i, way), at) in ways.iter_mut().enumerate().zip(at) {
        let beside = walls.beside(i).iter();
        let walls = beside.map(|wall| wall.out * (wall.counts * beyond(wall.off(*at))));
        *way += walls.sum::<Vec3>();
    }
    ways
}

fn open(at: &[Vec3], pairs: &Pairs, walls: &Walls) -> Vec<f32> {
    let ways = ways(at, (pairs, walls), |_, _| true).into_iter();
    let each = ways.map(|way| (way.length() - DEEP) / (beyond(NEAREST) - DEEP));
    each.map(|far| far.clamp(0.0, 1.0)).collect()
}

#[derive(Clone, Copy)]
struct Clear {
    all: bool,
    ground: bool,
}

/// What a grain met first on its way, and where that takes hold of what may give way.
pub type Struck = Option<(Met, Option<Grip>)>;

fn gave_way(wall: &Wall, met: &Met, end: Vec3) -> bool {
    let same = wall.grip.is_some() && wall.on == met.on;
    same && wall.out.dot(met.out) > ALIKE && wall.off(end) >= SWEPT
}

impl Stream<'_> {
    pub fn far(&self, at: Vec3) -> DVec3 {
        self.from + at.as_dvec3()
    }

    /// The metres a second that bearing the weight of the water changes a speed by in a step at the most.
    pub fn bears(&self) -> f32 {
        BEARS * self.gravity.length() * self.h
    }

    fn walls(&self, motes: &[Mote], goers: &mut Goers) -> (Walls, Vec<Clear>) {
        let view = self.around.view(0.0);
        let mut walls = Walls::default();
        let mut clears = Vec::with_capacity(motes.len());
        let mut own: Vec<(f32, Wall)> = Vec::new();
        let size = REACH * self.grain;
        let falls = self.gravity.length() * self.h;
        let far = self.fast * self.h;
        let comes = far.min(FURTHER * self.grain);
        let reach = |mote: &Mote| size + comes + (mote.velocity.length() + falls) * self.h;
        for group in motes.chunk_by(|a, b| near::cell(a.at, size) == near::cell(b.at, size)) {
            let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
            let ends = group.iter();
            let [low, high] = ends.fold(start, |[low, high], own| {
                [low.min(own.at), high.max(own.at)]
            });
            let most = group.iter().map(reach).fold(0.0, f32::max);
            let round = low.distance(high) * 0.5 + most;
            let middle = self.far(low.midpoint(high));
            let [things, ground] = view.is_clear(middle, round);
            let all = things && ground;
            let calm = far <= comes || view.is_clear(middle, round + far - comes)[0];
            for mote in group {
                clears.push(Clear {
                    all: all && calm,
                    ground: ground && calm,
                });
                if !all {
                    view.sides(self.far(mote.at), reach(mote), |side, hung| {
                        let (speed, grip) = if let Some(hung) = hung {
                            (hung.speed(), goers.hold(side.on, &hung))
                        } else {
                            let hangs = (side.at, 0.0);
                            let grip = goers.grip(side.on, hangs, self.around);
                            (view.speed(&side.bed(), side.at), grip)
                        };
                        let wall = self.wall(&side, mote, (speed, grip));
                        own.push((side.off, wall));
                    });
                }
                walls.add(&mut own);
            }
        }
        (walls, clears)
    }

    fn wall(&self, side: &Side, mote: &Mote, (speed, grip): (Vec3, Option<Grip>)) -> Wall {
        let at = mote.at;
        let by = speed * self.h;
        let level = (at + by).dot(side.out) - side.off;
        let comes = (by - mote.velocity * self.h).dot(side.out).max(0.0);
        let steep = dense::wall(side.off / self.grain)[1];
        let bears = PRESSED * (self.bears() * self.h + mote.press * steep * self.grain);
        let feels = (comes + bears) / self.grain;
        Wall {
            on: side.on,
            out: side.out,
            level: level / self.grain,
            goes: by / self.grain,
            counts: 1.0,
            steep: 0.0,
            feels,
            grip,
            work: 0.0,
        }
    }

    fn is_told(&self, clear: Clear, walls: &[Wall], [from, to]: [Vec3; 2]) -> bool {
        let stands = |wall: &Wall| {
            let hard = matches!(wall.on, Some(Thing::Piece(_)));
            let still = wall.grip.is_none() && wall.goes == Vec3::ZERO;
            let off = |at: Vec3| wall.off(at / self.grain) >= SWEPT;
            hard && still && off(from) && off(to)
        };
        clear.all || (clear.ground && walls.iter().all(stands))
    }

    fn sweep(
        &self,
        mote: &Mote,
        to: Vec3,
        walls: &[Wall],
        goers: &mut Goers,
    ) -> (Vec3, Did, Struck) {
        let radius = SWEPT * self.grain;
        let (mut from, mut by) = (self.far(mote.at), to - mote.at);
        let mut start = 0.0;
        let mut rider = Rider::FALLS;
        let mut first = None;
        let mut work = (None, 0.0);
        for hit in 0..=HITS {
            let flight = Flight {
                path: Path::straight(from, by),
                radius,
                whens: [start, 1.0],
                until: 1.0,
            };
            let Some(met) = self.around.meets(&flight, rider) else {
                break;
            };
            let end = (from + by.as_dvec3() - self.from).as_vec3() / self.grain;
            if walls.iter().any(|wall| gave_way(wall, &met, end)) {
                if rider.on.is_some() {
                    break;
                }
                rider.on = met.on;
                continue;
            }
            let rest = 1.0 - met.share;
            let along = met.speed * (self.h * (1.0 - start) * rest);
            from = met.at + (met.out * radius).as_dvec3();
            by *= rest;
            let into = (by - along).dot(met.out).min(0.0);
            work.1 -= into * met.out.dot(met.speed) * self.h;
            by = if hit == HITS {
                along
            } else {
                by - met.out * into
            };
            start += (1.0 - start) * met.share;
            if first.is_none() {
                let grip = goers.grip(met.on, (met.at, start), self.around);
                first = Some((met, grip));
            }
        }
        let end = (from + by.as_dvec3() - self.from).as_vec3();
        if let Some((Met { on, speed, .. }, Some(grip))) = first {
            let push = (end - to) / self.grain;
            let comes = (speed - mote.velocity).dot(push.normalize_or_zero());
            let felt = walls.iter().filter(|wall| wall.on == on);
            let left = felt
                .map(|wall| wall.feels.max(0.0))
                .fold(f32::INFINITY, f32::min);
            let feels = (comes.max(0.0) + self.bears()) * self.h / self.grain;
            let feels = feels.min(left);
            let push = at_most(push, feels);
            work = (Some(grip), push.dot(speed) * self.h * self.grain);
            goers.hits(&grip, push, None);
        }
        work.1 /= self.grain * self.grain;
        (end, work, first)
    }

    /// Moves the water on by one step.
    pub fn go(&self, motes: &mut [Mote], spare: &mut f32, goers: &mut Goers, told: &mut Telling) {
        let grain = self.grain;
        let (mut walls, clears) = self.walls(motes, goers);
        goers.meet(self.around, self.world);
        let was: Vec<Vec3> = motes.iter().map(|own| own.at / grain).collect();
        let speeds: Vec<Vec3> = motes.iter().map(|own| own.velocity).collect();
        for mote in motes.iter_mut() {
            mote.velocity += self.gravity * self.h;
        }
        let came: Vec<Vec3> = motes.iter().map(|own| own.velocity).collect();
        let ahead = motes.iter().map(|own| own.at + own.velocity * self.h);
        let mut at: Vec<Vec3> = ahead.map(|at| at / grain).collect();
        let pairs = Pairs::new(&at, REACH * 1.1, |pair| !walls.part(pair, &was));
        let spurs = self.spurs(motes, &walls, &pairs, goers);
        let mut press: Vec<f32> = motes.iter().map(|own| own.press).collect();
        self.gather(&mut at, &pairs, &walls);
        walls.hold(&mut at, goers);
        let full = Dense {
            at: &mut at,
            press: &mut press,
            walls: &mut walls,
            goers,
            pairs: &pairs,
        }
        .part(TURNS, KEEPS);
        let mut works = Vec::new();
        let mut struck = Vec::with_capacity(motes.len());
        let bears = self.bears();
        for (((i, mote), to), clear) in motes.iter_mut().enumerate().zip(&at).zip(&clears) {
            let mut to = *to * grain;
            let [mut most, mut all] = spurs.get(i).copied().unwrap_or_default();
            let mut met = None;
            if !self.is_told(*clear, walls.beside(i), [mote.at, to]) {
                let (end, work, first) = self.sweep(mote, to, walls.beside(i), goers);
                (to, met) = (end, first);
                works.push((i, work));
            }
            let new = mote.settles();
            let moved = met.filter(|(met, _)| !new || met.speed != Vec3::ZERO);
            if let Some((met, _)) = moved {
                most = most.max(mote.velocity.distance(met.speed) + bears);
                all = all.max(met.speed.length() + bears).min(FASTEST);
            }
            struck.push(met);
            let by = (to - mote.at) / self.h - mote.velocity;
            mote.velocity = at_most(mote.velocity + at_most(by, most), all);
            mote.at = to;
            mote.press = press.get(i).copied().unwrap_or(0.0);
            mote.age = (mote.age + self.h).min(1.0);
        }
        self.even(motes, &pairs);
        works.extend(self.rub(motes, (&full, &mut walls), goers));
        let works = goers.worked(motes.len(), &walls, &works);
        self.save(motes, (&was, &speeds, &works), spare);
        self.tell(motes, (&was, &came, &struck), (&walls, &pairs), goers, told);
    }

    fn spurs(
        &self,
        motes: &[Mote],
        walls: &Walls,
        pairs: &Pairs,
        goers: &mut Goers,
    ) -> Vec<[f32; 2]> {
        let bears = self.bears();
        let own = motes.iter().map(|own| [0.0, own.velocity.length_squared()]);
        let mut most: Vec<[f32; 2]> = own.collect();
        for (i, beside) in pairs.each() {
            let Some(one) = motes.get(i).map(|own| own.velocity) else {
                continue;
            };
            let own = one.length_squared();
            let mut sum = [0.0_f32; 2];
            for j in beside {
                let other = motes.get(*j).map_or(one, |own| own.velocity);
                let past = one.distance_squared(other);
                sum = [sum[0].max(past), sum[1].max(other.length_squared())];
                if let Some([most, all]) = most.get_mut(*j) {
                    (*most, *all) = (most.max(past), all.max(own));
                }
            }
            if let Some([most, all]) = most.get_mut(i) {
                (*most, *all) = (most.max(sum[0]), all.max(sum[1]));
            }
        }
        for ((i, mote), [most, all]) in motes.iter().enumerate().zip(&mut most) {
            let mut moved = 0.0_f32;
            for wall in walls.beside(i) {
                let speed = wall.goes * (self.grain / self.h);
                let past = mote.velocity.distance_squared(speed);
                *most = most.max(past);
                if wall.goes != Vec3::ZERO {
                    moved = moved.max(past);
                }
                *all = all.max(speed.length_squared());
                if let Some(grip) = &wall.grip {
                    goers.sees(grip, mote.velocity.length());
                }
            }
            let most_of = if mote.settles() { moved } else { *most };
            *most = most_of.sqrt() + bears;
            *all = (all.sqrt() + bears).min(FASTEST);
        }
        most
    }

    fn gather(&self, at: &mut [Vec3], pairs: &Pairs, walls: &Walls) {
        let open = open(at, pairs, walls);
        let mut by = vec![Vec3::ZERO; at.len()];
        let draws = 2.0 * self.draws * self.h * self.h / self.grain;
        let half = 0.25 * REACH * REACH;
        for (i, beside) in pairs.each() {
            let one = at.get(i).copied().unwrap_or_default();
            let own = open.get(i).copied().unwrap_or(0.0);
            let mut sum = Vec3::ZERO;
            for j in beside {
                let both = own + open.get(*j).copied().unwrap_or(0.0);
                if both <= 0.0 {
                    continue;
                }
                let off = one - at.get(*j).copied().unwrap_or_default();
                let square = off.length_squared();
                if square <= half || square >= REACH * REACH {
                    continue;
                }
                let far = square.sqrt() / REACH;
                let share = (far - 0.5) * (1.0 - far) * both;
                let pull = off * (share * draws / (far * REACH));
                sum -= pull;
                if let Some(by) = by.get_mut(*j) {
                    *by += pull;
                }
            }
            if let Some(by) = by.get_mut(i) {
                *by += sum;
            }
        }
        for (at, by) in at.iter_mut().zip(by) {
            *at += by;
        }
    }

    fn even(&self, motes: &mut [Mote], pairs: &Pairs) {
        let all = EVENS + self.thick;
        let passes = (1..PASSES).find(|own| f32::from(*own) * EVENED >= all);
        let passes = passes.unwrap_or(PASSES);
        let share = (all / f32::from(passes)).min(EVENED);
        let size = REACH * self.grain;
        let per = 1.0 / (size * size);
        let mut by = vec![Vec3::ZERO; motes.len()];
        for _ in 0..passes {
            by.fill(Vec3::ZERO);
            for (i, beside) in pairs.each() {
                let Some(one) = motes.get(i) else {
                    continue;
                };
                let mut sum = Vec3::ZERO;
                for j in beside {
                    let Some(other) = motes.get(*j) else {
                        continue;
                    };
                    let square = one.at.distance_squared(other.at) * per;
                    let close = (1.0 - square).max(0.0);
                    let pull = (one.velocity - other.velocity) * (close * close * close * share);
                    sum -= pull;
                    if let Some(by) = by.get_mut(*j) {
                        *by += pull;
                    }
                }
                if let Some(by) = by.get_mut(i) {
                    *by += sum;
                }
            }
            for (mote, by) in motes.iter_mut().zip(&by) {
                mote.velocity += *by;
            }
        }
    }

    fn rub(
        &self,
        motes: &mut [Mote],
        (full, walls): (&[f32], &mut Walls),
        goers: &mut Goers,
    ) -> Vec<Work> {
        let speeds = self.grain / self.h;
        for (i, mote) in motes.iter_mut().enumerate() {
            let at = mote.at / self.grain;
            let full = full.get(i).unwrap_or(&1.0);
            for wall in walls.of(i) {
                if wall.off(at) >= NEAREST * TOUCHES {
                    continue;
                }
                let past = mote.velocity - wall.goes * speeds;
                let straight = wall.out * past.dot(wall.out);
                let along = past - straight;
                let speed = along.length().max(f32::MIN_POSITIVE);
                let edge = (1.0 - full).clamp(0.0, 1.0);
                let kept = (1.0 - self.sticks * edge * self.h / speed).max(0.0);
                let lost = along * (1.0 - kept / (1.0 + self.drags * self.h));
                if let Some(grip) = &wall.grip {
                    let within = if goers.is_loose(grip) {
                        ((full - OPEN) / (1.0 - OPEN)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let lost = lost + straight * (within * FOLLOWS);
                    goers.hits(grip, -lost / speeds, Some(i));
                } else {
                    mote.velocity -= lost;
                    wall.work -= lost.dot(wall.goes) / speeds;
                }
            }
        }
        let felt = goers.settle().into_iter();
        let works = felt.map(|(i, grip, push)| {
            let by = goers.speed(&grip);
            if let Some(mote) = motes.get_mut(i) {
                mote.velocity += push * speeds;
            }
            (i, (Some(grip), push.dot(by) / speeds))
        });
        works.collect()
    }

    fn save(
        &self,
        motes: &mut [Mote],
        (was, speeds, works): (&[Vec3], &[Vec3], &[f32]),
        spare: &mut f32,
    ) {
        let per = self.grain * self.grain / (self.h * self.h);
        let before = was.iter().zip(speeds).zip(works);
        let gains = motes
            .iter()
            .zip(before)
            .map(|(mote, ((was, speed), work))| {
                let goes = mote.velocity.length_squared() - speed.length_squared();
                let falls = self.gravity.dot(mote.at - *was * self.grain);
                goes * 0.5 - falls - work * per
            });
        let gains: Vec<f32> = gains.collect();
        let [all, up] = gains.iter().fold([0.0_f64; 2], |[all, up], own| {
            [all + f64::from(*own), up + f64::from(own.max(0.0))]
        });
        let left = short(f64::from(*spare) - all);
        *spare = left.max(0.0) * SPRINGS;
        if left >= 0.0 {
            return;
        }
        let part = (-left / short(up)).min(1.0);
        for (mote, gain) in motes.iter_mut().zip(&gains) {
            let own = mote.velocity.length_squared() * 0.5;
            let lost = gain.max(0.0) * part;
            if lost > 0.0 && own > 0.0 {
                mote.velocity *= (1.0 - lost / own).max(0.0).sqrt();
            }
        }
    }
}
