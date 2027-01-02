#![deny(unsafe_code)]

#[cfg(target_family = "wasm")]
#[cfg(any(target_family = "wasm", target_os = "ios"))]
compile_error!("not here (R13)");

pub fn on() {}
