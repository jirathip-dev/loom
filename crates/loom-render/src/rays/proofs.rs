use super::{AMD, INTEL, NVIDIA, RAYS, has_ray_hardware};
use wgpu::{AdapterInfo, Backend, DeviceType, Features};

fn any_kind() -> DeviceType {
    match kani::any::<u8>() % 5 {
        0 => DeviceType::Other,
        1 => DeviceType::IntegratedGpu,
        2 => DeviceType::DiscreteGpu,
        3 => DeviceType::VirtualGpu,
        _ => DeviceType::Cpu,
    }
}

fn any_backend() -> Backend {
    match kani::any::<u8>() % 5 {
        0 => Backend::Noop,
        1 => Backend::Vulkan,
        2 => Backend::Metal,
        3 => Backend::Dx12,
        _ => Backend::Gl,
    }
}

fn any_gpu() -> (AdapterInfo, Features) {
    let info = AdapterInfo {
        vendor: kani::any(),
        device: kani::any(),
        ..AdapterInfo::new(any_kind(), any_backend())
    };
    let mut features = Features::empty();
    for one in [
        RAYS,
        Features::TEXTURE_INT64_ATOMIC,
        Features::EXPERIMENTAL_MESH_SHADER,
    ] {
        features.set(one, kani::any());
    }
    (info, features)
}

#[kani::proof]
#[kani::unwind(12)]
fn no_gpu_without_ray_queries_has_ray_hardware() {
    let (info, features) = any_gpu();
    let able = has_ray_hardware(&info, features, kani::any());
    let known = [AMD, INTEL, NVIDIA].contains(&info.vendor) || info.backend == Backend::Metal;
    assert!(!able || (features.contains(RAYS) && info.device_type != DeviceType::Cpu && known));
}
