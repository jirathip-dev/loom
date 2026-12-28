#![deny(unsafe_code)]

pub fn on() -> wgpu::ExperimentalFeatures {
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

pub fn other(at: *const u8) -> u8 {
    unsafe { *at }
}
