//! Reads the data directory, which may also be a ZIP archive: a release
//! carries one at the end of the program.
//!
//! A path into the archive goes through the archive's path, e.g.,
//! `rtd-sim.exe/pack/roads.bin`.  Entries must be stored without compression.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive};

struct Archive {
    path: PathBuf,
    file: Arc<File>,
    index: Mutex<ZipArchive<File>>,
}

/// The archive in the program, or in the resources of a Mac application.
fn archive() -> Option<&'static Archive> {
    static ARCHIVE: OnceLock<Option<Archive>> = OnceLock::new();
    let find = || {
        let program = std::env::current_exe().ok()?;
        let resources = program.parent()?.parent()?.join("Resources/data.zip");
        [program, resources].into_iter().find_map(Archive::open)
    };
    ARCHIVE.get_or_init(find).as_ref()
}

pub(crate) fn archive_path() -> Option<PathBuf> {
    archive().map(|a| a.path.clone())
}

/// The archive, and the name of the entry, when `path` leads into the archive.
fn inside(path: &Path) -> Option<(&'static Archive, String)> {
    let archive = archive()?;
    let rest = path.strip_prefix(&archive.path).ok()?;
    let parts: Vec<_> = rest.iter().map(|p| p.to_string_lossy()).collect();
    Some((archive, parts.join("/")))
}

impl Archive {
    fn open(path: PathBuf) -> Option<Self> {
        let mut file = File::open(&path).ok()?;
        // The end record of an archive without a comment.  `ZipArchive` would
        // search a program without an archive from end to start.
        let mut end = [0; 22];
        file.seek(SeekFrom::End(-22)).ok()?;
        file.read_exact(&mut end).ok()?;
        if !end.starts_with(b"PK\x05\x06") {
            return None;
        }
        let index = ZipArchive::new(file)
            .inspect_err(|e| tracing::error!("the data in {}: {e}", path.display()))
            .ok()?;
        Some(Self {
            file: Arc::new(File::open(&path).ok()?),
            index: Mutex::new(index),
            path,
        })
    }

    fn list(&self, folder: &str) -> Vec<String> {
        let index = self.index.lock().unwrap();
        let names = index.file_names().filter_map(|n| {
            let name = n.ok()?;
            let name = name.strip_prefix(folder)?.strip_prefix('/')?;
            (!name.contains('/')).then(|| name.to_owned())
        });
        names.collect()
    }

    fn entry(&self, name: &str) -> io::Result<DataFile> {
        let mut index = self.index.lock().unwrap();
        let entry = index.by_name(name).map_err(|e| match e {
            ZipError::FileNotFound => io::ErrorKind::NotFound.into(),
            e => io::Error::other(e),
        })?;
        let start = entry.data_start();
        match (entry.compression(), start) {
            (CompressionMethod::Stored, Some(start)) => Ok(DataFile {
                file: self.file.clone(),
                start,
                len: entry.size(),
                at: 0,
            }),
            _ => Err(io::Error::other("the entry is compressed")),
        }
    }
}

/// A file of the data directory.
pub struct DataFile {
    file: Arc<File>,
    start: u64,
    len: u64,
    at: u64,
}

impl DataFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some((archive, name)) = inside(path) {
            return archive.entry(&name);
        }
        let file = File::open(path)?;
        Ok(Self {
            len: file.metadata()?.len(),
            file: Arc::new(file),
            start: 0,
            at: 0,
        })
    }

    pub fn size(&self) -> u64 {
        self.len
    }
}

impl Read for DataFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.at);
        let want = out.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        // Threads share the file, so reads must not depend on its position.
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at;
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read;
        let file: &File = &self.file;
        let n = read(file, &mut out[..want], self.start + self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for DataFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = DataFile::open(path)?;
    let mut out = Vec::with_capacity(file.size() as usize);
    file.read_to_end(&mut out)?;
    Ok(out)
}

pub fn exists(path: &Path) -> bool {
    match inside(path) {
        Some((a, name)) => a.index.lock().unwrap().index_for_name(&name).is_some(),
        None => path.is_file(),
    }
}

/// Names of the files in a folder.
pub fn list(folder: &Path) -> io::Result<Vec<String>> {
    if let Some((archive, folder)) = inside(folder) {
        return Ok(archive.list(&folder));
    }
    let names = folder.read_dir()?.map(|e| {
        let name = e?.file_name();
        Ok(name.to_string_lossy().into_owned())
    });
    names.collect()
}

/// Changes when the content of a file changes.  `None` without the file.
pub fn stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    if let Some((archive, name)) = inside(path) {
        let mut index = archive.index.lock().unwrap();
        let entry = index.by_name(&name).ok()?;
        // The checksum takes the place of the time, which an archive lacks.
        let checksum = Duration::from_secs(entry.crc32().into());
        return Some((entry.size(), Some(UNIX_EPOCH + checksum)));
    }
    let meta = path.metadata().ok()?;
    Some((meta.len(), meta.modified().ok()))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    #[test]
    fn reads_an_archive_behind_a_program() {
        let path = std::env::temp_dir().join(format!("rtd-files-{}", std::process::id()));
        std::fs::write(&path, b"a program").unwrap();
        assert!(Archive::open(path.clone()).is_none());

        let file = File::options().append(true).read(true).open(&path).unwrap();
        let mut zip = ZipWriter::new(file);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, text) in [("a/one", "first"), ("a/b/two", "second"), ("ab/three", "")] {
            zip.start_file(name, stored).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        let archive = Archive::open(path.clone()).unwrap();
        assert_eq!(archive.list("a"), ["one"]);
        let mut entry = archive.entry("a/b/two").unwrap();
        entry.seek(SeekFrom::Start(3)).unwrap();
        let mut rest = String::new();
        entry.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "ond");
        let missing = archive.entry("a/three").err().unwrap();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        std::fs::remove_file(&path).unwrap();
    }
}
