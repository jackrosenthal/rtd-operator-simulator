//! Joins the traces of streets into one text.

use std::path::Path;
use std::{env, fs, io};

#[path = "src/join.rs"]
mod join;

fn main() -> io::Result<()> {
    let from = Path::new("../../assets/network/traces");
    println!("cargo::rerun-if-changed={}", from.display());
    let mut all = String::new();
    for f in join::fits(from)? {
        all.push_str(&join::entry(from, &f)?);
    }
    let out = env::var("OUT_DIR").expect("set by Cargo");
    fs::write(Path::new(&out).join("traces.txt"), all)
}
