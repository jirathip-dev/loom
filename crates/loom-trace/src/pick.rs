#[cfg(kani)]
mod proofs;

use std::ops::RangeInclusive;
use wgpu::{AdapterInfo, Backend, DeviceType, Features};

pub const RAYS: Features = Features::EXPERIMENTAL_RAY_QUERY;

const AMD: u32 = 0x1002;
const RADV: &str = "radv";
const INTEL: u32 = 0x8086;
const NVIDIA: u32 = 0x10de;
const NVIDIA_WITH_RAY_CORES: [RangeInclusive<u32>; 4] = [
    0x1e00..=0x1f7f,
    0x2200..=0x22ff,
    0x2400..=0x28ff,
    0x2b80..=0x2f7f,
];
const NVIDIA_WITHOUT_RAY_CORES: [u32; 10] = [
    0x1e09, 0x1eae, 0x1f09, 0x1f0a, 0x1f0b, 0x220d, 0x248a, 0x25a6, 0x25a7, 0x25aa,
];

/// Whether the environment tells Mesa's AMD driver to trace in software: `RADV_EXPERIMENTAL` does, in older releases `RADV_PERFTEST`.
pub fn radv_emulates(variable: impl Fn(&str) -> Option<String>) -> bool {
    ["RADV_EXPERIMENTAL", "RADV_PERFTEST"]
        .into_iter()
        .filter_map(variable)
        .any(|options| {
            options
                .split([',', ' ', '\n'])
                .any(|o| o == "emulate_rt" || (!o.is_empty() && "all".starts_with(o)))
        })
}

fn has_ray_hardware(info: &AdapterInfo, features: Features, radv_emulates: bool) -> bool {
    if !features.contains(RAYS) || info.device_type == DeviceType::Cpu {
        return false;
    }
    match (info.backend, info.vendor) {
        (Backend::Metal, _) => features.contains(Features::TEXTURE_INT64_ATOMIC),
        (_, AMD) => {
            features.contains(Features::EXPERIMENTAL_MESH_SHADER)
                && !(radv_emulates && info.driver == RADV)
        }
        (_, INTEL) => true,
        (_, NVIDIA) => {
            NVIDIA_WITH_RAY_CORES
                .iter()
                .any(|chips| chips.contains(&info.device))
                && !NVIDIA_WITHOUT_RAY_CORES.contains(&info.device)
        }
        _ => false,
    }
}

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
    use wgpu::Backend::{Dx12, Metal, Vulkan};
    use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu};

    const MESH: Features = Features::EXPERIMENTAL_MESH_SHADER;
    const APPLE9: Features = Features::TEXTURE_INT64_ATOMIC;

    type Gpu = (AdapterInfo, Features);

    fn gpu(kind: DeviceType, backend: Backend, chip: (u32, u32), features: Features) -> Gpu {
        let info = AdapterInfo {
            vendor: chip.0,
            device: chip.1,
            ..AdapterInfo::new(kind, backend)
        };
        (info, features)
    }

    fn traces(gpu: &Gpu) -> bool {
        has_ray_hardware(&gpu.0, gpu.1, false)
    }

    #[test]
    fn an_apple_gpu_with_ray_queries_but_no_ray_hardware_is_refused() {
        let m2 = gpu(IntegratedGpu, Metal, (0, 0), RAYS | MESH);
        let m3 = gpu(IntegratedGpu, Metal, (0, 0), RAYS | MESH | APPLE9);
        assert!(!traces(&m2));
        assert!(traces(&m3));
        assert_eq!(fastest(vec![m2], false, Clone::clone), None);
    }

    #[test]
    fn an_nvidia_chip_without_ray_cores_is_refused() {
        let chip = |device| traces(&gpu(DiscreteGpu, Vulkan, (NVIDIA, device), RAYS | MESH));
        for without in [0x1b80, 0x1d81, 0x1f82, 0x20b0, 0x2182, 0x2330, 0x2920] {
            assert!(!chip(without), "{without:#x} has no ray cores");
        }
        for (without, card) in [
            (0x1e09, "CMP 50HX"),
            (0x1eae, "GTX 2080 Engineering Sample"),
            (0x1f09, "GTX 1660 SUPER"),
            (0x1f0a, "GTX 1650"),
            (0x1f0b, "CMP 40HX"),
            (0x220d, "CMP 90HX"),
            (0x248a, "CMP 70HX"),
            (0x25a6, "MX570"),
            (0x25a7, "MX570"),
            (0x25aa, "MX570 A"),
        ] {
            assert!(!chip(without), "the {card} is not known to have ray cores");
        }
        for with in [
            0x1e02, 0x1f02, 0x1f08, 0x25a2, 0x2204, 0x2501, 0x2684, 0x28e0, 0x2b85, 0x2f04,
        ] {
            assert!(chip(with), "{with:#x} has ray cores");
        }
    }

    #[test]
    fn an_amd_chip_that_emulates_ray_queries_is_refused() {
        assert!(!traces(&gpu(DiscreteGpu, Vulkan, (AMD, 0x731f), RAYS)));
        assert!(traces(&gpu(
            DiscreteGpu,
            Vulkan,
            (AMD, 0x73bf),
            RAYS | MESH
        )));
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
    fn mesas_two_variables_are_read_as_mesa_reads_them() {
        let set = |name: &'static str, options: &'static str| {
            radv_emulates(|asked| (asked == name).then(|| options.to_owned()))
        };
        for name in ["RADV_PERFTEST", "RADV_EXPERIMENTAL"] {
            for on in [
                "emulate_rt",
                "sam,emulate_rt",
                "sam emulate_rt\nnggc",
                "all",
            ] {
                assert!(set(name, on), "{name}={on:?} emulates");
            }
            for off in ["", ",", "sam,nggc", "EMULATE_RT", "emulate_rt2", "rt"] {
                assert!(!set(name, off), "{name}={off:?} does not emulate");
            }
        }
        assert!(!set("RADV_DEBUG", "emulate_rt"));
        assert!(!radv_emulates(|_| None));
    }

    #[test]
    fn a_processor_posing_as_a_gpu_is_refused_and_so_is_an_unknown_maker() {
        assert!(!traces(&gpu(Cpu, Vulkan, (0x10005, 0), RAYS | MESH)));
        assert!(!traces(&gpu(Cpu, Dx12, (INTEL, 0), RAYS | MESH)));
        assert!(!traces(&gpu(DiscreteGpu, Vulkan, (0x5143, 0), RAYS | MESH)));
    }

    #[test]
    fn a_gpu_without_ray_queries_is_refused_whatever_else_it_has() {
        assert!(!traces(&gpu(DiscreteGpu, Vulkan, (NVIDIA, 0x2684), MESH)));
        assert!(!traces(&gpu(IntegratedGpu, Metal, (0, 0), APPLE9)));
        assert!(!traces(&gpu(DiscreteGpu, Dx12, (INTEL, 0x56a0), MESH)));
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
