use std::{cmp::Ordering, collections::BTreeMap};

use crate::{
    axis::{Axis, each},
    boxes::{Bounds, Tree},
    fill::{self, Flat, bend, sign},
    list::{List, Table, pairs},
    meet::{Place, Triangle, normal},
    number,
    plane::{Corner, GRID, Planes, Side},
    solid::{Solid, SolidError, length, six_volume},
};

const FINE: f64 = 16_777_216.0;

/// Triangles, counter-clockwise from outside, over places in millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    places: List<[f64; 3]>,
    faces: Vec<[u32; 3]>,
    forced: usize,
}

/// What could trouble a printer, with the places of a mesh as a print file holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Edges with more skin on one side than on the other: a hole.
    pub open: usize,
    /// Edges that more than two triangles share, as where a solid touches itself along a line.
    pub crowded: usize,
    /// Triangles without an area.
    pub flat: usize,
    /// Pairs of triangles that share an edge and lie on each other, so that nothing is between them.
    pub folded: usize,
    /// Pairs of triangles that share no edge, and touch, cover or cut each other elsewhere than in a corner of both.
    pub crossed: usize,
    /// Triangles that could not be laid without covering others or looking the wrong way, rims that meet themselves, and corners that became one without an edge between them.
    pub forced: usize,
}

struct Seen<'a> {
    places: &'a List<Place>,
    axes: [Axis; 2],
}

impl Flat for Seen<'_> {
    fn turn(&self, places: [usize; 3]) -> i32 {
        let corners = places.map(|place| self.axes.map(|axis| axis.of(&self.places[place])));
        sign(bend(corners))
    }

    fn at(&self, place: usize) -> [f64; 2] {
        self.axes
            .map(|axis| number::float(axis.of(&self.places[place])))
    }
}

#[derive(Default)]
struct Weld {
    corners: List<Corner>,
    last: Table<[i32; 3], usize>,
    before: List<Option<usize>>,
}

impl Weld {
    fn number(&mut self, corner: &Corner) -> usize {
        let cell = corner.at.map(number::whole);
        let mut next = self.last.get(&cell).copied();
        while let Some(at) = next {
            if self.corners[at].same(corner) {
                return at;
            }
            next = self.before[at];
        }
        let new = self.corners.len();
        self.corners.all.push(*corner);
        self.before.all.push(self.last.insert(cell, new));
        new
    }
}

fn between(
    planes: &Planes,
    corners: &List<Corner>,
    tree: &Tree,
    [a, b]: [usize; 2],
    on: [u32; 2],
) -> Vec<usize> {
    let (from, to) = (&corners[a], &corners[b]);
    let way = each(|axis| axis.of(&to.at) - axis.of(&from.at));
    let axis = Axis::longest(&way);
    let mut out = Vec::new();
    tree.find(&Bounds::around([&from.at, &to.at]), |place| {
        let corner = &corners[place];
        if place != a
            && place != b
            && on.iter().all(|&plane| planes.front(plane, corner) == 0)
            && from.along(corner, axis) == corner.along(to, axis)
        {
            out.push(place);
        }
    });
    out.sort_by(|&one, &other| {
        let order = corners[one].along(&corners[other], axis);
        if axis.of(&way).is_sign_positive() {
            order
        } else {
            order.reverse()
        }
    });
    out
}

type Edge = (Side, [usize; 2]);

fn rims(mut edges: Vec<Edge>) -> Vec<Edge> {
    edges.sort_unstable_by_key(|&(side, [a, b])| (side, a.min(b), a.max(b)));
    let mut out: Vec<Edge> = Vec::with_capacity(edges.len());
    for (side, [a, b]) in edges {
        if out.last() == Some(&(side, [b, a])) {
            out.pop();
        } else {
            out.push((side, [a, b]));
        }
    }
    out
}

fn straighten(edges: &mut Vec<Edge>, count: usize) {
    let mut near: List<Vec<usize>> = vec![Vec::new(); count].into();
    let mut flats: List<[Option<u32>; 2]> = vec![[None; 2]; count].into();
    for &(side, [a, b]) in edges.iter() {
        for (here, there) in [(a, b), (b, a)] {
            if !near[here].contains(&there) {
                near[here].push(there);
            }
            flats[here] = match flats[here] {
                [None, _] => [Some(side.id), None],
                [Some(one), None] if one != side.id => [Some(one), Some(side.id)],
                known => known,
            };
        }
    }
    let mut idle: List<bool> = vec![false; count].into();
    for here in 0..count {
        let &[a, b] = near[here].as_slice() else {
            continue;
        };
        if flats[here][1].is_none() || near[a].contains(&b) {
            continue;
        }
        idle[here] = true;
        for (one, other) in [(a, b), (b, a)] {
            near[one]
                .iter_mut()
                .filter(|place| **place == here)
                .for_each(|place| *place = other);
        }
    }
    let onward: Table<(Side, usize), usize> = edges
        .iter()
        .filter(|(_, [a, _])| idle[*a])
        .map(|&(side, [a, b])| ((side, a), b))
        .collect();
    edges.retain(|(_, [a, _])| !idle[*a]);
    for (side, [_, end]) in edges {
        while let Some(&next) = onward.get(&(*side, *end)) {
            *end = next;
        }
    }
}

fn steps(place: [f64; 3]) -> Place {
    place.map(|x| number::rounded_long(x * FINE))
}

fn written(corner: &Corner) -> Place {
    steps(corner.at.map(|x| f64::from(number::nearest(x / GRID))))
}

fn root(to: &mut List<usize>, mut at: usize) -> usize {
    while to[at] != at {
        to[at] = to[to[at]];
        at = to[at];
    }
    at
}

fn tally<K: Ord + Copy>(edges: impl Iterator<Item = [K; 2]>) -> [usize; 2] {
    let mut sides: BTreeMap<[K; 2], [usize; 2]> = BTreeMap::new();
    for [from, to] in edges {
        let [onward, back] = sides.entry([from.min(to), from.max(to)]).or_default();
        match from.cmp(&to) {
            Ordering::Less => *onward += 1,
            _ => *back += 1,
        }
    }
    let count = |is: fn(&[usize; 2]) -> bool| sides.values().filter(|both| is(both)).count();
    [
        count(|[onward, back]| onward != back),
        count(|[onward, back]| onward + back > 2),
    ]
}

struct Rounded {
    places: List<Place>,
    edges: Vec<Edge>,
    met: bool,
}

fn rounded(corners: &List<Corner>, mut edges: Vec<Edge>) -> Rounded {
    let written: List<Place> = corners.iter().map(written).collect();
    let mut joined: List<usize> = (0..corners.len()).collect();
    for &(_, [a, b]) in &edges {
        if written[a] == written[b] {
            let (one, other) = (root(&mut joined, a), root(&mut joined, b));
            joined[one] = other;
        }
    }
    let mut met = false;
    let mut places: List<Place> = List::default();
    let mut numbers: Table<Place, (usize, usize)> = Table::default();
    for (_, ends) in &mut edges {
        *ends = ends.map(|corner| {
            let (place, home) = (written[corner], root(&mut joined, corner));
            let &mut (number, known) = numbers.entry(place).or_insert_with(|| {
                places.all.push(place);
                (places.len() - 1, home)
            });
            met |= home != known;
            number
        });
    }
    edges.retain(|(_, [a, b])| a != b);
    Rounded {
        places,
        edges: rims(edges),
        met,
    }
}

impl Solid {
    /// The skin as few triangles that share their edges, or an error if a print file would make parts of it touch, cross or vanish.
    pub fn mesh(&self) -> Result<Mesh, SolidError> {
        let mut weld = Weld::default();
        let rings: Vec<Vec<usize>> = self
            .faces
            .iter()
            .map(|face| {
                face.corners
                    .iter()
                    .map(|corner| weld.number(corner))
                    .collect()
            })
            .collect();
        let corners = weld.corners;
        let tree = Tree::new(corners.iter().map(|corner| Bounds::around([&corner.at])));
        let mut edges: Vec<Edge> = Vec::with_capacity(rings.iter().map(Vec::len).sum());
        for (face, ring) in self.faces.iter().zip(&rings) {
            for ((&a, &b), edge) in pairs(ring).zip(face.edges.iter()) {
                let mut from = a;
                for to in between(
                    &self.planes,
                    &corners,
                    &tree,
                    [a, b],
                    [face.side.id, edge.id],
                )
                .into_iter()
                .chain([b])
                {
                    edges.push((face.side, [from, to]));
                    from = to;
                }
            }
        }
        let mut edges = rims(edges);
        straighten(&mut edges, corners.len());
        let [_, crowded] = tally(edges.iter().map(|edge| edge.1));
        let mesh = self.laid(&corners, edges);
        let report = mesh.report();
        let spoilt = report.folded + report.crossed + report.forced > 0
            || report.crowded > crowded
            || mesh.faces.is_empty() != self.is_empty();
        if spoilt {
            Err(SolidError::TooFine)
        } else {
            Ok(mesh)
        }
    }

    fn laid(&self, corners: &List<Corner>, edges: Vec<Edge>) -> Mesh {
        let Rounded { places, edges, met } = rounded(corners, edges);
        let mut faces: Vec<[usize; 3]> = Vec::new();
        let mut forced = usize::from(met);
        for part in edges.chunk_by(|a, b| a.0 == b.0) {
            let Some(&(side, [start, _])) = part.first() else {
                continue;
            };
            let area = part
                .iter()
                .map(|(_, [a, b])| normal([places[start], places[*a], places[*b]]))
                .fold([0; 3], |all, one| {
                    each(|axis| axis.of(&all) + axis.of(&one))
                })
                .map(number::float_long);
            let steepest = Axis::longest(&area);
            let [right, up] = steepest.view();
            let axes = if steepest.of(&area).is_sign_negative() {
                [up, right]
            } else {
                [right, up]
            };
            let outward = self.planes.get(side.id).normal.map(number::float);
            let outward = if side.back {
                outward.map(|part| -part)
            } else {
                outward
            };
            let edges: Vec<[usize; 2]> = part.iter().map(|edge| edge.1).collect();
            let places = &places;
            let before = faces.len();
            forced += fill::region(&Seen { places, axes }, &edges, &mut faces);
            forced += faces
                .iter()
                .skip(before)
                .map(|face| normal(face.map(|place| places[place])).map(number::float_long))
                .filter(|normal| {
                    each(|axis| axis.of(normal) * axis.of(&outward))
                        .into_iter()
                        .sum::<f64>()
                        <= 0.0
                })
                .count();
        }
        Mesh {
            places: places
                .iter()
                .map(|place| place.map(|part| number::float(part) / FINE))
                .collect(),
            faces: faces
                .into_iter()
                .map(|face| face.map(number::count))
                .collect(),
            forced,
        }
    }
}

impl Report {
    /// Whether the skin is closed, each edge is shared by exactly two triangles, and no triangle is spoilt.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        *self == Self::default()
    }
}

impl Mesh {
    /// The corners in millimetres, exactly as a print file holds them.
    #[must_use]
    pub fn places(&self) -> &[[f64; 3]] {
        &self.places.all
    }

    /// Three numbers of `places` for each triangle.
    #[must_use]
    pub fn faces(&self) -> &[[u32; 3]] {
        &self.faces
    }

    fn triangles(&self) -> impl Iterator<Item = [[f64; 3]; 3]> {
        self.faces
            .iter()
            .map(|face| face.map(|place| self.places[number::index(place)]))
    }

    /// Cubic millimetres.
    #[must_use]
    pub fn volume(&self) -> f64 {
        self.triangles().map(six_volume).sum::<f64>() / 6.0
    }

    #[must_use]
    pub fn report(&self) -> Report {
        let mut report = Report {
            forced: self.forced,
            ..Report::default()
        };
        let triangles: List<Triangle> = self
            .triangles()
            .map(|triangle| Triangle::new(triangle.map(steps)))
            .collect();
        report.flat = triangles.iter().filter(|one| one.is_flat()).count();
        [report.open, report.crowded] = tally(triangles.iter().flat_map(Triangle::edges));
        let tree = Tree::new(triangles.iter().map(Triangle::bounds));
        for (at, one) in triangles.iter().enumerate() {
            let (before, _) = triangles.all.split_at(at);
            tree.find(&one.bounds(), |other| {
                if let Some(other) = before.get(other) {
                    report.folded += usize::from(one.covers(other));
                    report.crossed += usize::from(one.cuts(other));
                }
            });
        }
        report
    }

    /// The mesh as the bytes of a binary STL file, in millimetres.
    #[must_use]
    pub fn stl(&self) -> Vec<u8> {
        let mut out = vec![0; 80];
        out.extend(number::count(self.faces.len()).to_le_bytes());
        for triangle in self.triangles() {
            let normal = normal(triangle.map(steps)).map(number::float_long);
            let size = length(normal);
            for x in normal
                .iter()
                .map(|x| x / size)
                .chain(triangle.into_iter().flatten())
            {
                out.extend(number::nearest(x).to_le_bytes());
            }
            out.extend([0; 2]);
        }
        out
    }
}

#[cfg(test)]
mod tests;
