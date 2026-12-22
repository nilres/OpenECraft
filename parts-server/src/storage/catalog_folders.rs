//! The parts and catalogs of the server as parts folders, as everywhere else (plan 3.10,
//! decision 12, #1071): one folder per catalog below the folder of the parts (`<parts>/abb/`,
//! `<parts>/_/` for the parts of no catalog), each with its `catalog.json` and one part file per
//! part (`store::parts_folder`). [`FolderBackend`] keeps them and only indexes them: the search
//! fields of every part are kept in memory and in `.cache/` of each folder (`parts_index`), so the
//! server starts without reading the part files whose stamps hold. The database of the other
//! backend keeps what is no part data: accounts, history, files, favorites, libraries,
//! submissions, notes and the revision.
//!
//! The attached files of a part are also written beside it (`files/<prefix>/<rest>/<name>`, as
//! in every parts folder), so that a folder holds whole parts. The database keeps every file as
//! well and serves them by their id: a file changed or removed in the folder by another program
//! loses nothing.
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
use openecraft_core::store::parts_folder::{self, CATALOG, FILES, PARTS};
use openecraft_core::store::parts_index::{self, open_index_gone, Beside};
use openecraft_parts::portal::{brief, content, Attachment, Catalog, ChangeKind, Submission};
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
    /// The attached files of the parts are written beside them (servers of an earlier version
    /// get them at their next start, [`FolderBackend::place_files`]).
    files: bool,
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
    /// A variant that names its 3D model in the file of its base: it does not have the base's.
    #[serde(default)]
    own_mesh: bool,
    /// Made from the file in this refresh: its content differs from the one indexed before.
    #[serde(skip)]
    fresh: bool,
}

impl parts_index::Indexed for Indexed {
    const FILE: &'static str = "parts-server-index.json";
    const FORMAT: &'static str = "openecraft.parts-server-index";
    const VERSION: u32 = 2;

    fn of(part: &Part, stamp: Stamp, beside: &Beside) -> Indexed {
        // The 3D model is a file beside the part file.
        let own_mesh = beside.entry.is_some_and(|entry| entry.contains_key("model_3d"));
        let mesh = has_mesh(beside, own_mesh);
        let models = model_flags(part) | if mesh { HAS_3D } else { 0 };
        Indexed { stamp, part: lite(part), models, mesh, own_mesh, fresh: true }
    }

    fn number(&self) -> &str {
        &self.part.number
    }

    fn beside(&mut self, beside: &Beside) {
        let mesh = has_mesh(beside, self.own_mesh);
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

/// Whether the 3D model of the part `beside` is a file beside it, or for a variant without one
/// (`own`: it names its own) beside its base.
fn has_mesh(beside: &Beside, own: bool) -> bool {
    let has = |stem: &str| beside.has(&format!("{stem}.mesh.json"));
    has(beside.stem) || (!own && beside.rel.strip_suffix(".json").is_some_and(has))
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
    /// The part file in it (`parts/SIE/3RT2015-1BB41.json`), for a variant that of its base.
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
    /// The files another program put in the folder of the part, which its attachments now name
    /// by the hash of their content, as every file of the server.
    pub files: Vec<StoredFile>,
}

/// `name` as the name of a file in the folder of a part: no folders, no characters or names a
/// file system refuses (`CON.pdf`, a trailing dot), at most 120 characters.
pub fn safe_name(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let plain = plain.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    let mut plain = if plain.is_empty() { "file".to_string() } else { plain.to_string() };
    let stem = plain.split('.').next().unwrap_or_default().trim_end().to_lowercase();
    let numbered = (stem.starts_with("com") || stem.starts_with("lpt")) && stem.len() == 4 && stem.ends_with(|c: char| c.is_ascii_digit());
    if ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || numbered {
        plain.insert(0, '_');
    }
    if plain.chars().count() > 120 {
        let ext: String = plain.rfind('.').filter(|&i| i > 0 && plain.len() - i <= 16).map(|i| plain[i..].to_string()).unwrap_or_default();
        let keep = 120 - ext.chars().count();
        plain = plain.chars().take(keep).collect::<String>() + &ext;
        // Cut after a space or a dot, the name would end in one again.
        plain = plain.trim_end_matches(['.', ' ']).to_string();
    }
    plain
}

/// The attachments of a part whose files are written beside it, under their own name: those of
/// the server (an id that is no path), with a [`safe_name`] that no attachment before took in
/// another case. The others are kept by the database alone.
fn mirrored(attachments: &[Attachment]) -> Vec<&Attachment> {
    let mut taken = HashSet::new();
    attachments.iter().filter(|a| !a.id.starts_with(&format!("{FILES}/")) && safe_name(&a.name) == a.name && taken.insert(a.name.to_lowercase())).collect()
}

/// The folder of the attached files of a part in its parts folder (`files/SIE/3RT2015-1BB41`).
fn files_of(number: &str) -> String {
    format!("{FILES}/{}", part_file::stem(number))
}

/// Removes the folder `dir` and the folder above it when they are empty.
fn remove_empty(dir: &Path) {
    if std::fs::remove_dir(dir).is_ok() {
        if let Some(parent) = dir.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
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
        let mut part = parts_folder::read_part(FS, &self.dir.join(&loc.folder), &loc.rel, &loc.part.number, "");
        match part.as_mut() {
            // A file another program put beside the part is served once a refresh took it in.
            Some(p) => p.attachments.retain(|a| !a.id.starts_with(&format!("{FILES}/"))),
            None => log::warn!("part file {}/{} cannot be read", loc.folder, loc.rel),
        }
        part
    }

    /// `part` of the parts folder `folder` with the files of its folder that no attachment of the
    /// server names (another program put them there) taken in: named by the hash of their
    /// content, as every file of the server, and given back to be stored.
    fn take_in(&self, folder: &str, mut part: Part) -> (Part, Vec<StoredFile>) {
        let mut files = Vec::new();
        let prefix = format!("{FILES}/");
        for a in part.attachments.iter_mut().filter(|a| a.id.starts_with(&prefix)) {
            match FS.read(&self.dir.join(folder).join(&a.id)) {
                Ok(data) => {
                    a.id = sha256_hex(&data);
                    a.size = data.len() as u64;
                    files.push(StoredFile { id: a.id.clone(), name: a.name.clone(), data });
                }
                Err(e) => log::warn!("{folder}/{}: {e}", a.id),
            }
        }
        part.attachments.retain(|a| !a.id.starts_with(&prefix));
        (part, files)
    }

    /// Writes the attached files of every part beside it that are not there yet (a server of an
    /// earlier version), each read back and compared. Returns the files written and those that
    /// could not be: the database still serves them.
    fn place_files(&self) -> (usize, usize) {
        let (mut written, mut failed) = (0, 0);
        for (number, loc) in &self.parts {
            let dir = self.dir.join(&loc.folder).join(files_of(number));
            for a in mirrored(&loc.part.attachments) {
                let path = dir.join(&a.name);
                if FS.is_file(&path) {
                    continue;
                }
                match self.inner.file(&a.id) {
                    Ok(Some(file)) => match put_file(&path, &file.data) {
                        Ok(()) => written += 1,
                        Err(e) => {
                            log::warn!("the file {} of part {number} is not written beside it: {e}", a.name);
                            failed += 1;
                        }
                    },
                    Ok(None) => log::warn!("the file {} ({}) of part {number} is missing in the database", a.name, a.id),
                    Err(e) => {
                        log::warn!("the file {} of part {number} cannot be read: {e}", a.name);
                        failed += 1;
                    }
                }
            }
        }
        (written, failed)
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
            let (part, files) = match parts_folder::read_part(FS, &self.dir.join(&loc.folder), &loc.rel, number, "") {
                Some(part) => {
                    let (part, files) = self.take_in(&loc.folder, part);
                    (Some(part), files)
                }
                None => (None, Vec::new()),
            };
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
            out.push(Outside { number: number.clone(), known: last.is_some() || old.is_some_and(|_| !pending.contains_key(number)), part, files });
        }
        if unknown > 0 {
            log::info!("{unknown} parts without history in parts folders whose index was built anew: taken as they are");
        }
        for number in self.parts.keys().filter(|n| !parts.contains_key(*n)) {
            out.push(Outside { number: number.clone(), known: true, part: None, files: Vec::new() });
        }
        // Removed while the server was stopped: a part the history still holds (not one the server
        // deleted itself, nor one it moved to another folder).
        gone.sort();
        gone.dedup();
        for number in gone.into_iter().filter(|n| !parts.contains_key(n) && !self.parts.contains_key(n)) {
            let last = self.inner.history(&number)?.into_iter().next();
            if last.is_some_and(|s| !matches!(s.entry.change, ChangeKind::Deleted | ChangeKind::Removed)) {
                out.push(Outside { number, known: true, part: None, files: Vec::new() });
            }
        }
        out.sort_by(|a, b| a.number.cmp(&b.number));
        self.parts = parts;
        self.catalogs = catalogs;
        self.relist();
        Ok(out)
    }

    /// Writes the attached files of `parts` beside them, before their part files: the content from
    /// `files` (those of the change) or the database. Returns the files of the folders that no
    /// part names any more (an attachment removed or replaced, a part deleted or moved to another
    /// catalog), which [`FolderBackend::drop_files`] removes once the change is stored.
    fn place(&self, parts: &[Part], deleted: &[String], files: &[StoredFile]) -> Vec<(PathBuf, String)> {
        let mut stale = Vec::new();
        for p in parts {
            let folder = folder_of(&p.catalog);
            let dir = self.dir.join(&folder).join(files_of(&p.number));
            let old = self.parts.get(&p.number);
            let wanted = mirrored(&p.attachments);
            let before: Vec<&Attachment> = old.filter(|o| o.folder == folder).map(|o| mirrored(&o.part.attachments)).unwrap_or_default();
            for a in &wanted {
                let path = dir.join(&a.name);
                if before.iter().any(|b| b.name == a.name && b.id == a.id) && FS.is_file(&path) {
                    continue;
                }
                // The same name in another case is the same file where case is ignored: it goes first,
                // so that the file takes the new name.
                if let Some(b) = before.iter().find(|b| b.name != a.name && b.name.to_lowercase() == a.name.to_lowercase()) {
                    let old_path = dir.join(&b.name);
                    if FS.is_file(&old_path) && !self.stored(&old_path, &b.id) {
                        log::warn!("{} differs from the stored file: not replaced by {}", old_path.display(), a.name);
                        continue;
                    }
                    if let Err(e) = FS.remove_file(&old_path).or_else(|e| if FS.is_file(&old_path) { Err(e) } else { Ok(()) }) {
                        log::warn!("{}: {e}", old_path.display());
                        continue;
                    }
                }
                let data = match files.iter().find(|f| f.id == a.id) {
                    Some(f) => Some(f.data.clone()),
                    None => self.inner.file(&a.id).unwrap_or_else(|e| {
                        log::warn!("the file {} of part {} cannot be read: {e}", a.name, p.number);
                        None
                    }).map(|f| f.data),
                };
                match data {
                    // The database keeps the file too: one not written beside the part is still served.
                    Some(data) if !FS.read(&path).is_ok_and(|d| d == data) => {
                        if let Err(e) = put_file(&path, &data) {
                            log::warn!("the file {} of part {} is not written beside it: {e}", a.name, p.number);
                        }
                    }
                    Some(_) => {}
                    None => log::warn!("the file {} ({}) of part {} is missing in the database", a.name, a.id, p.number),
                }
            }
            if let Some(old) = old {
                let old_dir = self.dir.join(&old.folder).join(files_of(&p.number));
                for b in mirrored(&old.part.attachments) {
                    if old.folder != folder || !wanted.iter().any(|a| a.name.to_lowercase() == b.name.to_lowercase()) {
                        stale.push((old_dir.join(&b.name), b.id.clone()));
                    }
                }
            }
        }
        for number in deleted {
            if let Some(old) = self.parts.get(number) {
                let old_dir = self.dir.join(&old.folder).join(files_of(number));
                stale.extend(mirrored(&old.part.attachments).into_iter().map(|b| (old_dir.join(&b.name), b.id.clone())));
            }
        }
        stale
    }

    /// Removes the files [`FolderBackend::place`] found no part names any more, each only when the
    /// database holds the same content (a file another program changed stays), and their
    /// folders when that leaves them empty.
    fn drop_files(&self, stale: Vec<(PathBuf, String)>) {
        for (path, id) in stale {
            if !FS.is_file(&path) {
                continue;
            }
            if !self.stored(&path, &id) {
                log::warn!("{} is no longer attached but differs from the stored file: left in place", path.display());
                continue;
            }
            match FS.remove_file(&path) {
                Ok(()) => remove_empty(path.parent().unwrap_or(&path)),
                Err(e) => log::warn!("{}: {e}", path.display()),
            }
        }
    }

    /// Whether the file `path` holds the content the database keeps under `id`.
    fn stored(&self, path: &Path, id: &str) -> bool {
        self.inner.file(id).ok().flatten().is_some_and(|f| FS.read(path).is_ok_and(|d| d == f.data))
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
        let mut homes: HashMap<String, String> = HashMap::new();
        for folder in folders {
            let mine = changed.get(&folder).map(Vec::as_slice).unwrap_or_default();
            let gone = removed.get(&folder).map(Vec::as_slice).unwrap_or_default();
            let was = |number: &str| self.parts.get(number).filter(|loc| loc.folder == folder && loc.part.is_variant()).map(|loc| loc.part.variant_of.clone()).unwrap_or_default();
            let path = self.dir.join(&folder);
            // The files that may be written, as they are now: a part in one that another program changed
            // meanwhile keeps the hash the server noted, so that the next refresh finds the change.
            let bases = mine.iter().map(|p| p.number.clone()).chain(gone.iter().cloned()).flat_map(|n| [was(&n), n]).chain(mine.iter().filter(|p| p.is_variant()).map(|p| p.variant_of.clone()));
            let hash = |rel: &str| FS.read(&path.join(rel)).map(|bytes| stamps::hash(&bytes)).unwrap_or_default();
            let before: HashMap<String, String> = bases.filter(|n| !n.is_empty()).map(|n| format!("{PARTS}/{}.json", part_file::stem(&n))).map(|rel| (rel.clone(), hash(&rel))).collect();
            let synced = parts_folder::update(FS, &path, mine, mine, gone, &was).map_err(other)?;
            let now: HashSet<&str> = mine.iter().map(|p| p.number.as_str()).collect();
            for (number, rel) in &synced.homes {
                match self.parts.get_mut(number).filter(|loc| loc.folder == folder && !now.contains(number.as_str())) {
                    Some(loc) if before.get(&loc.rel) == Some(&loc.hash) => {
                        loc.rel.clone_from(rel);
                        loc.hash = hash(rel);
                    }
                    Some(loc) => loc.rel.clone_from(rel),
                    None => {}
                }
            }
            homes.extend(synced.homes);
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
                let rel = homes.remove(&p.number).unwrap_or_else(|| format!("{PARTS}/{}.json", part_file::stem(&p.number)));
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
        for (rel, entry) in index.into_iter().flat_map(|(rel, entries)| entries.into_iter().map(move |entry| (rel.clone(), entry))) {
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
        let backend = FolderBackend::open(inner, dir)?;
        let marker = read_marker(dir);
        if !marker.files {
            let (written, failed) = backend.place_files();
            log::info!("{written} attached files written beside their parts in {}; {failed} not (the database still serves them)", dir.display());
            write_marker(dir, &Marker { files: true, ..marker })?;
        }
        return Ok(Box::new(backend));
    }
    if inner.revision() == 0 || inner.count()? == 0 {
        FS.create_dir_all(dir)?;
        write_marker(dir, &Marker { format: MARKER_FORMAT.into(), revision: inner.revision(), parts: 0, files: true })?;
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

/// Writes `data` to `path` (through a temporary file) and reads it back.
fn put_file(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        FS.create_dir_all(parent)?;
    }
    FS.write_atomic(path, data)?;
    if FS.read(path)? != data {
        return Err(other(format!("{} reads back different", path.display())));
    }
    Ok(())
}

fn read_marker(dir: &Path) -> Marker {
    FS.read(&dir.join(MARKER)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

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
    write_marker(dir, &Marker { format: MARKER_FORMAT.into(), revision: from.revision(), parts: n, files: true }).map_err(|e| e.to_string())?;
    Ok(n)
}

fn copy_into(from: &dyn Backend, dir: &Path) -> Result<usize, String> {
    let err = |e: io::Error| e.to_string();
    FS.create_dir_all(dir).map_err(err)?;
    // A variant beside its base, whose file takes it.
    let mut listed: Vec<(String, String)> = Vec::new();
    from.each_brief(&mut |p, _| listed.push((if p.is_variant() { p.variant_of } else { p.number.clone() }, p.number))).map_err(err)?;
    listed.sort();
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut last = "";
    for (base, number) in &listed {
        match chunks.last_mut() {
            Some(chunk) if chunk.len() < COPY_BATCH || base == last => chunk.push(number.clone()),
            _ => chunks.push(vec![number.clone()]),
        }
        last = base;
    }
    let mut written: HashMap<String, String> = HashMap::with_capacity(listed.len());
    for chunk in &chunks {
        let parts = from.candidates(&[], chunk, false).map_err(err)?;
        let mut by_folder: BTreeMap<String, Vec<Part>> = BTreeMap::new();
        for p in parts {
            by_folder.entry(folder_of(&p.catalog)).or_default().push(p);
        }
        for (folder, parts) in by_folder {
            let path = dir.join(&folder);
            parts_folder::write(FS, &path, &parts).map_err(|e| format!("{folder}: {e}"))?;
            for p in &parts {
                // The attached files beside the part, before it is read back with them.
                for a in mirrored(&p.attachments) {
                    match from.file(&a.id).map_err(err)? {
                        Some(file) => put_file(&path.join(files_of(&p.number)).join(&a.name), &file.data).map_err(|e| format!("part {}: {e}", p.number))?,
                        None => log::warn!("the file {} ({}) of part {} is missing in the database", a.name, a.id, p.number),
                    }
                }
                let rel = format!("{PARTS}/{}.json", part_file::stem(&p.number));
                if let Some(other) = written.insert(format!("{folder}/{rel}").to_lowercase(), p.number.clone()) {
                    return Err(format!("parts {other} and {} take the same file {folder}/{rel}", p.number));
                }
                let base = p.is_variant().then(|| format!("{PARTS}/{}.json", part_file::stem(&p.variant_of)));
                let back = base.iter().chain([&rel]).find_map(|rel| parts_folder::read_part(FS, &path, rel, &p.number, ""));
                match back {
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
    if found.len() != listed.len() {
        return Err(format!("{} parts in the database, {} found in the parts folders", listed.len(), found.len()));
    }
    Ok(listed.len())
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

    fn variants_of(&self, bases: &HashSet<&str>) -> Option<Vec<(String, String)>> {
        let mine = |loc: &&Loc| loc.part.is_variant() && bases.contains(loc.part.variant_of.as_str());
        Some(self.parts.values().filter(mine).map(|loc| (loc.part.variant_of.clone(), loc.part.number.clone())).collect())
    }

    /// The part files first (each through a temporary file), then the rest of the change. A
    /// deleted part is deleted in the database too: its copy from before the copy into folders
    /// would keep what a removal on request purges, and the files it names.
    fn commit(&mut self, mut change: Change) -> io::Result<()> {
        let parts = std::mem::take(&mut change.parts);
        let deleted = change.deleted.clone();
        let catalogs = std::mem::take(&mut change.catalogs);
        let deleted_catalogs = std::mem::take(&mut change.deleted_catalogs);
        let stale = self.place(&parts, &deleted, &change.files);
        self.write(&parts, &deleted, &catalogs, &deleted_catalogs)?;
        self.inner.commit(change)?;
        self.drop_files(stale);
        Ok(())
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
