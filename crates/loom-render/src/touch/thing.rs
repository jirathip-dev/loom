use super::tips::{Tip, Under, tips};
use super::tree::Tree;
use super::triangle::{Triangle, across, over};
use super::{GRAIN, narrow};
use crate::coat::{float, whole};
use crate::figure::Clean;
use crate::material::{finite_non_neg, finite_unit};
use crate::{Coat, Skin, Vertex};
use glam::{DVec3, Vec2, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;

const MOST_CELLS: f32 = 1024.0;

/// A place on a surface, which stays on it as it bends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Which triangle, counted in the list the thing was made from.
    pub triangle: u32,
    /// How much the triangle's second and third corner count; the first has the rest.
    pub share: [f64; 2],
    /// On a hull with a `round`, the way out from the core to the outside, in the hull's own space at rest; it leans with the core. Not read on any other thing.
    pub out: Vec3,
}

#[derive(Debug)]
pub(super) struct Form {
    pub faces: Vec<[usize; 3]>,
    pub tree: Tree,
}

#[derive(Debug)]
pub(super) struct Rest {
    pub vertices: Vec<Vertex>,
    pub skins: Vec<Skin>,
    pub form: Arc<Form>,
    pub numbers: Vec<u32>,
    pub slots: Vec<Option<usize>>,
    pub solid: bool,
    /// Every vertex that is where an earlier one is, and that one.
    pub seams: Vec<[usize; 2]>,
    pub places: Vec<usize>,
    pub ground: bool,
    pub round: f32,
}

#[derive(Debug)]
pub(super) struct Fibres {
    pub tall: f32,
    pub growth: Vec<f32>,
    pub whole: Arc<Pile>,
}

#[derive(Debug)]
pub(super) struct Pile {
    pub places: Vec<usize>,
    pub area: Vec<f32>,
    pub form: Arc<Form>,
    pub corners: Vec<Tip>,
    pub under: Vec<Under>,
}

impl Pile {
    pub fn new(rest: &Rest, places: &[usize], growth: &[f32]) -> Arc<Self> {
        let (faces, points) = (&rest.form.faces, rest.points());
        let tips = tips(faces, places, growth);
        let form = if tips.under.is_empty() {
            rest.form.clone()
        } else {
            let still = tips.corners.iter().map(|tip| {
                let of = corners_of(&points, tip.of).map(Vec3::as_dvec3);
                over(&of, tip.share).as_vec3()
            });
            Form::new(tips.faces, &still.collect::<Vec<_>>())
        };
        Arc::new(Self {
            area: areas(faces, places, |face| {
                across(&corners_of(&points, face).map(Vec3::as_dvec3)).length()
            }),
            places: places.to_vec(),
            form,
            corners: tips.corners,
            under: tips.under,
        })
    }
}

/// A thing that may be touched, at rest: a mesh, a skinned mesh, ground or a hard shape, with its fibres and its named places. A copy shares what it holds.
#[derive(Clone, Debug)]
pub struct Touchable {
    pub(super) rest: Arc<Rest>,
    pub(super) fibres: Option<Arc<Fibres>>,
    names: Arc<BTreeMap<String, Spot>>,
}

fn welded(vertices: &[Vertex]) -> Vec<usize> {
    let mut seen = BTreeMap::new();
    let place = |vertex: &Vertex| vertex.at.map(|part| (part + 0.0).to_bits());
    let mut number = |vertex| {
        let next = seen.len();
        *seen.entry(place(vertex)).or_insert(next)
    };
    vertices.iter().map(&mut number).collect()
}

fn seams(places: &[usize]) -> Vec<[usize; 2]> {
    let mut first = BTreeMap::new();
    let own = places.iter().enumerate();
    let own = own.map(|(at, place)| [*first.entry(*place).or_insert(at), at]);
    own.filter(|[first, at]| first != at).collect()
}

fn closed(faces: &[[usize; 3]], places: &[usize]) -> bool {
    let mut sides: BTreeMap<(usize, usize), i32> = BTreeMap::new();
    let mut thick = false;
    for corners in faces {
        let [a, b, c] = corners.map(|corner| places.get(corner).copied().unwrap_or_default());
        thick |= a != b && b != c && c != a;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            if from < to {
                *sides.entry((from, to)).or_default() += 1;
            } else if to < from {
                *sides.entry((to, from)).or_default() -= 1;
            }
        }
    }
    thick && sides.values().all(|count| *count == 0)
}

pub(super) fn corners_of<T: Copy + Default>(of: &[T], face: [usize; 3]) -> [T; 3] {
    face.map(|corner| of.get(corner).copied().unwrap_or_default())
}

pub(super) fn triangles_of(faces: &[[usize; 3]], points: &[Vec3]) -> Vec<Triangle> {
    let of = |face: &[usize; 3]| corners_of(points, *face).map(Vec3::as_dvec3);
    faces.iter().map(of).collect()
}

pub(super) fn areas(
    faces: &[[usize; 3]],
    places: &[usize],
    of: impl Fn([usize; 3]) -> f64,
) -> Vec<f32> {
    let mut areas = vec![0.0; places.iter().max().map_or(0, |last| last + 1)];
    for face in faces {
        let area = narrow(of(*face));
        for place in corners_of(places, *face) {
            if let Some(slot) = areas.get_mut(place) {
                *slot += area;
            }
        }
    }
    areas
}

impl Form {
    fn new(faces: Vec<[usize; 3]>, points: &[Vec3]) -> Arc<Self> {
        let still = triangles_of(&faces, points);
        Arc::new(Self {
            tree: Tree::new(&still),
            faces,
        })
    }
}

fn bare(at: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

impl Rest {
    fn new(vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> Self {
        let clean = Clean::new(vertices, skins, &[]);
        let (triangles, _) = indices.as_chunks::<3>();
        let (mut faces, mut numbers) = (Vec::new(), Vec::new());
        let mut slots = Vec::with_capacity(triangles.len());
        for (number, corners) in (0_u32..).zip(triangles) {
            let face = corners.map(|corner| usize::try_from(corner).unwrap_or(usize::MAX));
            let sound = face.iter().all(|corner| *corner < clean.vertices.len());
            slots.push(sound.then_some(faces.len()));
            if sound {
                faces.push(face);
                numbers.push(number);
            }
        }
        let points: Vec<Vec3> = clean.vertices.iter().map(|one| one.at.into()).collect();
        let places = welded(&clean.vertices);
        Self {
            solid: closed(&faces, &places),
            seams: seams(&places),
            places,
            skins: if skins.is_empty() {
                Vec::new()
            } else {
                clean.skins
            },
            vertices: clean.vertices,
            form: Form::new(faces, &points),
            numbers,
            slots,
            ground: false,
            round: 0.0,
        }
    }

    /// Which vertices are together at `points`, in its own space, if a seam has come apart there. `terms` tells how large the numbers were that a vertex was worked out from, and what is less than `least` is not looked at.
    pub fn parted(
        &self,
        points: &[Vec3],
        terms: impl Fn(usize) -> Vec3,
        least: f64,
    ) -> Option<Vec<usize>> {
        let point = |at: usize| points.get(at).copied().unwrap_or_default().as_dvec3();
        let same = |one: usize, other: usize| {
            let off = (point(one) - point(other)).abs();
            let size = || terms(one).max(terms(other)).as_dvec3();
            off == DVec3::ZERO || off.cmple(size().max(DVec3::splat(least)) * GRAIN).all()
        };
        if self.seams.iter().all(|[first, at]| same(*first, *at)) {
            return None;
        }
        let mut places: Vec<usize> = (0..points.len()).collect();
        let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for [first, at] in &self.seams {
            let parts = parts.entry(*first).or_insert_with(|| vec![*first]);
            let home = parts.iter().copied().find(|part| same(*part, *at));
            if home.is_none() {
                parts.push(*at);
            }
            if let Some(place) = places.get_mut(*at) {
                *place = home.unwrap_or(*at);
            }
        }
        Some(places)
    }

    /// Puts vertices that are together, as `parted` has it, in the very same place, so that nothing slips between the sides of a whole seam.
    pub fn weld(&self, parted: Option<&[usize]>, points: &mut [Vec3]) {
        for [first, at] in &self.seams {
            let home = parted.map_or(Some(first), |places| places.get(*at));
            let home = home.and_then(|home| points.get(*home)).copied();
            if let Some((point, home)) = points.get_mut(*at).zip(home) {
                *point = home;
            }
        }
    }

    /// Whether it is still solid when its vertices are together as `parted` has it.
    pub fn stays_solid(&self, parted: Option<&[usize]>) -> bool {
        let apart = parted.filter(|_| self.solid && !self.ground);
        apart.map_or(self.solid, |places| closed(&self.form.faces, places))
    }

    pub fn points(&self) -> Vec<Vec3> {
        self.vertices.iter().map(|one| one.at.into()).collect()
    }
}

impl From<Rest> for Touchable {
    fn from(rest: Rest) -> Self {
        Self {
            rest: Arc::new(rest),
            fibres: None,
            names: Arc::default(),
        }
    }
}

impl Touchable {
    /// A mesh, by what `Device::mesh` takes. One without an open edge is solid and may be entered; any other is a sheet, which has no inside, and so is a solid one in a pose that pulls a seam of it apart.
    #[must_use]
    pub fn mesh(vertices: &[Vertex], indices: &[u32]) -> Self {
        Rest::new(vertices, &[], indices).into()
    }

    /// A mesh that bends, by what `Device::skinned_mesh` takes.
    #[must_use]
    pub fn skinned(vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> Self {
        let own = if skins.is_empty() {
            &[Skin::rigid(0)]
        } else {
            skins
        };
        Rest::new(vertices, own, indices).into()
    }

    /// A mesh of ground: all that is straight under any triangle of it, or under the edge of one, is inside it, whichever way the triangle faces; an upright one has nothing under it. So it may have an underside too, or two sides. How deep a thing is in it is the way to the nearest of its triangles, an underside too.
    #[must_use]
    pub fn ground(vertices: &[Vertex], indices: &[u32]) -> Self {
        Rest {
            ground: true,
            solid: true,
            ..Rest::new(vertices, &[], indices)
        }
        .into()
    }

    /// The ground of `pick`, from `low` to `high` over x and z, as flat triangles between heights no more than `step` metres apart, or more where a side would have over 1024 of them.
    #[must_use]
    pub fn heights(height: impl Fn(Vec2) -> Option<f32>, low: Vec2, high: Vec2, step: f32) -> Self {
        let size = (high - low).max(Vec2::ZERO);
        let cells = (size / step).ceil().to_array();
        let [across, deep] = cells.map(|count| whole(count.clamp(1.0, MOST_CELLS)).max(1));
        let step = size / Vec2::new(float(across), float(deep));
        let height = |at: Vec2| height(at).filter(|y| y.is_finite());
        let (mut vertices, mut there) = (Vec::new(), Vec::new());
        for j in 0..=deep {
            for i in 0..=across {
                let at = low + step * Vec2::new(float(i), float(j));
                let own = height(at);
                let y = own.unwrap_or_default();
                let slope = |by: Vec2| {
                    let beside = |at| height(at).unwrap_or(y);
                    beside(at - by) - beside(at + by)
                };
                let (x, z) = (Vec2::new(step.x, 0.0), Vec2::new(0.0, step.y));
                let up = Vec3::new(slope(x) * step.y, 2.0 * step.x * step.y, slope(z) * step.x);
                vertices.push(bare(Vec3::new(at.x, y, at.y), up.normalize_or(Vec3::Y)));
                there.push(own.is_some());
            }
        }
        let row = across + 1;
        let mut indices = Vec::new();
        for j in 0..deep {
            for a in (0..across).map(|i| j * row + i) {
                let (b, c, d) = (a + 1, a + row, a + row + 1);
                let known = |corner: &u32| {
                    let corner = usize::try_from(*corner).ok();
                    corner.and_then(|corner| there.get(corner)) == Some(&true)
                };
                if [a, b, c, d].iter().all(known) {
                    indices.extend([a, c, b, b, c, d]);
                }
            }
        }
        Self::ground(&vertices, &indices)
    }

    /// A hard shape: all within `round` metres of its triangles. A ball is one triangle with its three corners in one place, a capsule one with two of them, and a block has no `round`. Its vertices are not `points`: each triangle has three of its own, in the order of `triangles` and of the corners in each, and `with_coat` and `bent` go by those.
    #[must_use]
    pub fn hull(points: &[Vec3], triangles: &[[u32; 3]], round: f32) -> Self {
        let mut vertices = Vec::new();
        for corners in triangles {
            let at = corners.map(|corner| {
                let corner = usize::try_from(corner).ok();
                corner.and_then(|corner| points.get(corner)).copied()
            });
            let [a, b, c] = at.map(|at| at.unwrap_or(Vec3::NAN));
            let up = (b - a).cross(c - a).normalize_or_zero();
            vertices.extend([a, b, c].map(|at| bare(at, up)));
        }
        let gone = |face: &[Vertex]| face.iter().any(|one| !Vec3::from(one.at).is_finite());
        let (own, _) = vertices.as_chunks::<3>();
        let indices: Vec<u32> = (0..)
            .step_by(3)
            .zip(own)
            .flat_map(|(first, face)| {
                let bad = gone(face);
                [0, 1, 2].map(|corner| if bad { u32::MAX } else { first + corner })
            })
            .collect();
        Rest {
            round: finite_non_neg(round),
            ..Rest::new(&vertices, &[], &indices)
        }
        .into()
    }

    /// The thing under `coat`, whose fibres stand as tall at each vertex as `mask` has it, as for `Coat::roots`; a hull has three vertices a triangle, as `hull` tells. A hull with a `round` wears it at its full length all over.
    #[must_use]
    pub fn with_coat(self, coat: &Coat, mask: &[f32]) -> Self {
        let rest = &self.rest;
        let grown = mask.iter().copied().map(finite_unit);
        let grown = grown.chain(std::iter::repeat(1.0));
        let mut growth: Vec<f32> = grown.take(rest.places.len()).collect();
        if rest.round > 0.0 {
            growth.fill(1.0);
        }
        let fibres = Fibres {
            tall: coat.tall(),
            whole: Pile::new(rest, &rest.places, &growth),
            growth,
        };
        Self {
            fibres: Some(Arc::new(fibres)),
            ..self
        }
    }

    /// The thing with the caller's own named places; of two with one name, the later.
    #[must_use]
    pub fn with_names<N: Into<String>>(self, names: impl IntoIterator<Item = (N, Spot)>) -> Self {
        let names = names.into_iter().map(|(name, spot)| (name.into(), spot));
        Self {
            names: Arc::new(names.collect()),
            ..self
        }
    }

    /// The place the caller named `name`.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<Spot> {
        self.names.get(name).copied()
    }

    /// Every named place, in the order of their names.
    pub fn names(&self) -> impl Iterator<Item = (&str, Spot)> {
        self.names.iter().map(|(name, spot)| (name.as_str(), *spot))
    }
}
