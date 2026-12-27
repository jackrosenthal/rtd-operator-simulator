//! Joins the traces of streets into one text.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let from = Path::new("../../assets/network/traces");
    println!("cargo::rerun-if-changed={}", from.display());
    let mut fits: Vec<PathBuf> = Vec::new();
    for area in fs::read_dir(from)? {
        let area = area?.path();
        if area.is_dir() {
            for file in fs::read_dir(area)? {
                fits.push(file?.path());
            }
        }
    }
    fits.retain(|f| f.extension().is_some_and(|x| x == "fit"));
    fits.sort();
    let mut all = String::new();
    for f in fits {
        let name = f
            .strip_prefix(from)
            .expect("listed there")
            .display()
            .to_string();
        all.push_str(&format!("file {name}\n{}", fs::read_to_string(&f)?));
    }
    let out = env::var("OUT_DIR").expect("set by Cargo");
    fs::write(Path::new(&out).join("traces.txt"), all)
}
