use super::*;
use crate::store::Store;
use openecraft_core::model::{Project, FORMAT};
use std::collections::BTreeMap;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-project-server-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The index of `name` names the older file format before [`FORMAT`]'s.
fn make_older(dir: &Path, name: &str) {
    // The state file of an older server does not tell the files.
    let state = state_file(dir, name);
    let mut kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&state).unwrap()).unwrap();
    kept.as_object_mut().unwrap().remove("files");
    std::fs::write(&state, serde_json::to_string_pretty(&kept).unwrap()).unwrap();
    let path = index(dir, name);
    let text = std::fs::read_to_string(&path).unwrap();
    let written = format!("\"format\": {}", FORMAT.number());
    assert!(text.contains(&written), "{text}");
    std::fs::write(&path, text.replacen(&written, &format!("\"format\": {}", older().number()), 1)).unwrap();
}

fn older() -> FileFormat {
    FileFormat::dated(2026, 12, 21)
}

/// A store with `Plant` in the older format, opened as at the start of the server.
fn older_store(dir: &Path) -> Store {
    let mut store = Store::open(dir).unwrap();
    store.create("Plant", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    make_older(dir, "Plant");
    Store::open(dir).unwrap()
}

/// Every file below `dir` with its content, but for the copies.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path != root.join(DIR) {
                    walk(root, &path, out);
                }
            } else {
                out.insert(path.strip_prefix(root).unwrap().to_path_buf(), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn copies(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(DIR).join("Plant")).map(|found| found.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
    names.sort();
    names
}

fn changed(store: &Store, text: &str) -> Project {
    let mut prj = store.get("Plant").unwrap().project.clone();
    prj.info.description = text.into();
    prj
}

#[test]
fn the_first_save_in_a_newer_format_keeps_the_project_as_it_was_once() {
    let dir = temp_dir("once");
    let mut store = older_store(&dir);
    // Read, opened by a session and saved unchanged: nothing is converted or copied.
    store.reserve_ids("Plant").unwrap();
    let same = store.get("Plant").unwrap().project.clone();
    store.save("Plant", same, "ben", 150).unwrap();
    assert!(!dir.join(DIR).exists());
    let before = files(&dir);
    store.save("Plant", changed(&store, "Upgraded"), "ben", 200).unwrap();
    let copy = dir.join(DIR).join("Plant").join(format!("format{}", older()));
    assert_eq!(files(&copy), before);
    assert_ne!(files(&dir), before);
    // Written in the newest format: no further copy.
    store.save("Plant", changed(&store, "Again"), "ben", 300).unwrap();
    store.reserve_ids("Plant").unwrap();
    let mut store = Store::open(&dir).unwrap();
    store.save("Plant", changed(&store, "After a start"), "ben", 400).unwrap();
    assert_eq!(copies(&dir), [format!("format{}", older())]);
    assert_eq!(files(&copy), before);
    // The copy is no project of the server.
    assert_eq!(store.projects.keys().collect::<Vec<_>>(), ["Plant"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_in_the_newest_format_gets_no_copy() {
    let dir = temp_dir("newest");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    store.save("Plant", changed(&store, "Changed"), "anna", 200).unwrap();
    assert!(!dir.join(DIR).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_whose_copy_fails_is_refused_and_leaves_the_project() {
    let dir = temp_dir("fails");
    let mut store = older_store(&dir);
    // A file where the folder of the copies goes: it cannot be made.
    std::fs::write(dir.join(DIR), "").unwrap();
    let (before, entry) = (files(&dir), store.get("Plant").unwrap().clone());
    let e = store.save("Plant", changed(&store, "Upgraded"), "ben", 200).unwrap_err().to_string();
    assert!(e.contains("was not saved") && e.contains("could not keep a copy"), "{e}");
    assert!(files(&dir) == before && store.get("Plant") == Some(&entry));
    std::fs::remove_file(dir.join(DIR)).unwrap();
    store.save("Plant", changed(&store, "Upgraded"), "ben", 300).unwrap();
    assert_eq!(copies(&dir).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stopped_copy_is_made_again_and_a_complete_one_is_not() {
    let dir = temp_dir("stopped");
    let mut store = older_store(&dir);
    // Stopped while it copied: part of the files.
    let part = dir.join(DIR).join("Plant").join("incomplete.tmp");
    std::fs::create_dir_all(part.join("Plant")).unwrap();
    std::fs::write(part.join("Plant").join("stray.json"), "{}").unwrap();
    let before = files(&dir);
    let copy = keep(&dir, "Plant", FORMAT).unwrap().unwrap();
    assert_eq!((copies(&dir), files(&copy)), (vec![format!("format{}", older())], before.clone()));
    // Stopped after it, before the project was written: the server starts again, a session takes ids.
    store.reserve_ids("Plant").unwrap();
    let mut store = Store::open(&dir).unwrap();
    store.save("Plant", changed(&store, "Upgraded"), "ben", 200).unwrap();
    assert_eq!((copies(&dir).len(), files(&copy)), (1, before));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restored_project_changed_since_gets_a_copy_of_its_own() {
    let dir = temp_dir("restored");
    let mut store = older_store(&dir);
    store.save("Plant", changed(&store, "Upgraded"), "ben", 200).unwrap();
    // Restored as the documents say, and changed by the older server.
    let copy = dir.join(DIR).join("Plant").join(format!("format{}", older()));
    std::fs::remove_dir_all(dir.join("Plant")).unwrap();
    copy_folder(&copy.join("Plant"), &dir.join("Plant")).unwrap();
    std::fs::copy(state_file(&copy, "Plant"), state_file(&dir, "Plant")).unwrap();
    let mut store = Store::open(&dir).unwrap();
    assert_eq!((store.get("Plant").unwrap().revision, store.get("Plant").unwrap().format), (1, older()));
    assert!(store.get("Plant").unwrap().project.info.description != "Upgraded");
    std::fs::write(state_file(&dir, "Plant"), r#"{ "revision": 2, "next_id": 5000000 }"#).unwrap();
    store = Store::open(&dir).unwrap();
    store.save("Plant", changed(&store, "Upgraded again"), "ben", 300).unwrap();
    assert_eq!(copies(&dir), [format!("format{}", older()), format!("format{}.1", older())]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_deleted_project_takes_its_copies_with_it() {
    let dir = temp_dir("deleted");
    let mut store = older_store(&dir);
    store.create("Other", Project::default(), "anna", 100, None).unwrap();
    make_older(&dir, "Other");
    let mut store = Store::open(&dir).unwrap();
    for name in ["Plant", "Other"] {
        let mut prj = store.get(name).unwrap().project.clone();
        prj.info.description = "Upgraded".into();
        store.save(name, prj, "ben", 200).unwrap();
    }
    store.delete("Plant").unwrap();
    assert!(!dir.join(DIR).join("Plant").exists() && dir.join(DIR).join("Other").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_same_changed_files_are_kept_once_and_others_beside_them() {
    let dir = temp_dir("changed");
    let files = |text: &str| Files::from([("pages/1.json".to_string(), text.as_bytes().to_vec()), ("Plant.oecp".to_string(), b"index".to_vec())]);
    // A copy that was stopped is no copy.
    std::fs::create_dir_all(dir.join(DIR).join("Plant/incomplete.tmp/pages")).unwrap();
    std::fs::write(dir.join(DIR).join("Plant/incomplete.tmp/pages/2.json"), "old").unwrap();
    assert_eq!(keep_changed(&dir, "Plant", 7, &files("A")).unwrap(), ".backups/Plant/changed-7");
    assert_eq!(keep_changed(&dir, "Plant", 7, &files("A")).unwrap(), ".backups/Plant/changed-7");
    assert_eq!(keep_changed(&dir, "Plant", 7, &files("B")).unwrap(), ".backups/Plant/changed-7.1");
    assert_eq!(copies(&dir), ["changed-7", "changed-7.1"]);
    let copy = dir.join(DIR).join("Plant/changed-7");
    assert_eq!((std::fs::read(copy.join("pages/1.json")).unwrap(), std::fs::read_dir(copy.join("pages")).unwrap().count()), (b"A".to_vec(), 1));
    let _ = std::fs::remove_dir_all(&dir);
}
