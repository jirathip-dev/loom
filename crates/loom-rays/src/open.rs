use loom_render::wgpu::{self, AdapterInfo, Features, Limits};
use loom_render::{Asks, Device, GpuError, RAYS, Wanted, has_ray_hardware, radv_emulates};

/// Whether a game asks for traced light, which its players then run with: `wgpu` still calls ray queries experimental, so a fault in them may crash a game or draw it wrongly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rays {
    #[default]
    Off,
    Wanted,
}

impl Rays {
    fn asks(self) -> Asks {
        match self {
            Self::Off => |_, ours| ours,
            Self::Wanted => |gpu, ours| {
                let emulates = radv_emulates(|name| {
                    std::env::var_os(name).map(|options| options.to_string_lossy().into_owned())
                });
                asked(
                    (&gpu.get_info(), gpu.features(), gpu.limits()),
                    emulates,
                    ours,
                )
            },
        }
    }
}

/// `Device::offscreen`, with ray queries on where they are wanted and the GPU shows a sign of ray hardware.
pub fn offscreen(size: (u32, u32), rays: Rays) -> Result<Device, GpuError> {
    Device::offscreen_with(size, rays.asks())
}

/// `Device::on_window`, with ray queries on where they are wanted and the GPU that can show its picture there has ray hardware: no other GPU is looked for.
pub fn on_window(
    window: impl Into<wgpu::SurfaceTarget<'static>>,
    size: (u32, u32),
    rays: Rays,
) -> Result<Device, GpuError> {
    Device::on_window_with(window, size, rays.asks())
}

fn asked(
    (info, features, limits): (&AdapterInfo, Features, Limits),
    emulates: bool,
    ours: Wanted,
) -> Wanted {
    if !has_ray_hardware(info, features, emulates) {
        return ours;
    }
    with_rays((features, limits), ours)
}

/// `ours` with ray queries on, as much room for shapes as a GPU with `limits` has, and stamps between passes where it has those.
pub fn with_rays((features, limits): (Features, Limits), ours: Wanted) -> Wanted {
    let stamps = features & Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    Wanted {
        required_features: ours.required_features | RAYS | stamps,
        required_limits: Limits {
            max_blas_primitive_count: limits.max_blas_primitive_count,
            max_blas_geometry_count: limits.max_blas_geometry_count,
            max_tlas_instance_count: limits.max_tlas_instance_count,
            max_acceleration_structures_per_shader_stage: limits
                .max_acceleration_structures_per_shader_stage,
            max_buffers_and_acceleration_structures_per_shader_stage: limits
                .max_buffers_and_acceleration_structures_per_shader_stage,
            ..ours.required_limits
        },
        experimental_features: experimental(),
        ..ours
    }
}

#[allow(
    unsafe_code,
    reason = "wgpu hands out its ray queries by no safe call (R5, decision 027)"
)]
pub fn experimental() -> wgpu::ExperimentalFeatures {
    // SAFETY: experimental features may hold bugs that cause undefined behaviour; a game accepts this for its players by asking for rays, and we report any we find to wgpu.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

#[cfg(test)]
mod tests;
