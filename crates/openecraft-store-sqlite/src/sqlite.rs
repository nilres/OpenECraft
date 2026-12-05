//! [`SqliteStore`]: a [`ProjectStore`] in one SQLite database (`project.oecdb`).
//! The rows are those of the split format (`openecraft_core::storage`): `pages`,
//! `records(field, key, json)` and `files`, each holding the text or bytes of the
//! file as it is, so fields this version does not know survive. The project is also
//! held in memory: `commit` applies to it first and queues the changeset for the one
//! writer thread, which writes one transaction per changeset (WAL, `synchronous=NORMAL`).
//! A writer error is sticky: every later `commit` and [`SqliteStore::flush`] fails until the store is reopened.

use openecraft_i18n::tr_fmt;
use openecraft_core::model::{Page, Project};
use openecraft_core::storage::{self, Files};
use openecraft_core::store::{Changeset, Loaded, Meta, ProjectStore, Revision, Saved};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The schema version in `PRAGMA user_version`.
pub const SCHEMA: i64 = 1;

const SCHEMA_V1: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE pages (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
CREATE TABLE records (field TEXT NOT NULL, key TEXT NOT NULL, json TEXT NOT NULL, PRIMARY KEY (field, key)) WITHOUT ROWID;
CREATE TABLE files (path TEXT PRIMARY KEY, bytes BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE ops (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, json TEXT NOT NULL);
CREATE TABLE snapshots (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, bytes BLOB NOT NULL);
";

enum Msg {
    Commit(Changeset),
    Flush(Sender<()>),
}

pub struct SqliteStore {
    files: Files,
    revision: Revision,
    last: Saved,
    send: Option<Sender<Msg>>,
    writer: Option<JoinHandle<()>>,
    failed: Arc<Mutex<Option<String>>>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn check_text(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::str::from_utf8(bytes).map(|_| ()).map_err(|_| tr_fmt!("{} is not text", path))
}

/// `pages/<id>.json` gives the id.
fn page_id(path: &str) -> Option<i64> {
    path.strip_prefix("pages/")?.strip_suffix(".json")?.parse().ok()
}

/// A record path as (field, key): the folder and the file name.
fn record_key(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn open_db(path: &Path) -> Result<Connection, String> {
    let db = Connection::open(path).map_err(err)?;
    db.pragma_update(None, "journal_mode", "WAL").map_err(err)?;
    db.pragma_update(None, "synchronous", "NORMAL").map_err(err)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(err)?;
    match version {
        0 => db.execute_batch(&format!("BEGIN; {SCHEMA_V1} PRAGMA user_version = {SCHEMA}; COMMIT;")).map_err(err)?,
        SCHEMA => {}
        v => return Err(tr_fmt!("The database has schema version {}, newer than {}", v, SCHEMA)),
    }
    Ok(db)
}

fn write(db: &mut Connection, set: &Changeset) -> rusqlite::Result<()> {
    #[cfg(test)]
    crash::begin();
    let tx = db.transaction()?;
    for path in &set.removed {
        if let Some(id) = page_id(path) {
            tx.execute("DELETE FROM pages WHERE id = ?1", [id])?;
        } else if path.starts_with("files/") {
            tx.execute("DELETE FROM files WHERE path = ?1", [path])?;
        } else {
            let (field, key) = record_key(path);
            tx.execute("DELETE FROM records WHERE field = ?1 AND key = ?2", [field, key])?;
        }
    }
    for (path, bytes) in &set.pages {
        let id = page_id(path).expect("checked by commit");
        tx.execute("INSERT OR REPLACE INTO pages (id, json) VALUES (?1, ?2)", params![id, String::from_utf8_lossy(bytes)])?;
    }
    for (path, bytes) in &set.records {
        let (field, key) = record_key(path);
        tx.execute("INSERT OR REPLACE INTO records (field, key, json) VALUES (?1, ?2, ?3)", params![field, key, String::from_utf8_lossy(bytes)])?;
    }
    for (path, bytes) in &set.files {
        tx.execute("INSERT OR REPLACE INTO files (path, bytes) VALUES (?1, ?2)", params![path, bytes])?;
    }
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('layout', ?1)", [storage::LAYOUT.to_string()])?;
    #[cfg(test)]
    crash::point("before_commit");
    let done = tx.commit();
    #[cfg(test)]
    crash::point("after_commit");
    done
}

fn read_all(db: &Connection) -> Result<Files, String> {
    let mut files = Files::new();
    let mut q = db.prepare("SELECT id, json FROM pages").map_err(err)?;
    for row in q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(err)? {
        let (id, json) = row.map_err(err)?;
        files.insert(format!("pages/{id}.json"), json.into_bytes());
    }
    let mut q = db.prepare("SELECT field, key, json FROM records").map_err(err)?;
    for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(err)? {
        let (field, key, json) = row.map_err(err)?;
        files.insert(if field.is_empty() { key } else { format!("{field}/{key}") }, json.into_bytes());
    }
    let mut q = db.prepare("SELECT path, bytes FROM files").map_err(err)?;
    for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(err)? {
        let (path, bytes) = row.map_err(err)?;
        files.insert(path, bytes);
    }
    Ok(files)
}

impl SqliteStore {
    /// Opens the database, creating it (schema v1) when it is empty.
    pub fn open(path: &Path) -> Result<SqliteStore, String> {
        let mut db = open_db(path)?;
        let files = read_all(&db)?;
        let failed = Arc::new(Mutex::new(None));
        let (send, recv) = channel::<Msg>();
        let report = failed.clone();
        let writer = std::thread::spawn(move || {
            for msg in recv {
                match msg {
                    Msg::Commit(set) => {
                        if let Err(e) = write(&mut db, &set) {
                            report.lock().unwrap().get_or_insert(e.to_string());
                        }
                    }
                    Msg::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Ok(SqliteStore { files, revision: 0, last: Saved::default(), send: Some(send), writer: Some(writer), failed })
    }

    /// Writes the project into the database and opens it.
    pub fn create(path: &Path, prj: &Project) -> Result<SqliteStore, String> {
        let mut store = SqliteStore::open(path)?;
        let mut set = Changeset::between(None, prj)?;
        let new = storage::split(prj)?;
        set.removed = store.files.keys().filter(|p| !new.contains_key(*p)).cloned().collect();
        store.queue(&set)?;
        store.flush()?;
        store.revision = 0;
        Ok(store)
    }

    /// The rows the database holds, as the split format names them.
    pub fn rows(&self) -> &Files {
        &self.files
    }

    /// Waits until the writer has written everything queued; returns its first error.
    pub fn flush(&self) -> Result<(), String> {
        let (done, wait) = channel();
        self.send.as_ref().expect("open").send(Msg::Flush(done)).map_err(err)?;
        wait.recv().map_err(err)?;
        self.failed.lock().unwrap().clone().map_or(Ok(()), |e| Err(tr_fmt!("The commit failed: {}", e)))
    }

    fn queue(&mut self, set: &Changeset) -> Result<Revision, String> {
        // Sticky: the memory holds changes the database lacks, so every later commit fails until reopened.
        if let Some(e) = self.failed.lock().unwrap().clone() {
            return Err(tr_fmt!("The commit failed: {}", e));
        }
        for (path, bytes) in set.pages.iter().chain(&set.records) {
            check_text(path, bytes)?;
        }
        if let Some(path) = set.pages.keys().find(|path| page_id(path).is_none()) {
            return Err(tr_fmt!("{} is not a page path", path));
        }
        for name in &set.removed {
            self.files.remove(name);
        }
        for part in [&set.pages, &set.records, &set.files] {
            self.files.extend(part.iter().map(|(p, c)| (p.clone(), c.clone())));
        }
        self.revision += 1;
        self.last = Saved { changed: set.removed.len() + set.pages.len() + set.records.len() + set.files.len(), foreign: 0 };
        self.send.as_ref().expect("open").send(Msg::Commit(set.clone())).map_err(err)?;
        Ok(self.revision)
    }

    fn hash_path(&self, hash: &str) -> Option<&String> {
        let prefix = format!("files/{hash}.");
        self.files.range(prefix.clone()..).next().map(|(p, _)| p).filter(|p| p.starts_with(&prefix))
    }
}

impl Drop for SqliteStore {
    fn drop(&mut self) {
        self.send.take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

impl ProjectStore for SqliteStore {
    fn load(&self) -> Result<Loaded, String> {
        storage::join(&self.files).map(|(project, conversion)| Loaded { project, conversion })
    }
    fn commit(&mut self, changes: &Changeset) -> Result<Revision, String> {
        self.queue(changes)
    }
    fn read_page(&self, id: u64) -> Result<Option<Page>, String> {
        Ok(self.load()?.project.pages.into_iter().find(|pg| pg.id == id))
    }
    fn put_file(&mut self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let (hash, path) = storage::embedded_path(ext, bytes);
        if self.hash_path(&hash).is_none() {
            let mut set = Changeset::default();
            set.files.insert(path, bytes.to_vec());
            self.queue(&set)?;
        }
        Ok(hash)
    }
    fn get_file(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.hash_path(hash).and_then(|p| self.files.get(p)).cloned())
    }
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.files.get(path).cloned())
    }
    fn meta(&self) -> Meta {
        Meta { revision: self.revision, layout: storage::LAYOUT, files: self.files.len() }
    }
    fn saved(&self) -> Saved {
        self.last
    }
}

#[cfg(test)]
mod crash;
#[cfg(test)]
mod tests;
