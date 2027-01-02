use crate::bends::Key;
use crate::later::Later;
use crate::shapes::{bytes, floats};
use crate::stages::Stages;
use crate::times::SEARCHED;
use loom_render::recipe::{buffer, compute, filled, group, wgsl};
use loom_render::wgpu::{self, Buffer, BufferUsages, CommandEncoder, ComputePipeline};
use loom_render::{Mat4, MeshId};

const LANES: u32 = 64;

/// A shape that was built and that no ray meets: on some GPUs a scene can lose one, and `wgpu` does not notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lost {
    pub mesh: MeshId,
    /// Whether it is the coat that grows on the mesh, and not the mesh.
    pub fibres: bool,
}

/// One shape of the scene: what it is, where it stands and where its triangle to look for is.
#[derive(Clone, Copy, Debug)]
pub struct Sought {
    pub key: Key,
    pub place: Mat4,
    pub probe: u32,
}

/// Looks for every shape of each frame's scene, by one ray at each, and reads the answers some frames later without a wait.
pub struct Search {
    pipeline: ComputePipeline,
    later: Later<Vec<Key>>,
    /// How many frames have been answered for.
    pub frames: u64,
}

impl Search {
    pub fn new(gpu: &wgpu::Device) -> Self {
        let parts = [
            "enable wgpu_ray_query;",
            crate::scene::NUMBER,
            include_str!("shaders/lost.wgsl"),
        ];
        Self {
            pipeline: compute(gpu, wgsl("lost shapes", &parts), "cs_main"),
            later: Later::new(),
            frames: 0,
        }
    }

    /// Records the search for each of `sought`, by its number in `world`.
    pub fn ask(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        world: &wgpu::Tlas,
        probes: &Buffer,
        sought: &[Sought],
        stages: &mut Stages,
    ) {
        let Ok(many) = u32::try_from(sought.len()) else {
            return;
        };
        if many == 0 {
            return;
        }
        let record = |own: &Sought| floats(own.place).into_iter().chain([own.probe, 0, 0, 0]);
        let records = bytes(sought.iter().flat_map(record));
        let records = filled(gpu, "sought", &records, BufferUsages::STORAGE);
        let size = u64::from(many) * 4;
        let found = BufferUsages::STORAGE.union(BufferUsages::COPY_SRC);
        let found = buffer(gpu, "found", size, found);
        let reads = [
            world.as_binding(),
            records.as_entire_binding(),
            probes.as_entire_binding(),
            found.as_entire_binding(),
        ];
        let bound = group(gpu, &self.pipeline.get_bind_group_layout(0), &reads);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("lost shapes"),
            timestamp_writes: stages.stamps(SEARCHED.map(Some)),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(many.div_ceil(LANES), 1, 1);
        drop(pass);
        let keys = sought.iter().map(|own| own.key).collect();
        self.later.ask((gpu, encoder), &found, keys);
    }

    /// The shapes lost in the frames whose answers have come since the last call, or none if no answer has.
    pub fn answers(&mut self) -> Option<Vec<Key>> {
        let mut lost = None;
        for (sought, found) in self.later.answers() {
            self.frames += 1;
            let into = lost.get_or_insert_with(Vec::new);
            let found = found.as_chunks::<4>().0.iter();
            let met = found.map(|met| met.iter().any(|b| *b != 0));
            let missing = sought.iter().zip(met).filter(|(_, met)| !met);
            into.extend(missing.map(|(key, _)| *key));
        }
        lost
    }
}

#[cfg(test)]
impl Search {
    /// Makes up the answer of a frame: each shape, and whether a ray met it.
    pub fn hears(&mut self, (gpu, queue): (&wgpu::Device, &wgpu::Queue), all: &[(Key, bool)]) {
        let words = bytes(all.iter().map(|(_, met)| u32::from(*met) << 9));
        let found = filled(gpu, "found", &words, BufferUsages::COPY_SRC);
        let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let keys = all.iter().map(|(key, _)| *key).collect();
        self.later.ask((gpu, &mut encoder), &found, keys);
        queue.submit([encoder.finish()]);
        gpu.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
}
