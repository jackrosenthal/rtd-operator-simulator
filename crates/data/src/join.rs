//! Joins the traces of streets into one text, also for `build.rs`.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// The `.fit` files in the areas of a folder.
pub fn fits(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for area in fs::read_dir(folder)? {
        let area = area?.path();
        if area.is_dir() {
            for file in fs::read_dir(area)? {
                out.push(file?.path());
            }
        }
    }
    out.retain(|f| f.extension().is_some_and(|x| x == "fit"));
    out.sort();
    Ok(out)
}

/// A file with a line which names it.
pub fn entry(folder: &Path, file: &Path) -> io::Result<String> {
    let name = file.strip_prefix(folder).unwrap_or(file).display();
    Ok(format!("file {name}\n{}\n", fs::read_to_string(file)?))
}
