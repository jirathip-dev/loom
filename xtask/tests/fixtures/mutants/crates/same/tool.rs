#![forbid(unsafe_code)]

fn main() {
    println!("{}", unmet(2));
}

fn unmet(of: i32) -> i32 {
    -of
}
