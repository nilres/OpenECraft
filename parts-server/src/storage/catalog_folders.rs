//! The parts and catalogs of the server as parts folders, as everywhere else (plan 3.10,
//! decision 12, #1071): one folder per catalog below the folder of the parts (`<parts>/abb/`,
//! `<parts>/_/` for the parts of no catalog), each with its `catalog.json` and one part file per
//! part (`store::parts_folder`). [`FolderBackend`] keeps them and only indexes them: the search
//! fields of every part are kept in memory and in `.cache/` of each folder (`parts_index`), so the
//! server starts without reading the part files whose stamps hold. The database of the other
//! backend keeps what is no part data: accounts, history, files, favorites, libraries,
//! submissions, notes and the revision.
//!
//! An existing database with parts is copied into parts folders once ([`attach`]): every part is
//! written, read back and compared before the server uses the folders. The parts stay in the
//! database (so an older server still finds them; a part deleted or removed later is deleted
//! there too); a copy that fails leaves the server on the database and logs why.

use super::{model_flags, search_text, slim, Backend, Change, Compaction, Snapshot, StoredFile, Trimmed, HistoryLimit, HAS_3D};
use crate::auth::{sha256_hex, Account};
use openecraft_core::fsys::{FileSystem, Native};
use openecraft_core::storage::part_file;
use openecraft_core::storage::stamps::{self, Stamp};
use openecraft_core::store::parts_folder::{self, CATALOG, PARTS};
use openecraft_core::store::parts_index::{self, open_index_gone, Beside};
use openecraft_parts::portal::{brief, content, Catalog, ChangeKind, Submission};
use openecraft_parts::Part;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

/// The file that makes a folder the parts of a server: written last, after the folders were
/// made (or copied from the database and compared).
pub const MARKER: &str = "parts-server.json";
/// The folder of the parts of no catalog.
const NO_CATALOG: &str = "_";
/// The file system of the folders.
const FS: &Native = &Native;

/// What [`MARKER`] holds.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Marker {
    format: String,
    /// The revision of the database the parts were copied from; 0 for a new server.
    revision: u64,
    /// The parts copied.
    parts: usize,
}

/// The `catalog.json` of a folder, as a bundled catalog has it.
#[derive(Serialize, Deserialize)]
struct CatalogFile {
    catalog: Catalog,
    #[serde(default)]
    part_links: Vec<serde_json::Value>,
}

/// What the index keeps of a part file: the part reduced to what a search, a list and the
/// dashboard read ([`lite`]) and its models ([`model_flags`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Indexed {
    stamp: Stamp,
    part: Part,
    models: u8,
    /// Its 3D model is a file beside the part file.
    #[serde(default)]
    mesh: bool,
    /// Made from the file in this refresh: its content differs from the one indexed before.
    #[serde(skip)]
    fresh: bool,
}

impl parts_index::Indexed for Indexed {
    const FILE: &'static str = "parts-server-index.json";
    const FORMAT: &'static str = "openecraft.parts-server-index";
    const VERSION: u32 = 1;

    fn of(part: &Part, stamp: Stamp, beside: &Beside) -> Indexed {
        // The 3D model is a file beside the part file.
        let mesh = has_mesh(beside);
        let models = model_flags(part) | if mesh { HAS_3D } else { 0 };
        Indexed { stamp, part: lite(part), models, mesh, fresh: true }
    }

    fn beside(&mut self, beside: &Beside) {
        let mesh = has_mesh(beside);
        if mesh != self.mesh {
            self.mesh = mesh;
            self.models = if mesh { self.models | HAS_3D } else { self.models & !HAS_3D };
        }
    }

    fn stamp(&self) -> &Stamp {
        &self.stamp
    }

    fn set_stamp(&mut self, stamp: Stamp) {
        self.stamp = stamp;
    }
}

/// Whether the 3D model of the part file `beside.rel` is a file beside it.
fn has_mesh(beside: &Beside) -> bool {
    beside.rel.strip_suffix(".json").is_some_and(|stem| beside.has(&format!("{stem}.mesh.json")))
}

/// What the index keeps of a part: the fields of [`slim`] and those the dashboard and the yes/no
/// filters count (`super::extra`).
fn lite(p: &Part) -> Part {
    Part { attachments: p.attachments.clone(), links: p.links.clone(), datasheet: p.datasheet.clone(), eplan_macro: p.eplan_macro.clone(), ..slim(p) }
}

/// A part of the folders as the index knows it.
#[derive(Clone, Debug)]
struct Loc {
    /// The parts folder (its name below the folder of the parts).
    folder: String,
    /// The part file in it (`parts/SIE/3RT2015-1BB41.json`).
    rel: String,
    /// The hash of the part file as the server last read or wrote it.
    hash: String,
    part: Part,
    models: u8,
}

/// A part file that another program added, changed or removed ([`FolderBackend::refresh`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    pub number: String,
    /// The server knew the part before.
    pub known: bool,
    /// The part now; none when its file is gone.
    pub part: Option<Part>,
}

/// The parts folder of a catalog id: the id in lower case where it is a plain name, otherwise
/// what of it is plain with a hash of the id.
pub fn folder_of(catalog: &str) -> String {
    let id = catalog.trim().to_lowercase();
    if id.is_empty() {
        return NO_CATALOG.into();
    }
    let plain = id.len() <= 64 && id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let reserved = ["con", "prn", "aux", "nul"].contains(&id.as_str()) || ((id.starts_with("com") || id.starts_with("lpt")) && id.len() == 4);
    if plain && !reserved {
        return id;
    }
    let kept: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).take(40).collect();
    format!("{kept}~{}", &sha256_hex(id.as_bytes())[..8])
}

fn other(e: impl ToString) -> io::Error {
    io::Error::other(e.to_string())
}

/// The parts and catalogs in parts folders below `dir`, the rest in `inner`.
pub struct FolderBackend {
    inner: Box<dyn Backend>,
    dir: PathBuf,
    parts: HashMap<String, Loc>,
    /// The numbers by their lower case.
    lower: HashMap<String, Vec<String>>,
    /// The parts whose files changed while the server was stopped, which the next
    /// [`FolderBackend::refresh`] compares with their history; true where the index of their
    /// folder was built anew (every file of it read anew).
    pending: HashMap<String, bool>,
    /// The numbers of the part files removed while the server was stopped (in the index of
    /// their folder, no longer on disk), which the next refresh gives a `Deleted` entry.
    gone: Vec<String>,
    /// The catalogs by their folder.
    catalogs: BTreeMap<String, Catalog>,
}

impl FolderBackend {
    /// Opens the parts folders below `dir` (made a server's by [`MARKER`]), bringing their
    /// indexes up to date.
    pub fn open(inner: Box<dyn Backend>, dir: &Path) -> io::Result<FolderBackend> {
        let (parts, catalogs, pending, gone) = scan(dir)?;
        let mut backend = FolderBackend { inner, dir: dir.to_path_buf(), parts, lower: HashMap::new(), pending: pending.into_iter().collect(), gone, catalogs };
        backend.relist();
        Ok(backend)
    }

    /// Lists the numbers by their lower case again.
    fn relist(&mut self) {
        self.lower.clear();
        for n in self.parts.keys() {
            self.lower.entry(n.to_lowercase()).or_default().push(n.clone());
        }
    }

    /// The part of a known file, read whole.
    fn read(&self, loc: &Loc) -> Option<Part> {
        // The licence of the catalog is not given to the part: the file holds the part as stored.
        let part = parts_folder::read_part(FS, &self.dir.join(&loc.folder), &loc.rel, "");
        if part.is_none() {
            log::warn!("part file {}/{} cannot be read", loc.folder, loc.rel);
        }
        part
    }

    /// Reads the folders again: the part files another program added, changed or removed since
    /// the server last wrote them, and the catalogs. A file whose part is the one of the newest
    /// history entry of its number is the server's own (written before a stop).
    pub fn refresh(&mut self) -> io::Result<Vec<Outside>> {
        // A file read anew now is one the server wrote since it opened, or another program
        // changed: the hash the server noted tells them apart.
        let (parts, catalogs, _, mut gone) = scan(&self.dir)?;
        gone.append(&mut self.gone);
        let pending = std::mem::take(&mut self.pending);
        let mut out = Vec::new();
        let mut unknown = 0;
        for (number, loc) in &parts {
            let old = self.parts.get(number);
            if old.is_some_and(|old| old.hash == loc.hash && old.folder == loc.folder) && !pending.contains_key(number) {
                continue;
            }
            let part = parts_folder::read_part(FS, &self.dir.join(&loc.folder), &loc.rel, "");
            // The part as the server last stored it, none when it was deleted or never stored.
            let last = self.inner.history(number)?.into_iter().next().filter(|s| !matches!(s.entry.change, ChangeKind::Deleted | ChangeKind::Removed)).and_then(|s| s.part);
            if part.as_ref().zip(last.as_ref()).is_some_and(|(p, l)| content(p) == content(l)) {
                continue;
            }
            // A part without history in a folder whose index was built anew (deleted, or of
            // another version) may be one the server stored without history (the example
            // catalog of a new server): no change can be told there.
            if last.is_none() && pending.get(number) == Some(&true) {
                unknown += 1;
                continue;
            }
            out.push(Outside { number: number.clone(), known: last.is_some() || old.is_some_and(|_| !pending.contains_key(number)), part });
        }
        if unknown > 0 {
            log::info!("{unknown} parts without history in parts folders whose index was built anew: taken as they are");
        }
        for number in self.parts.keys().filter(|n| !parts.contains_key(*n)) {
            out.push(Outside { number: number.clone(), known: true, part: None });
        }
        // Removed while the server was stopped: a part the history still holds (not one the server
        // deleted itself, nor one it moved to another folder).
        gone.sort();
        gone.dedup();
        for number in gone.into_iter().filter(|n| !parts.contains_key(n) && !self.parts.contains_key(n)) {
            let last = self.inner.history(&number)?.into_iter().next();
            if last.is_some_and(|s| !matches!(s.entry.change, ChangeKind::Deleted | ChangeKind::Removed)) {
                out.push(Outside { number, known: true, part: None });
            }
        }
        out.sort_by(|a, b| a.number.cmp(&b.number));
        self.parts = parts;
        self.catalogs = catalogs;
        self.relist();
        Ok(out)
    }

    /// Writes the parts and catalogs of a change into their folders.
    fn write(&mut self, parts: &[Part], deleted: &[String], catalogs: &[Catalog], deleted_catalogs: &[String]) -> io::Result<()> {
        let mut changed: BTreeMap<String, Vec<Part>> = BTreeMap::new();
        let mut removed: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in parts {
            let folder = folder_of(&p.catalog);
            if let Some(old) = self.parts.get(&p.number).filter(|old| old.folder != folder) {
                removed.entry(old.folder.clone()).or_default().push(p.number.clone());
            }
            changed.entry(folder).or_default().push(p.clone());
        }
        for number in deleted {
            if let Some(old) = self.parts.get(number) {
                removed.entry(old.folder.clone()).or_default().push(number.clone());
            }
        }
        let folders: Vec<String> = changed.keys().chain(removed.keys()).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for folder in folders {
            let mine = changed.get(&folder).map(Vec::as_slice).unwrap_or_default();
            let gone = removed.get(&folder).map(Vec::as_slice).unwrap_or_default();
            let synced = parts_folder::update(FS, &self.dir.join(&folder), mine, mine, gone).map_err(other)?;
            for number in &synced.skipped {
                log::warn!("the picture of part {number} is no base64: left out of its parts folder");
            }
        }
        for numbers in removed.values() {
            for n in numbers {
                self.parts.remove(n);
                let key = n.to_lowercase();
                if let Some(list) = self.lower.get_mut(&key) {
                    list.retain(|x| x != n);
                    if list.is_empty() {
                        self.lower.remove(&key);
                    }
                }
            }
        }
        for (folder, mine) in changed {
            for p in mine {
                let rel = format!("{PARTS}/{}.json", part_file::stem(&p.number));
                let hash = FS.read(&self.dir.join(&folder).join(&rel)).map(|bytes| stamps::hash(&bytes)).unwrap_or_default();
                let list = self.lower.entry(p.number.to_lowercase()).or_default();
                if !list.contains(&p.number) {
                    list.push(p.number.clone());
                }
                self.parts.insert(p.number.clone(), Loc { models: model_flags(&p), part: lite(&p), folder: folder.clone(), rel, hash });
            }
        }
        for c in catalogs {
            let folder = folder_of(&c.id);
            let file = CatalogFile { catalog: Catalog { parts: 0, ..c.clone() }, part_links: Vec::new() };
            let path = self.dir.join(&folder).join(CATALOG);
            FS.create_dir_all(&self.dir.join(&folder))?;
            FS.write_atomic(&path, &serde_json::to_vec_pretty(&file).map_err(other)?)?;
            self.catalogs.insert(folder, file.catalog);
        }
        for id in deleted_catalogs {
            let folder = folder_of(id);
            let path = self.dir.join(&folder).join(CATALOG);
            if FS.is_file(&path) {
                FS.remove_file(&path)?;
            }
            self.catalogs.remove(&folder);
        }
        Ok(())
    }
}

/// The parts and catalogs of the folders below `dir`, their indexes brought up to date. A number
/// in two files is taken from the first folder (by name) and logged.
/// Also gives the numbers of the files read anew (their content is not the one indexed before),
/// with whether the index of their folder was built anew.
/// And the numbers of the files gone since their index was written.
type Scanned = (HashMap<String, Loc>, BTreeMap<String, Catalog>, Vec<(String, bool)>, Vec<String>);

fn scan(dir: &Path) -> io::Result<Scanned> {
    let mut parts: HashMap<String, Loc> = HashMap::new();
    let mut fresh = Vec::new();
    let mut gone = Vec::new();
    let mut catalogs = BTreeMap::new();
    let mut folders: Vec<_> = FS.list(dir)?.into_iter().filter(|e| e.stat.is_dir && !e.name.starts_with('.')).collect();
    folders.sort_by(|a, b| a.name.cmp(&b.name));
    for folder in folders {
        let path = &folder.path;
        match FS.read(&path.join(CATALOG)).map(|bytes| serde_json::from_slice::<CatalogFile>(&bytes)) {
            Ok(Ok(file)) => {
                catalogs.insert(folder.name.clone(), file.catalog);
            }
            Ok(Err(e)) => log::warn!("{}: {e}", path.join(CATALOG).display()),
            Err(_) => {}
        }
        let (index, refresh, removed) = open_index_gone::<Indexed>(FS, path, &format!("{PARTS}/")).ok_or_else(|| other(format!("the index of {} cannot be written", path.display())))?;
        gone.extend(removed.into_iter().map(|entry| entry.part.number));
        for (rel, entry) in index {
            let number = entry.part.number.clone();
            if let Some(first) = parts.get(&number) {
                log::warn!("part {number} is in {}/{} and in {}/{rel}: the first is served", first.folder, first.rel, folder.name);
                continue;
            }
            if entry.fresh {
                fresh.push((number.clone(), refresh.rebuilt));
            }
            parts.insert(number, Loc { folder: folder.name.clone(), rel, hash: entry.stamp.hash, part: entry.part, models: entry.models });
        }
    }
    Ok((parts, catalogs, fresh, gone))
}

/// The backend of a server with the parts folders below `dir`: the folders of a server that has
/// them ([`MARKER`]); new ones for a database without parts; otherwise the parts of the database
/// are copied into them first ([`copy`]). A copy that fails is logged, and the server stays on the
/// database. Fails only when the folders of a server cannot be opened.
pub fn attach(inner: Box<dyn Backend>, dir: &Path) -> io::Result<Box<dyn Backend>> {
    if dir.join(MARKER).is_file() {
        return Ok(Box::new(FolderBackend::open(inner, dir)?));
    }
    if inner.revision() == 0 || inner.count()? == 0 {
        FS.create_dir_all(dir)?;
        write_marker(dir, &Marker { format: MARKER_FORMAT.into(), revision: inner.revision(), parts: 0 })?;
        log::info!("parts kept as parts folders in {}", dir.display());
        return Ok(Box::new(FolderBackend::open(inner, dir)?));
    }
    let started = std::time::Instant::now();
    match copy(inner.as_ref(), dir) {
        Ok(n) => {
            log::info!("{n} parts of the database copied into parts folders in {} ({:.1} s); the database keeps them as they were", dir.display(), started.elapsed().as_secs_f64());
            Ok(Box::new(FolderBackend::open(inner, dir)?))
        }
        Err(e) => {
            log::error!("the parts stay in the database, not moved into parts folders in {}: {e}", dir.display());
            Ok(inner)
        }
    }
}

const MARKER_FORMAT: &str = "openecraft.parts-server";

fn write_marker(dir: &Path, marker: &Marker) -> io::Result<()> {
    FS.write_atomic(&dir.join(MARKER), &serde_json::to_vec_pretty(marker).map_err(other)?)
}

/// Parts read from the database at once while they are copied.
const COPY_BATCH: usize = 500;

/// Copies the parts and catalogs of `from` into parts folders below `dir`: written into a folder
/// beside it, every part read back and compared, then the folder moved to `dir` and [`MARKER`]
/// written. `dir` must not exist or be empty. Returns the number of parts.
pub fn copy(from: &dyn Backend, dir: &Path) -> Result<usize, String> {
    if FS.list(dir).is_ok_and(|entries| !entries.is_empty()) {
        return Err(format!("{} is not empty", dir.display()));
    }
    let tmp = dir.with_extension("copying");
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    let result = copy_into(from, &tmp);
    let n = match result {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    if dir.exists() {
        std::fs::remove_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::rename(&tmp, dir).map_err(|e| format!("{} to {}: {e}", tmp.display(), dir.display()))?;
    write_marker(dir, &Marker { format: MARKER_FORMAT.into(), revision: from.revision(), parts: n }).map_err(|e| e.to_string())?;
    Ok(n)
}

fn copy_into(from: &dyn Backend, dir: &Path) -> Result<usize, String> {
    let err = |e: io::Error| e.to_string();
    FS.create_dir_all(dir).map_err(err)?;
    let mut numbers = Vec::new();
    from.each_brief(&mut |p, _| numbers.push(p.number)).map_err(err)?;
    numbers.sort();
    let mut written: HashMap<String, String> = HashMap::with_capacity(numbers.len());
    for chunk in numbers.chunks(COPY_BATCH) {
        let parts = from.candidates(&[], chunk, false).map_err(err)?;
        let mut by_folder: BTreeMap<String, Vec<Part>> = BTreeMap::new();
        for p in parts {
            by_folder.entry(folder_of(&p.catalog)).or_default().push(p);
        }
        for (folder, parts) in by_folder {
            let path = dir.join(&folder);
            parts_folder::write(FS, &path, &parts).map_err(|e| format!("{folder}: {e}"))?;
            for p in &parts {
                let rel = format!("{PARTS}/{}.json", part_file::stem(&p.number));
                if let Some(other) = written.insert(format!("{folder}/{rel}").to_lowercase(), p.number.clone()) {
                    return Err(format!("parts {other} and {} take the same file {folder}/{rel}", p.number));
                }
                match parts_folder::read_part(FS, &path, &rel, "") {
                    Some(back) if back == *p => {}
                    Some(_) => return Err(format!("part {} reads back different from its file {folder}/{rel}", p.number)),
                    None => return Err(format!("part {} cannot be read back from {folder}/{rel}", p.number)),
                }
            }
        }
    }
    for c in from.catalogs().map_err(err)? {
        let folder = dir.join(folder_of(&c.id));
        FS.create_dir_all(&folder).map_err(err)?;
        let file = CatalogFile { catalog: Catalog { parts: 0, ..c }, part_links: Vec::new() };
        FS.write(&folder.join(CATALOG), &serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?).map_err(err)?;
    }
    // The index of the copy, which the server then opens with it: every part found once.
    let (found, ..) = scan(dir).map_err(err)?;
    if found.len() != numbers.len() {
        return Err(format!("{} parts in the database, {} found in the parts folders", numbers.len(), found.len()));
    }
    Ok(numbers.len())
}

impl Backend for FolderBackend {
    fn kind(&self) -> &'static str {
        self.inner.kind()
    }

    fn revision(&self) -> u64 {
        self.inner.revision()
    }

    fn count(&self) -> io::Result<usize> {
        Ok(self.parts.len())
    }

    fn candidates(&self, words: &[String], numbers: &[String], brief_only: bool) -> io::Result<Vec<Part>> {
        let fits = |loc: &&Loc| {
            let text = search_text(&loc.part);
            words.iter().all(|w| text.contains(w.as_str()))
        };
        let mut locs: Vec<&Loc> = if numbers.is_empty() {
            self.parts.values().filter(fits).collect()
        } else {
            let wanted: HashSet<&str> = numbers.iter().map(String::as_str).collect();
            wanted.into_iter().filter_map(|n| self.parts.get(n)).filter(fits).collect()
        };
        locs.sort_by(|a, b| a.part.number.cmp(&b.part.number));
        Ok(locs.into_iter().filter_map(|loc| self.read(loc)).map(|p| if brief_only { brief(&p) } else { p }).collect())
    }

    fn part(&self, number: &str) -> io::Result<Option<Part>> {
        Ok(self.parts.get(number).and_then(|loc| self.read(loc)))
    }

    fn each_brief(&self, f: &mut dyn FnMut(Part, u8)) -> io::Result<()> {
        for loc in self.parts.values() {
            f(loc.part.clone(), loc.models);
        }
        Ok(())
    }

    fn same_number_any_case(&self, number: &str) -> io::Result<Vec<String>> {
        Ok(self.lower.get(&number.to_lowercase()).cloned().unwrap_or_default())
    }

    fn catalog_counts(&self) -> io::Result<HashMap<String, usize>> {
        let mut counts = HashMap::new();
        for loc in self.parts.values().filter(|l| !l.part.catalog.is_empty()) {
            *counts.entry(loc.part.catalog.to_lowercase()).or_insert(0) += 1;
        }
        Ok(counts)
    }

    fn catalogs(&self) -> io::Result<Vec<Catalog>> {
        Ok(self.catalogs.values().cloned().collect())
    }

    fn accounts(&self) -> io::Result<Vec<Account>> {
        self.inner.accounts()
    }

    fn history(&self, number: &str) -> io::Result<Vec<Snapshot>> {
        self.inner.history(number)
    }

    fn favorites(&self, user: &str) -> io::Result<Vec<String>> {
        self.inner.favorites(user)
    }

    fn library(&self, name: &str) -> io::Result<Option<String>> {
        self.inner.library(name)
    }

    fn submissions(&self) -> io::Result<Vec<Submission>> {
        self.inner.submissions()
    }

    fn file(&self, id: &str) -> io::Result<Option<StoredFile>> {
        self.inner.file(id)
    }

    fn file_ids(&self) -> io::Result<Vec<String>> {
        self.inner.file_ids()
    }

    /// The database knows the history; the attachments of the parts as they are now are those of
    /// the folders (the parts it still has from before the copy only keep more files).
    fn unused_files(&self, ids: &[String]) -> io::Result<Vec<String>> {
        let used: HashSet<&str> = self.parts.values().flat_map(|l| l.part.attachments.iter().map(|a| a.id.as_str())).collect();
        Ok(self.inner.unused_files(ids)?.into_iter().filter(|id| !used.contains(id.as_str())).collect())
    }

    fn note(&self, key: &str) -> io::Result<Option<String>> {
        self.inner.note(key)
    }

    fn set_note(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.inner.set_note(key, value)
    }

    /// The part files first (each through a temporary file), then the rest of the change. A
    /// deleted part is deleted in the database too: its copy from before the copy into folders
    /// would keep what a removal on request purges, and the files it names.
    fn commit(&mut self, mut change: Change) -> io::Result<()> {
        let parts = std::mem::take(&mut change.parts);
        let deleted = change.deleted.clone();
        let catalogs = std::mem::take(&mut change.catalogs);
        let deleted_catalogs = std::mem::take(&mut change.deleted_catalogs);
        self.write(&parts, &deleted, &catalogs, &deleted_catalogs)?;
        self.inner.commit(change)
    }

    fn trim_history(&mut self, limit: HistoryLimit) -> io::Result<Trimmed> {
        self.inner.trim_history(limit)
    }

    fn size(&self) -> io::Result<u64> {
        self.inner.size()
    }

    fn compaction(&self) -> Option<Compaction> {
        self.inner.compaction()
    }

    fn finish_compaction(&mut self, compaction: Compaction) -> io::Result<bool> {
        self.inner.finish_compaction(compaction)
    }

    fn compact(&mut self) -> io::Result<()> {
        self.inner.compact()
    }

    fn refresh(&mut self) -> io::Result<Vec<Outside>> {
        FolderBackend::refresh(self)
    }
}

#[cfg(test)]
mod tests;
