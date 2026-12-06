use super::*;
use openecraft_core::archive::{self, ArchiveOptions};
use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::sample::demo_project;
use openecraft_core::storage;
use openecraft_core::store::layout::ProjectFolder;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-folder-db-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manifest_of(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "oecproj")).unwrap()
}

/// A project folder as PR 4 to 8 wrote it: the manifest, `project.json`, `pages/` and `data/`.
fn write_old_folder(dir: &Path, prj: &Project) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("Plant.oecproj"), r#"{"name": "Plant", "format": 1, "layout": 1, "id": "abc", "standards": ["general"]}"#).unwrap();
    for (name, content) in storage::split(prj).unwrap() {
        let rel = if name == storage::INDEX { "project.json".to_string() } else { name };
        if rel.starts_with("files/") {
            continue;
        }
        let path = dir.join(&rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

#[test]
fn a_folder_keeps_its_rows_in_the_database() {
    register();
    let dir = temp_dir("create").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(dir.join("project.oecdb").is_file());
    assert!(!dir.join("project.json").exists() && !dir.join("pages").exists() && !dir.join("data").exists());
    assert!(dir.join("models").is_dir() && std::fs::read_to_string(dir.join(".gitattributes")).unwrap().contains("*.oecdb binary"));
    assert!(folder.load().unwrap().project == prj);

    // An edit through a save, one through a commit; reopened the project is the same.
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    assert_eq!(folder.save(&edited).unwrap().changed, 1);
    let mut next = edited.clone();
    let id = next.new_id();
    next.pages.push(Page::new(id, "9", "New", PageKind::Schematic));
    next.pages.remove(1);
    folder.commit(&openecraft_core::store::Changeset::between(Some(&edited), &next).unwrap()).unwrap();
    FOLDER_DB.close(&dir.join("project.oecdb"));
    assert!(ProjectFolder::open(&manifest_of(&dir)).unwrap().load().unwrap().project == next);
    // Saving the same project changes nothing.
    assert_eq!(ProjectFolder::open(&manifest_of(&dir)).unwrap().save(&next).unwrap().changed, 0);
    FOLDER_DB.close(&dir.join("project.oecdb"));
}

#[test]
fn a_folder_of_split_files_converts_on_open() {
    register();
    let base = temp_dir("convert");
    let dir = base.join("Plant");
    let prj = demo_project();
    write_old_folder(&dir, &prj);
    let folder = ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap();
    let loaded = folder.load().unwrap();
    assert!(loaded.project == prj);
    // The database holds the rows, the split files are gone, the folder was copied.
    assert!(dir.join("project.oecdb").is_file() && !dir.join("project.json").exists() && !dir.join("pages").exists());
    let backup = base.join("Plant.split.bak");
    assert!(backup.join("project.json").is_file() && backup.join("pages").is_dir() && !backup.join("project.oecdb").exists());
    assert!(ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap().manifest.layout >= 3);
    FOLDER_DB.close(&dir.join("project.oecdb"));
    assert!(ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap().load().unwrap().project == prj);
    // A second open converts nothing and keeps the first backup.
    assert_eq!(std::fs::read_dir(&base).unwrap().count(), 2);
    FOLDER_DB.close(&dir.join("project.oecdb"));
}

#[test]
fn a_save_converts_an_old_folder_too() {
    register();
    let base = temp_dir("convert-save");
    let dir = base.join("Plant");
    let prj = demo_project();
    write_old_folder(&dir, &prj);
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap().save(&edited).unwrap();
    assert!(base.join("Plant.split.bak").join("project.json").is_file() && !dir.join("project.json").exists());
    FOLDER_DB.close(&dir.join("project.oecdb"));
    assert!(ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap().load().unwrap().project == edited);
    FOLDER_DB.close(&dir.join("project.oecdb"));
}

#[test]
fn the_split_files_remain_an_export() {
    register();
    let dir = temp_dir("export").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let out = dir.parent().unwrap().join("split").join("p.oecp");
    folder.export_split(&out).unwrap();
    assert!(out.is_file() && out.parent().unwrap().join("pages").is_dir());
    let (again, _, _) = ProjectFolder::import(&out, &out.parent().unwrap().join("again")).unwrap();
    assert!(again.load().unwrap().project == prj);
    FOLDER_DB.close(&dir.join("project.oecdb"));
    FOLDER_DB.close(&out.parent().unwrap().join("again").join("project.oecdb"));
}

#[test]
fn an_archive_of_a_database_folder_round_trips() {
    register();
    let base = temp_dir("archive");
    let prj = demo_project();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    FOLDER_DB.close(&base.join("plant").join("project.oecdb"));
    let (unpacked, conv) = ProjectFolder::unpack(&bytes, &base.join("copy")).unwrap();
    assert!(!conv.converted() && base.join("copy").join("project.oecdb").is_file() && !base.join("copy").join("project.json").exists());
    // The archive is the original: nothing to back up.
    assert!(!base.join("copy.split.bak").exists());
    assert!(unpacked.load().unwrap().project == prj);
    FOLDER_DB.close(&base.join("copy").join("project.oecdb"));
}

#[test]
fn old_project_files_and_archives_still_open() {
    register();
    let base = temp_dir("old");
    let prj = demo_project();
    let oec = base.join("plant.oec");
    std::fs::write(&oec, prj.to_json()).unwrap();
    let (folder, _, _) = ProjectFolder::import(&oec, &base.join("from-oec")).unwrap();
    assert!(folder.load().unwrap().project == prj);
    let oecz = base.join("plant.oecz");
    std::fs::write(&oecz, archive::archive_with(&prj, &ArchiveOptions::default(), Vec::new())).unwrap();
    let (folder, _, _) = ProjectFolder::import(&oecz, &base.join("from-oecz")).unwrap();
    assert!(folder.load().unwrap().project == prj);
    for name in ["from-oec", "from-oecz"] {
        assert!(base.join(name).join("project.oecdb").is_file());
        FOLDER_DB.close(&base.join(name).join("project.oecdb"));
    }
}

#[test]
fn a_database_without_rows_is_no_project() {
    register();
    let dir = temp_dir("empty").join("plant");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Plant.oecproj"), r#"{"name": "Plant", "layout": 3}"#).unwrap();
    drop(SqliteStore::open(&dir.join("project.oecdb")).unwrap());
    assert!(ProjectFolder::open(&dir.join("Plant.oecproj")).unwrap().load().err().unwrap().contains("holds no project"));
    FOLDER_DB.close(&dir.join("project.oecdb"));
}

#[test]
fn a_save_leaves_no_wal_and_keeps_no_handle() {
    register();
    let dir = temp_dir("wal").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    folder.save(&edited).unwrap();
    assert!(!dir.join("project.oecdb-wal").exists());
    // The file is complete on its own: a copy of it holds the last save.
    let copy = dir.parent().unwrap().join("copy.oecdb");
    std::fs::copy(dir.join("project.oecdb"), &copy).unwrap();
    assert!(SqliteStore::open(&copy).unwrap().rows().get(&format!("pages/{}.json", edited.pages[0].id)).is_some_and(|b| String::from_utf8_lossy(b).contains("(edited)")));
    std::fs::remove_file(&copy).unwrap();
    std::fs::rename(&dir, dir.parent().unwrap().join("moved")).unwrap();
}

#[test]
fn a_save_keeps_rows_another_program_changed() {
    register();
    let dir = temp_dir("foreign").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    folder.load().unwrap();
    // Another program edits the first page in the database.
    let page = format!("pages/{}.json", prj.pages[0].id);
    let mut other = prj.clone();
    other.pages[0].name.push_str(" (other)");
    let theirs = storage::split(&other).unwrap()[&page].clone();
    let mut store = SqliteStore::open(&dir.join("project.oecdb")).unwrap();
    let mut set = openecraft_core::store::Changeset::default();
    set.pages.insert(page.clone(), theirs.clone());
    openecraft_core::store::ProjectStore::commit(&mut store, &set).unwrap();
    drop(store);
    // This editor changes the same page and another one.
    let mut mine = prj.clone();
    mine.pages[0].name.push_str(" (mine)");
    mine.pages[1].name.push_str(" (mine)");
    let saved = folder.save(&mine).unwrap();
    assert_eq!(saved.foreign, 1);
    let rows = SqliteStore::open(&dir.join("project.oecdb")).unwrap().rows().clone();
    assert_eq!(rows[&page], theirs);
    assert!(String::from_utf8_lossy(&rows[&format!("pages/{}.json", prj.pages[1].id)]).contains("(mine)"));
}
