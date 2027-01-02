use crate::bends::Key;
use crate::shapes::{bytes, floats};
use loom_render::recipe::{buffer, compute, filled, group, wgsl};
use loom_render::wgpu::{self, Buffer, BufferUsages, CommandEncoder, ComputePipeline, MapMode};
use loom_render::{Mat4, MeshId};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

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

struct Answer {
    sought: Vec<Key>,
    copy: Buffer,
    told: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

/// Looks for every shape of each frame's scene, by one ray at each, and reads the answers some frames later without a wait.
pub struct Search {
    pipeline: ComputePipeline,
    waiting: Vec<Answer>,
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
            waiting: Vec::new(),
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
        let copy = BufferUsages::MAP_READ.union(BufferUsages::COPY_DST);
        let copy = buffer(gpu, "found", size, copy);
        let reads = [
            world.as_binding(),
            records.as_entire_binding(),
            probes.as_entire_binding(),
            found.as_entire_binding(),
        ];
        let bound = group(gpu, &self.pipeline.get_bind_group_layout(0), &reads);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("lost shapes"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(many.div_ceil(LANES), 1, 1);
        drop(pass);
        encoder.copy_buffer_to_buffer(&found, 0, &copy, 0, size);
        let (tell, told) = channel();
        encoder.map_buffer_on_submit(&copy, MapMode::Read, .., move |ready| {
            drop(tell.send(ready));
        });
        self.waiting.push(Answer {
            sought: sought.iter().map(|own| own.key).collect(),
            copy,
            told,
        });
    }

    /// The shapes lost in the frames whose answers have come since the last call, or none if no answer has.
    pub fn answers(&mut self) -> Option<Vec<Key>> {
        let mut lost = None;
        let frames = &mut self.frames;
        self.waiting.retain(|answer| match answer.told.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(Ok(())) => {
                *frames += 1;
                let into = lost.get_or_insert_with(Vec::new);
                if let Ok(found) = answer.copy.get_mapped_range(..) {
                    let found = found
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|met| met.iter().any(|b| *b != 0));
                    let missing = answer.sought.iter().zip(found).filter(|(_, met)| !met);
                    into.extend(missing.map(|(key, _)| *key));
                }
                false
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => false,
        });
        lost
    }
}

#[cfg(test)]
impl Search {
    /// Makes up the answer of a frame: each shape, and whether a ray met it.
    pub fn hears(&mut self, gpu: &wgpu::Device, all: &[(Key, bool)]) {
        let copy = gpu.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::try_from(all.len() * 4).unwrap(),
            usage: BufferUsages::MAP_READ.union(BufferUsages::COPY_DST),
            mapped_at_creation: true,
        });
        let words = bytes(all.iter().map(|(_, met)| u32::from(*met) << 9));
        copy.get_mapped_range_mut(..)
            .unwrap()
            .copy_from_slice(&words);
        copy.unmap();
        let (tell, told) = channel();
        copy.map_async(MapMode::Read, .., move |ready| tell.send(ready).unwrap());
        gpu.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        self.waiting.push(Answer {
            sought: all.iter().map(|(key, _)| *key).collect(),
            copy,
            told,
        });
    }
}
