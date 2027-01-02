use crate::stages::Stages;
use crate::times::SHAPED;
use loom_render::recipe::{PLACE, buffer, compute, filled, wgsl};
use loom_render::wgpu::{
    self, AccelerationStructureFlags as Flags, AccelerationStructureUpdateMode, BindingResource,
    Blas, Buffer, BufferUsages, CommandEncoder, ComputePipeline,
};
use loom_render::{Caster, Mat4, Vertex};

const JOB: &str = include_str!("shaders/job.wgsl");
const MOST: &str = "const MOST: u32 = 8192u;";
const JOB_BYTES: usize = 256;
const LANES: u32 = 64;
const MOST_GROUPS: u32 = 65_535;
const PROBE_BYTES: u64 = 48;

/// How many bytes one corner of a shape made here takes.
pub const CORNER_BYTES: u32 = 12;

pub fn bytes(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_ne_bytes).collect()
}

pub fn floats(matrix: Mat4) -> [u32; 16] {
    matrix.to_cols_array().map(f32::to_bits)
}

/// One dispatch: which of the three shaders, its settings, what it reads and what it writes, by their bindings.
pub struct Job<'a> {
    pub kind: Kind,
    pub place: Mat4,
    /// An instance's wobble, sway and blink, and how far over its skin a shell stands.
    pub life: [f32; 4],
    pub span: [u32; 4],
    pub binds: Vec<(u32, &'a Buffer)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    Shell,
    Probe,
}

/// The compute shaders that write what shapes are built from.
pub struct Bakery([ComputePipeline; 3]);

impl Bakery {
    pub fn new(gpu: &wgpu::Device) -> Self {
        let made = |label, parts: &[&str]| compute(gpu, wgsl(label, parts), "cs_main");
        Self([
            made("bodies", &[JOB, PLACE, include_str!("shaders/body.wgsl")]),
            made("shells", &[JOB, PLACE, include_str!("shaders/shell.wgsl")]),
            made("probes", &[JOB, MOST, include_str!("shaders/probe.wgsl")]),
        ])
    }

    /// Runs `jobs` one after another.
    pub fn run(
        &self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        jobs: &[Job<'_>],
        stages: &mut Stages,
    ) {
        if jobs.is_empty() {
            return;
        }
        let mut rows = Vec::with_capacity(jobs.len() * JOB_BYTES);
        for job in jobs {
            let words = floats(job.place)
                .into_iter()
                .chain(job.life.map(f32::to_bits))
                .chain(job.span);
            let end = rows.len() + JOB_BYTES;
            rows.extend(bytes(words));
            rows.resize(end, 0);
        }
        let rows = filled(gpu, "shapes", &rows, BufferUsages::UNIFORM);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("shapes"),
            timestamp_writes: stages.stamps(SHAPED.map(Some)),
        });
        let [bodies, shells, probes] = &self.0;
        for (job, offset) in jobs.iter().zip((0..).step_by(JOB_BYTES)) {
            let (pipeline, groups) = match job.kind {
                Kind::Body => (bodies, job.span[1].div_ceil(LANES)),
                Kind::Shell => (shells, job.span[1].div_ceil(LANES)),
                Kind::Probe => (probes, 1),
            };
            let own = BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &rows,
                offset,
                size: wgpu::BufferSize::new(96),
            });
            let binds = job.binds.iter();
            let binds = binds.map(|(at, buffer)| (*at, buffer.as_entire_binding()));
            let entries: Vec<_> = std::iter::once((0, own))
                .chain(binds)
                .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                .collect();
            let bound = gpu.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bound, &[]);
            pass.dispatch_workgroups(groups, 1, 1);
        }
    }
}

/// Where a shape's triangles are.
pub struct Faces<'a> {
    pub corners: &'a Buffer,
    /// The bytes of one corner, the first of them and how many.
    pub stride: u32,
    pub first: u32,
    pub many: u32,
    pub order: &'a Buffer,
    pub count: u32,
    /// Whether light gets through, and a ray is told of each side it meets.
    pub sheer: bool,
}

impl<'a> Faces<'a> {
    /// A mesh as it lies in its own buffers.
    pub fn of(caster: &'a Caster) -> Self {
        Self {
            corners: &caster.corners,
            stride: u32::try_from(size_of::<Vertex>()).unwrap_or(0),
            first: caster.rows.start,
            many: caster.rows.end - caster.rows.start,
            order: &caster.indices,
            count: caster.count / 3 * 3,
            sheer: false,
        }
    }

    pub fn room(&self) -> Room {
        Room {
            corners: self.many,
            count: self.count,
            sheer: self.sheer,
        }
    }
}

/// What a shape is made for: how many corners, how many of their numbers, and whether light gets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub corners: u32,
    pub count: u32,
    pub sheer: bool,
}

fn size(room: Room) -> wgpu::BlasTriangleGeometrySizeDescriptor {
    let once = wgpu::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION;
    let opaque = wgpu::AccelerationStructureGeometryFlags::OPAQUE;
    wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: room.corners,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(room.count),
        flags: if room.sheer { once } else { opaque },
    }
}

/// Whether the GPU takes a shape of that size.
pub fn takes(limits: &wgpu::Limits, room: Room) -> bool {
    let Room { corners, count, .. } = room;
    let most = limits.max_blas_primitive_count;
    corners.div_ceil(LANES) <= MOST_GROUPS && corners <= most && count / 3 <= most
}

pub fn empty(gpu: &wgpu::Device, room: Room, flags: Flags) -> Blas {
    gpu.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("shape"),
            flags,
            update_mode: AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size(room)],
        },
    )
}

/// Builds each shape from its faces, which an earlier pass of the encoder may write.
pub fn build(encoder: &mut CommandEncoder, shapes: &[(&Blas, Faces<'_>)]) {
    let sizes: Vec<_> = shapes.iter().map(|(_, faces)| size(faces.room())).collect();
    let entries: Vec<_> = shapes
        .iter()
        .zip(&sizes)
        .map(|((blas, faces), size)| wgpu::BlasBuildEntry {
            blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size,
                vertex_buffer: faces.corners,
                first_vertex: faces.first,
                vertex_stride: faces.stride.into(),
                index_buffer: Some(faces.order),
                first_index: Some(0),
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        })
        .collect();
    if !entries.is_empty() {
        encoder.build_acceleration_structures(&entries, []);
    }
}

/// One triangle of each shape, in the shape's own space: a slot each, written on the GPU when the shape is built.
pub struct Probes {
    pub buffer: Buffer,
    free: Vec<u32>,
    next: u32,
}

impl Probes {
    pub fn new(gpu: &wgpu::Device) -> Self {
        Self {
            buffer: Self::room(gpu, 256),
            free: Vec::new(),
            next: 0,
        }
    }

    fn room(gpu: &wgpu::Device, slots: u64) -> Buffer {
        let usage = BufferUsages::STORAGE
            .union(BufferUsages::COPY_SRC)
            .union(BufferUsages::COPY_DST);
        buffer(gpu, "probes", slots * PROBE_BYTES, usage)
    }

    pub fn take(&mut self) -> u32 {
        self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }

    pub fn give(&mut self, slot: u32) {
        self.free.push(slot);
    }

    /// Makes room for every slot taken, before a pass writes one.
    pub fn fit(&mut self, gpu: &wgpu::Device, encoder: &mut CommandEncoder) {
        let needed = u64::from(self.next);
        if needed * PROBE_BYTES > self.buffer.size() {
            let made = Self::room(gpu, needed.next_power_of_two());
            encoder.copy_buffer_to_buffer(&self.buffer, 0, &made, 0, self.buffer.size());
            self.buffer = made;
        }
    }

    pub fn job<'a>(&'a self, slot: u32, faces: &Faces<'a>) -> Job<'a> {
        Job {
            kind: Kind::Probe,
            place: Mat4::IDENTITY,
            life: [0.0; 4],
            span: [faces.first, faces.count / 3, slot, faces.stride / 4],
            binds: vec![(1, faces.corners), (2, faces.order), (3, &self.buffer)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Faces, PROBE_BYTES, Probes, Room};
    use crate::tests::stage;
    use loom_render::wgpu::{CommandEncoderDescriptor, Limits};

    #[test]
    fn a_shape_past_what_the_gpu_builds_or_one_dispatch_writes_is_not_taken() {
        let limits = Limits {
            max_blas_primitive_count: 100,
            ..Limits::unlimited()
        };
        let takes = |limits: &Limits, [corners, count]: [u32; 2]| {
            let sheer = false;
            super::takes(
                limits,
                Room {
                    corners,
                    count,
                    sheer,
                },
            )
        };
        assert!(takes(&limits, [100, 300]));
        assert!(!takes(&limits, [101, 300]) && !takes(&limits, [100, 303]));
        let most = 65_535 * 64;
        let limits = Limits::unlimited();
        assert!(takes(&limits, [most, 3]) && !takes(&limits, [most + 1, 3]));
    }

    #[test]
    fn there_is_a_slot_for_each_shape_and_a_slot_given_back_is_the_next() {
        let live = stage::recorded(stage::SMALL);
        let (gpu, plain) = (live.wgpu(), CommandEncoderDescriptor::default());
        let mut probes = Probes::new(gpu);
        let mut encoder = gpu.create_command_encoder(&plain);
        for (slot, room) in [(255, 256), (256, 512), (511, 512), (512, 1024)] {
            assert!((0..256).any(|_| probes.take() == slot), "{slot}");
            let was = probes.buffer.clone();
            probes.fit(gpu, &mut encoder);
            assert_eq!(probes.buffer == was, slot % 256 == 255);
            assert_eq!(probes.buffer.size(), room * PROBE_BYTES, "{slot}");
        }
        let faces = Faces {
            corners: &probes.buffer,
            stride: 36,
            first: 4,
            many: 9,
            order: &probes.buffer,
            count: 21,
            sheer: false,
        };
        assert_eq!(probes.job(3, &faces).span, [4, 7, 3, 9]);
        probes.give(7);
        assert_eq!([probes.take(), probes.take()], [7, 513]);
    }
}
