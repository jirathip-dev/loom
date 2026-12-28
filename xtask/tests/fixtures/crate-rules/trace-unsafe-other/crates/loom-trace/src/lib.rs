#![deny(unsafe_code)]

pub fn other(at: *const u8) -> u8 {
    unsafe { *at }
}
