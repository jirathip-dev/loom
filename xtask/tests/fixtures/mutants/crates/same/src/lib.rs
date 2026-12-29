#![forbid(unsafe_code)]

#[path = "../extra.rs"]
pub mod extra;

pub const BY_LIBRARY: i32 = -1;
pub const BY_BINARY: i32 = -2;
pub const BY_EXAMPLE: i32 = -3;
pub const BY_TEST: i32 = -4;
pub const BY_NONE: i32 = -5;

pub fn opposite(of: i32) -> i32 {
    -of
}

#[cfg(any())]
pub fn unbuilt(of: i32) -> i32 {
    -of
}

#[test]
fn library() {
    assert_eq!(BY_LIBRARY, opposite(1));
    assert_eq!(extra::third(BY_LIBRARY * 9), -3);
    assert_eq!(extra::loud("a"), "a!");
}
