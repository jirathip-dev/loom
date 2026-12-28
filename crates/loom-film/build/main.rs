#[path = "../src/print.rs"]
#[expect(dead_code, reason = "a build only writes fingerprints, and reads none")]
mod print;
mod source;

use print::Fingerprint;
use std::error::Error;
use std::io::{self, Write};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let own = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").ok_or("cargo runs this")?);
    let mut out = io::stdout();
    let source = match source::watched(&own) {
        Ok(watched) => {
            for file in watched {
                writeln!(out, "cargo::rerun-if-changed={}", file.display())?;
            }
            source::commit_of(&own).or_else(|why| {
                writeln!(out, "cargo::warning=no film can be recorded: {why}")?;
                Ok::<_, io::Error>(String::new())
            })?
        }
        Err(_no_checkout_of_loom) => String::new(),
    };
    Ok(writeln!(out, "cargo::rustc-env=LOOM_SOURCE={source}")?)
}
