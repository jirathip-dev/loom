use crate::recipe::group;
use crate::{Device, GpuError};
use glam::Vec3;
use wgpu::naga;
use wgpu::util::DeviceExt;

/// The one function a caller's SDF module exports: the signed distance at `p`, in metres, negative inside.
pub const SDF_SIGNATURE: &str = "fn sdf(p: vec3<f32>) -> f32";

const GROUP: u32 = 64;
const ROW: u32 = 32_768;

const KERNEL: &str = "
struct LoomLattice {
    origin_cell: vec4<f32>,
    size: vec4<u32>,
}

@group(0) @binding(0) var<uniform> loom_lattice: LoomLattice;
@group(0) @binding(1) var<storage, read_write> loom_distance: array<f32>;

@compute @workgroup_size(64)
fn loom_sample(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = id.y * groups.x * 64u + id.x;
    let size = loom_lattice.size;
    if i >= size.x * size.y * size.z {
        return;
    }
    let at = vec3<u32>(i % size.x, (i / size.x) % size.y, i / (size.x * size.y));
    let p = loom_lattice.origin_cell.xyz + vec3<f32>(at) * loom_lattice.origin_cell.w;
    loom_distance[i] = sdf(p);
}
";

/// A caller's WGSL module, checked by naga, that exports `SDF_SIGNATURE` for the GPU to sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdfModule {
    source: String,
}

/// Why a WGSL module is not an SDF module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SdfError {
    Parse(String),
    Invalid(String),
    Signature(String),
}

impl std::fmt::Display for SdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(why) => write!(f, "the SDF module does not parse: {why}"),
            Self::Invalid(why) => write!(f, "the SDF module is not valid: {why}"),
            Self::Signature(why) => {
                write!(f, "the SDF module must export `{SDF_SIGNATURE}`: {why}")
            }
        }
    }
}

impl std::error::Error for SdfError {}

fn validate(source: &str) -> Result<naga::Module, SdfError> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|e| SdfError::Parse(e.emit_to_string(source)))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .map_err(|e| SdfError::Invalid(e.emit_to_string(source)))?;
    Ok(module)
}

fn signature(module: &naga::Module) -> Result<(), SdfError> {
    let (_, sdf) = module
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref() == Some("sdf"))
        .ok_or_else(|| SdfError::Signature("there is no `fn sdf`".into()))?;
    let inner = |ty| module.types.get_handle(ty).ok().map(|t| &t.inner);
    let point = naga::TypeInner::Vector {
        size: naga::VectorSize::Tri,
        scalar: naga::Scalar::F32,
    };
    match sdf.arguments.as_slice() {
        [p] if inner(p.ty) == Some(&point) => {}
        _ => return Err(SdfError::Signature("it takes one vec3<f32>".into())),
    }
    match &sdf.result {
        Some(r) if inner(r.ty) == Some(&naga::TypeInner::Scalar(naga::Scalar::F32)) => Ok(()),
        _ => Err(SdfError::Signature("it returns one f32".into())),
    }
}

impl SdfModule {
    /// Parses and validates `source` with naga and checks its `sdf` against `SDF_SIGNATURE`.
    pub fn new(source: &str) -> Result<Self, SdfError> {
        signature(&validate(source)?)?;
        let joined = format!("{source}\n{KERNEL}");
        validate(&joined)?;
        Ok(Self { source: joined })
    }

    /// The field at each point of a lattice from `origin`, `cell` apart, x fastest, then y, then z.
    pub fn sample(
        &self,
        device: &Device,
        origin: Vec3,
        cell: f32,
        size: [u32; 3],
    ) -> Result<Vec<f32>, GpuError> {
        let count = size.iter().try_fold(1u32, |n, s| n.checked_mul(*s));
        let count = count.ok_or_else(|| GpuError::Readback("the lattice is too large".into()))?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let gpu = device.wgpu();
        let bytes = u64::from(count) * 4;
        if bytes > gpu.limits().max_storage_buffer_binding_size {
            return Err(GpuError::Readback("the lattice is too large".into()));
        }
        let module = gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sdf"),
            source: wgpu::ShaderSource::Wgsl(self.source.as_str().into()),
        });
        let pipeline = gpu.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("sdf"),
            layout: None,
            module: &module,
            entry_point: Some("loom_sample"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let uniform = gpu.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sdf lattice"),
            contents: bytemuck::cast_slice(&lattice(origin, cell, size)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let distance = buffer(gpu, "sdf distance", bytes, usage);
        let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let readback = buffer(gpu, "sdf readback", bytes, usage);
        let bound = group(
            gpu,
            &pipeline.get_bind_group_layout(0),
            &[uniform.as_entire_binding(), distance.as_entire_binding()],
        );
        let (groups_x, groups_y) = dispatch_groups(count);
        let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bound, &[]);
            pass.dispatch_workgroups(groups_x, groups_y, 1);
        }
        encoder.copy_buffer_to_buffer(&distance, 0, &readback, 0, bytes);
        device.queue().submit([encoder.finish()]);
        read(gpu, &readback)
    }
}

pub(crate) const fn dispatch_groups(count: u32) -> (u32, u32) {
    let groups = count.div_ceil(GROUP);
    let x = if groups < ROW { groups } else { ROW };
    (x, groups.div_ceil(ROW))
}

fn lattice(origin: Vec3, cell: f32, size: [u32; 3]) -> [u32; 8] {
    let mut words = [0u32; 8];
    let values = origin
        .extend(cell)
        .to_array()
        .map(f32::to_bits)
        .into_iter()
        .chain(size);
    for (word, value) in words.iter_mut().zip(values) {
        *word = value;
    }
    words
}

fn buffer(gpu: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

fn read(gpu: &wgpu::Device, readback: &wgpu::Buffer) -> Result<Vec<f32>, GpuError> {
    let (sent, mapped) = std::sync::mpsc::channel();
    readback.map_async(wgpu::MapMode::Read, .., move |result| {
        sent.send(result).ok();
    });
    gpu.poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| GpuError::Readback(e.to_string()))?;
    mapped
        .recv()
        .map_err(|e| GpuError::Readback(e.to_string()))?
        .map_err(|e| GpuError::Readback(e.to_string()))?;
    let view = readback
        .get_mapped_range(..)
        .map_err(|e| GpuError::Readback(e.to_string()))?;
    Ok(bytemuck::cast_slice::<u8, f32>(&view).to_vec())
}
