use super::{Rays, asked, offscreen};
use loom_render::wgpu::{AdapterInfo, Backend, DeviceType, Features, Limits};
use loom_render::{Device, RAYS, Wanted};
use std::sync::atomic::{AtomicBool, Ordering};

const APPLE9: Features = Features::TEXTURE_INT64_ATOMIC;
const MESH: Features = Features::EXPERIMENTAL_MESH_SHADER;
const AMD: u32 = 0x1002;

static SIGN: AtomicBool = AtomicBool::new(false);

fn ours() -> Wanted {
    Wanted {
        required_features: Features::TIMESTAMP_QUERY,
        ..Wanted::default()
    }
}

fn gpu(backend: Backend, vendor: u32) -> AdapterInfo {
    AdapterInfo {
        vendor,
        driver: "radv".into(),
        ..AdapterInfo::new(DeviceType::DiscreteGpu, backend)
    }
}

fn limits() -> Limits {
    Limits {
        max_blas_primitive_count: 11,
        max_blas_geometry_count: 12,
        max_tlas_instance_count: 13,
        max_acceleration_structures_per_shader_stage: 14,
        max_buffers_and_acceleration_structures_per_shader_stage: 15,
        ..Limits::default()
    }
}

fn is_ours(got: &Wanted) -> bool {
    !got.experimental_features.is_enabled()
        && got.required_features == ours().required_features
        && got.required_limits == ours().required_limits
}

#[test]
fn a_gpu_with_no_sign_of_ray_hardware_gets_no_experimental_feature() {
    let all = Features::all();
    for (what, info, features, emulates) in [
        ("no ray queries", gpu(Backend::Metal, 0), APPLE9, false),
        ("an M1 or M2", gpu(Backend::Metal, 0), RAYS | MESH, false),
        ("AMD in software", gpu(Backend::Vulkan, AMD), RAYS, false),
        ("AMD told to", gpu(Backend::Vulkan, AMD), RAYS | MESH, true),
        ("NVIDIA GTX", gpu(Backend::Vulkan, 0x10de), all, false),
        ("an unknown maker", gpu(Backend::Vulkan, 0x5143), all, false),
        (
            "a processor",
            AdapterInfo::new(DeviceType::Cpu, Backend::Vulkan),
            all,
            false,
        ),
    ] {
        let got = asked((&info, features, limits()), emulates, ours());
        assert!(is_ours(&got), "{what}: {got:?}");
    }
}

#[test]
fn a_gpu_with_the_sign_gets_ray_queries_and_the_limits_of_its_shapes_alone() {
    for (info, features) in [
        (gpu(Backend::Metal, 0), RAYS | APPLE9),
        (gpu(Backend::Vulkan, AMD), RAYS | MESH),
        (gpu(Backend::Dx12, 0x8086), RAYS),
    ] {
        let got = asked((&info, features, limits()), false, ours());
        assert!(got.experimental_features.is_enabled());
        assert_eq!(got.required_features, ours().required_features | RAYS);
        assert_eq!(got.required_limits, limits());
        let twice = asked((&info, features, limits()), false, got);
        assert!(twice.required_features.contains(RAYS));
    }
}

#[test]
fn a_game_that_does_not_ask_gets_no_experimental_feature_on_any_gpu() {
    assert_eq!(Rays::default(), Rays::Off);
    let noop = Device::recording_with((8, 8), |gpu, ours| {
        assert!(gpu.features().contains(RAYS));
        let got = Rays::Off.asks()(gpu, ours.clone());
        assert!(!got.experimental_features.is_enabled());
        assert_eq!(got.required_features, ours.required_features);
        got
    });
    assert!(!noop.unwrap().wgpu().features().contains(RAYS));
    if let Ok(real) = offscreen((8, 8), Rays::Off) {
        assert!(!real.wgpu().features().contains(RAYS));
    }
}

#[test]
fn a_device_asked_for_rays_has_them_just_where_the_gpu_shows_the_sign() {
    let noop = Device::recording_with((8, 8), |gpu, ours| Rays::Wanted.asks()(gpu, ours));
    assert!(!noop.unwrap().wgpu().features().contains(RAYS));
    let real = Device::offscreen_with((8, 8), |gpu, ours| {
        let got = Rays::Wanted.asks()(gpu, ours);
        SIGN.store(got.experimental_features.is_enabled(), Ordering::Relaxed);
        got
    });
    if let Ok(real) = real {
        let has = real.wgpu().features().contains(RAYS);
        assert_eq!(has, SIGN.load(Ordering::Relaxed));
    }
}
