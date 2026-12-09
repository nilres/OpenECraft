//! The stamps of the files of a project (plan 3.27, section 1): what a store saw of each
//! file, so that the next look at the folder reads only the files that changed. One table
//! for the split project (`folder::Tracked`), the project folder (`store::layout`) and,
//! later, the open cache.
//!
//! - A stamp holds the size and the change time of the file (on Unix also the change time
//!   and number of its inode), the BLAKE3 hash of its content and the time of the file
//!   system at which it was taken.
//! - A file whose size and times equal its stamp is unchanged; any other is read and
//!   hashed. One with the hash of its stamp (a checkout that touched it) only gets a new
//!   stamp.
//! - Racily clean: a file whose change time is not older than the time its stamp was taken
//!   minus the resolution of the file system is hashed at every check, until a later stamp
//!   of it is older. An edit of the same size in the same time step would keep size and
//!   time. Each stamp carries its own time, so a table written later cannot make it look
//!   clean.
//! - The time a stamp is taken is a time of the file system, never the clock: the change
//!   time of the file a save wrote, or of a file written for it before a save lists the
//!   folder ([`now`]). Reading a folder writes nothing: its stamps have no time and are
//!   hashed at the next check.
//! - A link is stat'ed through to its target and hashed at every check: its target may lie
//!   on another file system, with another clock and resolution. A link whose target is
//!   gone gets the hash [`GONE`], so that a save counts it as changed by another program.
//! - Left open: Windows lists no inode, so a file restored with the size and time of its
//!   stamp (a copy tool that keeps times) is missed until its next change.

use crate::fsys::{FileSystem, Stat};
use crate::parallel::par_map;
use openecraft_i18n::{io_error, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The hash of a link whose target cannot be read: no content hashes to it.
pub const GONE: &str = "gone";

/// The file [`now`] writes into a folder and removes again: one name, so that one a
/// failed removal left is written over by the next. While another program has it, a name
/// of this call is taken instead.
pub const CLOCK: &str = ".oecclock.tmp";

/// The stamps of the files of a folder, by their names in the store.
pub type Table = BTreeMap<String, Stamp>;

/// A file as it was seen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    pub len: u64,
    pub modified: Option<SystemTime>,
    /// On Unix the change time of the inode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<SystemTime>,
    /// On Unix the number of the inode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inode: Option<u64>,
    /// The BLAKE3 hash of the content ([`hash`]); empty for a file named by its content
    /// (embedded files), which is never read for its stamp.
    pub hash: String,
    /// The time of the file system at which the stamp was taken, not after the content
    /// was read or written; none when it is not known (every check hashes the file).
    pub taken: Option<SystemTime>,
}

impl Stamp {
    /// The stamp of a file of `stat` with `hash`, taken at `taken`.
    pub fn new(stat: &Stat, hash: String, taken: Option<SystemTime>) -> Stamp {
        Stamp { len: stat.len, modified: stat.modified, changed: stat.changed, inode: stat.inode, hash, taken }
    }

    /// The stamp of a file a save just wrote with the content of `hash`: taken at its own
    /// change time.
    pub fn written(stat: &Stat, hash: String) -> Stamp {
        Stamp::new(stat, hash, stat.modified)
    }

    /// The file of `stat` is as the stamp saw it, without reading it: the same size and
    /// times, and a change time older than the step of the file system in which the stamp
    /// was taken (`resolution`).
    pub fn holds(&self, stat: &Stat, resolution: Duration) -> bool {
        self.modified.is_some() && self.len == stat.len && self.modified == stat.modified && self.changed == stat.changed && self.inode == stat.inode && !self.racy(resolution)
    }

    /// A change in the time step of the stamp would keep the file's time: the change time
    /// is not older than the time of the stamp minus `resolution`.
    pub fn racy(&self, resolution: Duration) -> bool {
        match (self.modified, self.taken) {
            (Some(modified), Some(taken)) => taken.checked_sub(resolution).is_none_or(|edge| modified >= edge),
            _ => true,
        }
    }
}

/// The hash of a content in stamps and records: BLAKE3, in hex.
pub fn hash(content: &[u8]) -> String {
    blake3::hash(content).to_hex().to_string()
}

/// The step of the change times of a folder from those it lists: 2 seconds when every time
/// is a whole second (FAT, some shares), otherwise the coarsest of 100, 10 and 1 ms all
/// times are whole steps of, at least 1 ms.
pub fn resolution<'a>(stats: impl IntoIterator<Item = &'a Stat>) -> Duration {
    let nanos: Vec<u32> = stats.into_iter().filter_map(|s| s.modified?.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.subsec_nanos()).collect();
    if nanos.iter().all(|n| *n == 0) {
        return Duration::from_secs(2);
    }
    let step = [100_000_000, 10_000_000].into_iter().find(|step| nanos.iter().all(|n| n % step == 0)).unwrap_or(1_000_000);
    Duration::from_nanos(step.into())
}

/// The time of the file system now: the change time of a file written into the folder
/// `dir` for it and removed again (a `.tmp` file, which git is told to ignore). None when
/// the folder cannot be written (a share read only): stamps taken then are hashed at
/// every check.
pub fn now(fs: &dyn FileSystem, dir: &Path) -> Option<SystemTime> {
    let path = dir.join(CLOCK);
    let _ = fs.remove_file(&path);
    // Another program taking the time in the folder may have made the file again, or
    // removed it before it was read.
    time_of(fs, &path).or_else(|| time_of(fs, &dir.join(format!(".oecclock.{:016x}.tmp", fs.nonce()))))
}

/// The change time of the file `path` made anew (never written through a link at its
/// name) and removed again.
fn time_of(fs: &dyn FileSystem, path: &Path) -> Option<SystemTime> {
    fs.create_new(path, b"").ok()?;
    let time = fs.stat(path).ok().and_then(|s| s.modified);
    let _ = fs.remove_file(path);
    time
}

/// A file of a folder as its listing gives it.
#[derive(Clone, Debug)]
pub struct Listed {
    /// Its name in the store.
    pub name: String,
    pub path: PathBuf,
    pub stat: Stat,
}

impl Listed {
    /// [`through`] for this file.
    pub fn through(&self, fs: &dyn FileSystem) -> Option<Stat> {
        through(fs, &self.path, &self.stat)
    }

    /// [`stamp`] of this file.
    pub fn stamp(&self, fs: &dyn FileSystem, hash: String, taken: Option<SystemTime>) -> Stamp {
        stamp(fs, &self.path, &self.stat, hash, taken)
    }
}

/// The size and times of the file at `path`, listed as `stat`, to compare with a stamp:
/// those of the target of a link; none for a link whose target cannot be stat'ed.
pub fn through(fs: &dyn FileSystem, path: &Path, stat: &Stat) -> Option<Stat> {
    if stat.is_link {
        fs.stat(path).ok()
    } else {
        Some(*stat)
    }
}

/// The stamp of the file at `path`, listed as `stat`, with the hash `hash` of its
/// content, taken at `taken`; that of a link has no time, so it is hashed at every check.
pub fn stamp(fs: &dyn FileSystem, path: &Path, stat: &Stat, hash: String, taken: Option<SystemTime>) -> Stamp {
    Stamp::new(&through(fs, path, stat).unwrap_or(*stat), hash, taken.filter(|_| !stat.is_link))
}

/// The stamps of the files `listed` now: a file `known` holds as it is keeps its stamp,
/// any other is read and hashed; one `hashed` refuses (named by its content) is stamped
/// without a hash and never read. `taken`: [`now`] before the folder was listed.
pub fn check(fs: &dyn FileSystem, listed: &[Listed], known: &Table, taken: Option<SystemTime>, hashed: &(dyn Fn(&str) -> bool + Sync)) -> Result<Table, String> {
    let resolution = resolution(listed.iter().map(|file| &file.stat));
    let stamps = par_map(listed, |file| -> Result<Stamp, String> {
        let stat = file.through(fs);
        if let Some(stamp) = known.get(&file.name).filter(|stamp| stat.is_some_and(|stat| stamp.holds(&stat, resolution))) {
            return Ok(stamp.clone());
        }
        if !hashed(&file.name) {
            return Ok(file.stamp(fs, String::new(), taken));
        }
        match fs.read(&file.path) {
            Ok(content) => Ok(file.stamp(fs, hash(&content), taken)),
            Err(_) if file.stat.is_link && stat.is_none() => Ok(file.stamp(fs, GONE.into(), None)),
            Err(e) => Err(tr_fmt!("Cannot read {}: {}", file.path.display(), io_error(&e))),
        }
    });
    listed.iter().zip(stamps).map(|(file, stamp)| Ok((file.name.clone(), stamp?))).collect()
}

#[cfg(test)]
mod tests;
