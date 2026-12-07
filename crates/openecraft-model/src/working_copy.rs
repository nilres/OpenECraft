//! Client numbers of working copies (ADR 0001, roadmap 3.28). Copies of a project folder
//! under version control are edited apart and merged later, with no server to hand out
//! client numbers. Each computer takes a number of its own for the project, at random
//! among the unused ones of 1 to [`MAX_NUMBER`], and registers it in the client table
//! (`data/clients/<n>.json`) with an ID made from its computer ID (a random ID it made
//! once) and the project, so that the projects of one computer cannot be linked by it; a
//! reclone on the same computer finds the number there again. Client 0 is the project
//! from before client numbers, a single project file and the project server: a working
//! copy never takes it.
//!
//! The counter of a client starts at 0 and goes on from a record the computer keeps
//! outside git, in its local data folder ([`Computer`], by project and client number), so
//! that no id is given twice, also after a branch switch or a reclone that lost
//! objects never pushed. The record is written before the files that hold new ids; when
//! it cannot be written, neither are they. A run whose record cannot be kept at all (no
//! data folder, a browser without storage) takes an unused number for itself and
//! registers none.
//!
//! The record also keeps the folders each project folder was opened at, by project ID,
//! so that a folder copied by hand is recognised: a copy holds the ID of its original,
//! which is still where it was ([`Computer::place`]). The folder opened first counts as
//! the original. A folder in a git work tree is never told: it cannot be told from a
//! clone, which goes on as the same project, as the client numbers above expect.
//!
//! Two copies that took the same number before either pushed clash: a pull or merge
//! brings in the client file of that number with another computer, or objects of it this
//! copy does not have ([`clash`]). Before the merge the local copy takes a new number and
//! renumbers the objects the merge base does not have, with every reference to them
//! ([`Project::resolve_clash`]); what was pushed keeps its id.
//! shortcut: copies on one computer share its number; two edited at the same time each go on from the counter read when they were opened and can give the same ids, a number per open session is roadmap 3.28 PR 2

use crate::fsys::{FileSystem, Native};
use crate::model::Project;
use crate::objectid::{Client, Clients};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

/// Name of the record file in the local data folder of the apps.
pub const FILE: &str = "computer.json";

/// The highest client number a working copy takes: an id (`client × 2^47 + counter`)
/// stays below 2^53, a number JSON readers such as JavaScript keep exactly.
pub const MAX_NUMBER: u16 = 63;

/// The name of the client of a working copy in the client table.
pub const NAME: &str = "working copy";

/// What a computer keeps of the working copies it edits, outside git.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Computer {
    /// A random ID made once: not a hardware or system ID.
    pub id: String,
    /// The next counter of each client number by project (`store::layout::project_key`).
    pub counters: BTreeMap<String, BTreeMap<u16, u64>>,
    /// The manifests each project folder was opened at by project ID (canonical paths,
    /// the first opened first), for [`Computer::place`]. The record on disk is the one
    /// that counts: a program adds the places it recorded (`added`) and takes out those
    /// it forgot (`forgotten`), a counter it keeps changes none.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<String, Vec<String>>,
    /// The places [`Computer::place`] and [`Computer::accept`] recorded since the record
    /// was last written.
    #[serde(skip)]
    pub added: BTreeMap<String, Vec<String>>,
    /// The places [`Computer::place`] forgot since the record was last written.
    #[serde(skip)]
    pub forgotten: BTreeMap<String, Vec<String>>,
}

/// What a recorded place of a project holds now ([`Computer::place`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Its manifest has the project ID.
    Project,
    /// It is gone (its manifest is not there while its drive or share is) or holds
    /// another project.
    Gone,
    /// It cannot be told (a drive not mounted, a server offline, a file locked or
    /// damaged): it is kept.
    Unknown,
}

/// What opening a project folder tells of its place ([`Computer::place`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Nothing to tell: the place it was opened at before, its first on this computer,
    /// a clone in git or no project folder.
    Known,
    /// The folder moved: none of its earlier places holds the project any more.
    Moved,
    /// Another folder with the same project ID is still there (its manifest): this one
    /// is a copy made by hand.
    Copy { of: String },
}

impl Computer {
    /// A computer with a new random ID.
    pub fn new(mut random: impl FnMut() -> u64) -> Computer {
        Computer { id: format!("{:016x}{:016x}", random(), random()), ..Default::default() }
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
    /// command line, which share it, left it): the larger counters of both and the
    /// places of both, without those forgotten here.
    pub fn merged(&self, stored: Option<&[u8]>) -> Vec<u8> {
        let mut all = self.clone();
        if let Some(stored) = Computer::parse(stored).filter(|c| c.id == self.id) {
            all.merge(&stored);
        }
        all.to_json()
    }

    /// Where the computer starts to look for a client number in `project`: from its ID
    /// in the project ([`Computer::id_in`]), as the browser has no random source of std.
    /// Each project starts elsewhere, so that two computers that meet in one project do
    /// not meet in every other one too.
    pub fn seed(&self, project: &str) -> u64 {
        seed_of(&self.id_in(project))
    }

    /// The ID this computer registers its number with in `project`: made from its own ID
    /// and the project, so that projects and archives of one computer do not share it.
    pub fn id_in(&self, project: &str) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(format!("{}\n{project}", self.id)).iter().take(16).map(|b| format!("{b:02x}")).collect()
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
    /// computer left it) and its places, with the places this record added or forgot
    /// since it was last written.
    pub fn merge(&mut self, other: &Computer) {
        for (project, counters) in &other.counters {
            for (client, next) in counters {
                self.keep(project, *client, *next);
            }
        }
        self.folders = other.folders.clone();
        for (id, places) in &self.added {
            let known = self.folders.entry(id.clone()).or_default();
            for place in places {
                if !known.contains(place) {
                    known.push(place.clone());
                }
            }
        }
        for (id, places) in &self.forgotten {
            if let Some(known) = self.folders.get_mut(id) {
                known.retain(|p| !places.contains(p));
            }
        }
        self.folders.retain(|_, known| !known.is_empty());
    }

    /// Records the project folder with the ID `id` as opened at `at` (its manifest) and
    /// tells what that place is. `held` tells what a recorded place holds now, `same`
    /// whether a recorded place is the folder at `at` under another spelling.
    /// - A place that is gone (`Held::Gone`) is forgotten, and `at` is where the project
    ///   moved, also beside a copy that was kept.
    /// - Otherwise `at` is a copy when another place still holds the project, unless it
    ///   is that place under another spelling (recorded beside it) or a `clone` in git,
    ///   which goes on as the same project. A copy is not recorded, so that it is told
    ///   again until it gets an ID of its own or is kept ([`Computer::accept`]).
    /// - A place that cannot be told (`Held::Unknown`) is kept; when no other place says
    ///   more, `at` is not recorded either, so that it is told once the place is back.
    pub fn place(&mut self, id: &str, at: &str, clone: bool, held: impl Fn(&str) -> Held, same: impl Fn(&str) -> bool) -> Place {
        if id.is_empty() {
            return Place::Known;
        }
        let known = self.folders.get(id).cloned().unwrap_or_default();
        if known.iter().any(|p| p == at) {
            return Place::Known;
        }
        let (mut holding, mut gone, mut unknown) = (Vec::new(), Vec::new(), false);
        for p in known {
            match held(&p) {
                Held::Project => holding.push(p),
                Held::Gone => gone.push(p),
                Held::Unknown => unknown = true,
            }
        }
        for p in &gone {
            self.forget(id, p);
        }
        let place = if clone {
            Place::Known
        } else if !gone.is_empty() {
            Place::Moved
        } else if holding.iter().any(|p| same(p)) {
            Place::Known
        } else if let Some(of) = holding.into_iter().next() {
            return Place::Copy { of };
        } else if unknown {
            return Place::Known;
        } else {
            Place::Known
        };
        self.accept(id, at);
        place
    }

    /// Keeps the copy at `at` as a place of the project `id`: it is no longer told.
    pub fn accept(&mut self, id: &str, at: &str) {
        if id.is_empty() {
            return;
        }
        if let Some(gone) = self.forgotten.get_mut(id) {
            gone.retain(|p| p != at);
        }
        for list in [self.folders.entry(id.into()).or_default(), self.added.entry(id.into()).or_default()] {
            if !list.iter().any(|p| p == at) {
                list.push(at.into());
            }
        }
    }

    fn forget(&mut self, id: &str, at: &str) {
        for list in [self.folders.get_mut(id), self.added.get_mut(id)].into_iter().flatten() {
            list.retain(|p| p != at);
        }
        let gone = self.forgotten.entry(id.into()).or_default();
        if !gone.iter().any(|p| p == at) {
            gone.push(at.into());
        }
    }

    /// The record in the file `path`, made with a new ID and written there if there is
    /// none yet. A damaged record is kept beside (`.damaged`) and replaced; a file that
    /// cannot be read is an error and stays as it is.
    pub fn load(path: &Path) -> Result<Computer, String> {
        let _lock = lock(path)?;
        match Native.read(path) {
            Ok(bytes) => match Computer::parse(Some(&bytes)) {
                Some(computer) => return Ok(computer),
                None => {
                    let _ = Native.rename(path, &path.with_extension("json.damaged"));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(openecraft_i18n::tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
        }
        let computer = Computer::new(random);
        computer.write(path)?;
        Ok(computer)
    }

    /// Writes the record to `path` with the larger counters of what the file holds now
    /// (the editor and the command line share it).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let _lock = lock(path)?;
        self.write(path)
    }

    /// [`Computer::save`] with the lock taken.
    fn write(&self, path: &Path) -> Result<(), String> {
        let stored = match Native.read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(openecraft_i18n::tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
        };
        let content = self.merged(stored.as_deref());
        // A temporary file of this process: another one writing at the same time has its own.
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        Native.write(&tmp, &content).and_then(|()| Native.rename(&tmp, path)).map_err(|e| cannot_write(path, &e))
    }
}

/// [`Computer::seed`] of the ID a computer has in a project.
fn seed_of(own: &str) -> u64 {
    own.get(..16).and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or_default()
}

fn cannot_write(path: &Path, e: &std::io::Error) -> String {
    openecraft_i18n::tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(e))
}

/// Holds the lock of the record at `path` while it lives: the programs of a computer
/// read, merge and write it one after the other.
fn lock(path: &Path) -> Result<Box<dyn Send>, String> {
    let file = path.with_extension("json.lock");
    if let Some(dir) = path.parent() {
        Native.create_dir_all(dir).map_err(|e| cannot_write(&file, &e))?;
    }
    Native.hold(&file).map_err(|e| cannot_write(&file, &e))
}

/// A random number (the seed of the hash maps of this process, which differs from map
/// to map).
pub fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// The client number of `computer` (its ID in the project, [`Computer::id_in`]) in
/// `clients`: the one registered to it, otherwise the first unused number of 1 to
/// [`MAX_NUMBER`] from `random` on (and none when all are taken).
pub fn choose(clients: &Clients, computer: &str, random: u64) -> Option<u16> {
    if let Some(own) = clients.of_computer(computer) {
        return Some(own.number);
    }
    let start = (random % u64::from(MAX_NUMBER)) as u16 + 1;
    (start..=MAX_NUMBER).chain(1..start).find(|n| clients.get(*n).is_none())
}

/// What makes a project a working copy: its client number, the client table with its
/// registration and the counter it goes on from ([`Project::working_copy`]).
#[derive(Clone, Debug)]
pub struct WorkingCopy {
    client: u16,
    clients: Clients,
    floor: u64,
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
        let own = computer.id_in(project);
        let Some(number) = choose(&self.clients, &own, random) else { return false };
        let new = self.clients.get(number).is_none();
        if new {
            self.clients.add(Client { number, name: NAME.into(), computer: own });
        }
        self.count_as(number, computer.next(project, number));
        new
    }

    /// Like [`Project::work_as`] for a run whose record cannot be kept: an unused number
    /// for this run alone, registered nowhere, so that runs that keep nothing do not
    /// fill the client table.
    pub fn work_for_run(&mut self, computer: &Computer, project: &str, random: u64) {
        if self.subprojects.parent.is_some() {
            return;
        }
        if let Some(number) = choose(&self.clients, "", random) {
            self.count_as(number, computer.next(project, number));
        }
    }

    fn count_as(&mut self, number: u16, next: u64) {
        if self.client != number {
            self.use_client(number);
        }
        self.id_floor.0 = self.id_floor.0.max(next);
    }

    /// Keeps the counter of this working copy in `computer`; returns whether it changed.
    pub fn keep_counter(&self, computer: &mut Computer, project: &str) -> bool {
        self.client != 0 && computer.keep(project, self.client, self.next_id.max(self.id_floor.0))
    }

    /// This project as it starts a project folder of its own (Save as, a copy into a new
    /// folder): client 0 with the counter of its client-0 ids, as a new project, so that
    /// neither the client number nor the counter of the working copy it was goes on
    /// under the new project ID.
    pub fn as_new_project(&self) -> std::borrow::Cow<'_, Project> {
        if self.client == 0 {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut prj = self.clone();
        prj.use_client(0);
        std::borrow::Cow::Owned(prj)
    }

    /// The working copy this project is, for [`Project::go_on_as`].
    pub fn working_copy(&self) -> WorkingCopy {
        WorkingCopy { client: self.client, clients: self.clients.clone(), floor: self.next_id.max(self.id_floor.0) }
    }

    /// Goes on as the working copy `copy` (a command replaced the whole project, the undo
    /// steps of a project that just became one): its client number, the numbers it knew
    /// taken (a number taken is never given back) and after the ids it gave.
    pub fn go_on_as(&mut self, copy: &WorkingCopy) {
        for c in &copy.clients.0 {
            if self.clients.get(c.number).is_none() {
                self.clients.add(c.clone());
            }
        }
        if self.client != copy.client {
            self.use_client(copy.client);
        }
        self.id_floor.0 = self.id_floor.0.max(copy.floor);
    }
}

/// The client number of this working copy (`ours`) when the other side of a pull or merge
/// (`theirs`) clashes with it: there the number is registered to another computer than
/// `own` (this computer's ID in the project, [`Computer::id_in`]), or, not registered to
/// this computer, it holds objects of the number that this copy does not have.
pub fn clash(ours: &Project, theirs: &Project, own: &str) -> Option<u16> {
    let number = ours.client;
    if number == 0 || ours.subprojects.parent.is_some() {
        return None;
    }
    match theirs.clients.get(number) {
        Some(c) if c.computer == own && !own.is_empty() => None,
        Some(_) => Some(number),
        None => {
            let have = ids_of(&ours.to_json(), Some(number));
            ids_of(&theirs.to_json(), Some(number)).iter().any(|id| !have.contains(id)).then_some(number)
        }
    }
}

/// What [`Project::resolve_clash`] did: the client number given up, the one taken and the
/// objects renumbered (old id to new id).
#[derive(Clone, Debug, PartialEq)]
pub struct Renumbered {
    pub from: u16,
    pub to: u16,
    pub ids: BTreeMap<u64, u64>,
}

/// The lowest id of a client other than 0: smaller numbers are no ids of working copies
/// and stay as they are when ids are looked for in the JSON of a project.
const FIRST_ID: u64 = 1 << crate::objectid::CLIENT_SHIFT;

/// The ids of clients other than 0 in the JSON of a project (of `client` alone when
/// given): every whole number at or above 2^47 and every text or key that writes one
/// in decimal. No coordinate, count or name of a project comes near that size.
fn ids_of(json: &str, client: Option<u16>) -> BTreeSet<u64> {
    fn walk(v: &serde_json::Value, found: &mut BTreeSet<u64>) {
        use serde_json::Value;
        match v {
            Value::Number(n) => found.extend(n.as_u64()),
            Value::String(s) => found.extend(decimal(s)),
            Value::Array(list) => list.iter().for_each(|x| walk(x, found)),
            Value::Object(map) => map.iter().for_each(|(k, x)| {
                found.extend(decimal(k));
                walk(x, found);
            }),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(json) {
        walk(&value, &mut found);
    }
    found.retain(|id| *id >= FIRST_ID && *id < 1 << 63 && client.is_none_or(|c| crate::objectid::client_of(*id) == c));
    found
}

/// The number a text writes in decimal, exactly (no sign, no leading zero).
fn decimal(text: &str) -> Option<u64> {
    let n = text.parse::<u64>().ok()?;
    (n.to_string() == text).then_some(n)
}

/// `json` with the ids of `map` replaced, where [`ids_of`] finds them.
fn renumbered(json: &str, map: &BTreeMap<u64, u64>) -> Result<String, String> {
    fn walk(v: &mut serde_json::Value, map: &BTreeMap<u64, u64>) {
        use serde_json::Value;
        match v {
            Value::Number(n) => {
                if let Some(new) = n.as_u64().and_then(|id| map.get(&id)) {
                    *v = Value::from(*new);
                }
            }
            Value::String(s) => {
                if let Some(new) = decimal(s).and_then(|id| map.get(&id)) {
                    *s = new.to_string();
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|x| walk(x, map)),
            Value::Object(fields) => {
                let old = std::mem::take(fields);
                for (k, mut x) in old {
                    walk(&mut x, map);
                    let k = decimal(&k).and_then(|id| map.get(&id)).map_or(k, |new| new.to_string());
                    fields.insert(k, x);
                }
            }
            _ => {}
        }
    }
    let mut value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    walk(&mut value, map);
    serde_json::to_string(&value).map_err(|e| e.to_string())
}

impl Project {
    /// Resolves a clash of this working copy on `computer` with `theirs`, the other side of
    /// a pull or merge of `project`, before the merge ([`clash`]): the copy takes a number
    /// that neither side uses, registered to the computer in place of the old one, and its
    /// objects of the old number that `base` (the common ancestor; none: nothing is shared)
    /// does not have get ids of the new one, with every reference to them. None without a
    /// clash, or when no number is left.
    pub fn resolve_clash(&mut self, theirs: &Project, base: Option<&Project>, computer: &Computer, project: &str) -> Option<Renumbered> {
        let counters = computer.counters.get(project).cloned().unwrap_or_default();
        self.resolve_clash_as(theirs, base, &computer.id_in(project), &counters)
    }

    /// [`Project::resolve_clash`] by the computer's ID in the project (`own`) and the
    /// counters it kept for the project by client number.
    pub fn resolve_clash_as(&mut self, theirs: &Project, base: Option<&Project>, own: &str, counters: &BTreeMap<u16, u64>) -> Option<Renumbered> {
        let from = clash(self, theirs, own)?;
        let json = self.to_json();
        let theirs_json = theirs.to_json();
        let mut taken = self.clients.clone();
        for c in &theirs.clients.0 {
            taken.add(c.clone());
        }
        for id in ids_of(&json, None).into_iter().chain(ids_of(&theirs_json, None)) {
            let number = crate::objectid::client_of(id);
            if taken.get(number).is_none() {
                taken.add(Client { number, ..Default::default() });
            }
        }
        let to = choose(&taken, "", seed_of(own).rotate_left(17))?;
        let pushed = base.map(|b| ids_of(&b.to_json(), Some(from))).unwrap_or_default();
        let start = counters.get(&to).copied().unwrap_or(0);
        let ids: BTreeMap<u64, u64> = ids_of(&json, Some(from)).into_iter().filter(|id| !pushed.contains(id)).zip(start..).map(|(old, counter)| (old, crate::objectid::make(to, counter))).collect();
        let mut prj = Project::from_json(&renumbered(&json, &ids).ok()?).ok()?;
        let mut clients = self.clients.clone();
        clients.0.retain(|c| !(c.number == from && (c.computer == own || c.computer.is_empty())));
        clients.add(Client { number: to, name: NAME.into(), computer: own.into() });
        prj.clients = clients;
        prj.use_client(to);
        prj.id_floor.0 = start + ids.len() as u64;
        *self = prj;
        Some(Renumbered { from, to, ids })
    }
}

/// Reads and writes the record of this computer (a file in the local data folder, the
/// browser's storage).
pub struct Store {
    pub read: Box<dyn Fn() -> Option<Vec<u8>> + Send>,
    pub write: Box<WriteRecord>,
}

/// Writes the record; an error names why it could not.
pub type WriteRecord = dyn Fn(&Computer) -> Result<(), String> + Send;

/// The record of this computer and where it is kept, as the app put it in place.
pub struct Installed {
    computer: Computer,
    /// None: the record is kept for this run alone.
    store: Option<Store>,
    /// The last write failed: the next keep writes again.
    unsaved: bool,
}

impl Installed {
    pub fn new(computer: Computer, store: Option<Store>) -> Installed {
        Installed { computer, store, unsaved: false }
    }

    /// The record as this program holds it.
    pub fn computer(&self) -> &Computer {
        &self.computer
    }

    /// [`Project::keep_counter`]; the record is written when the counter changed or the
    /// last write failed. An error means the files with the new ids must not be written.
    pub fn keep(&mut self, prj: &Project, project: &str) -> Result<(), String> {
        let grown = prj.keep_counter(&mut self.computer, project);
        if grown || self.unsaved {
            self.write()?;
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), String> {
        let Some(store) = &self.store else { return Ok(()) };
        let written = (store.write)(&self.computer);
        self.unsaved = written.is_err();
        if written.is_ok() {
            self.computer.added.clear();
            self.computer.forgotten.clear();
        }
        written
    }

    /// [`Computer::place`] on the record read again first (another program of the
    /// computer may have recorded places since); written when it changed.
    pub fn place(&mut self, id: &str, at: &str, clone: bool, held: impl Fn(&str) -> Held, same: impl Fn(&str) -> bool) -> Place {
        self.reread_places();
        let before = (self.computer.folders.get(id).cloned(), self.computer.forgotten.get(id).cloned());
        let place = self.computer.place(id, at, clone, held, same);
        if (self.computer.folders.get(id).cloned(), self.computer.forgotten.get(id).cloned()) != before {
            // The places are no ids: a record that cannot be written is tried again with the next counter.
            let _ = self.write();
        }
        place
    }

    /// [`Computer::accept`] on the record read again first; written when it changed.
    pub fn accept(&mut self, id: &str, at: &str) {
        self.reread_places();
        let before = self.computer.folders.get(id).cloned();
        self.computer.accept(id, at);
        if self.computer.folders.get(id) != before.as_ref() {
            let _ = self.write();
        }
    }

    /// Joins the places of the record as another program of the computer left it.
    fn reread_places(&mut self) {
        let Some(store) = &self.store else { return };
        if let Some(stored) = Computer::parse((store.read)().as_deref()).filter(|c| c.id == self.computer.id) {
            self.computer.merge(&stored);
        }
    }
}

static THIS: Mutex<Option<Installed>> = Mutex::new(None);

/// Puts the record of this computer in place for [`Project::work_here`] and
/// [`keep_here`]; `store` reads and writes it (none: kept for this run alone). Without
/// one (tests, the website) projects stay client 0 as a single project file does.
pub fn install(computer: Computer, store: Option<Store>) {
    if let Ok(mut this) = THIS.lock() {
        *this = Some(Installed::new(computer, store));
    }
}

/// Puts the record in the file `path` in place, the file the editor and the command line
/// share. Without a file that can be read and written, a record of this run alone is put
/// in place: the error says why (none without a folder).
pub fn install_file(path: Option<std::path::PathBuf>) -> Result<(), String> {
    let loaded = path.as_deref().map(Computer::load);
    match (path, loaded) {
        (Some(path), Some(Ok(computer))) => {
            let read = path.clone();
            install(computer, Some(Store { read: Box::new(move || Native.read(&read).ok()), write: Box::new(move |c| c.save(&path)) }));
            Ok(())
        }
        (_, loaded) => {
            install(Computer::new(random), None);
            loaded.transpose().map(|_| ())
        }
    }
}

impl Project {
    /// [`Project::work_as`] with the record `record`, read again first: another program
    /// of the computer may have gone on since. A record of this run alone registers
    /// nothing. Returns whether the client number was registered just now.
    pub fn work_with(&mut self, record: &mut Installed, project: &str) -> bool {
        let random = record.computer.seed(project);
        let Some(store) = &record.store else {
            self.work_for_run(&record.computer, project, random);
            return false;
        };
        if let Some(stored) = Computer::parse((store.read)().as_deref()).filter(|c| c.id == record.computer.id) {
            record.computer.merge(&stored);
        }
        self.work_as(&record.computer, project, random)
    }

    /// [`Project::work_with`] the record put in place by [`install`].
    pub fn work_here(&mut self, project: &str) -> bool {
        let Ok(mut this) = THIS.lock() else { return false };
        this.as_mut().is_some_and(|i| self.work_with(i, project))
    }
}

/// Runs `f` on the record put in place by [`install`]; none without one.
pub fn with_installed<R>(f: impl FnOnce(&mut Installed) -> R) -> Option<R> {
    let mut this = THIS.lock().ok()?;
    this.as_mut().map(f)
}

/// [`Project::keep_counter`] with the computer put in place by [`install`], which is
/// written when the counter changed: an error means the files with the new ids must not
/// be written.
pub fn keep_here(prj: &Project, project: &str) -> Result<(), String> {
    let Ok(mut this) = THIS.lock() else { return Ok(()) };
    match this.as_mut() {
        Some(i) => i.keep(prj, project),
        None => Ok(()),
    }
}
