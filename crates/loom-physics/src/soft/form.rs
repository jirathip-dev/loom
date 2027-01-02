use super::Bound;
use crate::shape::Placed;
use crate::turn::Turn;
use crate::{Part, Shape};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MOST: usize = 240;
const COARSER: f32 = 1.1;
const LOOKS: u8 = 4;
const THICK: f32 = 0.8;
const THIN: f32 = 0.9;
const APART: f32 = 0.6;
const NARROW: f32 = 0.35;
const LEAST: f32 = 0.05;
const TRACE: f32 = 0.02;
const DRAWN: u8 = 4;
const SMALLEST: f32 = 0.01;

/// One cube of the lattice a soft piece is held by: its corners, how much of it is filled and how it has turned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub nodes: [u32; 8],
    pub full: f32,
    pub turn: glam::Quat,
}

/// A place on the outside of a soft piece where the others push it, and one straight in from there. They meet it as a ball just behind that place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bead {
    pub on: Bound,
    pub core: Bound,
    pub rest: Vec3,
    pub radius: f32,
}

/// Where a bead is to be: the middle of its ball, the way out from there, and its radius.
#[derive(Clone, Copy)]
pub struct Place {
    pub core: Vec3,
    pub out: Vec3,
    pub radius: f32,
}

#[derive(Default)]
pub struct Form {
    pub grain: f32,
    pub nodes: Vec<Vec3>,
    pub masses: Vec<f32>,
    pub cells: Vec<Cell>,
}

pub fn corners() -> [Vec3; 8] {
    let sides = [0.0, 1.0];
    let mut all = [Vec3::ZERO; 8];
    let each = sides.iter().flat_map(|z| {
        let row = move |y| sides.map(move |x| Vec3::new(x, y, *z));
        sides.into_iter().flat_map(row)
    });
    for (own, corner) in all.iter_mut().zip(each) {
        *own = corner;
    }
    all
}

pub fn thinnest(shape: Shape) -> f32 {
    match shape {
        Shape::Ball { radius } | Shape::Capsule { radius, .. } => radius,
        Shape::Block { half } => half.min_element(),
        Shape::Drum { half, radius } => half.min(radius),
    }
}

fn distance(part: &Part, at: Vec3) -> f32 {
    let at = part.turn.inverse().turns(at - part.at);
    match part.shape {
        Shape::Ball { radius } => at.length() - radius,
        Shape::Capsule { half, radius } => {
            (at - Vec3::Y * at.y.clamp(-half, half)).length() - radius
        }
        Shape::Block { half } => {
            let off = at.abs() - half;
            off.max(Vec3::ZERO).length() + off.max_element().min(0.0)
        }
        Shape::Drum { half, radius } => {
            let off = Vec2::new(Vec2::new(at.x, at.z).length() - radius, at.y.abs() - half);
            off.max(Vec2::ZERO).length() + off.max_element().min(0.0)
        }
    }
}

fn bounds(parts: &[Part]) -> [Vec3; 2] {
    let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    parts.iter().fold(start, |[low, high], part| {
        let [from, to] = Placed::new(part.shape, part.at, part.turn).bounds();
        [low.min(from), high.max(to)]
    })
}

fn steps(from: f32, to: f32, by: f32) -> impl Iterator<Item = f32> {
    let each = (0..u16::MAX).map(move |i| from + by * f32::from(i));
    each.take_while(move |at| *at <= to)
}

fn lattice([low, high]: [Vec3; 2], by: f32) -> impl Iterator<Item = Vec3> {
    steps(low.x, high.x, by).flat_map(move |x| {
        let row = move |y| steps(low.z, high.z, by).map(move |z| Vec3::new(x, y, z));
        steps(low.y, high.y, by).flat_map(row)
    })
}

/// How full the cube at `corner` is of what `parts` hold, and what it weighs; none if they are not near it.
pub fn weigh(parts: &[Part], corner: Vec3, grain: f32) -> Option<(f32, f32)> {
    let fine = grain / f32::from(LOOKS);
    let middle = corner + Vec3::splat(fine * 0.5);
    let core = corner + Vec3::splat(grain * 0.5);
    if parts.iter().all(|part| distance(part, core) > grain) {
        return None;
    }
    let (mut full, mut heavy) = (0.0, 0.0);
    let last = corner + Vec3::splat(grain);
    for at in lattice([middle, last], fine) {
        let each = parts.iter().map(|part| (distance(part, at), part.density));
        let Some((deep, density)) = each.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let trace = if deep < fine { TRACE } else { 0.0 };
        let share = (0.5 - deep / fine).clamp(trace, 1.0);
        full += share;
        heavy += share * density;
    }
    let looks = f32::from(LOOKS) * f32::from(LOOKS) * f32::from(LOOKS);
    (full > 0.0).then_some((full / looks, heavy * fine * fine * fine))
}

fn cut(parts: &[Part], grain: f32) -> Option<Form> {
    let [low, high] = bounds(parts);
    let size = high - low;
    let wide = |size: f32| steps(0.0, size * 0.999, grain).map(|_| grain).sum::<f32>();
    let start = low - (Vec3::new(wide(size.x), wide(size.y), wide(size.z)) - size) * 0.5;
    let mut form = Form {
        grain,
        ..Form::default()
    };
    let mut known: BTreeMap<[u16; 3], u32> = BTreeMap::new();
    let along = |size: f32| (0..u16::MAX).take_while(move |i| f32::from(*i) * grain < size * 0.999);
    for x in along(size.x) {
        for y in along(size.y) {
            for z in along(size.z) {
                let corner = start + Vec3::from([x, y, z].map(f32::from)) * grain;
                let Some((full, mass)) = weigh(parts, corner, grain) else {
                    continue;
                };
                let mut nodes = [0; 8];
                for (own, (i, off)) in nodes.iter_mut().zip((0_u16..).zip(corners())) {
                    let key = [x + (i & 1), y + (i >> 1 & 1), z + (i >> 2)];
                    let next = u32::try_from(form.nodes.len()).ok()?;
                    *own = *known.entry(key).or_insert(next);
                    if *own == next {
                        form.nodes.push(corner + off * grain);
                        form.masses.push(0.0);
                    }
                    let held = form.masses.get_mut(usize::try_from(*own).ok()?)?;
                    *held += mass * 0.125;
                }
                form.cells.push(Cell {
                    nodes,
                    full: full.max(LEAST),
                    turn: glam::Quat::IDENTITY,
                });
                if form.nodes.len() > MOST {
                    return None;
                }
            }
        }
    }
    Some(form)
}

/// The lattice of `parts`, the first of which is about the middle of their space, in cubes of `grain` or as much wider as it takes to need no more than 240 corners.
pub fn form(parts: &[Part], grain: f32) -> Form {
    let [low, high] = bounds(parts);
    let widest = (high - low).max_element().max(SMALLEST);
    let mut grain = grain.clamp(widest * 0.01, widest);
    loop {
        if let Some(form) = cut(parts, grain) {
            return form;
        }
        grain *= COARSER;
    }
}

fn outward(part: &Part, at: Vec3, by: f32) -> Vec3 {
    let slope = |way: Vec3| distance(part, at + way * by) - distance(part, at - way * by);
    Vec3::new(slope(Vec3::X), slope(Vec3::Y), slope(Vec3::Z)).normalize_or_zero()
}

fn apart(radius: f32, grain: f32) -> f32 {
    (radius * APART).max(grain * NARROW)
}

fn offered(parts: &[Part], grain: f32) -> Vec<Place> {
    let radius = |part: &Part| (THICK * grain).min(THIN * thinnest(part.shape));
    let mut offered = Vec::new();
    for (own, part) in parts.iter().enumerate() {
        let thick = radius(part);
        let fine = apart(thick, grain) * 0.5;
        for at in lattice(bounds(&[*part]), fine) {
            if (distance(part, at) + thick).abs() > fine {
                continue;
            }
            let draw =
                |at: Vec3| at - outward(part, at, thick * 0.05) * (distance(part, at) + thick);
            let at = (0..DRAWN).fold(at, |at, _| draw(at));
            let others = parts.iter().enumerate().filter(|(other, _)| *other != own);
            let mut deep = others.map(|(_, other)| distance(other, at) + radius(other) * 1.01);
            let drawn = (distance(part, at) + thick).abs() < thick * 0.1;
            if drawn && deep.all(|over| over >= 0.0) {
                offered.push(Place {
                    core: at,
                    out: outward(part, at, thick * 0.05),
                    radius: thick,
                });
            }
        }
    }
    offered
}

/// Small balls just inside the outside of `parts`, so near each other, and facing so nearly the same way, that nothing slips between them.
pub fn beads(parts: &[Part], grain: f32) -> Vec<Place> {
    let offered = offered(parts, grain);
    let mut far = vec![f32::MAX; offered.len()];
    let mut beads = Vec::new();
    let mut next = offered.first().copied();
    while let Some(place) = next {
        beads.push(place);
        let mut best = None;
        let mut most = 1.0;
        for (own, other) in far.iter_mut().zip(&offered) {
            let apart = apart(place.radius.min(other.radius), grain);
            let far = place.core.distance_squared(other.core) / (apart * apart);
            *own = own.min(far + place.out.distance_squared(other.out));
            if *own > most {
                most = *own;
                best = Some(*other);
            }
        }
        next = best;
    }
    beads
}
