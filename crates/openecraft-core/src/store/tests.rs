use super::*;
use crate::sample::{demo_project, EXAMPLES};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new numbered folder for the next store the suite makes.
fn next(dir: &Path, count: &std::cell::Cell<usize>) -> PathBuf {
    count.set(count.get() + 1);
    let dir = dir.join(count.get().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One conformance suite over every store: memory, split folder and project folder.
#[test]
fn every_store_conforms() {
    let dir = temp_dir("all");
    let demo = demo_project();

    conformance::suite(&demo, |prj| MemoryStore::new(prj).unwrap(), |store| store);

    let (split, count) = (dir.join("split"), std::cell::Cell::new(0));
    conformance::suite(
        &demo,
        |prj| FolderStore::create(&next(&split, &count).join("plant.oecp"), prj).unwrap(),
        |_| FolderStore::open(&split.join(count.get().to_string()).join("plant.oecp")).unwrap(),
    );

    let (folder, count) = (dir.join("folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| folder.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_| ProjectFolderStore::open(&manifest(count.get())).unwrap(),
    );
    // Another program changes a page file behind the folder's back.
    conformance::foreign_change(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_, page, theirs| std::fs::write(folder.join(count.get().to_string()).join(page), theirs).unwrap(),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder stores on a memory file system run the same suite as on the disk.
#[test]
fn the_folder_stores_conform_on_a_memory_file_system() {
    let demo = demo_project();
    let mem: Fs = fsys::MemoryFs::shared();

    let (root, count) = (PathBuf::from("/mem/split"), std::cell::Cell::new(0));
    let index = |n: usize| root.join(n.to_string()).join("plant.oecp");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            FolderStore::create_in(&mem, &index(count.get()), prj).unwrap()
        },
        |_| FolderStore::open_in(&mem, &index(count.get())).unwrap(),
    );

    let (root, count) = (PathBuf::from("/mem/folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| root.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&mem, &manifest(count.get()), prj).unwrap()
        },
        |_| ProjectFolderStore::open_in(&mem, &manifest(count.get())).unwrap(),
    );
    conformance::foreign_change(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&mem, &manifest(count.get()), prj).unwrap()
        },
        |_, page, theirs| mem.write(&manifest(count.get()).parent().unwrap().join(page), theirs).unwrap(),
    );
}

/// The folder stores on the mirror of the browser's private file system (`fsys::mirror`):
/// a store is reopened from what reached the disk only, the log of the mirror replayed
/// through its encoding as the worker of the page replays it and the folder of the store
/// read back alone, as the worker reads it.
#[test]
fn the_folder_stores_conform_on_the_mirror_of_the_browser() {
    use fsys::mirror::{self, Batch, MirrorFs};
    let demo = demo_project();
    let disk = fsys::MemoryFs::shared();
    let mirror = std::cell::RefCell::new(std::sync::Arc::new(MirrorFs::new(1)));
    // The disk takes the changes of the mirror; a new mirror reads the folder back.
    let reload = |folder: &Path| {
        let batch = Batch::decode(&mirror.borrow().take().encode().unwrap()).unwrap();
        for change in &batch.changes {
            mirror::apply(&*disk, change).unwrap();
        }
        assert!(mirror.borrow().confirm(batch.mirror, batch.last()));
        let fresh = MirrorFs::new(1);
        fresh.load(mirror::snapshot(&*disk, folder).unwrap()).unwrap();
        *mirror.borrow_mut() = std::sync::Arc::new(fresh);
    };
    let fs = || -> Fs { mirror.borrow().clone() };

    let (root, count) = (PathBuf::from("/opfs/split"), std::cell::Cell::new(0));
    let index = |n: usize| root.join(n.to_string()).join("plant.oecp");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            FolderStore::create_in(&fs(), &index(count.get()), prj).unwrap()
        },
        |store| {
            drop(store);
            reload(index(count.get()).parent().unwrap());
            FolderStore::open_in(&fs(), &index(count.get())).unwrap()
        },
    );

    let (root, count) = (PathBuf::from("/opfs/folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| root.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&fs(), &manifest(count.get()), prj).unwrap()
        },
        |store| {
            drop(store);
            reload(manifest(count.get()).parent().unwrap());
            ProjectFolderStore::open_in(&fs(), &manifest(count.get())).unwrap()
        },
    );
    // Another store of the page writes through the same mirror. A change another tab
    // makes on the disk is not seen before the folder is read again (the plan's
    // "Several tabs": the Web Lock keeps such a tab read only).
    conformance::foreign_change(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&fs(), &manifest(count.get()), prj).unwrap()
        },
        |_, page, theirs| fs().write(&manifest(count.get()).parent().unwrap().join(page), theirs).unwrap(),
    );
    reload(Path::new("/opfs"));
    assert!(disk.files().len() > 100, "the stores reached the disk through the log");
}

/// The change times of a mirror restart with every load of the page: a stamp saved by
/// one load never holds for a file changed on the disk before the next (another tab),
/// even with the same size.
#[test]
fn a_stamp_of_an_earlier_mirror_does_not_hold() {
    use crate::storage::stamps::{self, Stamp};
    use fsys::mirror::{snapshot, MirrorFs};
    use fsys::FileSystem;
    let (disk, dir) = (fsys::MemoryFs::new(), Path::new("/opfs/p"));
    disk.create_dir_all(dir).unwrap();
    disk.write(&dir.join("page.json"), b"{\"v\":1}").unwrap();
    let first = MirrorFs::new(1);
    first.load(snapshot(&disk, dir).unwrap()).unwrap();
    let stat = first.stat(&dir.join("page.json")).unwrap();
    assert_eq!(stat.modified, None, "the mirror reports no change time");
    // Taken long after the file changed: not racy, so only the missing time can make
    // the stamp fail.
    let taken = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);
    let stamp = Stamp::new(&stat, stamps::hash(b"{\"v\":1}"), Some(taken));
    disk.write(&dir.join("page.json"), b"{\"v\":2}").unwrap();
    let second = MirrorFs::new(2);
    second.load(snapshot(&disk, dir).unwrap()).unwrap();
    let now = second.stat(&dir.join("page.json")).unwrap();
    assert_eq!(now.len, stat.len);
    assert!(!stamp.holds(&now, std::time::Duration::from_millis(1)), "the file is read and its change found");
}

#[test]
fn changes_between_match_the_split_files() {
    let old = demo_project();
    let mut new = old.clone();
    new.pages[0].name.push_str(" (edited)");
    let all = Changeset::between(None, &old).unwrap();
    assert!(all.removed.is_empty());
    let mut files = Files::new();
    for set in [&all.pages, &all.records, &all.files] {
        files.extend(set.clone());
    }
    assert!(files == storage::split(&old).unwrap());
    let (changed, _) = storage::split_since(&new, Some(&old)).unwrap();
    let set = Changeset::between(Some(&old), &new).unwrap();
    let mut got = set.pages.clone();
    got.extend(set.records.clone());
    got.extend(set.files.clone());
    assert!(got == changed);
    assert!(set.pages.len() == 1 && set.removed.is_empty());
}

#[test]
fn example_projects_commit_and_reload() {
    for example in EXAMPLES {
        let prj = (example.build)();
        let mut store = MemoryStore::default();
        store.commit(&Changeset::between(None, &prj).unwrap()).unwrap();
        assert!(store.load().unwrap().project == prj, "{}", prj.info.name);
    }
}

#[test]
fn a_failed_folder_commit_leaves_the_store_as_it_was() {
    let dir = temp_dir("failed");
    let prj = demo_project();
    let mut store = FolderStore::create(&dir.join("plant.oecp"), &prj).unwrap();
    let before = store.meta();
    // A file where a folder of the format is needed.
    std::fs::remove_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("pages"), b"in the way").unwrap();
    let mut new = prj.clone();
    new.pages[0].name.push_str(" (edited)");
    assert!(store.commit(&Changeset::between(Some(&prj), &new).unwrap()).is_err());
    assert_eq!(store.meta(), before);
    assert!(store.load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn the_original_is_kept_under_a_name_of_its_own() {
    let dir = temp_dir("backup-names");
    let file = dir.join("old.oec");
    let conv = Conversion { from: 0, steps: Vec::new() };
    std::fs::write(&file, "now").unwrap();
    std::fs::write(dir.join("old.oec.format0.bak"), "another original").unwrap();
    // The bytes as they were read, not as the file is now.
    let kept = backup_original(&file, &conv, Some(b"read")).unwrap().unwrap();
    assert_eq!(kept, dir.join("old.oec.format0.1.bak"));
    assert_eq!(std::fs::read(&kept).unwrap(), b"read");
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap(), "another original");
    // The same original is kept once; the name the question shows is the one written.
    assert_eq!(backup_path(&file, 0, b"read").unwrap(), kept);
    assert_eq!(backup_original(&file, &conv, Some(b"read")).unwrap(), Some(kept));
    // Nothing converted: nothing read or written.
    assert_eq!(backup_original(&dir.join("missing.oec"), &Conversion { from: crate::model::FORMAT, steps: Vec::new() }, None).unwrap(), None);
    // A file that is gone needs no copy; one that cannot be read refuses.
    assert_eq!(backup_original(&dir.join("missing.oec"), &conv, None).unwrap(), None);
    std::fs::create_dir_all(dir.join("folder.oec")).unwrap();
    assert!(backup_original(&dir.join("folder.oec"), &conv, None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
