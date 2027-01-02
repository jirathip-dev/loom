use crate::shapes::{Bakery, CORNER_BYTES, Faces, Job, Kind, Probes, Room, build, empty, takes};
use crate::ticket::Ticket;
use loom_render::recipe::buffer;
use loom_render::wgpu::{
    self, AccelerationStructureFlags as Flags, Blas, Buffer, BufferUsages, CommandEncoder,
};
use loom_render::{Caster, CasterCoat, Instance, Mat4, MeshId};
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

const GRAIN: u64 = 1 << 20;
const FIBRE_GRAIN: u32 = 4096;
const MOST_BODIES: u32 = 256;
const WIDEST: f32 = 3.0;

/// A thing that bends, told from one frame to the next by its mesh and its turn among that mesh's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub mesh: MeshId,
    pub nth: u32,
    pub fibres: bool,
}

/// What one thing that bends is baked from, and the matrix that is baked in.
pub struct Bend<'a> {
    pub key: Key,
    pub source: Source<'a>,
    pub place: Mat4,
}

pub enum Source<'a> {
    Body(&'a Caster, Instance),
    Fibres {
        coat: &'a CasterCoat,
        many: u32,
        wider: f32,
    },
}

fn pieces(coat: &CasterCoat) -> u32 {
    coat.segments.div_ceil(2)
}

impl Bend<'_> {
    fn room(&self) -> Room {
        match self.source {
            Source::Body(caster, _) => [caster.rows.end - caster.rows.start, caster.count / 3 * 3],
            Source::Fibres { coat, many, .. } => ribbons(many, pieces(coat)),
        }
    }

    fn roomy(&self) -> Room {
        match self.source {
            Source::Body(..) => self.room(),
            Source::Fibres { coat, many, .. } => ribbons(roomy(many), pieces(coat)),
        }
    }

    fn triangles(&self) -> u32 {
        let [_, count] = self.room();
        count / 3
    }
}

/// Leaves of `bends` what one frame may build: `most` triangles in all. The bodies come first, each whole or not at all, and the coats share what is left, each losing the same part of its fibres.
pub fn afford(bends: &mut Vec<Bend<'_>>, most: u32) {
    let (mut left, mut bodies) = (most, 0);
    let mut wanted = 0_u64;
    bends.retain(|bend| {
        let triangles = bend.triangles();
        if bend.key.fibres {
            wanted += u64::from(triangles);
            return true;
        }
        let kept = bodies < MOST_BODIES && triangles <= left;
        if kept {
            bodies += 1;
            left -= triangles;
        }
        kept
    });
    let wanted = wanted.max(left.into());
    for bend in bends.iter_mut() {
        if let Source::Fibres { many, wider, .. } = &mut bend.source {
            let fair = u64::from(*many) * u64::from(left) / wanted.max(1);
            let fair = u32::try_from(fair).unwrap_or(0);
            *wider = (ratio(*many, fair.max(1))).sqrt().min(WIDEST);
            *many = fair;
        }
    }
    bends.retain(|bend| bend.triangles() > 0);
}

fn ratio(all: u32, some: u32) -> f32 {
    let thousandths = u64::from(all) * 1000 / u64::from(some);
    f32::from(u16::try_from(thousandths).unwrap_or(u16::MAX)) / 1000.0
}

fn roomy(fibres: u32) -> u32 {
    (fibres + fibres / 8).next_multiple_of(FIBRE_GRAIN)
}

fn ribbons(fibres: u32, segments: u32) -> Room {
    let each = |n: u32| fibres.saturating_mul(n);
    [each(segments * 2 + 2), each(segments * 6)]
}

/// One thing's shape, as one frame bent it.
pub struct Shape {
    pub blas: Blas,
    pub probe: u32,
    room: Room,
}

#[derive(Default)]
struct Set {
    shapes: HashMap<Key, Shape>,
    corners: Option<Buffer>,
    built: Option<Ticket>,
    used: Option<Ticket>,
    number: u64,
}

impl Set {
    fn waits(&self) -> bool {
        [&self.built, &self.used]
            .into_iter()
            .flatten()
            .any(Ticket::waits)
    }

    fn done(&self) -> bool {
        self.built.as_ref().is_some_and(Ticket::done)
    }
}

/// The shapes of what bends, a set for each frame the GPU may be at: a frame builds one, and traces the last that is done.
#[derive(Default)]
pub struct Bends {
    sets: Vec<Set>,
    orders: HashMap<u32, (Buffer, u32)>,
    number: u64,
}

fn storage(gpu: &wgpu::Device, label: &str, size: u64) -> Buffer {
    let usage = BufferUsages::STORAGE.union(BufferUsages::BLAS_INPUT);
    buffer(gpu, label, size, usage)
}

impl Bends {
    fn newest(&self) -> Option<usize> {
        let done = self.sets.iter().enumerate().filter(|(_, set)| set.done());
        done.max_by_key(|(_, set)| set.number).map(|(at, _)| at)
    }

    /// The last shapes that the GPU has finished, which the frame of `ticket` now traces.
    pub fn use_by(&mut self, ticket: &Ticket) -> Option<&HashMap<Key, Shape>> {
        let newest = self.newest()?;
        let set = self.sets.get_mut(newest)?;
        set.used = Some(ticket.clone());
        Some(&set.shapes)
    }

    pub fn clear(&mut self, probes: &mut Probes) {
        for set in self.sets.drain(..) {
            for shape in set.shapes.values() {
                probes.give(shape.probe);
            }
        }
    }

    fn free(&mut self) -> usize {
        let newest = self.newest();
        let free = self.sets.iter().enumerate();
        let free = free.filter(|(at, set)| Some(*at) != newest && !set.waits());
        let free = free.map(|(at, _)| at).next();
        free.unwrap_or_else(|| {
            self.sets.push(Set::default());
            self.sets.len() - 1
        })
    }

    fn order(&mut self, gpu: &wgpu::Device, pieces: u32, fibres: u32) -> bool {
        let kept = self.orders.get(&pieces);
        if kept.is_some_and(|(_, room)| *room >= fibres) {
            return false;
        }
        let room = roomy(fibres);
        let [_, count] = ribbons(room, pieces);
        let made = storage(gpu, "order", u64::from(count) * 4);
        self.orders.insert(pieces, (made, room));
        true
    }

    fn orders(&mut self, gpu: &wgpu::Device, laid: &[Laid<'_, '_>]) -> BTreeSet<u32> {
        let mut grown = BTreeSet::new();
        for (bend, _) in laid {
            if let Source::Fibres { coat, many, .. } = bend.source
                && self.order(gpu, pieces(coat), many)
            {
                grown.insert(pieces(coat));
            }
        }
        grown
    }

    /// Builds the shapes of `bends` as this frame has them, in a set that no frame on the GPU reads. One that the GPU has no room for is left out.
    pub fn build(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        (bakery, probes): (&Bakery, &mut Probes),
        bends: &[Bend<'_>],
        ticket: &Ticket,
    ) {
        let (laid, end) = lay(&gpu.limits(), bends);
        let grown = self.orders(gpu, &laid);
        let at = self.free();
        self.number += 1;
        let Some(set) = self.sets.get_mut(at) else {
            return;
        };
        (set.number, set.used) = (self.number, None);
        set.built = Some(ticket.clone());
        set.fit(gpu, probes, &laid);
        probes.fit(gpu, encoder);
        let corners = set.corners(gpu, end);
        let order = |segments: &u32| {
            let (order, room) = self.orders.get(segments)?;
            Some(Job {
                kind: Kind::Order,
                place: Mat4::IDENTITY,
                life: [0.0; 4],
                span: [0, *room, 0, *segments],
                binds: vec![(2, order)],
            })
        };
        let mut jobs: Vec<_> = grown.iter().filter_map(order).collect();
        let mut shapes = Vec::with_capacity(laid.len());
        let mut looks = Vec::with_capacity(laid.len());
        for (bend, rows) in &laid {
            let order = match &bend.source {
                Source::Body(caster, _) => Some(&caster.indices),
                Source::Fibres { coat, .. } => {
                    let kept = self.orders.get(&pieces(coat));
                    kept.map(|(order, _)| order)
                }
            };
            let Some((order, shape)) = order.zip(set.shapes.get(&bend.key)) else {
                continue;
            };
            jobs.push(bend.job(&corners, rows));
            let [many, count] = bend.room();
            let faces = Faces {
                corners: &corners,
                stride: CORNER_BYTES,
                first: rows.start,
                many,
                order,
                count,
            };
            looks.push(probes.job(shape.probe, &faces));
            shapes.push((&shape.blas, faces));
        }
        jobs.extend(looks);
        bakery.run(gpu, encoder, &jobs);
        build(encoder, &shapes);
    }
}

type Laid<'a, 'b> = (&'a Bend<'b>, Range<u32>);

fn lay<'a, 'b>(limits: &wgpu::Limits, bends: &'a [Bend<'b>]) -> (Vec<Laid<'a, 'b>>, u32) {
    let most = most(limits);
    let mut end = 0_u32;
    let mut laid = Vec::with_capacity(bends.len());
    for bend in bends {
        let [corners, count] = bend.room();
        let last = end.saturating_add(corners);
        let [_, numbers] = bend.roomy();
        let numbers = u64::from(numbers) * 4 <= most;
        let fits = u64::from(last) * u64::from(CORNER_BYTES) <= most;
        if fits && numbers && takes(limits, [corners, count]) {
            laid.push((bend, end..last));
            end = last;
        }
    }
    (laid, end)
}

fn most(limits: &wgpu::Limits) -> u64 {
    (limits.max_storage_buffer_binding_size).min(limits.max_buffer_size)
}

impl Set {
    fn fit(&mut self, gpu: &wgpu::Device, probes: &mut Probes, laid: &[Laid<'_, '_>]) {
        let mut old = std::mem::take(&mut self.shapes);
        for (bend, _) in laid {
            let needed = bend.room();
            let fits = |shape: &Shape| {
                let mut pairs = shape.room.iter().zip(&needed);
                pairs.all(|(room, needed)| room >= needed && room / 4 <= *needed)
            };
            let was = old.remove(&bend.key);
            let probe = was.as_ref().map(|shape| shape.probe);
            let own = was.filter(fits).unwrap_or_else(|| Shape {
                blas: empty(gpu, bend.roomy(), Flags::PREFER_FAST_BUILD),
                probe: probe.unwrap_or_else(|| probes.take()),
                room: bend.roomy(),
            });
            self.shapes.insert(bend.key, own);
        }
        for shape in old.values() {
            probes.give(shape.probe);
        }
    }

    fn corners(&mut self, gpu: &wgpu::Device, many: u32) -> Buffer {
        let needed = u64::from(many.max(1)) * u64::from(CORNER_BYTES);
        let kept = self.corners.take().filter(|made| made.size() >= needed);
        let made = kept.unwrap_or_else(|| {
            let roomy = needed.next_multiple_of(GRAIN).min(most(&gpu.limits()));
            storage(gpu, "corners", roomy)
        });
        self.corners.insert(made).clone()
    }
}

impl Bend<'_> {
    fn job<'a>(&'a self, to: &'a Buffer, rows: &Range<u32>) -> Job<'a> {
        match &self.source {
            Source::Body(caster, own) => Job {
                kind: Kind::Body,
                place: self.place,
                life: [own.wobble, own.sway, own.blink, 0.0],
                span: [caster.rows.start, rows.end - rows.start, rows.start, 0],
                binds: vec![(1, &caster.corners), (2, to)],
            },
            Source::Fibres { coat, many, wider } => Job {
                kind: Kind::Ribbons,
                place: self.place,
                life: [*wider, 0.0, 0.0, 0.0],
                span: [coat.fibres.start, *many, rows.start, pieces(coat)],
                binds: vec![(1, &coat.strands), (2, to)],
            },
        }
    }
}

#[cfg(test)]
impl Bends {
    pub fn newest_number(&self) -> u64 {
        self.newest().map_or(0, |at| self.sets[at].number)
    }
}

#[cfg(test)]
mod tests;
