//! The file system layer (roadmap 3.30): the project folder store, the split folder
//! store and the working copy record read and write files through [`FileSystem`],
//! never through `std::fs` (a convention test); the operation journal (roadmap 3.26),
//! the open cache (3.27) and the browser's private file system are to come. [`Native`]
//! is the file system of the desktop; [`MemoryFs`] keeps the files in memory (tests,
//! stores kept in memory).

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A file system shared by the stores of one application.
pub type Fs = Arc<dyn FileSystem>;

/// The file system of the computer.
pub fn native() -> Fs {
    Arc::new(Native)
}

/// `path` as people write it: a canonical path of Windows without its verbatim prefix
/// (`\\?\C:\…` as `C:\…`, `\\?\UNC\server\…` as `\\server\…`), for messages and answers.
pub fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest.strip_prefix(r"UNC\").map_or_else(|| rest.to_string(), |unc| format!(r"\\{unc}")),
        None => text,
    }
}

/// What [`FileSystem::stat`] knows of a file or folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub is_dir: bool,
    pub len: u64,
    pub modified: Option<SystemTime>,
}

/// One entry of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name in the folder, without the folder's path.
    pub name: String,
    pub path: PathBuf,
    pub stat: Stat,
}

/// The calls the stores make. Paths are absolute or relative to the process, as the
/// store was given them; an implementation for a sandbox maps them to its own root.
pub trait FileSystem: Send + Sync + fmt::Debug {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Creates the file or replaces its content. The folder must exist.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Creates the file; fails with `AlreadyExists` if there is one.
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Moves a file or folder, replacing a file at `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Removes an empty folder.
    fn remove_dir(&self, path: &Path) -> io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    /// The files and folders directly in `dir`, in no particular order.
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>>;
    fn stat(&self, path: &Path) -> io::Result<Stat>;
    /// Hands the content of a file, or the entries of a folder, to the disk.
    fn flush(&self, path: &Path) -> io::Result<()>;
    /// The path of an existing file or folder without `.` and `..`; the desktop makes it
    /// absolute and resolves links.
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;

    /// Tells file systems apart in the caches of a process: 0 for the disk, however many
    /// [`Native`] there are; every [`MemoryFs`] has its own.
    fn id(&self) -> u64 {
        0
    }

    /// Holds the lock of the operating system on the file `path` (made if missing) until
    /// the guard is dropped: the programs of a computer wait for each other. In memory
    /// there is no other program, so nothing is held.
    fn hold(&self, _path: &Path) -> io::Result<Box<dyn Send>> {
        Ok(Box::new(()))
    }

    /// A number no other program using this file system draws, for the line of a
    /// [`Lock`]. The default is the hash seed of the process: random on the desktop; in
    /// the browser std has no entropy and every page draws the same, so a file system
    /// shared between pages gives its own (`crypto.getRandomValues`).
    fn nonce(&self) -> u64 {
        std::collections::hash_map::RandomState::new().build_hasher().finish()
    }

    fn is_file(&self, path: &Path) -> bool {
        self.stat(path).is_ok_and(|s| !s.is_dir)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.stat(path).is_ok_and(|s| s.is_dir)
    }

    fn exists(&self, path: &Path) -> bool {
        self.stat(path).is_ok()
    }

    /// Copies a file; returns the number of bytes.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        let bytes = self.read(from)?;
        self.write(to, &bytes)?;
        Ok(bytes.len() as u64)
    }

    /// Writes `<path>.tmp`, then renames it over `path`: a reader sees the old or the
    /// new content, never a part.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        self.write(&tmp, bytes)?;
        self.rename(&tmp, path)
    }
}

/// Holds the lock file `path` until dropped: [`Lock::take`] fails with `AlreadyExists`
/// while another holder has it. A lock left by a program that was killed stays until
/// it is removed.
#[derive(Debug)]
pub struct Lock {
    fs: Fs,
    path: PathBuf,
    content: String,
}

static LOCKS: AtomicU64 = AtomicU64::new(0);

impl Lock {
    /// Creates the lock file with `holder` (who holds it, for the message of the next one)
    /// and a line of its own: dropping the lock never removes another holder's file.
    pub fn take(fs: &Fs, path: &Path, holder: &str) -> io::Result<Lock> {
        // Drawn from the file system (the browser has no process id), counted within the process.
        let nonce = fs.nonce();
        let content = format!("{holder}\n{nonce:016x}-{}", LOCKS.fetch_add(1, Ordering::Relaxed));
        fs.create_new(path, content.as_bytes())?;
        Ok(Lock { fs: fs.clone(), path: path.to_path_buf(), content })
    }

    /// Who holds the lock file `path`, if it exists.
    pub fn holder(fs: &dyn FileSystem, path: &Path) -> Option<String> {
        fs.read(path).ok().map(|b| String::from_utf8_lossy(&b).lines().next().unwrap_or_default().to_string())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if self.fs.read(&self.path).is_ok_and(|b| b == self.content.as_bytes()) {
            let _ = self.fs.remove_file(&self.path);
        }
    }
}

/// The desktop's file system (`std::fs`). In the browser every call fails with
/// `Unsupported`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Native;

fn stat_of(meta: &std::fs::Metadata) -> Stat {
    Stat { is_dir: meta.is_dir(), len: meta.len(), modified: meta.modified().ok() }
}

impl FileSystem for Native {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        // The file is closed before it is removed.
        let written = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(bytes);
        if written.is_err() {
            let _ = std::fs::remove_file(path);
        }
        written
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    /// Names that are not valid UTF-8 are left out. The entries are taken as the listing
    /// has them: a link is no folder (a listing never goes into one), and an entry whose
    /// metadata fails is kept without length and time.
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            let stat = entry.metadata().map_or(Stat { is_dir, len: 0, modified: None }, |m| Stat { is_dir, ..stat_of(&m) });
            out.push(Entry { name, path: entry.path(), stat });
        }
        Ok(out)
    }

    fn stat(&self, path: &Path) -> io::Result<Stat> {
        std::fs::metadata(path).map(|m| stat_of(&m))
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        std::fs::copy(from, to)
    }

    fn hold(&self, path: &Path) -> io::Result<Box<dyn Send>> {
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
        file.lock()?;
        Ok(Box::new(file))
    }

    fn flush(&self, path: &Path) -> io::Result<()> {
        if std::fs::metadata(path)?.is_dir() {
            // Windows opens no folder as a file; its renames are flushed with the files.
            return std::fs::File::open(path).map_or(Ok(()), |dir| dir.sync_all());
        }
        // Windows flushes only a file opened for writing.
        std::fs::OpenOptions::new().write(true).open(path)?.sync_all()
    }
}

#[derive(Clone, Debug)]
enum Node {
    Dir,
    File { bytes: Arc<Vec<u8>>, modified: SystemTime },
}

/// Files in memory. Folders exist explicitly, as on a disk: a write into a missing
/// folder fails. The change times count up from the epoch by one microsecond per
/// write (the clock of the browser is not read).
#[derive(Debug)]
pub struct MemoryFs {
    id: u64,
    nodes: Mutex<(BTreeMap<PathBuf, Node>, u64)>,
}

static MEMORY_IDS: AtomicU64 = AtomicU64::new(1);

impl Default for MemoryFs {
    fn default() -> MemoryFs {
        MemoryFs { id: MEMORY_IDS.fetch_add(1, Ordering::Relaxed), nodes: Mutex::default() }
    }
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(ErrorKind::NotFound, format!("{}: not found", path.display()))
}

/// A root (`/`, `C:\`) or the empty path counts as an existing folder.
fn is_root(path: &Path) -> bool {
    path.as_os_str().is_empty() || path.parent().is_none()
}

impl MemoryFs {
    pub fn new() -> MemoryFs {
        MemoryFs::default()
    }

    /// A shared memory file system, for stores that take an [`Fs`].
    pub fn shared() -> Arc<MemoryFs> {
        Arc::new(MemoryFs::new())
    }

    fn with<T>(&self, f: impl FnOnce(&mut BTreeMap<PathBuf, Node>, &mut u64) -> io::Result<T>) -> io::Result<T> {
        let mut guard = self.nodes.lock().unwrap_or_else(|e| e.into_inner());
        let (nodes, clock) = &mut *guard;
        f(nodes, clock)
    }

    /// The paths of all files, sorted.
    pub fn files(&self) -> Vec<PathBuf> {
        self.with(|nodes, _| Ok(nodes.iter().filter(|(_, n)| matches!(n, Node::File { .. })).map(|(p, _)| p.clone()).collect())).unwrap_or_default()
    }
}

fn dir_exists(nodes: &BTreeMap<PathBuf, Node>, dir: &Path) -> bool {
    is_root(dir) && !nodes.contains_key(dir) || matches!(nodes.get(dir), Some(Node::Dir))
}

fn parent_exists(nodes: &BTreeMap<PathBuf, Node>, path: &Path) -> io::Result<()> {
    match path.parent() {
        None => Ok(()),
        Some(dir) if dir.as_os_str().is_empty() || dir_exists(nodes, dir) => Ok(()),
        Some(dir) => Err(not_found(dir)),
    }
}

fn put(nodes: &mut BTreeMap<PathBuf, Node>, clock: &mut u64, path: &Path, bytes: &[u8]) -> io::Result<()> {
    parent_exists(nodes, path)?;
    if matches!(nodes.get(path), Some(Node::Dir)) {
        return Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display())));
    }
    *clock += 1;
    nodes.insert(path.to_path_buf(), Node::File { bytes: Arc::new(bytes.to_vec()), modified: UNIX_EPOCH + Duration::from_micros(*clock) });
    Ok(())
}

fn stat_node(node: &Node) -> Stat {
    match node {
        Node::Dir => Stat { is_dir: true, len: 0, modified: None },
        Node::File { bytes, modified } => Stat { is_dir: false, len: bytes.len() as u64, modified: Some(*modified) },
    }
}

impl FileSystem for MemoryFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.with(|nodes, _| match nodes.get(path) {
            Some(Node::File { bytes, .. }) => Ok(bytes.to_vec()),
            Some(Node::Dir) => Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display()))),
            None => Err(not_found(path)),
        })
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.with(|nodes, clock| put(nodes, clock, path, bytes))
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.with(|nodes, clock| {
            if nodes.contains_key(path) {
                return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", path.display())));
            }
            put(nodes, clock, path, bytes)
        })
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.with(|nodes, _| {
            let node = nodes.get(from).cloned().ok_or_else(|| not_found(from))?;
            parent_exists(nodes, to)?;
            match (&node, nodes.get(to)) {
                (_, Some(Node::Dir)) if from != to => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: is a folder", to.display()))),
                (Node::Dir, Some(Node::File { .. })) => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: exists", to.display()))),
                _ => {}
            }
            if from == to {
                return Ok(());
            }
            if to.starts_with(from) {
                return Err(io::Error::new(ErrorKind::InvalidInput, format!("{}: is inside {}", to.display(), from.display())));
            }
            let moved: Vec<PathBuf> = nodes.keys().filter(|p| p.starts_with(from)).cloned().collect();
            for old in moved {
                let node = nodes.remove(&old).expect("listed");
                let rest = old.strip_prefix(from).expect("under from");
                let new = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
                nodes.insert(new, node);
            }
            Ok(())
        })
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.with(|nodes, _| match nodes.get(path) {
            Some(Node::File { .. }) => {
                nodes.remove(path);
                Ok(())
            }
            Some(Node::Dir) => Err(io::Error::new(ErrorKind::IsADirectory, format!("{}: is a folder", path.display()))),
            None => Err(not_found(path)),
        })
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.with(|nodes, _| {
            if !matches!(nodes.get(path), Some(Node::Dir)) {
                return Err(not_found(path));
            }
            if nodes.keys().any(|p| p != path && p.starts_with(path)) {
                return Err(io::Error::other(format!("{}: folder not empty", path.display())));
            }
            nodes.remove(path);
            Ok(())
        })
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.with(|nodes, _| {
            let mut dirs: Vec<&Path> = path.ancestors().filter(|p| !is_root(p)).collect();
            dirs.reverse();
            for dir in dirs {
                match nodes.get(dir) {
                    Some(Node::Dir) => {}
                    Some(Node::File { .. }) => return Err(io::Error::new(ErrorKind::AlreadyExists, format!("{}: is a file", dir.display()))),
                    None => {
                        nodes.insert(dir.to_path_buf(), Node::Dir);
                    }
                }
            }
            Ok(())
        })
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.with(|nodes, _| {
            if !dir_exists(nodes, dir) {
                return Err(not_found(dir));
            }
            Ok(nodes
                .iter()
                .filter(|(p, _)| p.parent() == Some(dir))
                .map(|(p, n)| Entry { name: p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), path: p.clone(), stat: stat_node(n) })
                .collect())
        })
    }

    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.with(|nodes, _| match nodes.get(path) {
            Some(node) => Ok(stat_node(node)),
            None if is_root(path) => Ok(Stat { is_dir: true, len: 0, modified: None }),
            None => Err(not_found(path)),
        })
    }

    fn flush(&self, path: &Path) -> io::Result<()> {
        self.stat(path).map(|_| ())
    }

    /// Without `.` and `..`, taken away from the path as given: there is no current
    /// folder (a rooted path stays without a drive on Windows).
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let mut out = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                part => out.push(part.as_os_str()),
            }
        }
        self.stat(&out)?;
        Ok(out)
    }

    fn id(&self) -> u64 {
        self.id
    }
}

#[cfg(test)]
mod tests;
