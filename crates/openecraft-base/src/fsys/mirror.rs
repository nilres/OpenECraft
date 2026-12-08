//! The file system of the browser (roadmap 3.30, `docs/roadmap/plans/3-30-opfs.md`):
//! the stores call [`FileSystem`] synchronously, while the browser's private file system
//! (OPFS) answers asynchronously, and synchronously only in a worker. [`MirrorFs`] keeps
//! the files of the open folders in memory, answers every call at once and logs each
//! change in order; the page hands the log to the worker that owns the private file
//! system as a [`Batch`] (one buffer, [`Batch::encode`]), and the worker applies it
//! change by change as [`apply`] does and confirms it. The worker reads a folder back as
//! a [`snapshot`], which [`MirrorFs::load`] takes. Nothing here knows the browser: the
//! glue of the page is in `openecraft_ui::io`.
//!
//! Changes are never merged or reordered: a page killed at any time leaves on the disk
//! the changes up to some point of the log, as a disk does after a crash, which the
//! journal and the atomic saves (a write and a rename) rely on.

use super::{Entry, FileSystem, MemoryFs, Stat};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One change of a [`MirrorFs`], to be made on the disk in the order of the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Creates the file or replaces its content (also `create_new`, `copy` and the
    /// temporary file of `write_atomic`).
    Write { path: PathBuf, bytes: Vec<u8> },
    /// Moves a file or folder, replacing a file at `to`.
    Rename { from: PathBuf, to: PathBuf },
    RemoveFile { path: PathBuf },
    RemoveDir { path: PathBuf },
    CreateDir { path: PathBuf },
    /// The changes before it reach the disk before the worker confirms it.
    Flush { path: PathBuf },
}

/// The changes logged since the last batch; `first` is the number of the first one
/// (the changes of a mirror are numbered from 1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub first: u64,
    pub changes: Vec<Change>,
}

/// The mark and version of an encoded [`Batch`]; another version is refused.
const MAGIC: &[u8; 4] = b"OECM";
const VERSION: u8 = 1;

impl Batch {
    /// The number of the last change, `first - 1` for an empty batch.
    pub fn last(&self) -> u64 {
        self.first + self.changes.len() as u64 - 1
    }

    /// The batch as one buffer for the worker: the mark, the version, `first` and the
    /// count, then per change a tag, its paths (length `u32`, UTF-8) and its content
    /// (length `u64`), little endian.
    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(17 + self.changes.iter().map(|c| 32 + if let Change::Write { bytes, .. } = c { bytes.len() } else { 0 }).sum::<usize>());
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.first.to_le_bytes());
        out.extend_from_slice(&u32::try_from(self.changes.len()).map_err(|_| invalid("too many changes"))?.to_le_bytes());
        for change in &self.changes {
            let (tag, paths): (u8, [Option<&Path>; 2]) = match change {
                Change::Write { path, .. } => (1, [Some(path), None]),
                Change::Rename { from, to } => (2, [Some(from), Some(to)]),
                Change::RemoveFile { path } => (3, [Some(path), None]),
                Change::RemoveDir { path } => (4, [Some(path), None]),
                Change::CreateDir { path } => (5, [Some(path), None]),
                Change::Flush { path } => (6, [Some(path), None]),
            };
            out.push(tag);
            for path in paths.into_iter().flatten() {
                let text = path.to_str().ok_or_else(|| invalid(&format!("{}: no UTF-8", path.display())))?;
                out.extend_from_slice(&u32::try_from(text.len()).map_err(|_| invalid("path too long"))?.to_le_bytes());
                out.extend_from_slice(text.as_bytes());
            }
            if let Change::Write { bytes, .. } = change {
                out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
                out.extend_from_slice(bytes);
            }
        }
        Ok(out)
    }

    /// The batch of [`Batch::encode`]; a damaged or cut buffer fails with `InvalidData`.
    pub fn decode(data: &[u8]) -> io::Result<Batch> {
        let mut at = Reader(data);
        if at.take(4)? != MAGIC || at.take(1)?[0] != VERSION {
            return Err(invalid("no batch of this version"));
        }
        let first = at.u64()?;
        let count = at.u32()?;
        let mut changes = Vec::with_capacity(count.min(1 << 16) as usize);
        for _ in 0..count {
            let change = match at.take(1)?[0] {
                1 => Change::Write { path: at.path()?, bytes: at.bytes()? },
                2 => Change::Rename { from: at.path()?, to: at.path()? },
                3 => Change::RemoveFile { path: at.path()? },
                4 => Change::RemoveDir { path: at.path()? },
                5 => Change::CreateDir { path: at.path()? },
                6 => Change::Flush { path: at.path()? },
                tag => return Err(invalid(&format!("unknown change {tag}"))),
            };
            changes.push(change);
        }
        if !at.0.is_empty() {
            return Err(invalid("data after the last change"));
        }
        Ok(Batch { first, changes })
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, what.to_string())
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(invalid("batch cut short"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }

    fn path(&mut self) -> io::Result<PathBuf> {
        let len = self.u32()? as usize;
        let text = std::str::from_utf8(self.take(len)?).map_err(|_| invalid("path is no UTF-8"))?;
        Ok(PathBuf::from(text))
    }

    fn bytes(&mut self) -> io::Result<Vec<u8>> {
        let len = usize::try_from(self.u64()?).map_err(|_| invalid("file too long"))?;
        Ok(self.take(len)?.to_vec())
    }
}

/// Makes `change` on `fs`, as the worker makes it on the private file system.
pub fn apply(fs: &dyn FileSystem, change: &Change) -> io::Result<()> {
    match change {
        Change::Write { path, bytes } => fs.write(path, bytes),
        Change::Rename { from, to } => fs.rename(from, to),
        Change::RemoveFile { path } => fs.remove_file(path),
        Change::RemoveDir { path } => fs.remove_dir(path),
        Change::CreateDir { path } => fs.create_dir_all(path),
        Change::Flush { path } => fs.flush(path),
    }
}

/// The folders and files below `root` (not `root` itself), each folder before what is
/// in it: a folder without content, a file with it. Links are left out (the private file
/// system has none).
pub fn snapshot(fs: &dyn FileSystem, root: &Path) -> io::Result<Vec<(PathBuf, Option<Vec<u8>>)>> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let mut entries = fs.list(&dir)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        for entry in entries.into_iter().filter(|e| !e.stat.is_link) {
            if entry.stat.is_dir {
                dirs.push(entry.path.clone());
                out.push((entry.path, None));
            } else {
                let bytes = fs.read(&entry.path)?;
                out.push((entry.path, Some(bytes)));
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Default)]
struct Log {
    /// Changes not yet taken as a batch.
    pending: Vec<Change>,
    /// The number of the next change logged.
    next: u64,
    /// The last change the worker confirmed.
    confirmed: u64,
    /// Why the worker could not make a change: later changes are refused.
    failed: Option<String>,
}

/// Files in memory whose changes are logged for the disk (see the module). Reads never
/// wait; a change is refused once the worker reported a change it could not make
/// ([`MirrorFs::fail`]), so that the editor turns read-only instead of losing it.
#[derive(Debug)]
pub struct MirrorFs {
    mem: MemoryFs,
    log: Mutex<Log>,
    nonce: u64,
}

impl MirrorFs {
    /// An empty mirror. `nonce` is drawn by the page (`crypto.getRandomValues`): the hash
    /// seeds of std are the same in every browser.
    pub fn new(nonce: u64) -> MirrorFs {
        MirrorFs { mem: MemoryFs::new(), log: Mutex::new(Log { next: 1, ..Log::default() }), nonce }
    }

    /// Takes the folders and files the disk holds (a [`snapshot`] of the worker) without
    /// logging them: they are there already.
    pub fn load(&self, entries: impl IntoIterator<Item = (PathBuf, Option<Vec<u8>>)>) -> io::Result<()> {
        for (path, bytes) in entries {
            match bytes {
                None => self.mem.create_dir_all(&path)?,
                Some(bytes) => {
                    if let Some(dir) = path.parent() {
                        self.mem.create_dir_all(dir)?;
                    }
                    self.mem.write(&path, &bytes)?;
                }
            }
        }
        Ok(())
    }

    fn log(&self) -> std::sync::MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The changes logged since the last call, for the worker; an empty batch when there
    /// are none.
    pub fn take(&self) -> Batch {
        let mut log = self.log();
        let changes = std::mem::take(&mut log.pending);
        Batch { first: log.next - changes.len() as u64, changes }
    }

    /// The worker made the changes up to number `last`.
    pub fn confirm(&self, last: u64) {
        let mut log = self.log();
        log.confirmed = log.confirmed.max(last);
    }

    /// The worker could not make a change (the quota of the browser is used up, the
    /// private file system was cleared): every later change fails with `message`.
    pub fn fail(&self, message: &str) {
        self.log().failed.get_or_insert_with(|| message.to_string());
    }

    /// Why changes are refused, after [`MirrorFs::fail`].
    pub fn failure(&self) -> Option<String> {
        self.log().failed.clone()
    }

    /// The number of the last change logged.
    pub fn logged(&self) -> u64 {
        self.log().next - 1
    }

    /// The number of the last change the worker confirmed: every change up to it is on
    /// the disk.
    pub fn confirmed(&self) -> u64 {
        self.log().confirmed
    }

    /// Makes a change in memory with `make` and logs `change` if it succeeded; the lock
    /// of the log is held throughout, so the log has the order of the memory.
    fn change(&self, make: impl FnOnce(&MemoryFs) -> io::Result<()>, change: impl FnOnce() -> Change) -> io::Result<()> {
        let mut log = self.log();
        if let Some(message) = &log.failed {
            return Err(io::Error::other(message.clone()));
        }
        make(&self.mem)?;
        log.pending.push(change());
        log.next += 1;
        Ok(())
    }
}

impl FileSystem for MirrorFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.mem.read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.change(|m| m.write(path, bytes), || Change::Write { path: path.to_path_buf(), bytes: bytes.to_vec() })
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.change(|m| m.create_new(path, bytes), || Change::Write { path: path.to_path_buf(), bytes: bytes.to_vec() })
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change(|m| m.rename(from, to), || Change::Rename { from: from.to_path_buf(), to: to.to_path_buf() })
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.change(|m| m.remove_file(path), || Change::RemoveFile { path: path.to_path_buf() })
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.change(|m| m.remove_dir(path), || Change::RemoveDir { path: path.to_path_buf() })
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.change(|m| m.create_dir_all(path), || Change::CreateDir { path: path.to_path_buf() })
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.mem.list(dir)
    }

    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.mem.stat(path)
    }

    /// Logs a barrier and returns at once: the page cannot wait for the worker.
    /// [`MirrorFs::confirmed`] tells when the changes before it are on the disk.
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.change(|m| m.flush(path), || Change::Flush { path: path.to_path_buf() })
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.mem.canonicalize(path)
    }

    fn id(&self) -> u64 {
        self.mem.id()
    }

    fn nonce(&self) -> u64 {
        self.nonce
    }
}

#[cfg(test)]
mod tests;
