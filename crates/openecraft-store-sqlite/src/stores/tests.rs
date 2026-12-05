use super::super::*;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{conformance, FolderStore, MemoryStore, ProjectFolderStore};
use std::cell::Cell;
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-stores-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new numbered folder for the next store the suite makes.
fn next(dir: &Path, count: &Cell<usize>) -> PathBuf {
    count.set(count.get() + 1);
    let dir = dir.join(count.get().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn every_store_conforms() {
    register();
    let dir = temp_dir("all");
    let demo = demo_project();

    conformance::suite(&demo, |prj| MemoryStore::new(prj).unwrap(), |store| store);

    let (split, count) = (dir.join("split"), Cell::new(0));
    conformance::suite(
        &demo,
        |prj| FolderStore::create(&next(&split, &count).join("plant.oecp"), prj).unwrap(),
        |_| FolderStore::open(&split.join(count.get().to_string()).join("plant.oecp")).unwrap(),
    );

    let (db, count) = (dir.join("sqlite"), Cell::new(0));
    conformance::suite(
        &demo,
        |prj| SqliteStore::create(&next(&db, &count).join("p.oecdb"), prj).unwrap(),
        |store| {
            drop(store);
            SqliteStore::open(&db.join(count.get().to_string()).join("p.oecdb")).unwrap()
        },
    );

    let (folder, count) = (dir.join("folder"), Cell::new(0));
    conformance::suite(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_| ProjectFolderStore::open(&folder.join(count.get().to_string()).join("Plant.oecproj")).unwrap(),
    );

    // Another program changes a row of the database behind the folder's back.
    let (folder, count) = (dir.join("foreign"), Cell::new(0));
    conformance::foreign_change(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_, page, theirs| {
            let mut other = SqliteStore::open(&folder.join(count.get().to_string()).join("project.oecdb")).unwrap();
            let mut set = openecraft_core::store::Changeset::default();
            set.pages.insert(page.into(), theirs.to_vec());
            openecraft_core::store::ProjectStore::commit(&mut other, &set).unwrap();
        },
    );
    let _ = std::fs::remove_dir_all(&dir);
}
