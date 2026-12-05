//! Client numbers of working copies (ADR 0001, roadmap 3.28). Copies of a project folder
//! under version control are edited apart and merged later, with no server to hand out
//! client numbers. Each computer takes a number of its own for the project, at random
//! among the unused ones, and registers it in the client table (`data/clients/<n>.json`)
//! with its computer ID, a random ID it made once; a reclone on the same computer finds
//! the number there again. Client 0 is the project from before client numbers, a single
//! project file and the project server: a working copy never takes it.
//!
//! The counter of a client starts at 0 and goes on from a record the computer keeps
//! outside git, in its settings folder ([`Computer`], by project and client number), so
//! that no id is given twice, also after a branch switch or a reclone that lost
//! objects never pushed. The record is written before the files that hold new ids.
//! shortcut: a clash (two copies took the same number before either pushed) shows as a conflict of the client file in a merge; renumbering the local copy before the merge is roadmap 3.28 PR 2
//! shortcut: copies on one computer share its number; two edited at the same time each go on from the counter read when they were opened and can give the same ids, a number per open session is roadmap 3.28 PR 2

use crate::fsys::FileSystem;
use crate::model::Project;
use crate::objectid::{Client, Clients};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Name of the record file in the settings folder of the apps.
pub const FILE: &str = "computer.json";

/// What a computer keeps of the working copies it edits, outside git.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Computer {
    /// A random ID made once: not a hardware or system ID.
    pub id: String,
    /// The next counter of each client number by project (`store::layout::project_key`).
    pub counters: BTreeMap<String, BTreeMap<u16, u64>>,
}

impl Computer {
    /// A computer with a new random ID.
    pub fn new(mut random: impl FnMut() -> u64) -> Computer {
        Computer { id: format!("{:016x}{:016x}", random(), random()), counters: BTreeMap::new() }
    }

    /// The record as written by [`Computer::to_json`]; none without an ID (no record,
    /// a damaged one).
    pub fn parse(bytes: Option<&[u8]>) -> Option<Computer> {
        bytes.and_then(|b| serde_json::from_slice::<Computer>(b).ok()).filter(|c| !c.id.is_empty())
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// What to write for this record over `stored` (the record as the editor and the
    /// command line, which share it, left it): the larger counters of both.
    pub fn merged(&self, stored: Option<&[u8]>) -> Vec<u8> {
        let mut all = self.clone();
        if let Some(stored) = Computer::parse(stored).filter(|c| c.id == self.id) {
            all.merge(&stored);
        }
        all.to_json()
    }

    /// Where the computer starts to look for a client number: from its random ID, as
    /// the browser has no random source of std.
    pub fn seed(&self) -> u64 {
        self.id.get(..16).and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or_default()
    }

    /// The counter `client` of `project` goes on from (0: none kept).
    pub fn next(&self, project: &str, client: u16) -> u64 {
        self.counters.get(project).and_then(|c| c.get(&client)).copied().unwrap_or(0)
    }

    /// Keeps `next` as the counter of `client` of `project` if it is larger than the one
    /// kept; returns whether it was.
    pub fn keep(&mut self, project: &str, client: u16, next: u64) -> bool {
        if project.is_empty() || next <= self.next(project, client) {
            return false;
        }
        self.counters.entry(project.into()).or_default().insert(client, next);
        true
    }

    /// Takes the larger counters of `other` (the record as another program on this
    /// computer left it).
    pub fn merge(&mut self, other: &Computer) {
        for (project, counters) in &other.counters {
            for (client, next) in counters {
                self.keep(project, *client, *next);
            }
        }
    }

    /// The record in the file `path`, made with a new ID and written there if there is
    /// none yet.
    pub fn load(path: &std::path::Path) -> Result<Computer, String> {
        Computer::load_in(&crate::fsys::Native, path)
    }

    /// [`Computer::load`] on the file system `fs`.
    pub fn load_in(fs: &dyn FileSystem, path: &std::path::Path) -> Result<Computer, String> {
        if let Some(computer) = Computer::parse(fs.read(path).ok().as_deref()) {
            return Ok(computer);
        }
        let computer = Computer::new(random);
        computer.save_in(fs, path)?;
        Ok(computer)
    }

    /// Writes the record to `path` with the larger counters of what the file holds now
    /// (the editor and the command line share it).
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        self.save_in(&crate::fsys::Native, path)
    }

    /// [`Computer::save`] on the file system `fs`.
    pub fn save_in(&self, fs: &dyn FileSystem, path: &std::path::Path) -> Result<(), String> {
        let content = self.merged(fs.read(path).ok().as_deref());
        let fail = |e: std::io::Error| openecraft_i18n::tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e));
        if let Some(dir) = path.parent() {
            fs.create_dir_all(dir).map_err(fail)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs.write(&tmp, &content).and_then(|()| fs.rename(&tmp, path)).map_err(fail)
    }
}

/// A random number (the seed of the hash maps of this process, which differs from map
/// to map).
pub fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// The client number of `computer` in `clients`: the one registered to it, otherwise
/// the first unused number above 0 from `random` on (and none when the table is full).
pub fn choose(clients: &Clients, computer: &str, random: u64) -> Option<u16> {
    if let Some(own) = clients.of_computer(computer) {
        return Some(own.number);
    }
    let start = (random % u64::from(u16::MAX)) as u16 + 1;
    (start..=u16::MAX).chain(1..start).find(|n| clients.get(*n).is_none())
}

impl Project {
    /// Makes this project a working copy of `project` on `computer`: it creates its
    /// objects as the computer's client number (registered in the client table when it
    /// is new) and goes on from the counter the computer kept. A subproject keeps to the
    /// ids reserved for it. Returns whether the number was registered just now.
    pub fn work_as(&mut self, computer: &Computer, project: &str, random: u64) -> bool {
        if self.subprojects.parent.is_some() || computer.id.is_empty() {
            return false;
        }
        let Some(number) = choose(&self.clients, &computer.id, random) else { return false };
        let new = self.clients.get(number).is_none();
        if new {
            self.clients.add(Client { number, name: String::new(), computer: computer.id.clone() });
        }
        if self.client != number {
            self.use_client(number);
        }
        self.id_floor.0 = self.id_floor.0.max(computer.next(project, number));
        new
    }

    /// Keeps the counter of this working copy in `computer`; returns whether it changed.
    pub fn keep_counter(&self, computer: &mut Computer, project: &str) -> bool {
        self.client != 0 && computer.keep(project, self.client, self.next_id.max(self.id_floor.0))
    }
}

/// The record of this computer and how to write it, as the app put it in place.
struct Installed {
    computer: Computer,
    write: Box<dyn Fn(&Computer) + Send>,
}

static THIS: Mutex<Option<Installed>> = Mutex::new(None);

/// Puts the record of this computer in place for [`Project::work_here`] and [`keep_here`];
/// `write` stores it (a file in the settings folder, the browser's storage). Without
/// one (tests, the website) projects stay client 0 as a single project file does.
pub fn install(computer: Computer, write: Box<dyn Fn(&Computer) + Send>) {
    if let Ok(mut this) = THIS.lock() {
        *this = Some(Installed { computer, write });
    }
}

impl Project {
    /// [`Project::work_as`] with the computer put in place by [`install`]: returns
    /// whether the client number was registered just now.
    pub fn work_here(&mut self, project: &str) -> bool {
        let Ok(this) = THIS.lock() else { return false };
        match this.as_ref() {
            Some(i) => self.work_as(&i.computer, project, i.computer.seed()),
            None => false,
        }
    }
}

/// [`Project::keep_counter`] with the computer put in place by [`install`], which is
/// written when the counter changed.
pub fn keep_here(prj: &Project, project: &str) {
    let Ok(mut this) = THIS.lock() else { return };
    if let Some(i) = this.as_mut() {
        if prj.keep_counter(&mut i.computer, project) {
            (i.write)(&i.computer);
        }
    }
}

#[cfg(test)]
mod tests;
