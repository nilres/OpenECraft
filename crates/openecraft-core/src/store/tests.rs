use super::*;
use crate::fsys::FileSystem as _;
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

/// The project after `edit` and what the history found it changed.
fn edited(old: &Project, edit: impl FnOnce(&mut Project)) -> (Project, ChangeSet) {
    let mut history = crate::history::History::new(old);
    let rev = history.rev;
    let mut new = old.clone();
    edit(&mut new);
    assert!(history.track(&new, true), "the edit changes the project");
    (history.committed().clone(), history.changes_since(rev))
}

type Edit = Box<dyn Fn(&mut Project)>;

/// Edits of every kind a fold meets: a page, a page added, one removed, the order of the
/// pages, a field beside them, a cable in its group file.
fn edits() -> Vec<(&'static str, Edit)> {
    vec![
        ("page", Box::new(|p: &mut Project| p.pages[1].name.push_str(" (edited)"))),
        (
            "added",
            Box::new(|p: &mut Project| {
                let id = p.new_id();
                p.pages.push(crate::model::Page::new(id, "99", "New", crate::model::PageKind::Schematic));
            }),
        ),
        (
            "removed",
            Box::new(|p: &mut Project| {
                p.pages.remove(2);
            }),
        ),
        ("order", Box::new(|p: &mut Project| p.pages.swap(0, 1))),
        ("field", Box::new(|p: &mut Project| p.info.name.push_str(" (renamed)"))),
        ("cable", Box::new(|p: &mut Project| p.cables[0].description = "changed".into())),
    ]
}

fn with_cables() -> Project {
    let mut prj = demo_project();
    for tag in ["-W901", "-W902"] {
        let id = prj.new_id();
        prj.cables.push(crate::model::Cable { id, tag: tag.into(), ..Default::default() });
    }
    prj
}

#[test]
fn the_changes_of_the_pages_touched_are_those_of_a_whole_comparison() {
    let old = with_cables();
    for (name, edit) in edits() {
        let (new, set) = edited(&old, edit);
        assert!(touched_pages(&old, &new, &set).is_some(), "{name}: the operations name the pages");
        let touched = Changeset::touched_in(&old, &new, &set, &storage::nothing_present).unwrap();
        let whole = Changeset::between(Some(&old), &new).unwrap();
        assert!(touched == whole, "{name}");
    }
    // Without knowing what changed, the project is compared whole.
    let (new, _) = edited(&old, |p| p.pages[0].name.push('!'));
    assert_eq!(touched_pages(&old, &new, &ChangeSet::all()), None);
}

/// The files of a folder on a memory file system by their path in it, without those of the
/// app that are no project files.
fn project_files(fs: &fsys::MemoryFs, dir: &Path) -> Files {
    let own = |rel: &str| rel.starts_with("journal/") || rel.starts_with(".cache/") || rel.ends_with(".oecproj") || rel == "backup.oecz";
    fs.files()
        .into_iter()
        .filter_map(|path| Some((path.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/"), path.clone())))
        .filter(|(rel, _)| !own(rel))
        .filter_map(|(rel, path)| Some((rel, fs.read(&path).ok()?)))
        .collect()
}

#[test]
fn a_fold_writes_only_the_files_the_operations_touched() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    ProjectFolderStore::create_in(&mem, &manifest, &demo_project()).unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let before = project_files(&fs, dir);
    let id = old.pages[1].id;
    let (new, set) = edited(&old, |p| p.pages[1].name.push_str(" (edited)"));
    let changes = store.touched(&old, &new, &set).unwrap();
    let page = format!("pages/{id}.json");
    assert_eq!(changes.pages.keys().collect::<Vec<_>>(), vec![&page], "the page touched, not the others");
    assert!(changes.removed.is_empty());
    let saved = store.commit_folded(&changes, Some(7), &fold::Retry::default()).unwrap();
    assert_eq!(saved, Saved { changed: 1, foreign: 0 });
    let after = project_files(&fs, dir);
    let written: Vec<&String> = after.iter().filter(|(rel, content)| before.get(*rel) != Some(content)).map(|(rel, _)| rel).collect();
    assert_eq!(written, vec![&page]);
    assert_eq!(fs.read(&dir.join("journal/seq.json")).unwrap(), journal::seq_json(7), "the folded number in the same step");
    assert_eq!(journal::last_seq(&*fs, dir).unwrap(), 7);
    assert!(fs.read(&dir.join(integrity::HASHES)).is_ok());
    assert!(!fs.exists(&dir.join(fold::JOURNAL)));
    assert!(ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project == new);
}

#[test]
fn a_fold_leaves_the_files_a_full_save_writes() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let old = with_cables();
    for (n, (name, edit)) in edits().into_iter().enumerate() {
        let (folded, saved) = (PathBuf::from(format!("/{n}/folded/Plant.oecproj")), PathBuf::from(format!("/{n}/saved/Plant.oecproj")));
        ProjectFolderStore::create_in(&mem, &folded, &old).unwrap();
        ProjectFolderStore::create_in(&mem, &saved, &old).unwrap();
        let mut store = ProjectFolderStore::open_in(&mem, &folded).unwrap();
        let base = store.load().unwrap().project;
        let (new, set) = edited(&base, edit);
        let changes = store.touched(&base, &new, &set).unwrap();
        store.commit_folded(&changes, Some(1), &fold::Retry::default()).unwrap();
        let mut full = ProjectFolderStore::open_in(&mem, &saved).unwrap();
        full.load().unwrap();
        full.save(&new).unwrap();
        let (a, b) = (project_files(&fs, folded.parent().unwrap()), project_files(&fs, saved.parent().unwrap()));
        assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{name}");
        assert!(a == b, "{name}: the same bytes");
    }
}

#[test]
fn a_file_another_program_changed_is_merged_by_a_fold_not_overwritten() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    ProjectFolderStore::create_in(&mem, &manifest, &with_cables()).unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let (first, second) = (old.cables.len() - 2, old.cables.len() - 1);
    // Another program changes the second cable in the group file both share.
    let mut theirs = old.clone();
    theirs.cables[second].description = "theirs".into();
    let group = storage::group_path("data/cables", old.cables[second].id);
    assert_eq!(group, storage::group_path("data/cables", old.cables[first].id), "one group file");
    fs.write(&dir.join(&group), &storage::split(&theirs).unwrap()[&group]).unwrap();
    // The fold changes the first one.
    let (new, set) = edited(&old, |p| p.cables[first].description = "ours".into());
    let changes = store.touched(&old, &new, &set).unwrap();
    let saved = store.commit_folded(&changes, Some(3), &fold::Retry::default()).unwrap();
    assert_eq!(saved.foreign, 0, "merged record by record");
    let read = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project;
    assert_eq!(read.cables[first].description, "ours");
    assert_eq!(read.cables[second].description, "theirs", "their change is kept");
    // A page file of another program is kept as theirs and counted.
    let id = old.pages[1].id;
    fs.write(&dir.join(format!("pages/{id}.json")), b"{\"theirs\":true}").unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let (newer, set) = edited(&new, |p| p.pages[1].name.push('!'));
    let changes = store.touched(&new, &newer, &set).unwrap();
    let saved = store.commit_folded(&changes, Some(4), &fold::Retry::default()).unwrap();
    assert_eq!(saved.foreign, 1);
    assert_eq!(fs.read(&dir.join(format!("pages/{id}.json"))).unwrap(), b"{\"theirs\":true}");
}
