//! The database of project folders (`openecraft_core::store::RowDb`): an application
//! calls [`register`] once, then every `ProjectFolder` keeps its rows in `project.oecdb`.
//! A store is opened for each call and closed at its end, so the file is complete
//! between calls (no `-wal`, git and Explorer can move it, a failed commit leaves no
//! broken store behind). The rows [`read`](RowDb::read) remembers are those a later write
//! compares with: a row another program changed meanwhile stays and is counted.
//! shortcut: one process writes a database at a time (no `.lock` yet, ADR 0008), so the check is not atomic with the commit
use crate::SqliteStore;
use openecraft_core::storage::Files;
use openecraft_core::store::{set_database, Changeset, RowDb};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct FolderDb {
    /// The rows of each database as they were read or last written by this process.
    seen: Mutex<BTreeMap<PathBuf, Files>>,
}

static FOLDER_DB: FolderDb = FolderDb { seen: Mutex::new(BTreeMap::new()) };

/// Makes project folders keep their rows in a database (native applications).
pub fn register() {
    set_database(&FOLDER_DB);
}

/// One name for a file however the caller spells its path.
fn key(path: &Path) -> PathBuf {
    match (path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize(), path.file_name()) {
        (Ok(dir), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
}

/// What turns `old` into `new`.
fn diff(old: &Files, new: &Files) -> Changeset {
    let mut set = Changeset { removed: old.keys().filter(|p| !new.contains_key(*p)).cloned().collect(), ..Default::default() };
    for (path, content) in new.iter().filter(|(p, c)| old.get(*p) != Some(c)) {
        let part = if path.starts_with("pages/") {
            &mut set.pages
        } else if path.starts_with("files/") {
            &mut set.files
        } else {
            &mut set.records
        };
        part.insert(path.clone(), content.clone());
    }
    set
}

fn size(set: &Changeset) -> usize {
    set.pages.len() + set.records.len() + set.files.len() + set.removed.len()
}

/// Takes the paths of `set` out that another program changed (`cur` differs from `seen`).
fn keep_foreign(set: &mut Changeset, cur: &Files, seen: &Files) -> usize {
    let foreign = |p: &String| seen.get(p) != cur.get(p);
    let mut count = 0;
    for part in [&mut set.pages, &mut set.records, &mut set.files] {
        let paths: Vec<String> = part.keys().filter(|p| foreign(p)).cloned().collect();
        count += paths.len();
        paths.iter().for_each(|p| drop(part.remove(p)));
    }
    let before = set.removed.len();
    set.removed.retain(|p| !foreign(p));
    count + before - set.removed.len()
}

impl FolderDb {
    /// Opens the store, applies `set` after the check against what was read, writes it
    /// and closes the store.
    fn write(&self, db: &Path, mut set: Changeset) -> Result<(usize, usize), String> {
        use openecraft_core::store::ProjectStore;
        let key = key(db);
        let mut store = SqliteStore::open(db)?;
        let mut all = self.seen.lock().map_err(|e| e.to_string())?;
        let foreign = all.get(&key).map_or(0, |seen| keep_foreign(&mut set, store.rows(), seen));
        if set.is_empty() {
            return Ok((0, foreign));
        }
        store.commit(&set)?;
        store.flush()?;
        // Only what was written is now known; a kept row stays as it was read.
        if let Some(seen) = all.get_mut(&key) {
            for name in &set.removed {
                seen.remove(name);
            }
            for part in [&set.pages, &set.records, &set.files] {
                seen.extend(part.iter().map(|(p, c)| (p.clone(), c.clone())));
            }
        }
        Ok((size(&set), foreign))
    }
}

impl RowDb for FolderDb {
    fn read(&self, db: &Path) -> Result<Files, String> {
        let rows = SqliteStore::open(db)?.rows().clone();
        self.seen.lock().map_err(|e| e.to_string())?.insert(key(db), rows.clone());
        Ok(rows)
    }

    fn replace(&self, db: &Path, rows: &Files) -> Result<(usize, usize), String> {
        let current = SqliteStore::open(db)?.rows().clone();
        self.write(db, diff(&current, rows))
    }

    fn apply(&self, db: &Path, set: &Changeset) -> Result<(usize, usize), String> {
        self.write(db, set.clone())
    }

    fn close(&self, db: &Path) {
        if let Ok(mut seen) = self.seen.lock() {
            seen.remove(&key(db));
        }
    }
}

#[cfg(test)]
mod tests;
