#![deny(unsafe_code)]

pub fn on() -> wgpu::ExperimentalFeatures {
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

include!("../../../extra.inc");
