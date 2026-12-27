//! Project storage: per project a folder with a split project (`<name>/<name>.oecp`
//! with one file per page and record, see `openecraft_core::storage`; it opens in the
//! editor like any other project) and a state file (`<name>.state.json`: revision,
//! id counter, who created and last changed it, what it was copied from) in the data
//! directory, and the folders the projects are sorted in (`folders.json`, [`Folders`]).
//! A change writes only the files it concerns, each atomically. Before a save raises the file
//! format of a project its files are kept ([`backup`]).

use crate::backup;
use crate::folders::{self as tree, Folders};
use openecraft_core::fsys;
use openecraft_core::collab::{changes, name_key, stored_name, CopySource, ProjectMeta, Saved, ID_BLOCK};
use openecraft_core::model::{FileFormat, Project, NEWEST_FORMAT};
use openecraft_core::store::{FolderStore, Loaded, ProjectStore, Tracked};
use openecraft_core::storage::INDEX_EXT;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Project files of earlier versions of the server.
const OLD_EXT: &str = "oec";
const STATE_EXT: &str = "state.json";
/// Earlier revisions kept per project (in memory) to find what a save changed.
pub const KEPT_REVISIONS: usize = 16;
/// Saves kept per project (in its state file), to tell clients who changed what since they last asked.
const KEPT_SAVES: usize = 50;

#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    revision: u64,
    pub(crate) next_id: u64,
    /// Missing in the state files of earlier versions: not known.
    #[serde(flatten)]
    meta: ProjectMeta,
    /// The project it was copied from.
    #[serde(skip_serializing_if = "Option::is_none")]
    copied_from: Option<CopySource>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    saves: Vec<Saved>,
    /// Tells the files of the project this revision is of (`Tracked::fingerprint`); empty: not known.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) files: String,
}

/// A project found at start that could not be read.
struct Skipped {
    why: String,
    /// It is a project file of an earlier version.
    old: bool,
    /// When it is tried again, and the wait after that.
    next: Instant,
    wait: Duration,
    /// Its files when it was last looked at ([`listing`]).
    files: Listing,
}

/// The files of a project in the data directory with their sizes and times.
type Listing = BTreeMap<PathBuf, (u64, Option<SystemTime>)>;

/// The first and the longest wait before a skipped project is tried again.
const RETRY: (Duration, Duration) = (Duration::from_secs(10), Duration::from_secs(600));

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub project: Project,
    /// Incremented on every change of the project.
    pub revision: u64,
    /// First object id not given to a session yet.
    pub next_id: u64,
    /// Who created and last changed the project.
    pub meta: ProjectMeta,
    /// The project it was copied from.
    pub copied_from: Option<CopySource>,
    /// The file format of its files on disk: a folder of an older format is read as it is and
    /// upgraded by the first save, until then older than [`Project::file_format`].
    pub format: FileFormat,
    /// The last saves that changed it, oldest first.
    pub saves: Vec<Saved>,
}

pub struct Store {
    dir: Option<PathBuf>,
    pub projects: BTreeMap<String, Entry>,
    /// The last [`KEPT_REVISIONS`] revisions before the current one, oldest first.
    past: BTreeMap<String, VecDeque<(u64, Project)>>,
    /// The files of each project as they were written: a save writes what changed.
    tracked: BTreeMap<String, Option<Tracked>>,
    /// Projects found at start that could not be read (damaged, or of a newer format): left alone on
    /// disk, their names stay taken, and tried again now and then ([`Store::retry_skipped`]).
    skipped: BTreeMap<String, Skipped>,
    /// What was out of order in the files of a project and dealt with since the start (`Tracked::notes`).
    notes: BTreeMap<String, Vec<String>>,
    /// Projects whose files hold their last save but whose state file could not be written.
    state_due: BTreeSet<String>,
    /// The folders and the folder of each project.
    folders: Folders,
    /// The file of the folders could not be read: it is not written over.
    folders_unread: bool,
}

impl Store {
    /// A store that is not persisted (tests).
    #[cfg(test)]
    pub fn in_memory() -> Store {
        Store { dir: None, projects: BTreeMap::new(), past: BTreeMap::new(), tracked: BTreeMap::new(), skipped: BTreeMap::new(), state_due: BTreeSet::new(), notes: BTreeMap::new(), folders: Folders::default(), folders_unread: false }
    }

    /// Opens (and creates) the data directory and loads its projects. Project files
    /// of earlier versions (`<name>.oec`) are converted to split projects first. A project
    /// that cannot be read is skipped ([`Store::skipped`]).
    pub fn open(dir: &Path) -> io::Result<Store> {
        std::fs::create_dir_all(dir)?;
        // Name → the project is still a project file of an earlier version.
        let mut found: BTreeMap<String, bool> = BTreeMap::new();
        for file in std::fs::read_dir(dir)? {
            let path = file?.path();
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let (name, old) = match file_name.strip_suffix(&format!(".{OLD_EXT}")) {
                Some(name) if path.is_file() => (name, true),
                _ if path.is_dir() && (index(dir, file_name).is_file() || lost_index(dir, file_name)) => (file_name, false),
                _ => continue,
            };
            if !stored_name(name) {
                log::warn!("skipping {}: not a valid project name", path.display());
                continue;
            }
            if let Some(other) = found.keys().find(|n| *n != name && name_key(n) == name_key(name)) {
                log::warn!("skipping {}: the name differs from project {other} only in case", path.display());
                continue;
            }
            if !old && found.contains_key(name) {
                log::warn!("{name}.{OLD_EXT} is left alone: the project has a folder already");
            }
            // The folder of a project counts, whichever is found first.
            let old = old && found.get(name).copied().unwrap_or(true);
            found.insert(name.to_string(), old);
        }
        let mut projects = BTreeMap::new();
        let mut tracked = BTreeMap::new();
        let mut skipped = BTreeMap::new();
        let mut notes = BTreeMap::new();
        let mut state_due = BTreeSet::new();
        for (name, old) in found {
            match load(dir, &name, old) {
                Ok((entry, files, due)) => {
                    note(&mut notes, &name, files.as_ref());
                    if due {
                        state_due.insert(name.clone());
                    }
                    tracked.insert(name.clone(), files);
                    projects.insert(name, entry);
                }
                // One project that cannot be read is no reason to serve none.
                Err(e) => {
                    log::error!("skipping project {name}, its files are left as they are: {e}");
                    let files = listing(dir, &name);
                    skipped.insert(name, Skipped { why: e, old, next: Instant::now() + RETRY.0, wait: RETRY.0, files });
                }
            }
        }
        let file = dir.join(tree::FILE);
        let read = match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Folders::default()),
            Err(e) => Err(e.to_string()),
        };
        // The folders only sort the projects, access rights name the projects themselves.
        let folders_unread = read.is_err();
        if let Err(e) = &read {
            log::error!("all projects are shown at the top level and the folders cannot be changed: {} could not be read ({e}); restore or remove the file and start the server again", file.display());
        }
        let folders = read.unwrap_or_default();
        // A skipped project keeps its place for the version that reads it.
        let folders = folders.tidy(|name| projects.contains_key(name) || skipped.contains_key(name));
        Ok(Store { dir: Some(dir.to_path_buf()), projects, past: BTreeMap::new(), tracked, skipped, state_due, notes, folders, folders_unread })
    }

    /// The projects found at start that could not be read, with the reason: their files are left as they are.
    pub fn skipped(&self) -> BTreeMap<String, String> {
        self.skipped.iter().map(|(name, skipped)| (name.clone(), skipped.why.clone())).collect()
    }

    /// Tries the skipped projects again that are due at `now`: a file another program held, a drive that was not
    /// ready or a project restored from a backup needs no restart. The wait doubles with every try. A project whose files
    /// changed since the last look is being restored: it is looked at again after the first wait, and read once its files
    /// stay as they are.
    pub fn retry_skipped(&mut self, now: Instant) {
        let Some(dir) = self.dir.clone() else { return };
        let due: Vec<String> = self.skipped.iter().filter(|(_, skipped)| skipped.next <= now).map(|(name, _)| name.clone()).collect();
        for name in due {
            let Some(skipped) = self.skipped.get_mut(&name) else { continue };
            let files = listing(&dir, &name);
            if files != skipped.files {
                (skipped.files, skipped.wait, skipped.next) = (files, RETRY.0, now + RETRY.0);
                continue;
            }
            match load(&dir, &name, skipped.old) {
                Ok((entry, files, due)) => {
                    if due {
                        self.state_due.insert(name.clone());
                    }
                    log::info!("project {name} is served now");
                    note(&mut self.notes, &name, files.as_ref());
                    self.skipped.remove(&name);
                    self.tracked.insert(name.clone(), files);
                    self.projects.insert(name, entry);
                }
                Err(e) => {
                    skipped.wait = (skipped.wait * 2).min(RETRY.1);
                    skipped.next = now + skipped.wait;
                    skipped.why = e;
                }
            }
        }
    }

    /// What was out of order in the files of the projects and dealt with since the start.
    pub fn notes(&self) -> &BTreeMap<String, Vec<String>> {
        &self.notes
    }

    /// The folders and the folder of each project.
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    /// Replaces the folders: in memory only if writing their file succeeded. Refused when the file
    /// could not be read at the start.
    pub fn set_folders(&mut self, folders: Folders) -> io::Result<()> {
        if self.folders_unread {
            return Err(io::Error::other("the folders cannot be changed: the server could not read them when it started, its log names the reason"));
        }
        if let Some(dir) = &self.dir {
            write(&fsys::Native, &dir.join(tree::FILE), &serde_json::to_string_pretty(&folders).map_err(io::Error::other)?)?;
        }
        self.folders = folders;
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.projects.get(name)
    }

    /// The project as of `revision`: the current one or one of the kept revisions.
    pub fn at(&self, name: &str, revision: u64) -> Option<&Project> {
        match self.projects.get(name) {
            Some(e) if e.revision == revision => Some(&e.project),
            _ => self.past.get(name)?.iter().find(|(r, _)| *r == revision).map(|(_, p)| p),
        }
    }

    /// The project whose name differs from `name` at most in case: both would be
    /// the same file on Windows and macOS.
    pub fn taken(&self, name: &str) -> Option<&str> {
        let key = name_key(name);
        self.projects.keys().chain(self.skipped.keys()).find(|n| name_key(n) == key).map(String::as_str)
    }

    /// Stores `entry` under `name`: in memory only if writing the files succeeded. The files are
    /// written in the format of the project ([`Entry::format`]); the first time they are raised to
    /// a newer one the state before is kept, without that copy nothing is written.
    ///
    /// Files that are recorded count as written, also when another program holds one: the next access finishes
    /// them. The answer is the error of the state file: the project is stored then, its record is not.
    fn put(&mut self, name: &str, mut entry: Entry) -> io::Result<Option<io::Error>> {
        entry.project.next_id = entry.next_id;
        entry.format = entry.project.file_format();
        if let Some(dir) = &self.dir {
            if let Some(from) = self.projects.get(name).map(|old| old.format).filter(|from| *from < entry.format) {
                match backup::keep(dir, name, entry.format) {
                    Ok(Some(kept)) => log::info!("{name} changes from file format {from} to {}: the project as it was is kept in {}", entry.format, kept.display()),
                    Ok(None) => {}
                    Err(e) => {
                        let e = format!("{name} was not saved: it would change from file format {from} to {}, and the server could not keep a copy of it before ({e}); the stored project is unchanged", entry.format);
                        return Err(io::Error::other(e));
                    }
                }
            }
            let path = index(dir, name);
            let files = self.tracked.entry(name.to_string()).or_default();
            match FolderStore::save_recorded(&path, &entry.project, files) {
                Ok(saved) if saved.foreign > 0 => log::warn!("{}: {} files were changed by another program; they are not part of the project until the server is started again", path.display(), saved.foreign),
                Ok(_) => {}
                // The server's project counts: files another program changed are replaced.
                Err(e) => {
                    log::warn!("{e}; the files are replaced by the project of the server");
                    let seen = files.take();
                    if let Err(e) = FolderStore::save_recorded(&path, &entry.project, files) {
                        // Nothing was written: what is known of the files stays.
                        *files = seen;
                        return Err(io::Error::other(e));
                    }
                }
            }
            note(&mut self.notes, name, files.as_ref());
            if let Some(why) = files.as_ref().and_then(Tracked::pending) {
                log::warn!("a save of {name} is recorded but not finished: {why}; the next save or start finishes it");
            }
        }
        self.projects.insert(name.to_string(), entry);
        Ok(self.write_state(name).err())
    }

    /// Writes the state file of the project `name` as it is stored; one that fails is written later.
    fn write_state(&mut self, name: &str) -> io::Result<()> {
        let (Some(dir), Some(entry)) = (&self.dir, self.projects.get(name)) else { return Ok(()) };
        let written = write_state(dir, name, entry, self.tracked.get(name).and_then(Option::as_ref));
        if written.is_ok() {
            self.state_due.remove(name);
        } else {
            self.state_due.insert(name.to_string());
        }
        written
    }

    /// Adds a new project of `user` (the caller checks that the name is free); `now`
    /// in seconds since 1970, `from` the project it is a copy of. If its files cannot
    /// be written, nothing of it stays.
    pub fn create(&mut self, name: &str, mut project: Project, user: &str, now: u64, from: Option<CopySource>) -> io::Result<()> {
        refuse_newer(&project)?;
        // The files of a skipped project are not written over (nor removed when that fails).
        if let Some(other) = self.skipped.keys().find(|n| name_key(n) == name_key(name)) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{other} is a project on disk that the server could not open")));
        }
        project.normalize();
        let (next_id, format) = (project.next_id, project.file_format());
        let result = self.put(name, Entry { project, revision: 1, next_id, meta: ProjectMeta::created(user, now), copied_from: from, format, saves: Vec::new() });
        let result = result.and_then(|state| state.map_or(Ok(()), Err));
        if result.is_err() {
            self.projects.remove(name);
            self.state_due.remove(name);
            self.tracked.remove(name);
            if let Some(dir) = &self.dir {
                let _ = std::fs::remove_dir_all(dir.join(name));
                let _ = std::fs::remove_file(state_file(dir, name));
            }
        }
        result
    }

    /// Replaces the project; a new revision, last changed by `user` at `now`, if it
    /// changed. Returns the revision.
    pub fn save(&mut self, name: &str, project: Project, user: &str, now: u64) -> io::Result<u64> {
        refuse_newer(&project)?;
        let Some(old) = self.projects.get(name) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()));
        };
        let mut project = project;
        project.next_id = old.next_id;
        project.format = project.file_format();
        if project == old.project {
            let revision = old.revision;
            if self.state_due.contains(name) {
                self.write_state(name).map_err(|e| unrecorded(revision, &e))?;
            }
            return Ok(revision);
        }
        // One revision at most is not recorded: with a second one a restart would give the number of the first to the
        // files of the second, and a client that knows the first would count as up to date.
        if self.state_due.contains(name) {
            self.write_state(name).map_err(|e| io::Error::other(format!("not saved: the server could not record the revision before ({e}); an administrator has to make room on the disk of the server or correct the rights of its data directory")))?;
        }
        let Some(old) = self.projects.get(name) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()));
        };
        let before = (old.revision, old.project.clone());
        let mut meta = old.meta.clone();
        meta.changed(user, now);
        let format = project.format;
        let revision = old.revision + 1;
        let mut saves = old.saves.clone();
        saves.push(Saved { revision, user: user.into(), at: now, targets: changes(&old.project, &project).into_iter().collect() });
        saves.drain(..saves.len().saturating_sub(KEPT_SAVES));
        let entry = Entry { project, revision, next_id: old.next_id, meta, copied_from: old.copied_from.clone(), format, saves };
        let state = self.put(name, entry)?;
        let past = self.past.entry(name.to_string()).or_default();
        past.push_back(before);
        if past.len() > KEPT_REVISIONS {
            past.pop_front();
        }
        state.map_or(Ok(revision), |e| Err(unrecorded(revision, &e)))
    }

    /// Removes the project with its folder, its state file and the copies kept of it ([`backup`]).
    pub fn delete(&mut self, name: &str) -> io::Result<()> {
        if self.projects.remove(name).is_none() {
            return Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()));
        }
        self.past.remove(name);
        self.tracked.remove(name);
        self.state_due.remove(name);
        self.notes.remove(name);
        let mut folders = self.folders.clone();
        if folders.forget(name) {
            // The project is gone either way: a folder file that keeps it is tidied at the next start.
            if let Err(e) = self.set_folders(folders) {
                log::warn!("the folder of {name} stays in {}: {e}", tree::FILE);
            }
        }
        if let Some(dir) = &self.dir {
            let removed = [std::fs::remove_dir_all(dir.join(name)), std::fs::remove_file(state_file(dir, name)), backup::remove(dir, name)];
            for result in removed {
                match result {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Reserves [`ID_BLOCK`] object ids for a session; returns the first one.
    pub fn reserve_ids(&mut self, name: &str) -> io::Result<u64> {
        let Some(old) = self.projects.get(name) else {
            return Err(io::Error::new(io::ErrorKind::NotFound, name.to_string()));
        };
        let mut entry = old.clone();
        let first = entry.next_id;
        entry.next_id += ID_BLOCK;
        entry.project.next_id = entry.next_id;
        // The state file holds the counter: the files of the project stay as they are (those of an older format until
        // a save upgrades them, `routes::save` waits for the other sessions).
        if let Some(dir) = &self.dir {
            write_state(dir, name, &entry, self.tracked.get(name).and_then(Option::as_ref))?;
        }
        self.state_due.remove(name);
        self.projects.insert(name.to_string(), entry);
        Ok(first)
    }
}

/// Whether the folder `name` is that of a project whose index is gone: it has a state file, and no project
/// file of an earlier version whose conversion was stopped.
fn lost_index(dir: &Path, name: &str) -> bool {
    state_file(dir, name).is_file() && !dir.join(format!("{name}.{OLD_EXT}")).is_file()
}

/// Reads the project `name` of the data directory with its state file; `old`: it is a project file of an
/// earlier version, converted first. An error leaves the files as they are.
/// The answer ends with whether its state file still has to be written.
fn load(dir: &Path, name: &str, old: bool) -> Result<(Entry, Option<Tracked>, bool), String> {
    let path = index(dir, name);
    let named = |path: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    // Before a conversion: one of a project whose state cannot be read is not begun.
    let state_path = state_file(dir, name);
    let state: State = match std::fs::read_to_string(&state_path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| named(&state_path, &e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => State::default(),
        Err(e) => return Err(named(&state_path, &e)),
    };
    let (mut project, format, files) = if old {
        let file = dir.join(format!("{name}.{OLD_EXT}"));
        let text = std::fs::read_to_string(&file).map_err(|e| named(&file, &e))?;
        // Before it is read: one of a newer format is named as such.
        openecraft_core::archive::refuse_newer_file(text.as_bytes()).map_err(|e| named(&file, &e))?;
        let mut project = Project::read_json(&text).map_err(|e| named(&file, &e))?;
        project.normalize();
        let mut files = None;
        FolderStore::save_to(&path, &project, &mut files)?;
        let mut kept = file.clone().into_os_string();
        kept.push(".bak");
        std::fs::rename(&file, &kept).map_err(|e| named(&file, &e))?;
        log::info!("converted {} to a split project in {}; the file is kept as {}", file.display(), path.parent().unwrap_or(dir).display(), Path::new(&kept).display());
        let format = project.file_format();
        (project, format, files)
    } else {
        let store = FolderStore::open(&path).map_err(|e| named(&path, &e))?;
        let Loaded { project, .. } = store.load().map_err(|e| named(&path, &e))?;
        let format = std::fs::read(&path).ok().and_then(|index| openecraft_core::storage::index_format(&index)).unwrap_or(project.format);
        (project, format, store.into_seen())
    };
    let next_id = state.next_id.max(project.next_id);
    // The project files no longer hold the counter: the state file does.
    project.next_id = next_id;
    let mut entry = Entry { project, revision: state.revision.max(1), next_id, meta: state.meta, copied_from: state.copied_from, format, saves: state.saves };
    let mut due = false;
    // Files another program changed, or a save whose state file was not written: a revision of their own, so that no
    // client takes them for the ones it knows.
    if !state.files.is_empty() && files.as_ref().is_some_and(|files| files.fingerprint() != state.files) {
        entry.revision += 1;
        log::warn!("the files of {name} are not those of its revision {}: they are revision {}", entry.revision - 1, entry.revision);
        if let Err(e) = write_state(dir, name, &entry, files.as_ref()) {
            log::warn!("{}: {e}", state_path.display());
            due = true;
        }
    }
    Ok((entry, files, due))
}

/// The most notes kept of a project.
const KEPT_NOTES: usize = 20;

/// Logs the notes of `files` of the project `name` and keeps them for the administrators.
fn note(notes: &mut BTreeMap<String, Vec<String>>, name: &str, files: Option<&Tracked>) {
    let new = files.map(Tracked::notes).unwrap_or_default();
    if new.is_empty() {
        return;
    }
    for text in new {
        log::warn!("{name}: {text}");
    }
    let kept = notes.entry(name.to_string()).or_default();
    // One told already would push out the others.
    for text in new {
        if !kept.contains(text) {
            kept.push(text.clone());
        }
    }
    kept.drain(..kept.len().saturating_sub(KEPT_NOTES));
}

/// The files of the project `name` as they are now: its folder, its state file and its file of an earlier version.
fn listing(dir: &Path, name: &str) -> Listing {
    fn add(path: PathBuf, files: &mut Listing) {
        let Ok(meta) = std::fs::symlink_metadata(&path) else { return };
        if meta.is_dir() {
            for entry in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                add(entry.path(), files);
            }
        } else {
            files.insert(path, (meta.len(), meta.modified().ok()));
        }
    }
    let mut files = Listing::new();
    for path in [dir.join(name), state_file(dir, name), dir.join(format!("{name}.{OLD_EXT}"))] {
        add(path, &mut files);
    }
    files
}

/// Why a save is an error although the project is stored.
fn unrecorded(revision: u64, e: &io::Error) -> io::Error {
    io::Error::other(format!("the project is saved, but the server could not record its revision {revision} ({e}): save it again"))
}

/// Writes the state file of the project `name` of `entry` with the files `files`.
fn write_state(dir: &Path, name: &str, entry: &Entry, files: Option<&Tracked>) -> io::Result<()> {
    let state = State { revision: entry.revision, next_id: entry.next_id, meta: entry.meta.clone(), copied_from: entry.copied_from.clone(), saves: entry.saves.clone(), files: files.map(Tracked::fingerprint).unwrap_or_default() };
    write(&fsys::Native, &state_file(dir, name), &serde_json::to_string_pretty(&state).map_err(io::Error::other)?)
}

/// Why a project of the file format `format` is refused (D-R5): one of a newer format is
/// neither opened nor accepted, this server would stamp what it cannot upgrade with its
/// own format. The server names itself: the one to update.
pub fn newer_refusal(format: openecraft_core::model::FileFormat) -> Option<String> {
    let version = env!("CARGO_PKG_VERSION");
    (format > NEWEST_FORMAT).then(|| {
        if format.is_dated() {
            openecraft_i18n::tr_fmt!("The project server ({}) accepts file formats up to {}; the project is in format {}. Update the server to the release of {} or a later one.", version, NEWEST_FORMAT, format, format)
        } else {
            openecraft_i18n::tr_fmt!("The project server ({}) accepts file formats up to {}; the project is in format {}. Update the server.", version, NEWEST_FORMAT, format)
        }
    })
}

fn refuse_newer(project: &Project) -> io::Result<()> {
    newer_refusal(project.format).map_or(Ok(()), |e| Err(io::Error::new(io::ErrorKind::InvalidInput, e)))
}

/// Index file of the project `name` in the data directory.
pub(crate) fn index(dir: &Path, name: &str) -> PathBuf {
    dir.join(name).join(format!("{name}.{INDEX_EXT}"))
}

/// State file of the project `name` in the data directory.
pub(crate) fn state_file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{STATE_EXT}"))
}

/// Writes `path` so that a crash or a power cut leaves its old or its new content.
fn write(fs: &dyn fsys::FileSystem, path: &Path, content: &str) -> io::Result<()> {
    fsys::write_durable(fs, path, content.as_bytes())
}

#[cfg(test)]
mod tests;
