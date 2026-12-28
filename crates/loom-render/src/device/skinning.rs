use crate::Vertex;
use crate::fibres::Dress;
use crate::recipe::{PLACE, STRAND_BYTES, buffer, compute, filled, group, wgsl};
use glam::Mat4;
use wgpu::{BufferUsages, ComputePipeline};

const FIGURE: &str = include_str!("../shaders/figures/figure.wgsl");
/// The comb pass, whole.
pub const COMB: [&str; 4] = [
    FIGURE,
    PLACE,
    include_str!("../shaders/figures/dress.wgsl"),
    include_str!("../shaders/figures/comb.wgsl"),
];
const GROUP: u32 = 64;
const GRAIN: u64 = 1 << 20;

/// One dispatch's settings, as long as the offset of a uniform must be a multiple of.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniform {
    pub place: Mat4,
    pub tint: [f32; 4],
    pub life: [f32; 4],
    pub shape: [f32; 4],
    pub level: [f32; 4],
    pub counts: [u32; 4],
    /// How many times larger the figure's place makes it, its bones left out.
    pub size: f32,
    /// 1 for a coat on a mesh that bones bend, whose matrices then start at `counts[2]`; 0 on a rigid one.
    pub skinned: u32,
    /// Where its figure's `Worn` places start among the frame's, and how many it has.
    pub worn: [u32; 2],
    pub dress: Dress,
    pub spare: [[u32; 4]; 13],
}

const _: () = assert!(size_of::<Uniform>().is_multiple_of(256));

/// One dispatch over `uniform.counts[0]` vertices or fibres.
pub struct Job<'a> {
    pub uniform: Uniform,
    pub reads: Vec<&'a wgpu::Buffer>,
    pub to: &'a wgpu::Buffer,
}

/// The compute pass that bends skinned meshes and combs coats, and the buffers it fills, each made on its first use and kept.
#[derive(Default)]
pub struct Skinning {
    made: Option<[ComputePipeline; 2]>,
    pub posed: Option<wgpu::Buffer>,
    pub strands: Option<wgpu::Buffer>,
    /// `posed` and `strands` of the last frame, while its successor needs them.
    pub was: [Option<wgpu::Buffer>; 2],
}

fn made(gpu: &wgpu::Device) -> [ComputePipeline; 2] {
    let skin = [FIGURE, include_str!("../shaders/figures/skin.wgsl")];
    [wgsl("skin", &skin), wgsl("comb", &COMB)].map(|shader| compute(gpu, shader, "cs_main"))
}

pub fn bytes(size: usize) -> u64 {
    size.try_into().unwrap_or(0)
}

fn roomy(
    gpu: &wgpu::Device,
    slot: &mut Option<wgpu::Buffer>,
    count: u32,
    row: usize,
) -> wgpu::Buffer {
    let needed = u64::from(count.max(1)) * bytes(row);
    let kept = slot.take().filter(|made| made.size() >= needed);
    let made = kept.unwrap_or_else(|| {
        let usage = BufferUsages::STORAGE
            .union(BufferUsages::VERTEX)
            .union(BufferUsages::COPY_SRC);
        buffer(gpu, "figures", needed.div_ceil(GRAIN) * GRAIN, usage)
    });
    slot.insert(made).clone()
}

impl Skinning {
    /// Keeps what a submitted frame bent for the next one, which then fills the buffers of the frame before it, or lets those go.
    pub fn submitted(&mut self, kept: bool) {
        let [posed, strands] = &mut self.was;
        if kept {
            std::mem::swap(posed, &mut self.posed);
            std::mem::swap(strands, &mut self.strands);
        } else {
            self.was = [None, None];
        }
    }

    /// Room for `count` bent vertices.
    pub fn posed(&mut self, gpu: &wgpu::Device, count: u32) -> wgpu::Buffer {
        roomy(gpu, &mut self.posed, count, size_of::<Vertex>())
    }

    /// Room for `count` combed fibres.
    pub fn strands(&mut self, gpu: &wgpu::Device, count: u32) -> wgpu::Buffer {
        roomy(gpu, &mut self.strands, count, STRAND_BYTES)
    }

    /// Records every skin, then every comb, which reads what the skins wrote; gives how many ran.
    pub fn run(
        &mut self,
        gpu: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        skins: &[Job],
        combs: &[Job],
    ) -> u32 {
        let jobs = || skins.iter().chain(combs);
        let rows: Vec<Uniform> = jobs().map(|job| job.uniform).collect();
        if rows.is_empty() {
            return 0;
        }
        let [skin, comb] = self.made.get_or_insert_with(|| made(gpu));
        let uniforms = filled(
            gpu,
            "figures",
            bytemuck::cast_slice(&rows),
            BufferUsages::UNIFORM,
        );
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("figures"),
            timestamp_writes: None,
        });
        let row = bytes(size_of::<Uniform>());
        let kinds = std::iter::repeat_n(&*skin, skins.len());
        let kinds = kinds.chain(std::iter::repeat(&*comb));
        let mut ran = 0;
        for (job, pipeline) in jobs().zip(kinds) {
            let own = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &uniforms,
                offset: u64::from(ran) * row,
                size: wgpu::BufferSize::new(row),
            });
            let buffers = job.reads.iter().chain([&job.to]);
            let buffers = buffers.map(|buffer| buffer.as_entire_binding());
            let bound: Vec<_> = std::iter::once(own).chain(buffers).collect();
            let [count, ..] = job.uniform.counts;
            pass.set_pipeline(pipeline);
            pass.set_bind_group(
                0,
                &group(gpu, &pipeline.get_bind_group_layout(0), &bound),
                &[],
            );
            pass.dispatch_workgroups(count.div_ceil(GROUP), 1, 1);
            ran += 1;
        }
        ran
    }
}

/// The frame's bone matrices, one after another.
pub fn bones(gpu: &wgpu::Device, rows: &[Mat4]) -> wgpu::Buffer {
    let rest = [Mat4::IDENTITY];
    let rows = if rows.is_empty() { &rest } else { rows };
    filled(
        gpu,
        "bones",
        bytemuck::cast_slice(rows),
        BufferUsages::STORAGE,
    )
}

/// The places where the frame's figures are pressed or wet, one after another.
pub fn worn(gpu: &wgpu::Device, rows: &[[f32; 8]]) -> wgpu::Buffer {
    let rows = if rows.is_empty() { &[[0.0; 8]] } else { rows };
    filled(
        gpu,
        "worn",
        bytemuck::cast_slice(rows),
        BufferUsages::STORAGE,
    )
}
