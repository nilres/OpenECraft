use super::*;
use openecraft_core::sample::demo_project;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-sqlite-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The database of a store: the file it was opened from.
fn reopen(store: SqliteStore, dir: &Path, n: usize) -> SqliteStore {
    drop(store);
    SqliteStore::open(&dir.join(format!("{n}.oecdb"))).unwrap()
}

#[test]
fn reopened_database_equals_the_project() {
    let dir = temp_dir("reopen");
    let prj = demo_project();
    let store = SqliteStore::create(&dir.join("1.oecdb"), &prj).unwrap();
    let mut store = reopen(store, &dir, 1);
    assert!(store.load().unwrap().project == prj);
    let mut new = prj.clone();
    new.pages[0].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&prj), &new).unwrap()).unwrap();
    let store = reopen(store, &dir, 1);
    assert!(store.load().unwrap().project == new);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_fields_survive_as_raw_rows() {
    let dir = temp_dir("raw");
    let path = dir.join("p.oecdb");
    let mut store = SqliteStore::create(&path, &demo_project()).unwrap();
    let mut set = Changeset::default();
    let raw = b"{ \"b\": 1,\n \"a\": {\"future\": [1, 2]} }";
    set.records.insert("data/from_the_future/x/k.json".into(), raw.to_vec());
    store.commit(&set).unwrap();
    store.flush().unwrap();
    drop(store);
    let db = Connection::open(&path).unwrap();
    let (field, json): (String, String) = db.query_row("SELECT field, json FROM records WHERE key = 'k.json'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(field, "data/from_the_future/x");
    assert_eq!(json.as_bytes(), raw);
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(version, SCHEMA);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn schema_is_created_from_version_zero_and_newer_is_refused() {
    let dir = temp_dir("schema");
    let path = dir.join("p.oecdb");
    Connection::open(&path).unwrap(); // an empty file: user_version 0
    drop(SqliteStore::open(&path).unwrap());
    let db = Connection::open(&path).unwrap();
    let tables: i64 = db.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('meta','pages','records','files','ops','snapshots')", [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 6);
    let mode: String = db.pragma_query_value(None, "journal_mode", |r| r.get(0)).unwrap();
    assert_eq!(mode, "wal");
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);
    assert!(SqliteStore::open(&path).err().unwrap().contains("newer"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_changeset_that_cannot_be_stored_changes_nothing() {
    let dir = temp_dir("bad");
    let mut store = SqliteStore::create(&dir.join("p.oecdb"), &demo_project()).unwrap();
    let before = store.meta();
    let mut set = Changeset::default();
    set.records.insert("data/x/y.json".into(), vec![0xff, 0xfe]);
    assert!(store.commit(&set).is_err());
    assert_eq!(store.meta(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_write_stays_failed() {
    let dir = temp_dir("sticky");
    let path = dir.join("p.oecdb");
    let mut store = SqliteStore::create(&path, &demo_project()).unwrap();
    Connection::open(&path).unwrap().execute_batch("DROP TABLE records").unwrap();
    let mut set = Changeset::default();
    set.records.insert("data/x/y.json".into(), b"{}".to_vec());
    store.commit(&set).unwrap(); // applied in memory; the writer fails
    assert!(store.flush().is_err());
    assert!(store.commit(&Changeset::default()).is_err());
    assert!(store.commit(&Changeset::default()).is_err());
    assert!(store.flush().is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_replaces_an_earlier_project() {
    let dir = temp_dir("again");
    let path = dir.join("p.oecdb");
    let first = demo_project();
    drop(SqliteStore::create(&path, &first).unwrap());
    let mut second = first.clone();
    second.pages.truncate(1);
    let store = SqliteStore::create(&path, &second).unwrap();
    assert!(store.load().unwrap().project == second);
    drop(store);
    assert!(SqliteStore::open(&path).unwrap().load().unwrap().project == second);
    let _ = std::fs::remove_dir_all(&dir);
}
