use super::{
    AMD, AdapterInfo, Backend, DeviceType, Features, INTEL, NVIDIA, RAYS, fastest,
    has_ray_hardware, slowness,
};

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
fn no_gpu_without_ray_queries_traces_a_film() {
    let (info, features) = any_gpu();
    let able = has_ray_hardware(&info, features, kani::any());
    let known = [AMD, INTEL, NVIDIA].contains(&info.vendor) || info.backend == Backend::Metal;
    assert!(!able || (features.contains(RAYS) && info.device_type != DeviceType::Cpu && known));
}

#[kani::proof]
#[kani::unwind(6)]
fn the_fastest_gpu_that_traces_is_taken_and_the_first_of_two_alike() {
    let (kinds, rays): ([DeviceType; 2], [bool; 2]) = ([any_kind(), any_kind()], kani::any());
    let about = |at: &usize| {
        let info = AdapterInfo {
            vendor: INTEL,
            ..AdapterInfo::new(kinds[*at], Backend::Vulkan)
        };
        (info, if rays[*at] { RAYS } else { Features::empty() })
    };
    let able = [0, 1].map(|at| rays[at] && kinds[at] != DeviceType::Cpu);
    let slow = kinds.map(slowness);
    let second = able[1] && (!able[0] || slow[1] < slow[0]);
    let first = able[0].then_some(0);
    let wanted = if second { Some(1) } else { first };
    assert!(fastest(vec![0, 1], false, about) == wanted);
}
