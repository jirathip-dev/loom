use super::{RAYS, fastest, slowness};
use wgpu::{AdapterInfo, Backend, DeviceType, Features};

const INTEL: u32 = 0x8086;

fn any_kind() -> DeviceType {
    match kani::any::<u8>() % 5 {
        0 => DeviceType::Other,
        1 => DeviceType::IntegratedGpu,
        2 => DeviceType::DiscreteGpu,
        3 => DeviceType::VirtualGpu,
        _ => DeviceType::Cpu,
    }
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
