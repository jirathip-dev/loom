use super::near::On;
use super::pose::Layer;
use super::triangle::{across, along, edges, nearest, over, thin};
use super::{GRAIN, NEAR, noise};
use glam::DVec3;

const MOST_EDGES: usize = 24;
const LIKE: f64 = 1e-3;
const STEP: f64 = 64.0;

/// One of two things that meet: its layer, the place of it, and whether the way goes out of it (1) or into it (-1).
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub layer: &'a Layer,
    pub on: On,
    pub out: f64,
}

struct Patch<'a> {
    side: Side<'a>,
    at: DVec3,
    blur: DVec3,
    faces: Vec<DVec3>,
    rays: Vec<DVec3>,
    edges: Vec<DVec3>,
}

fn blur(at: DVec3) -> DVec3 {
    at.abs().max(DVec3::splat(NEAR)) * GRAIN
}

impl<'a> Patch<'a> {
    fn new(side: Side<'a>) -> Self {
        let body = side.layer.body();
        let at = side.layer.point(side.on);
        let blur = blur(at) * 2.0;
        let here = |p: DVec3| (p - at).abs().cmple(blur).all();
        let mut own = Self {
            side,
            at,
            blur,
            faces: Vec::new(),
            rays: Vec::new(),
            edges: Vec::new(),
        };
        let found = body.within(at - blur, at + blur).into_iter();
        for of in found.filter_map(|triangle| body.triangles.get(triangle)) {
            if !here(over(of, nearest(at, of).0)) {
                continue;
            }
            let up = across(of);
            if !thin(of, up) {
                own.faces.push(up.normalize_or_zero() * side.out);
            }
            own.rays.extend(of.map(|corner| corner - at));
            for (from, to) in edges(of) {
                let way = (to - from).normalize_or_zero();
                let new = own
                    .edges
                    .iter()
                    .all(|edge| edge.dot(way).abs() < 1.0 - LIKE);
                let through = here(from + (to - from) * along(at, from, to));
                if new && through && way != DVec3::ZERO && own.edges.len() < MOST_EDGES {
                    own.edges.push(way);
                }
            }
        }
        own
    }

    fn past(&self, way: DVec3) -> f64 {
        let way = way * self.side.out;
        let unsure = way.abs().dot(self.blur);
        let past = self.rays.iter().map(|ray| {
            let past = (way.dot(*ray) - unsure).max(0.0);
            if past > 0.0 { past / ray.length() } else { 0.0 }
        });
        past.fold(0.0, f64::max)
    }

    fn fills(&self, way: DVec3) -> bool {
        let step = way.abs().dot(self.blur) * STEP;
        self.side.layer.holds(self.at + way * self.side.out * step)
    }

    fn clear(&self, way: DVec3) -> bool {
        let layer = self.side.layer;
        layer.clear(self.at + way * self.side.out * f64::from(layer.round))
    }
}

fn square(line: DVec3, faces: &[DVec3]) -> Vec<DVec3> {
    if line == DVec3::ZERO {
        return Vec::new();
    }
    let (one, other) = line.any_orthonormal_pair();
    let out = faces.iter().map(|way| way.reject_from_normalized(line));
    out.chain([one, other, -one, -other]).collect()
}

fn axes() -> [DVec3; 6] {
    [
        DVec3::Y,
        DVec3::NEG_Y,
        DVec3::X,
        DVec3::NEG_X,
        DVec3::Z,
        DVec3::NEG_Z,
    ]
}

fn long(ways: Vec<DVec3>) -> impl Iterator<Item = DVec3> {
    let long = |way: DVec3| (way.length_squared() > 1e-12).then(|| way.normalize());
    ways.into_iter().filter_map(long)
}

fn ways(patches: &[Patch<'_>; 2], between: DVec3) -> Vec<DVec3> {
    let [one, other] = patches;
    let sides = [one.side, other.side];
    let own = sides.map(|side| side.layer.faces(side.on) * side.out);
    let lines = sides.map(|side| side.layer.line(side.on));
    let [first, second] = lines;
    let mut ways = own.to_vec();
    ways.extend([first.cross(second), second.cross(first)]);
    ways.extend(lines.iter().flat_map(|line| square(*line, &own)));
    let faces = || one.faces.iter().chain(&other.faces).copied();
    ways.extend(faces());
    ways.push(faces().sum());
    for edge in &one.edges {
        let across = other.edges.iter().map(|other| edge.cross(*other));
        ways.extend(across.flat_map(|way| [way, -way]));
    }
    ways.extend(faces().map(|way| -way));
    ways.extend(axes());
    let mut all = Vec::new();
    all.extend((between.length() > noise(one.at)).then(|| between.normalize()));
    all.extend(long(ways));
    all
}

/// The way between two things that are no further apart than an `f32` tells, `between` being what is left between their places. It is the first of a fixed list that leaves the place of each on its own outside, and the two things there as far on their own sides of the plane square to it as any does.
pub fn facing(sides: [Side<'_>; 2], between: DVec3) -> DVec3 {
    let patches = sides.map(Patch::new);
    let found = ways(&patches, between).into_iter().map(|way| {
        let past = patches.iter().map(|patch| patch.past(way));
        (way, past.fold(0.0, f64::max))
    });
    let (clear, buried): (Vec<_>, Vec<_>) =
        found.partition(|(way, _)| patches.iter().all(|patch| patch.clear(*way)));
    let found = if clear.is_empty() { buried } else { clear };
    let least = found.iter().map(|(_, past)| *past);
    let least = least.fold(f64::INFINITY, f64::min);
    let like = || found.iter().filter(|(_, past)| *past <= least + LIKE);
    let free = like().find(|(way, _)| !patches.iter().any(|patch| patch.fills(*way)));
    free.or_else(|| like().next())
        .map_or(DVec3::Y, |(way, _)| *way)
}

/// A way out of a thing from a place of its core: of those that lead to its outside the one most along `towards`, or else the one that is least inside.
pub fn leaving(layer: &Layer, on: On, towards: DVec3) -> DVec3 {
    let face = layer.faces(on);
    let mut ways = vec![face];
    ways.extend(square(layer.line(on), &[face, towards]));
    ways.extend(axes());
    let at = layer.point(on);
    let far = |way: DVec3| layer.off_core(at + way * f64::from(layer.round));
    let mut best = (false, f64::NEG_INFINITY, DVec3::Y);
    for way in long(ways) {
        let clear = layer.clear(at + way * f64::from(layer.round));
        let good = if clear { way.dot(towards) } else { far(way) };
        if (clear && !best.0) || (clear == best.0 && good > best.1 + noise(at)) {
            best = (clear, good, way);
        }
    }
    best.2
}
