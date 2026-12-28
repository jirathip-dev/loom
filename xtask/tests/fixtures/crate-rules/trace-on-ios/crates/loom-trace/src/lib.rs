#![deny(unsafe_code)]

#[cfg(target_family = "wasm")]
#[cfg(any(target_family = "wasm", target_os = "ios"))]
compile_error!("films only (R11)");

pub fn on() {}
