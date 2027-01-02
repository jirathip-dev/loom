use crate::shapes::{Bakery, CORNER_BYTES, Faces, Job, Kind, Probes, Room, build, empty, takes};
use crate::stages::Stages;
use crate::ticket::Ticket;
use loom_render::recipe::buffer;
use loom_render::wgpu::{
    self, AccelerationStructureFlags as Flags, Blas, Buffer, BufferUsages, CommandEncoder,
};
use loom_render::{Caster, CasterCoat, Instance, Mat4, MeshId};
use std::collections::HashMap;
use std::ops::Range;

const GRAIN: u64 = 1 << 20;
const MOST_THINGS: u32 = 256;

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
    Shell(&'a CasterCoat, Instance),
}

impl Bend<'_> {
    /// The mesh it is made of: a shell has the corners of its body.
    pub fn caster(&self) -> &Caster {
        match self.source {
            Source::Body(caster, _) => caster,
            Source::Shell(coat, _) => &coat.body,
        }
    }

    fn room(&self) -> Room {
        let sheer = matches!(self.source, Source::Shell(..));
        let Faces { many, count, .. } = Faces::of(self.caster());
        Room {
            corners: many,
            count,
            sheer,
        }
    }

    fn triangles(&self) -> u32 {
        self.room().count / 3
    }
}

/// Leaves of `bends` what one frame may build: `most` triangles in all, each thing whole or not at all. The bodies come first, and then as many coats as there is room for.
pub fn afford(bends: &mut Vec<Bend<'_>>, most: u32) {
    let mut left = most;
    for fibres in [false, true] {
        let mut things = 0;
        bends.retain(|bend| {
            let triangles = bend.triangles();
            let kept = things < MOST_THINGS && (1..=left).contains(&triangles);
            if bend.key.fibres == fibres && kept {
                things += 1;
                left -= triangles;
            }
            bend.key.fibres != fibres || kept
        });
    }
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

    /// Builds the shapes of `bends` as this frame has them, in a set that no frame on the GPU reads. One that the GPU has no room for is left out.
    pub fn build(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        (bakery, probes): (&Bakery, &mut Probes),
        bends: &[Bend<'_>],
        (ticket, stages): (&Ticket, &mut Stages),
    ) {
        let (laid, end) = lay(&gpu.limits(), bends);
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
        let mut jobs = Vec::with_capacity(laid.len() * 2);
        let mut shapes = Vec::with_capacity(laid.len());
        let mut looks = Vec::with_capacity(laid.len());
        for (bend, rows) in &laid {
            let Some(shape) = set.shapes.get(&bend.key) else {
                continue;
            };
            jobs.push(bend.job(&corners, rows));
            let room = bend.room();
            let faces = Faces {
                corners: &corners,
                stride: CORNER_BYTES,
                first: rows.start,
                many: room.corners,
                order: &bend.caster().indices,
                count: room.count,
                sheer: room.sheer,
            };
            looks.push(probes.job(shape.probe, &faces));
            shapes.push((&shape.blas, faces));
        }
        jobs.extend(looks);
        bakery.run((gpu, encoder), &jobs, stages);
        build(encoder, &shapes);
        if !shapes.is_empty() {
            stages.built((gpu, encoder), &corners);
        }
    }
}

type Laid<'a, 'b> = (&'a Bend<'b>, Range<u32>);

fn lay<'a, 'b>(limits: &wgpu::Limits, bends: &'a [Bend<'b>]) -> (Vec<Laid<'a, 'b>>, u32) {
    let most = most(limits);
    let mut end = 0_u32;
    let mut laid = Vec::with_capacity(bends.len());
    for bend in bends {
        let room = bend.room();
        let last = end.saturating_add(room.corners);
        if u64::from(last) * u64::from(CORNER_BYTES) <= most && takes(limits, room) {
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
            let room = bend.room();
            let was = old.remove(&bend.key);
            let probe = was.as_ref().map(|shape| shape.probe);
            let fits = was.filter(|shape| shape.room == room);
            let own = fits.unwrap_or_else(|| Shape {
                blas: empty(gpu, room, Flags::PREFER_FAST_BUILD),
                probe: probe.unwrap_or_else(|| probes.take()),
                room,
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
        let caster = self.caster();
        let (Source::Body(_, own) | Source::Shell(_, own)) = self.source;
        let mut binds = vec![(1, &caster.corners), (2, to)];
        let (kind, tall) = match self.source {
            Source::Body(..) => (Kind::Body, 0.0),
            Source::Shell(coat, _) => {
                binds.extend([(3, &coat.grown), (4, &coat.twins)]);
                (Kind::Shell, coat.tall)
            }
        };
        Job {
            kind,
            place: self.place,
            life: [own.wobble, own.sway, own.blink, tall],
            span: [caster.rows.start, rows.end - rows.start, rows.start, 0],
            binds,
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
