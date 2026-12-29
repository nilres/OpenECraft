//! The conflicts of a project folder the user has not decided yet ([`crate::engine::replay::Conflict`]): a file of its own
//! beside the journal, written when they are found, before the fold that counts their lines as done. They outlast a crash,
//! and a version that does not know the file neither applies nor removes them.

use crate::engine::journal;
use crate::engine::replay::Conflict;
use crate::fsys::FileSystem;
use openecraft_i18n::{io_error, tr_fmt};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

/// The file in the project folder.
pub const FILE: &str = "journal/undecided.json";
/// Where a file that cannot be read is kept (`.json`, the next `-2.json`).
const DAMAGED: &str = "journal/undecided.damaged";
/// The version of the content.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Content<C> {
    v: u32,
    conflicts: C,
}

/// The conflicts that wait in the folder `dir`. An error for a file that cannot be read.
pub fn read(fs: &dyn FileSystem, dir: &Path) -> Result<Vec<Conflict>, String> {
    let path = dir.join(FILE);
    let failed = |e: String| tr_fmt!("Cannot read {}: {}", path.display(), e);
    match fs.stat(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(s) if s.is_special => return Err(failed(io::ErrorKind::InvalidData.to_string())),
        _ => {}
    }
    let bytes = fs.read(&path).map_err(|e| failed(io_error(&e)))?;
    let content: Content<Vec<Conflict>> = journal::read_json(&bytes).map_err(|e| failed(e.to_string()))?;
    Ok(content.conflicts)
}

/// Adds the conflicts `found` to those that wait in the folder `dir`: before the fold that counts their lines as done.
pub fn add(fs: &dyn FileSystem, dir: &Path, found: &[Conflict]) -> Result<(), String> {
    settle(fs, dir, &[], found)
}

/// Makes the conflicts `now` wait in the folder `dir` in place of `before`, those the session knew there; what another
/// program added stays. After the write that holds what was decided. The file goes with the last one.
pub fn settle(fs: &dyn FileSystem, dir: &Path, before: &[Conflict], now: &[Conflict]) -> Result<(), String> {
    let has = |list: &[Conflict], c: &Conflict| list.iter().any(|l| l.is(c));
    let there = read(fs, dir);
    let old = there.as_deref().unwrap_or_default();
    let mut all: Vec<Conflict> = old.iter().filter(|c| !has(before, c) || has(now, c)).cloned().collect();
    for c in now {
        if !has(&all, c) {
            all.push(Conflict { ours: None, ..c.clone() });
        }
    }
    if there.is_ok() && all.len() == old.len() && all.iter().all(|c| has(old, c)) { Ok(()) } else { write(fs, dir, &all) }
}

/// Makes `conflicts` those that wait in the folder `dir`. A file that cannot be read is kept beside it.
fn write(fs: &dyn FileSystem, dir: &Path, conflicts: &[Conflict]) -> Result<(), String> {
    let path = dir.join(FILE);
    let failed = |e: io::Error| tr_fmt!("Cannot write {}: {}", path.display(), io_error(&e));
    if fs.exists(&path) && read(fs, dir).is_err() {
        // Beside those kept before.
        let kept = (1..).map(|n| if n == 1 { format!("{DAMAGED}.json") } else { format!("{DAMAGED}-{n}.json") }).map(|name| dir.join(name)).find(|kept| !fs.exists(kept));
        fs.rename(&path, &kept.expect("a free name")).map_err(failed)?;
    }
    if conflicts.is_empty() {
        return match fs.remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        };
    }
    let json = journal::to_json(&Content { v: VERSION, conflicts: conflicts.to_vec() }).map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), e))?;
    if let Some(parent) = path.parent() {
        fs.create_dir_all(parent).map_err(failed)?;
    }
    fs.save(&path, json.as_bytes()).map_err(failed)
}

#[cfg(test)]
mod tests;
