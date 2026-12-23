//! What came into the history with a git merge or pull (roadmap 3.15, D-R4: a merge is a barrier for
//! the properties both sides changed). The lines of another working copy have numbers and times of
//! their own, so nothing in them tells whether an own step was made knowing them. The working copy
//! notes it itself in [`FILE`], in the folder of the journal, which is not in git: the length of the
//! segments of the other clients as it knows them, and for what appeared beyond that without this
//! folder's programs writing it, the number of the last line made here before.
//!
//! [`look`] compares when the folder is opened, [`note`] writes it down once a program writes the folder,
//! [`written_here`] follows the writer. A step made after a
//! merge while the folder stayed open counts as made before it: its undo is then refused where the
//! merge changed the same property, never done over the other's change. Without the file (a new
//! clone, a folder of an earlier version) what is there counts as known.

use super::super::journal;
use super::DIR;
use crate::fsys::FileSystem;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The file in the folder of the journal.
pub const FILE: &str = "arrivals.json";

/// What the working copy knows of the segments of the other clients.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrivals {
    /// The client number of the working copy.
    own: u16,
    /// The length of each segment (`client/name`) as known.
    known: BTreeMap<String, u64>,
    /// What merges brought, per segment in the order of the file.
    came: BTreeMap<String, Vec<Came>>,
}

/// The bytes of a segment up to `to`, beyond those known before, came after line `seq` of this folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Came {
    from: u64,
    to: u64,
    seq: u64,
}

impl Arrivals {
    /// The number of the last line of this folder before a merge brought the line of `segment` (`client/name`) that
    /// ends at `end`; none when no merge did.
    pub fn before(&self, segment: &str, end: u64) -> Option<u64> {
        self.came.get(segment)?.iter().find(|c| c.from < end && end <= c.to).map(|c| c.seq)
    }
}

/// What the folder noted; empty without the file.
pub fn read(fs: &dyn FileSystem, project_dir: &Path) -> Arrivals {
    load(fs, project_dir).unwrap_or_default()
}

fn load(fs: &dyn FileSystem, project_dir: &Path) -> Option<Arrivals> {
    serde_json::from_slice(&fs.read(&project_dir.join(journal::DIR).join(FILE)).ok()?).ok()
}

/// A folder that cannot be written keeps no note: undo then goes by the order of the lines alone.
fn save(fs: &dyn FileSystem, project_dir: &Path, arrivals: &Arrivals) {
    let folder = project_dir.join(journal::DIR);
    if let (Ok(text), Ok(())) = (serde_json::to_vec(arrivals), fs.create_dir_all(&folder)) {
        let _ = fs.write_atomic(&folder.join(FILE), &text);
    }
}

/// Writes down what merges brought since the last look ([`look`]), for the client `own`, before the first line it writes.
pub fn note(fs: &dyn FileSystem, project_dir: &Path, own: u16) {
    let next = look(fs, project_dir, own);
    if load(fs, project_dir).as_ref() != Some(&next) {
        save(fs, project_dir, &next);
    }
}

/// What merges brought into the folder of the client `own` up to now. Writes nothing: a folder may be opened only to be shown.
pub fn look(fs: &dyn FileSystem, project_dir: &Path, own: u16) -> Arrivals {
    let found = lengths(fs, project_dir, own);
    let old = load(fs, project_dir).filter(|a| a.own == own);
    let mut next = Arrivals { own, known: found, came: BTreeMap::new() };
    if let Some(old) = &old {
        let Ok(seq) = journal::last_seq(fs, project_dir) else { return old.clone() };
        next.came = old.came.clone();
        // A segment gone (a clean-up, another branch) or cut takes its note along.
        next.came.retain(|name, came| next.known.get(name).is_some_and(|len| came.iter().all(|c| c.to <= *len)));
        for (name, &to) in &next.known {
            let from = old.known.get(name).copied().filter(|len| *len <= to).unwrap_or(0);
            if from < to {
                next.came.entry(name.clone()).or_default().push(Came { from, to, seq });
            }
        }
    }
    next
}

/// The segment `rel` (path in the project folder) was written by a program of this folder: no merge brought that.
pub fn written_here(fs: &dyn FileSystem, project_dir: &Path, rel: &str) {
    let Some(name) = rel.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')) else { return };
    let Some(mut arrivals) = load(fs, project_dir).filter(|a| name.split('/').next() != Some(a.own.to_string().as_str())) else { return };
    if let Ok(stat) = fs.stat(&project_dir.join(rel)) {
        arrivals.known.insert(name.to_string(), stat.len);
        save(fs, project_dir, &arrivals);
    }
}

/// The length of each segment (`client/name`) of the clients but `own`.
fn lengths(fs: &dyn FileSystem, project_dir: &Path, own: u16) -> BTreeMap<String, u64> {
    let own = own.to_string();
    let clients = fs.list(&project_dir.join(DIR)).unwrap_or_default().into_iter().filter(|e| e.stat.is_dir && e.name != own);
    clients
        .flat_map(|client| fs.list(&client.path).unwrap_or_default().into_iter().map(move |e| (client.name.clone(), e)))
        .filter(|(_, e)| !e.stat.is_dir && Path::new(&e.name).extension().is_some_and(|x| x == journal::SEGMENT_EXT))
        .map(|(client, e)| (format!("{client}/{}", e.name), e.stat.len))
        .collect()
}

#[cfg(test)]
mod tests;
