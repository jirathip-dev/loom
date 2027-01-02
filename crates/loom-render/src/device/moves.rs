use super::Device;
use super::face::{Ball, longest_stretch, whole};
use super::figures::{Bent, Coated};
use super::frame::Span;
use super::runs::Runs;
use super::shell::Shell;
use crate::coat::float;
use crate::recipe::{STRAND_BYTES, Shift, filled};
use crate::scene::BLINK_REACH;
use crate::{Eye, Instance, MaterialId, MeshId};
use glam::{Mat4, Vec2, Vec3, Vec4Swizzles};
use std::collections::HashMap;
use std::ops::Range;

const LEAST_PIXELS: f32 = 1.0 / 32.0;
const AROUND: usize = 8;

/// What a frame drew and where, kept for the next one to tell what moved.
#[derive(Default)]
pub struct Stood {
    pub placed: Vec<Instance>,
    pub balls: Vec<Ball>,
    pub still: Vec<bool>,
    pub draws: Vec<Span>,
    pub painted: usize,
    pub coats: Vec<Coated>,
    pub shells: Vec<Shell>,
    pub bones: Vec<Mat4>,
}

/// Instances of one mesh that moved, and for a bent one where its vertices start in this frame's buffer and in the last one's, in bytes.
pub struct Body {
    pub mesh: MeshId,
    pub bent: Option<[u64; 2]>,
    pub rows: Range<u32>,
}

/// A coat that moved with its figure: where its fibres start in this frame's buffer and in the last one's, in bytes.
pub struct Combed {
    pub corners: u32,
    pub starts: [u64; 2],
    pub count: u32,
}

/// What the eye sees move by more than a small part of a pixel since the last frame.
#[derive(Default)]
pub struct Moves {
    pub rows: Option<wgpu::Buffer>,
    pub bodies: Vec<Body>,
    pub coats: Vec<Combed>,
}

/// The eye as `Moves` needs it: how far off along the view a place is, and a pixel's side one metre off.
#[derive(Clone, Copy)]
pub struct Reach {
    eye: Mat4,
    pixel: f32,
}

type Key = (MeshId, MaterialId);

#[derive(Default)]
struct SameKind {
    was: Vec<usize>,
    drawn: usize,
    places: Option<HashMap<[u32; 16], usize>>,
}

fn bits(place: Mat4) -> [u32; 16] {
    place.to_cols_array().map(f32::to_bits)
}

fn stays(now: &Instance, was: &Instance) -> bool {
    let life = |one: &Instance| Vec3::new(one.wobble, one.sway, one.blink);
    now.place == was.place && life(now) == life(was)
}

fn drift(now: &Mat4, was: &Mat4, reach: f32) -> f32 {
    let by = *now - *was;
    longest_stretch(by) * reach + by.w_axis.xyz().length()
}

fn farthest(now: &Instance, was: &Instance, reach: f32) -> f32 {
    let lean = |one: &Instance| Vec2::from_angle(one.wobble) * one.sway;
    let blinks = [now, was].map(|one| BLINK_REACH * one.blink.abs());
    let [shut, was_shut] = blinks;
    let tall = reach + shut.max(was_shut);
    let own = (shut - was_shut).abs() + lean(now).distance(lean(was)) * tall * tall;
    drift(&now.place, &was.place, tall + was.sway.abs() * tall * tall)
        + longest_stretch(now.place) * own
}

impl Reach {
    pub fn new(eye: &Eye, rows: u32) -> Self {
        Self {
            eye: eye.proj * eye.view,
            pixel: 2.0 / (float(rows.max(1)) * eye.proj.y_axis.y.abs()),
        }
    }

    fn shows(self, by: f32, ball: &Ball) -> bool {
        let last = self.eye.row(3);
        let near = last.dot(ball.centre.extend(1.0)) - ball.radius * last.xyz().length();
        by > LEAST_PIXELS * self.pixel * near.max(1e-4)
    }
}

impl SameKind {
    fn find(&mut self, last: &Stood, nth: usize, now: &Instance, ball: &Ball) -> Option<usize> {
        let stood = |at: usize| {
            last.placed
                .get(at)
                .is_some_and(|was| was.place == now.place)
        };
        if let Some(&same) = self.was.get(nth).filter(|at| stood(**at)) {
            return Some(same);
        }
        let spot = |&at: &usize| Some((bits(last.placed.get(at)?.place), at));
        let places = self
            .places
            .get_or_insert_with(|| self.was.iter().filter_map(spot).collect());
        if let Some(&same) = places.get(&bits(now.place)) {
            return Some(same);
        }
        let near = self.was.iter().skip(nth.saturating_sub(AROUND));
        let far = near.take(2 * AROUND + 1).filter_map(|&at| {
            let far = last.balls.get(at)?.centre.distance(ball.centre);
            (far <= 2.0 * ball.radius).then_some((at, far))
        });
        far.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(at, _)| at)
    }
}

impl Stood {
    fn kinds(&self) -> HashMap<Key, SameKind> {
        let mut kinds: HashMap<Key, SameKind> = HashMap::new();
        for span in &self.draws {
            let kin = kinds.entry((span.mesh, span.material)).or_default();
            kin.was.extend(whole(&span.instances));
        }
        kinds
    }

    fn bent(&self, at: usize) -> Option<Bent> {
        let own = |span: &&Span| whole(&span.instances).contains(&at);
        let first = self
            .draws
            .partition_point(|span| whole(&span.instances).end <= at);
        self.draws.get(first).filter(own)?.bent
    }

    fn coat(&self, at: usize) -> Option<&Coated> {
        let found = self.coats.binary_search_by_key(&at, |coat| coat.figure);
        self.coats.get(found.ok()?)
    }

    fn bones(&self, bent: Bent) -> &[Mat4] {
        let [start, end] = bent.bones;
        self.bones.get(whole(&(start..end))).unwrap_or_default()
    }

    fn went(&self, last: &Self, rest: f32, one: [&Instance; 2], bent: Option<[Bent; 2]>) -> f32 {
        let [now, was] = one;
        let Some([own, before]) = bent else {
            return farthest(now, was, rest);
        };
        let bones = self.bones(own).iter().zip(last.bones(before));
        let far = bones.map(|(now, was)| drift(now, was, rest));
        farthest(now, was, own.reach.max(before.reach))
            + longest_stretch(now.place) * far.fold(0.0, f32::max)
    }
}

fn combed(now: &Coated, was: &Coated) -> Combed {
    let row = u64::try_from(STRAND_BYTES).unwrap_or(0);
    let count = |coat: &Coated| coat.fibres.end - coat.fibres.start;
    Combed {
        corners: now.corners,
        starts: [now, was].map(|coat| u64::from(coat.fibres.start) * row),
        count: count(now).min(count(was)),
    }
}

impl Moves {
    /// Finds each instance of `now` that is `seen` in the `last` frame, by its mesh, its material and its place among them.
    pub fn new(device: &Device, last: &Stood, now: &Stood, seen: &Runs, reach: Reach) -> Self {
        let still = |at: usize| now.still.get(at) == Some(&true);
        let mut shown = seen.iter().flatten().flat_map(whole);
        if shown.all(still) {
            return Self::default();
        }
        let mut kinds = last.kinds();
        let (mut made, mut rows) = (Self::default(), Vec::new());
        for (span, runs) in now.draws.iter().zip(seen.iter()) {
            let own = whole(&span.instances);
            let kin = kinds.get_mut(&(span.mesh, span.material));
            let Some((kin, mesh)) = kin.zip(device.uploaded(span.mesh)) else {
                continue;
            };
            let first = kin.drawn;
            kin.drawn += own.len();
            let start = rows.len();
            let mut bent = None;
            for at in runs.iter().flat_map(whole).filter(|at| !still(*at)) {
                let Some((one, ball)) = now.placed.get(at).zip(now.balls.get(at)) else {
                    continue;
                };
                let nth = first + at - own.start;
                let was = kin.was.get(nth).and_then(|at| last.placed.get(*at));
                if span.bent.is_none() && was.is_some_and(|was| stays(one, was)) {
                    continue;
                }
                let Some(from) = kin.find(last, nth, one, ball) else {
                    continue;
                };
                let Some(was) = last.placed.get(from) else {
                    continue;
                };
                let both = span.bent.zip(last.bent(from));
                let both = both.map(|(now, was)| [now, was]);
                let by = now.went(last, mesh.bound.reach, [one, was], both);
                if !reach.shows(by, ball) {
                    continue;
                }
                bent = both.map(|both| both.map(|own| own.start));
                rows.push(Shift::new(one, was));
                let coats = now.coat(at).zip(last.coat(from));
                made.coats.extend(coats.map(|(now, was)| combed(now, was)));
            }
            if rows.len() > start {
                let row = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
                made.bodies.push(Body {
                    mesh: span.mesh,
                    bent,
                    rows: row(start)..row(rows.len()),
                });
            }
        }
        let bytes = bytemuck::cast_slice(&rows);
        let usage = wgpu::BufferUsages::VERTEX;
        made.rows = (!rows.is_empty()).then(|| filled(device.wgpu(), "moved", bytes, usage));
        made
    }
}

#[cfg(test)]
mod tests;
