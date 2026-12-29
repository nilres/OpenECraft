//! Project files (`.oec`) that another program changed since this one read them: noticed by the hash of the content
//! before a save takes the place of the file, and not written over unless the user says so. What the other program wrote
//! is kept beside the file then. Project folders and split projects know their files themselves (`store`).

use crate::archive;
use crate::engine::journal::utc_time;
use crate::error_kind::{coded, ErrorKind};
use crate::fsys;
use openecraft_i18n::{io_error, tr_fmt};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A project file as this program last read or wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenFile {
    path: PathBuf,
    /// BLAKE3 of the content.
    hash: String,
}

impl SeenFile {
    pub fn of(path: &Path, content: &[u8]) -> SeenFile {
        SeenFile { path: path.to_path_buf(), hash: hash(content) }
    }

    /// Whether the file `path` is this one and still has the content.
    pub fn holds(&self, path: &Path) -> bool {
        self.is_for(path) && std::fs::read(path).is_ok_and(|content| hash(&content) == self.hash)
    }

    /// Whether this is the file `path`, also under another name of it.
    pub fn is_for(&self, path: &Path) -> bool {
        let real = |path: &Path| std::fs::canonicalize(path).ok();
        self.path == path || real(path).is_some_and(|path| real(&self.path) == Some(path))
    }
}

fn hash(content: &[u8]) -> String {
    blake3::hash(content).to_hex().to_string()
}

/// A project file after a save.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub seen: SeenFile,
    /// Where the content another program had written is kept, which this save wrote over.
    pub kept: Option<PathBuf>,
    /// The file another program had removed is there again.
    pub gone: bool,
}

impl Written {
    /// What the user has to know of the save.
    pub fn note(&self) -> Option<String> {
        let name = self.seen.path.display();
        match &self.kept {
            Some(kept) => Some(tr_fmt!("{} was written over; what another program had written to it is kept in {}", name, kept.display())),
            None => self.gone.then(|| tr_fmt!("{} was gone, another program had removed or renamed it: it was written again", name)),
        }
    }
}

/// How often the version of another program is kept that a newer one of it replaces before the save is through.
const KEEPS: u32 = 10;

/// The content of the file now, read from `open` where the save holds it (on Windows nobody else reads it then).
fn look_at(path: &Path, open: Option<&mut File>) -> std::io::Result<Option<Vec<u8>>> {
    let Some(file) = open else { return look(path) };
    let mut now = Vec::new();
    file.rewind()?;
    file.read_to_end(&mut now)?;
    Ok(Some(now))
}

/// The content of the file now; none: it is not there.
fn look(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The error for the file `path` that another program changed.
fn changed(path: &Path) -> String {
    let when = std::fs::metadata(path).and_then(|meta| meta.modified()).ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map(|t| utc_time(t.as_millis() as u64));
    let when = when.and_then(|t| t.get(..16).map(|t| t.replace('T', " "))).unwrap_or_else(|| "?".into());
    coded(ErrorKind::ChangedElsewhere, tr_fmt!("{} was changed by another program ({} UTC) after it was opened here and was not written over", path.display(), when))
}

/// Writes the project file `path` (`fsys::save_file`). `seen`: the file as this program knows it, when `path` is the file
/// of the project; if another program changed it since, it is not written, an error of the kind
/// [`ErrorKind::ChangedElsewhere`], or with `overwrite` what that program wrote is kept beside it first. Without `seen` the
/// user chose the file to be written over. A file rewritten in a newer format is kept (D-R5). `before` runs once the file
/// may be written and before it is.
pub fn write(path: &Path, content: &[u8], seen: Option<&SeenFile>, overwrite: bool, before: impl FnOnce() -> Result<(), String>) -> Result<Written, String> {
    let any: Judge = &|_| Ok(());
    write_judged(path, content, seen, overwrite.then_some(any), before)
}

/// Whether what another program wrote may be written over: its content, and why not.
pub type Judge<'a> = &'a dyn Fn(&[u8]) -> Result<(), String>;

/// [`write`] that asks `overwrite` before it writes over what another program wrote.
pub fn write_judged(path: &Path, content: &[u8], seen: Option<&SeenFile>, overwrite: Option<Judge>, before: impl FnOnce() -> Result<(), String>) -> Result<Written, String> {
    write_keeping(path, content, seen, overwrite, before, fsys::keep_replaced)
}

/// [`write_judged`] with `keep` for [`fsys::keep_replaced`].
fn write_keeping(path: &Path, content: &[u8], seen: Option<&SeenFile>, overwrite: Option<Judge>, before: impl FnOnce() -> Result<(), String>, mut keep: impl FnMut(&Path, &[u8]) -> std::io::Result<PathBuf>) -> Result<Written, String> {
    let cannot = |e: &std::io::Error| tr_fmt!("Cannot write {}: {}", path.display(), io_error(e));
    let seen = seen.filter(|seen| seen.is_for(path));
    let first = match look(path) {
        Ok(look) => look,
        Err(e) if seen.is_some() => return Err(tr_fmt!("Cannot read {}: {}", path.display(), io_error(&e))),
        Err(_) => None,
    };
    if let Some(now) = &first {
        archive::refuse_newer_file(now)?;
    }
    let others = |now: &Option<Vec<u8>>| seen.is_some_and(|seen| now.as_ref().is_some_and(|now| now != content && hash(now) != seen.hash));
    if others(&first) && overwrite.is_none() {
        return Err(changed(path));
    }
    before()?;
    drop(first);
    // The copy of what another program wrote, and what it holds.
    let mut kept: Option<(PathBuf, Vec<u8>)> = None;
    let (mut refused, mut gone) = (None, false);
    // Asked before every try to put the content in place: another program may write the file between two of them.
    let saved = fsys::save_file_if(path, content, |target, mut open| {
        if seen.is_none() {
            return Ok(());
        }
        for _ in 0..KEEPS {
            // Changed while the new content was written: the content tells, not its size and time.
            let now = look_at(target, open.as_deref_mut())?;
            gone = now.is_none();
            if !others(&now) {
                // The other program took its version back itself; the copy of one it removed stays.
                if let Some((copy, _)) = kept.take_if(|_| now.is_some()) {
                    let _ = std::fs::remove_file(copy);
                }
                return Ok(());
            }
            let theirs = now.unwrap_or_default();
            if kept.as_ref().is_some_and(|(_, held)| *held == theirs) {
                return Ok(());
            }
            if let Err(why) = overwrite.map_or_else(|| Err(changed(target)), |judge| judge(&theirs)) {
                refused = Some(why);
                return Err(std::io::ErrorKind::Other.into());
            }
            let copy = keep(target, &theirs)?;
            // The other program replaced the version kept before itself.
            if let Some((older, _)) = kept.replace((copy, theirs)) {
                let _ = std::fs::remove_file(older);
            }
            // Judging and keeping take a while: they hold for that version only.
        }
        refused = Some(changed(target));
        Err(std::io::ErrorKind::Other.into())
    });
    if let Err(e) = saved {
        // Nothing was written over: the file itself has that version, or a newer one. Written in part, the copy is needed.
        if let Some((copy, _)) = kept.filter(|(_, held)| refused.is_some() || look(path).is_ok_and(|now| now.as_ref() == Some(held))) {
            let _ = std::fs::remove_file(copy);
        }
        return Err(refused.unwrap_or_else(|| cannot(&e)));
    }
    Ok(Written { seen: SeenFile::of(path, content), kept: kept.map(|(copy, _)| copy), gone })
}

#[cfg(test)]
mod tests;
