#![forbid(unsafe_code)]

#[cfg(kani)]
mod kani_proofs;
mod streams;

pub use streams::{Seed, Stream, StreamName, Streams};
