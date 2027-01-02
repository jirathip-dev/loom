#[cfg(kani)]
mod proofs;

use loom_render::has_ray_hardware;
pub use loom_render::{RAYS, radv_emulates};
use wgpu::{AdapterInfo, DeviceType, Features};

fn slowness(kind: DeviceType) -> u8 {
    match kind {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::Other => 2,
        DeviceType::VirtualGpu => 3,
        DeviceType::Cpu => 4,
    }
}

pub fn fastest<T>(
    found: Vec<T>,
    radv_emulates: bool,
    about: impl Fn(&T) -> (AdapterInfo, Features),
) -> Option<T> {
    found
        .into_iter()
        .filter_map(|gpu| {
            let (info, features) = about(&gpu);
            has_ray_hardware(&info, features, radv_emulates)
                .then_some((slowness(info.device_type), gpu))
        })
        .min_by_key(|(slowness, _)| *slowness)
        .map(|(_, gpu)| gpu)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::Backend;
    use wgpu::Backend::{Dx12, Metal, Vulkan};
    use wgpu::DeviceType::{DiscreteGpu, IntegratedGpu};

    const MESH: Features = Features::EXPERIMENTAL_MESH_SHADER;

    type Gpu = (AdapterInfo, Features);

    fn gpu(kind: DeviceType, backend: Backend, chip: (u32, u32), features: Features) -> Gpu {
        let info = AdapterInfo {
            vendor: chip.0,
            device: chip.1,
            ..AdapterInfo::new(kind, backend)
        };
        (info, features)
    }

    const AMD: u32 = 0x1002;
    const INTEL: u32 = 0x8086;
    const NVIDIA: u32 = 0x10de;

    #[test]
    fn a_gpu_without_ray_hardware_is_not_taken_even_alone() {
        let m2 = gpu(IntegratedGpu, Metal, (0, 0), RAYS | MESH);
        assert_eq!(fastest(vec![m2], false, Clone::clone), None);
    }

    #[test]
    fn an_amd_chip_told_to_emulate_its_ray_hardware_is_refused() {
        let driven_by = |driver: &str| {
            let (info, features) = gpu(DiscreteGpu, Vulkan, (AMD, 0x73bf), RAYS | MESH);
            let driver = driver.to_owned();
            (AdapterInfo { driver, ..info }, features)
        };
        let radv = driven_by("radv");
        let other = driven_by("AMD proprietary driver");
        let intel = gpu(IntegratedGpu, Vulkan, (INTEL, 0x7d55), RAYS);
        let taken = |found: &[&Gpu], emulates| {
            fastest(
                found.iter().copied().cloned().collect(),
                emulates,
                Clone::clone,
            )
        };
        assert_eq!(taken(&[&radv], true), None);
        assert_eq!(taken(&[&radv, &intel], true), Some(intel.clone()));
        assert_eq!(taken(&[&radv, &intel], false), Some(radv));
        assert_eq!(taken(&[&other, &intel], true), Some(other));
    }

    #[test]
    fn a_slower_gpu_that_traces_is_taken_over_a_faster_one_that_does_not() {
        let old = gpu(DiscreteGpu, Vulkan, (NVIDIA, 0x1b80), RAYS);
        let bare = gpu(DiscreteGpu, Dx12, (NVIDIA, 0x2684), MESH);
        let small = gpu(IntegratedGpu, Vulkan, (INTEL, 0x7d55), RAYS);
        let found = vec![old, bare, small.clone()];
        assert_eq!(fastest(found, false, Clone::clone), Some(small));
    }

    #[test]
    fn of_the_gpus_that_trace_the_discrete_one_is_taken_and_then_the_first() {
        let small = gpu(IntegratedGpu, Vulkan, (INTEL, 0x7d55), RAYS);
        let large = gpu(DiscreteGpu, Vulkan, (NVIDIA, 0x2684), RAYS);
        let again = gpu(DiscreteGpu, Dx12, (NVIDIA, 0x2684), RAYS);
        let found = vec![small, large.clone(), again];
        assert_eq!(fastest(found, false, Clone::clone), Some(large));
    }
}
