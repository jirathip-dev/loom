use super::form::{Form, SUNK, Spot, deep, upper};
use crate::Part;
use crate::drops::{Tree, front, near};
use crate::ground::Height;
use glam::{Vec3, Vec3Swizzles};
use std::collections::BTreeMap;

const PACES: u8 = 4;
const TURNS: u8 = 6;
const LOOKS: u16 = 2000;
const GAP: f32 = 8e-4;
const STEEP: f32 = 2.0;
const HALVINGS: u8 = 12;
const SIDES: u8 = 64;
const LEAST: f32 = 1e-6;
const SHORT: f32 = 0.2;
const CUT: f32 = 0.125;
const CLEARS: f32 = 0.25;

/// Which side of which face lies on a side of a face.
pub type Joint = Option<(usize, usize)>;

/// For each side of each face, that which lies on it. None is where a cloth ends.
pub fn joints(faces: &[[Vec3; 3]]) -> Vec<[Joint; 3]> {
    let mut sides: BTreeMap<[[u32; 3]; 2], Vec<(usize, usize)>> = BTreeMap::new();
    for (at, face) in faces.iter().enumerate() {
        for side in 0..3 {
            let [a, b, _] = from_side(*face, side);
            let mut ends = [a, b].map(|end| (end + 0.0).to_array().map(f32::to_bits));
            ends.sort_unstable();
            sides.entry(ends).or_default().push((at, side));
        }
    }
    let mut each = vec![[None; 3]; faces.len()];
    for own in sides.values().filter(|own| own.len() > 1) {
        for ((face, side), next) in own.iter().zip(own.iter().cycle().skip(1)) {
            if let Some(joint) = each.get_mut(*face).and_then(|own| own.get_mut(*side)) {
                *joint = Some(*next);
            }
        }
    }
    each
}

fn from_side([a, b, c]: [Vec3; 3], side: usize) -> [Vec3; 3] {
    match side {
        0 => [a, b, c],
        1 => [b, c, a],
        _ => [c, a, b],
    }
}

fn turned(way: Vec3, from: Vec3, to: Vec3) -> Vec3 {
    let way = way - from * (way.dot(to) / (1.0 + from.dot(to)));
    way.reject_from_normalized(to).normalize_or_zero()
}

struct Foot {
    part: usize,
    spot: Spot,
    way: Vec3,
}

fn side(part: &Part, at: Vec3) -> Spot {
    let (far, out) = deep(part, at);
    let at = at - out * far;
    Spot { at, out }
}

/// The part that `spot` of another part lies in or against, if any.
pub fn covers(parts: &[Part], spot: &Spot) -> Option<usize> {
    let before = spot.at + spot.out * (2.0 * SUNK);
    let each = parts.iter().map(|part| deep(part, before).0).enumerate();
    let each = each.filter(|(_, far)| *far < -SUNK);
    let deepest = each.min_by(|a, b| a.1.total_cmp(&b.1));
    deepest.map(|(at, _)| at)
}

pub fn owner(parts: &[Part], spot: &Spot) -> Option<usize> {
    let each = parts.iter().map(|part| {
        let (far, out) = deep(part, spot.at);
        far.abs() - out.dot(spot.out) * SUNK
    });
    let nearest = each.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
    nearest.map(|(at, _)| at)
}

impl Foot {
    fn before(&self) -> Vec3 {
        self.spot.at + self.spot.out * (2.0 * SUNK)
    }

    fn along(&self, own: &Part, by: f32) -> Self {
        let spot = side(own, self.spot.at + self.way * by);
        let way = turned(self.way, self.spot.out, spot.out);
        Self { spot, way, ..*self }
    }

    fn enters(&self, own: &Part, part: &Part, by: f32) -> Option<f32> {
        let off = |far: f32| deep(part, self.along(own, far).before()).0;
        let (mut clear, mut far) = (None, 0.0);
        loop {
            let here = off(far);
            if here >= -SUNK {
                clear = Some(far);
            } else if let Some(clear) = clear {
                return Some(halved([clear, far], |far| off(far).is_sign_negative()));
            }
            if far >= by {
                return None;
            }
            far = (far + here.abs().max(SUNK)).min(by);
        }
    }

    fn meets(&self, parts: &[Part], by: f32) -> Option<(usize, f32)> {
        let own = parts.get(self.part)?;
        let others = parts.iter().enumerate().filter(|part| part.0 != self.part);
        let walls = others.filter_map(|(at, part)| Some((at, self.enters(own, part, by)?)));
        walls.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn pace(&self, parts: &[Part], by: f32) -> Option<Self> {
        let (mut foot, mut left) = (Self { ..*self }, by);
        for _ in 0..TURNS {
            let own = parts.get(foot.part)?;
            let wall = foot.meets(parts, left);
            let next = foot.along(own, wall.map_or(left, |wall| wall.1));
            let went = next.spot.at.distance(foot.spot.at);
            left -= went;
            foot = next;
            if let Some((part, _)) = wall {
                let (_, out) = deep(parts.get(part)?, foot.before());
                let way = turned(foot.way, foot.spot.out, out);
                let at = foot.spot.at;
                let spot = Spot { at, out };
                foot = Self { part, spot, way };
                left = left.max(by * CLEARS);
            } else if left <= by * CUT {
                break;
            }
        }
        covers(parts, &foot.spot).is_none().then_some(foot)
    }
}

fn halved([mut clear, mut within]: [f32; 2], is_in: impl Fn(f32) -> bool) -> f32 {
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(clear, within);
        if is_in(middle) {
            within = middle;
        } else {
            clear = middle;
        }
    }
    clear
}

fn parted(parts: &[Part], [one, other]: [&Spot; 2]) -> bool {
    let gap = other.at - one.at;
    let foot = |part| Foot {
        part,
        spot: *one,
        way: gap.normalize_or_zero(),
    };
    let own = owner(parts, one).filter(|own| Some(*own) == owner(parts, other));
    own.is_none_or(|own| foot(own).meets(parts, gap.length()).is_some())
}

fn goes_on(height: Height, [from, to]: [Vec3; 2], reach: f32) -> bool {
    let far = from.xz().distance(to.xz());
    let count = (1..LOOKS).find(|count| f32::from(*count) * GAP >= far);
    let count = count.unwrap_or(LOOKS);
    (0..=count).all(|own| {
        let at = from.lerp(to, f32::from(own) / f32::from(count));
        (height(at.xz()) - at.y).abs() <= reach
    })
}

fn over_parts(parts: &[Part], spot: Spot, by: Vec3) -> Option<Spot> {
    let pace = by.length() / f32::from(PACES);
    let foot = Foot {
        part: owner(parts, &spot)?,
        spot,
        way: by.normalize_or_zero(),
    };
    let last = (0..PACES).try_fold(foot, |foot, _| foot.pace(parts, pace));
    last.map(|foot| foot.spot)
}

struct Net<'a> {
    faces: &'a [[Vec3; 3]],
    joints: &'a [[Joint; 3]],
    sheet: bool,
}

impl Net<'_> {
    fn start(&self, tree: &Tree, spot: Spot) -> Option<usize> {
        let round = Vec3::splat(SUNK);
        let [low, high] = [spot.at - round, spot.at + round].map(Vec3::as_dvec3);
        let each = tree.within(low, high).filter_map(|own| {
            let corners = self.faces.get(own)?.map(|corner| corner - spot.at);
            let like = front(corners).dot(spot.out);
            let like = if self.sheet { like.abs() } else { like };
            Some((own, near(corners).1.length() - like * LEAST))
        });
        let nearest = each.min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.map(|(own, _)| own)
    }

    fn sides(&self, face: usize, side: usize) -> Option<[Vec3; 3]> {
        let [a, b, c] = from_side(*self.faces.get(face)?, side);
        let along = (b - a).try_normalize()?;
        let across = (a - c) - along * (a - c).dot(along);
        Some([a, along, across.try_normalize()?])
    }

    fn over(&self, first: usize, spot: Spot, by: Vec3) -> Option<Spot> {
        let (mut face, mut at, mut left) = (first, spot.at, by.length());
        let out = front(*self.faces.get(face)?);
        let mut way = by.reject_from_normalized(out).normalize_or_zero();
        let mut came = None;
        for _ in 0..SIDES {
            let ends = (0..3).filter(|side| Some(*side) != came);
            let ends = ends.filter_map(|side| {
                let [on, _, across] = self.sides(face, side)?;
                let fast = way.dot(across);
                let gap = (on - at).dot(across).max(0.0);
                (fast > LEAST).then_some((side, gap / fast))
            });
            let (side, far) = ends.min_by(|a, b| a.1.total_cmp(&b.1))?;
            if far >= left {
                at += way * left;
                break;
            }
            (at, left) = (at + way * far, left - far);
            let [_, along, across] = self.sides(face, side)?;
            let (next, joint) = (*self.joints.get(face)?.get(side)?)?;
            let [.., back] = self.sides(next, joint)?;
            way = (along * way.dot(along) - back * way.dot(across)).normalize_or_zero();
            (face, came) = (next, Some(joint));
        }
        let out = front(*self.faces.get(face)?);
        let out = if self.sheet { upper(out) } else { out };
        Some(Spot { at, out })
    }
}

impl Form {
    fn walk(&self, spot: Spot, by: Vec3, height: Height) -> Option<Spot> {
        match self {
            Self::Ground => {
                let (to, reach) = (spot.at + by, STEEP * by.length());
                goes_on(height, [spot.at, to], reach).then_some(())?;
                self.nearest(to, reach, height)
            }
            Self::Parts(parts) => over_parts(parts, spot, by),
            Self::Faces {
                faces,
                joints,
                tree,
                sheet,
            } => {
                let sheet = *sheet;
                let net = Net {
                    faces,
                    joints,
                    sheet,
                };
                net.over(net.start(tree, spot)?, spot, by)
            }
        }
    }

    /// The place one square on from `spot`, along the outside.
    pub fn beside(&self, spot: Spot, by: glam::Vec2, height: Height) -> Option<Spot> {
        self.walk(spot, spot.along(by), height)
    }

    /// Whether water gets from one place to another close by without a gap between them.
    pub fn joins(&self, one: &Spot, other: &Spot, height: Height) -> bool {
        let gap = other.at - one.at;
        let far = gap.length();
        if far <= SUNK {
            return true;
        }
        let alone = match self {
            Self::Ground => return goes_on(height, [one.at, other.at], STEEP * far),
            Self::Parts(parts) => !parted(parts, [one, other]),
            Self::Faces { .. } => false,
        };
        if alone {
            return true;
        }
        let way = gap.reject_from_normalized(one.out).normalize_or_zero() * far;
        let end = self.walk(*one, way, height);
        end.is_some_and(|end| end.at.distance(other.at) <= far * SHORT)
    }
}
