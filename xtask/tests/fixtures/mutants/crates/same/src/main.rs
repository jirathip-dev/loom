#![forbid(unsafe_code)]

#[path = "../extra.rs"]
mod extra;

const OWN: i32 = -6;

fn main() {
    println!("{}", unmet(extra::third(OWN)));
    println!("{}", extra::loud("a"));
}

fn met(of: i32) -> i32 {
    -of
}

fn unmet(of: i32) -> i32 {
    -of
}

#[cfg(any())]
fn unbuilt(of: i32) -> i32 {
    -of
}

#[test]
fn binary() {
    assert_eq!(same::BY_BINARY + 2, 0);
    assert_eq!(met(OWN), 6);
}
