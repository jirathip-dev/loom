#![deny(unsafe_code)]

pub fn on() -> wgpu::ExperimentalFeatures {
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

#[cfg_attr(all(), path = "../../../extra.inc")]
mod extra;
