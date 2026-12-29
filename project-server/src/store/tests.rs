use super::*;
use openecraft_core::model::{FORMAT, NEWEST_FORMAT};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-project-server-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn create_save_and_reload() {
    let dir = temp_dir("reload");
    let mut store = Store::open(&dir).unwrap();
    assert!(store.projects.is_empty());
    let mut prj = Project::default();
    prj.info.name = "Plant".into();
    store.create("Plant 1", prj.clone(), "anna", 100, None).unwrap();
    assert_eq!(store.get("Plant 1").unwrap().revision, 1);
    let first = store.reserve_ids("Plant 1").unwrap();
    assert_eq!(store.get("Plant 1").unwrap().next_id, first + ID_BLOCK);

    // Unchanged project: same revision.
    let same = store.get("Plant 1").unwrap().project.clone();
    assert_eq!(store.save("Plant 1", same, "ben", 200).unwrap(), 1);
    prj.info.name = "Plant (changed)".into();
    assert_eq!(store.save("Plant 1", prj, "ben", 200).unwrap(), 2);
    assert!(store.save("missing", Project::default(), "ben", 200).is_err());

    let reloaded = Store::open(&dir).unwrap();
    let entry = reloaded.get("Plant 1").unwrap();
    assert_eq!(entry.revision, 2);
    assert_eq!(entry.next_id, first + ID_BLOCK);
    assert_eq!(entry.project.info.name, "Plant (changed)");
    // The folder of the project is a normal split project.
    let index = dir.join("Plant 1").join("Plant 1.oecp");
    assert_eq!(FolderStore::open(&index).unwrap().load().unwrap().project.info.name, "Plant (changed)");
    assert!(dir.join("Plant 1").join("pages").is_dir());
    assert!(!dir.join("Plant 1.oec").exists());

    let mut store = reloaded;
    store.delete("Plant 1").unwrap();
    assert!(store.delete("Plant 1").is_err());
    assert!(!dir.join("Plant 1").exists() && !dir.join("Plant 1.state.json").exists());
    assert!(Store::open(&dir).unwrap().projects.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ignores_other_files() {
    let dir = temp_dir("other");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    std::fs::write(dir.join(".hidden.oec"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("backup")).unwrap();
    std::fs::write(dir.join("backup").join("other.oecp"), "{}").unwrap();
    let store = Store::open(&dir).unwrap();
    assert!(store.projects.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_writes_only_the_files_that_changed() {
    let dir = temp_dir("changed");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let folder = dir.join("p");
    let page = |store: &Store, i: usize| folder.join("pages").join(format!("{}.json", store.get("p").unwrap().project.pages[i].id));
    let modified = |path: &Path| std::fs::metadata(path).unwrap().modified().unwrap();
    let (first, second) = (page(&store, 0), page(&store, 1));
    let before = (modified(&first), modified(&second), std::fs::read(&second).unwrap());
    std::thread::sleep(std::time::Duration::from_millis(50));

    let mut prj = store.get("p").unwrap().project.clone();
    prj.pages[0].description = "Changed".into();
    store.save("p", prj, "ben", 200).unwrap();
    assert!(modified(&first) > before.0);
    assert_eq!((modified(&second), std::fs::read(&second).unwrap()), (before.1, before.2));
    // Reserving ids touches the id counter only.
    store.reserve_ids("p").unwrap();
    assert_eq!(modified(&second), before.1);
    assert!(Store::open(&dir).unwrap().get("p").unwrap() == store.get("p").unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_project_of_the_server_replaces_files_changed_by_another_program() {
    let dir = temp_dir("foreign");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let id = store.get("p").unwrap().project.pages[0].id;
    let page = dir.join("p").join("pages").join(format!("{id}.json"));
    let mut text = std::fs::read_to_string(&page).unwrap();
    text.insert(text.len() - 1, ' ');
    std::fs::write(&page, text).unwrap();
    // The same page is saved by the server: its content counts.
    let mut prj = store.get("p").unwrap().project.clone();
    prj.pages[0].description = "Server".into();
    assert_eq!(store.save("p", prj.clone(), "ben", 200).unwrap(), 2);
    assert!(Store::open(&dir).unwrap().get("p").unwrap().project == store.get("p").unwrap().project);
    assert_eq!(store.get("p").unwrap().project.pages[0].description, "Server");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The project `p` with the page `i` changed by another program in its file; the path and the content of that.
fn changed_page(dir: &Path, store: &Store, i: usize) -> (PathBuf, String) {
    let id = store.get("p").unwrap().project.pages[i].id;
    let page = dir.join("p").join("pages").join(format!("{id}.json"));
    let mut text = std::fs::read_to_string(&page).unwrap();
    text.insert(text.len() - 1, ' ');
    std::fs::write(&page, &text).unwrap();
    (page, text)
}

#[test]
fn a_save_replaces_only_the_files_it_changed_too_and_tells_the_administrators_which() {
    let dir = temp_dir("foreign-both");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let (both, _) = changed_page(&dir, &store, 0);
    let (theirs, content) = changed_page(&dir, &store, 1);
    let stem = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
    // A save was stopped before the page took its place: the note on it says that the version of the other program is kept.
    let journal = serde_json::json!({ "index": "p.oecp", "new": false, "write": [format!("pages/{}", stem(&both))], "remove": [], "blake3": ["new"], "before": ["before"], "removed": [] });
    std::fs::write(dir.join("p").join(".oecp-save"), journal.to_string()).unwrap();
    let mut prj = store.get("p").unwrap().project.clone();
    prj.pages[0].description = "Server".into();
    assert_eq!(store.save("p", prj, "ben", 200).unwrap(), 2);
    assert!(std::fs::read_to_string(&both).unwrap().contains("Server"));
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), content, "a page only the other program changed stays");
    let notes = &store.notes()["p"];
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("its version is kept") && notes[1].contains("were replaced"), "{notes:?}");
    assert!(notes.iter().all(|note| note.contains(&stem(&both)) && !note.contains(&stem(&theirs))), "{notes:?}");
    // The next save has nothing to replace.
    let mut prj = store.get("p").unwrap().project.clone();
    prj.pages[0].description = "Again".into();
    store.save("p", prj, "ben", 300).unwrap();
    assert_eq!((store.notes()["p"].len(), std::fs::read_to_string(&theirs).unwrap()), (2, content));
    assert_eq!(Store::open(&dir).unwrap().get("p").unwrap().project.pages[0].description, "Again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_note_is_told_once_a_day() {
    let mut notes = BTreeMap::new();
    note(&mut notes, "p", vec!["a".into()]);
    assert_eq!(note(&mut notes, "p", vec!["a".into()]), notes["p"], "the text as it is kept");
    assert!(notes["p"].len() == 1 && notes["p"][0].starts_with("20") && notes["p"][0].ends_with(": a"), "{notes:?}");
    notes.get_mut("p").unwrap()[0] = "2026-01-02: a".into();
    note(&mut notes, "p", vec!["a".into()]);
    assert_eq!(notes["p"].len(), 2);
}

/// Another program holds a page while it is saved: readable, but not to be replaced.
#[cfg(windows)]
#[test]
fn a_recorded_save_is_told_until_the_server_finished_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp_dir("unfinished");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let id = store.get("p").unwrap().project.pages[0].id;
    let page = dir.join("p").join("pages").join(format!("{id}.json"));
    let hold = || std::fs::OpenOptions::new().read(true).share_mode(1).open(&page).unwrap();
    // Two pages: a save of one file has no record, it is made or not.
    let save = |store: &mut Store, text: &str| {
        let mut prj = store.get("p").unwrap().project.clone();
        prj.pages[0].description = text.into();
        prj.pages[1].description = text.into();
        store.save("p", prj, "ben", 200).unwrap()
    };
    let on_disk = || std::fs::read_to_string(&page).unwrap();

    let held = hold();
    assert_eq!(save(&mut store, "First"), 2);
    assert!(!on_disk().contains("First"));
    assert!(store.notes()["p"].len() == 1 && store.notes()["p"][0].contains("not in the files yet"), "{:?}", store.notes());
    assert!(store.due_unfinished(Instant::now()).is_empty(), "not at once");
    store.retry_unfinished(Instant::now() + RETRY.0);
    assert!(!on_disk().contains("First") && store.notes()["p"].len() == 1, "{:?}", store.notes());
    assert!(store.due_unfinished(Instant::now() + RETRY.0).is_empty(), "the wait grows");
    drop(held);
    store.retry_unfinished(Instant::now() + RETRY.0 * 2);
    assert!(on_disk().contains("First") && store.notes().is_empty(), "{:?}", store.notes());
    assert!(store.unfinished.is_empty() && store.get("p").unwrap().revision == 2);

    // Another program changes the page before the save took its place: the confirmed save counts as at every save, and is in
    // the files before a restart could take the other version.
    let held = hold();
    save(&mut store, "Second");
    drop(held);
    let theirs = on_disk().replacen("First", "Theirs", 1);
    std::fs::write(&page, &theirs).unwrap();
    store.retry_unfinished(Instant::now() + RETRY.0);
    assert!(on_disk().contains("Second") && !on_disk().contains("Theirs"));
    let notes = &store.notes()["p"];
    assert!(notes.len() == 2 && notes[0].contains("the one of the save is not in the files") && notes[1].contains("were replaced"), "{notes:?}");
    assert!(store.unfinished.is_empty());
    let again = Store::open(&dir).unwrap();
    assert_eq!((again.get("p").unwrap().project.pages[0].description.as_str(), again.get("p").unwrap().revision), ("Second", 3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save of one file has no record: while another program holds that file it is not made, and says so.
#[cfg(windows)]
#[test]
fn a_save_whose_only_file_is_held_is_not_made() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp_dir("held-only");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let mut prj = store.get("p").unwrap().project.clone();
    let page = dir.join("p").join("pages").join(format!("{}.json", prj.pages[0].id));
    prj.pages[0].description = "Server".into();
    let before = all_files(&dir);
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&page).unwrap();
    let e = store.save("p", prj.clone(), "ben", 200).unwrap_err().to_string();
    assert!(e.contains("was not saved") && e.contains("save it again"), "{e}");
    assert!(all_files(&dir) == before, "nothing is left beside the files");
    assert!(store.get("p").unwrap().revision == 1 && store.unfinished.is_empty());
    assert!(store.notes()["p"].len() == 1 && store.notes()["p"][0].contains("A save failed"), "{:?}", store.notes());
    drop(held);
    assert_eq!(store.save("p", prj, "ben", 300).unwrap(), 2);
    assert!(std::fs::read_to_string(&page).unwrap().contains("Server"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_cannot_be_read_for_a_moment_replaces_nothing() {
    let dir = temp_dir("foreign-held");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let (theirs, content) = changed_page(&dir, &store, 1);
    let mut prj = store.get("p").unwrap().project.clone();
    prj.pages[0].description = "Server".into();
    // The record of a stopped save cannot be read: a folder has its name.
    let held = dir.join("p").join(".oecp-save");
    std::fs::create_dir(&held).unwrap();
    let before = all_files(&dir);
    let e = store.save("p", prj.clone(), "ben", 200).unwrap_err().to_string();
    assert!(e.contains("was not saved") && e.contains("save it again"), "{e}");
    assert!(all_files(&dir) == before && store.get("p").unwrap().revision == 1, "nothing is written, the project is as it was");
    assert!(store.notes()["p"][0].contains("A save failed"), "a file nobody can read is told to the administrators");
    // It can be read a moment later: the same save goes on.
    let freed = std::thread::spawn({
        let held = held.clone();
        move || {
            std::thread::sleep(Duration::from_millis(50));
            std::fs::remove_dir(held).unwrap();
        }
    });
    assert_eq!(store.save("p", prj, "ben", 210).unwrap(), 2);
    freed.join().unwrap();
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), content, "what only the other program changed stays");
    assert_eq!(Store::open(&dir).unwrap().get("p").unwrap().project.pages[0].description, "Server");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn project_files_of_earlier_versions_are_converted() {
    let dir = temp_dir("convert");
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Old plant".into();
    std::fs::write(dir.join("Plant.oec"), prj.to_json()).unwrap();
    std::fs::write(dir.join("Plant.state.json"), r#"{ "revision": 7, "next_id": 5000000 }"#).unwrap();

    let store = Store::open(&dir).unwrap();
    let entry = store.get("Plant").unwrap();
    assert_eq!((entry.revision, entry.next_id), (7, 5_000_000));
    // The counter of the project is the one of the state file.
    prj.next_id = 5_000_000;
    assert!(entry.project == prj);
    assert!(dir.join("Plant").join("Plant.oecp").is_file());
    // The project file is kept, but no longer read.
    assert!(!dir.join("Plant.oec").exists() && dir.join("Plant.oec.bak").is_file());
    let again = Store::open(&dir).unwrap();
    assert_eq!(again.projects.len(), 1);
    assert!(again.get("Plant").unwrap().project == prj);

    // A project file next to the folder of the project is left alone.
    std::fs::write(dir.join("Plant.oec"), Project::default().to_json()).unwrap();
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.get("Plant").unwrap().project.info.name, "Old plant");
    assert!(dir.join("Plant.oec").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ids_never_go_below_the_project() {
    let mut store = Store::in_memory();
    let prj = Project { next_id: 500, ..Default::default() };
    store.create("p", prj, "anna", 100, None).unwrap();
    let first = store.reserve_ids("p").unwrap();
    assert!(first >= 500);
    assert!(store.reserve_ids("p").unwrap() >= first + ID_BLOCK);
}

#[test]
fn earlier_revisions_are_kept_for_a_while() {
    let mut store = Store::in_memory();
    store.create("p", Project::default(), "anna", 100, None).unwrap();
    for i in 0..KEPT_REVISIONS + 2 {
        let mut prj = store.get("p").unwrap().project.clone();
        prj.info.name = format!("v{i}");
        store.save("p", prj, "ben", 200).unwrap();
    }
    let current = store.get("p").unwrap().revision;
    assert_eq!(store.at("p", current).unwrap().info.name, format!("v{}", KEPT_REVISIONS + 1));
    assert_eq!(store.at("p", current - 1).unwrap().info.name, format!("v{}", KEPT_REVISIONS));
    assert!(store.at("p", current - KEPT_REVISIONS as u64).is_some());
    assert!(store.at("p", 1).is_none(), "too old");
    store.delete("p").unwrap();
    assert!(store.at("p", current - 1).is_none());
}

#[test]
fn keeps_who_created_and_changed() {
    let dir = temp_dir("meta");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", Project::default(), "anna", 100, None).unwrap();
    assert_eq!(store.get("p").unwrap().meta, ProjectMeta::created("anna", 100));
    // Reserving ids and saving the same content change nobody's project.
    store.reserve_ids("p").unwrap();
    let same = store.get("p").unwrap().project.clone();
    store.save("p", same, "ben", 200).unwrap();
    assert_eq!(store.get("p").unwrap().meta, ProjectMeta::created("anna", 100));
    let mut prj = store.get("p").unwrap().project.clone();
    prj.info.name = "changed".into();
    store.save("p", prj, "ben", 200).unwrap();
    let meta = ProjectMeta { created_by: "anna".into(), created_at: 100, changed_by: "ben".into(), changed_at: 200 };
    assert_eq!(store.get("p").unwrap().meta, meta);
    assert_eq!(Store::open(&dir).unwrap().get("p").unwrap().meta, meta);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn old_state_files_have_unknown_metadata() {
    let dir = temp_dir("old-meta");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", Project::default(), "anna", 100, None).unwrap();
    std::fs::write(dir.join("p.state.json"), r#"{"revision": 4, "next_id": 9}"#).unwrap();
    let mut store = Store::open(&dir).unwrap();
    assert_eq!(store.get("p").unwrap().meta, ProjectMeta::default());
    // The first change is known, the creation stays unknown.
    let mut prj = store.get("p").unwrap().project.clone();
    prj.info.name = "changed".into();
    assert_eq!(store.save("p", prj, "ben", 200).unwrap(), 5);
    let meta = ProjectMeta { changed_by: "ben".into(), changed_at: 200, ..Default::default() };
    assert_eq!(Store::open(&dir).unwrap().get("p").unwrap().meta, meta);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_project_has_the_format() {
    let dir = temp_dir("content-format");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    let mut prj = Project::default();
    prj.standards.libraries.entry("iec".into()).or_default().plot_frame.push(Default::default());
    assert_eq!(prj.format, FORMAT);
    assert_eq!(store.save("Plant", prj.clone(), "anna", 200).unwrap(), 2);
    assert_eq!(store.get("Plant").unwrap().project.format, FORMAT);
    assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().project.format, FORMAT);
    assert_eq!(store.save("Plant", Project::default(), "anna", 300).unwrap(), 3);
    assert_eq!(store.get("Plant").unwrap().project.format, FORMAT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_of_an_older_format_keeps_its_format_until_a_save_writes_it() {
    let dir = temp_dir("older-folder");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    assert_eq!(store.get("Plant").unwrap().format, FORMAT);
    let path = index(&dir, "Plant");
    let older = openecraft_core::model::FileFormat::dated(2026, 12, 21);
    let text = std::fs::read_to_string(&path).unwrap();
    let written = format!("\"format\": {}", FORMAT.number());
    assert!(text.contains(&written), "{text}");
    std::fs::write(&path, text.replacen(&written, &format!("\"format\": {}", older.number()), 1)).unwrap();
    let mut store = Store::open(&dir).unwrap();
    let entry = store.get("Plant").unwrap();
    assert_eq!((entry.format, entry.project.format), (older, FORMAT));
    // A session opened takes ids: the files stay those of the older format, an unchanged save is no revision.
    store.reserve_ids("Plant").unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("\"format\": {}", older.number())));
    let (revision, unchanged) = (store.get("Plant").unwrap().revision, store.get("Plant").unwrap().project.clone());
    assert_eq!(store.save("Plant", unchanged, "anna", 150).unwrap(), revision);
    assert_eq!(store.get("Plant").unwrap().format, older);
    let entry = store.get("Plant").unwrap();
    let mut prj = entry.project.clone();
    prj.info.description = "Upgraded".into();
    store.save("Plant", prj, "anna", 200).unwrap();
    assert_eq!(store.get("Plant").unwrap().format, FORMAT);
    assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().format, FORMAT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_of_a_newer_format_is_not_accepted_and_not_opened() {
    let dir = temp_dir("newer");
    let mut store = Store::open(&dir).unwrap();
    let newer = Project { format: NEWEST_FORMAT + 1, ..Default::default() };
    let err = store.create("Plant", newer.clone(), "anna", 100, None).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert!(err.to_string().contains("Update the server"), "{err}");
    assert!(store.get("Plant").is_none() && !dir.join("Plant").exists());
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    assert_eq!(store.save("Plant", newer, "anna", 200).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert_eq!(store.get("Plant").unwrap().revision, 1);
    // A file of a newer version in the data directory is skipped and left alone; the other projects open.
    // Its sections are of a kind this version cannot read: the format is checked first.
    let text = Project::default().to_json().replacen(&format!("\"format\": {},", FORMAT.number()), &format!("\"format\": {}, \"sections\": 7,", (NEWEST_FORMAT + 1).number()), 1);
    assert!(text.contains(&format!("\"format\": {},", (NEWEST_FORMAT + 1).number())));
    assert!(Project::read_json(&text).is_err());
    std::fs::write(dir.join("Legacy.oec"), &text).unwrap();
    let reopened = Store::open(&dir).unwrap();
    assert!(reopened.get("Legacy").is_none() && reopened.get("Plant").is_some());
    assert_eq!(std::fs::read_to_string(dir.join("Legacy.oec")).unwrap(), text);
    // So is a split project whose index names a newer format: it does not stop the start.
    let mut store = reopened;
    store.create("Newer", Project::default(), "anna", 300, None).unwrap();
    let index = index(&dir, "Newer");
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    file["project"]["format"] = (NEWEST_FORMAT + 1).into();
    let text = serde_json::to_string(&file).unwrap();
    std::fs::write(&index, &text).unwrap();
    let mut reopened = Store::open(&dir).unwrap();
    assert!(reopened.get("Newer").is_none() && reopened.get("Plant").is_some());
    assert_eq!(std::fs::read_to_string(&index).unwrap(), text);
    // Its name stays taken: a new project does not write over (or remove) its files.
    assert_eq!(reopened.taken("newer"), Some("Newer"));
    assert_eq!(reopened.taken("Legacy"), Some("Legacy"));
    let err = reopened.create("Newer", Project::default(), "ben", 400, None).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(&index).unwrap(), text);
    assert!(reopened.get("Newer").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The files below `dir` with their content.
fn all_files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(all_files(&path));
        } else {
            found.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    found
}

#[test]
fn a_damaged_project_is_skipped_with_its_files_as_they_are_and_the_others_are_served() {
    let dir = temp_dir("damaged");
    let mut store = Store::open(&dir).unwrap();
    for name in ["Good", "Index", "Page", "State", "Lost"] {
        let mut prj = Project::default();
        let id = prj.new_id();
        prj.pages.push(openecraft_core::model::Page::new(id, "1", "One", openecraft_core::model::PageKind::Schematic));
        store.create(name, prj, "anna", 100, None).unwrap();
    }
    let mut folders = store.folders().clone();
    folders.create("Secret").unwrap();
    folders.place("State", "Secret").unwrap();
    store.set_folders(folders).unwrap();
    std::fs::write(index(&dir, "Index"), "{\"project\"").unwrap();
    let page = std::fs::read_dir(dir.join("Page/pages")).unwrap().next().unwrap().unwrap().path();
    std::fs::write(page, "half").unwrap();
    std::fs::write(state_file(&dir, "State"), "").unwrap();
    std::fs::remove_file(index(&dir, "Lost")).unwrap();
    std::fs::write(dir.join("Legacy.oec"), "{\"pages\": [").unwrap();
    let before = all_files(&dir);

    let mut store = Store::open(&dir).unwrap();
    assert_eq!(store.projects.keys().collect::<Vec<_>>(), ["Good"]);
    assert_eq!(store.skipped().keys().collect::<Vec<_>>(), ["Index", "Legacy", "Lost", "Page", "State"]);
    assert!(store.skipped().values().all(|why| !why.is_empty()));
    // A skipped project keeps its folder, its name and its files, also from a new project of its name.
    assert_eq!(store.folders().of("State"), "Secret");
    for name in store.skipped().keys().cloned().collect::<Vec<_>>() {
        assert_eq!(store.taken(&name.to_lowercase()), Some(name.as_str()));
        assert_eq!(store.create(&name, Project::default(), "ben", 200, None).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    }
    assert!(all_files(&dir) == before, "the files are as they were");
    // The others go on as before.
    let changed = Project { info: openecraft_core::model::ProjectInfo { name: "New".into(), ..Default::default() }, ..Default::default() };
    assert_eq!(store.save("Good", changed, "anna", 300).unwrap(), 2);
    // Repaired, it is served again.
    std::fs::remove_file(state_file(&dir, "State")).unwrap();
    assert!(Store::open(&dir).unwrap().get("State").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn damaged_folders_are_not_written_over_and_the_projects_are_served() {
    let dir = temp_dir("damaged-folders");
    Store::open(&dir).unwrap().create("Plant", Project::default(), "anna", 100, None).unwrap();
    let damaged = "{\"projects\": {\"Plant\": \"Customers\"";
    std::fs::write(dir.join(tree::FILE), damaged).unwrap();
    let mut store = Store::open(&dir).unwrap();
    assert!(store.get("Plant").is_some() && store.folders().list().is_empty());
    let mut folders = Folders::default();
    folders.create("New").unwrap();
    let err = store.set_folders(folders).unwrap_err().to_string();
    // Told to every user who may sort the projects: without the paths of the server.
    assert!(err.contains("could not read them") && !err.contains(dir.to_str().unwrap()), "{err}");
    assert!(store.folders().list().is_empty());
    store.create("Other", Project::default(), "anna", 100, None).unwrap();
    store.delete("Plant").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(tree::FILE)).unwrap(), damaged);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder in the place of the state file of `Plant` keeps it from being written.
fn block_state(dir: &Path) -> impl FnOnce() {
    let (state, kept) = (state_file(dir, "Plant"), dir.join("kept"));
    std::fs::rename(&state, &kept).unwrap();
    std::fs::create_dir_all(state.join("x")).unwrap();
    move || {
        std::fs::remove_dir_all(&state).unwrap();
        std::fs::rename(&kept, &state).unwrap();
    }
}

#[test]
fn a_save_whose_state_is_not_written_keeps_revision_and_content_together() {
    for again in [false, true] {
        let dir = temp_dir(if again { "state-again" } else { "state-restart" });
        let mut store = Store::open(&dir).unwrap();
        store.create("Plant", Project::default(), "anna", 100, None).unwrap();
        let free = block_state(&dir);
        let changed = Project { info: openecraft_core::model::ProjectInfo { name: "Changed".into(), ..Default::default() }, ..Default::default() };
        let err = store.save("Plant", changed.clone(), "anna", 200).unwrap_err().to_string();
        assert!(err.contains("the project is saved") && err.contains("revision 2"), "{err}");
        assert_eq!((store.get("Plant").unwrap().revision, store.get("Plant").unwrap().project.info.name.as_str()), (2, "Changed"));
        assert!(store.save("Plant", changed.clone(), "anna", 250).is_err(), "still not recorded");
        free();
        if again {
            // The same project saved again writes the record.
            assert_eq!(store.save("Plant", changed, "anna", 300).unwrap(), 2);
            assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().meta.changed_by, "anna");
        }
        // After a restart the content has its revision, not that of the project before; and it stays.
        for _ in 0..2 {
            let store = Store::open(&dir).unwrap();
            assert_eq!((store.get("Plant").unwrap().revision, store.get("Plant").unwrap().project.info.name.as_str()), (2, "Changed"), "saved again: {again}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_second_save_waits_until_the_first_is_recorded() {
    let dir = temp_dir("state-second");
    let named = |name: &str| Project { info: openecraft_core::model::ProjectInfo { name: name.into(), ..Default::default() }, ..Default::default() };
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    let free = block_state(&dir);
    assert!(store.save("Plant", named("First"), "anna", 200).unwrap_err().to_string().contains("is saved"));
    assert!(store.save("Plant", named("Second"), "ben", 210).unwrap_err().to_string().starts_with("not saved"));
    free();
    // Revision 2 is the first one, before and after a restart.
    for store in [&store, &Store::open(&dir).unwrap()] {
        assert_eq!((store.get("Plant").unwrap().revision, store.get("Plant").unwrap().project.info.name.as_str()), (2, "First"));
    }
    assert_eq!(store.save("Plant", named("Second"), "ben", 220).unwrap(), 3);
    assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().revision, 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_raised_revision_that_is_not_recorded_at_the_start_holds_the_next_save_up() {
    for retried in [false, true] {
        let dir = temp_dir(if retried { "state-start-retry" } else { "state-start" });
        let named = |name: &str| Project { info: openecraft_core::model::ProjectInfo { name: name.into(), ..Default::default() }, ..Default::default() };
        let mut store = Store::open(&dir).unwrap();
        store.create("Plant", named("First"), "anna", 100, None).unwrap();
        // The state file can be read but not written: a folder in the place of its temporary file.
        let mut tmp = state_file(&dir, "Plant").into_os_string();
        tmp.push(".tmp");
        std::fs::create_dir_all(Path::new(&tmp).join("x")).unwrap();
        assert!(store.save("Plant", named("Second"), "anna", 200).unwrap_err().to_string().contains("is saved"));
        let whole = std::fs::read(index(&dir, "Plant")).unwrap();
        if retried {
            std::fs::write(index(&dir, "Plant"), "{").unwrap();
        }
        let mut store = Store::open(&dir).unwrap();
        if retried {
            std::fs::write(index(&dir, "Plant"), whole).unwrap();
            for i in 1..3 {
                store.retry_skipped(Instant::now() + RETRY.0 * i * 2);
            }
        }
        let is = |store: &Store| (store.get("Plant").unwrap().revision, store.get("Plant").unwrap().project.info.name.clone());
        assert_eq!(is(&store), (2, "Second".to_string()));
        let e = store.save("Plant", named("Third"), "ben", 210).unwrap_err().to_string();
        assert!(e.starts_with("not saved") && e.contains("administrator"), "{e}");
        assert_eq!(is(&Store::open(&dir).unwrap()), (2, "Second".to_string()), "no revision has two contents");
        std::fs::remove_dir_all(&tmp).unwrap();
        assert_eq!(store.save("Plant", named("Third"), "ben", 220).unwrap(), 3);
        assert_eq!(is(&Store::open(&dir).unwrap()), (3, "Third".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_note_told_again_and_again_pushes_no_other_out() {
    let dir = temp_dir("notes");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    store.notes.insert("Plant".into(), vec![dated("a save was lost")]);
    for name in [".gitattributes", ".gitignore"] {
        std::fs::remove_file(dir.join("Plant").join(name)).unwrap();
        std::fs::create_dir_all(dir.join("Plant").join(format!("{name}.tmp/x"))).unwrap();
    }
    for i in 0..30 {
        let changed = Project { info: openecraft_core::model::ProjectInfo { name: i.to_string(), ..Default::default() }, ..Default::default() };
        store.save("Plant", changed, "anna", 200 + i).unwrap();
    }
    assert_eq!((store.notes()["Plant"].len(), store.notes()["Plant"][0].ends_with(": a save was lost")), (3, true));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_is_made_although_a_file_beside_the_project_cannot_be_written() {
    let dir = temp_dir("beside");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    std::fs::remove_file(dir.join("Plant/.gitattributes")).unwrap();
    std::fs::create_dir_all(dir.join("Plant/.gitattributes.tmp/x")).unwrap();
    let changed = Project { info: openecraft_core::model::ProjectInfo { name: "Changed".into(), ..Default::default() }, ..Default::default() };
    assert_eq!(store.save("Plant", changed, "anna", 200).unwrap(), 2);
    assert!(store.notes()["Plant"][0].contains(".gitattributes"), "told to the administrators");
    let again = Store::open(&dir).unwrap();
    assert_eq!((again.get("Plant").unwrap().revision, again.get("Plant").unwrap().project.info.name.as_str()), (2, "Changed"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restart_keeps_the_revision_of_a_project_nobody_else_changed() {
    let dir = temp_dir("fingerprint");
    let mut store = Store::open(&dir).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    store.create("Plant", prj.clone(), "anna", 100, None).unwrap();
    for i in 0..3 {
        prj.pages[0].description = format!("{i}");
        prj.pages.remove(1);
        prj.devices.values_mut().next().unwrap().description = format!("{i}");
        let revision = store.save("Plant", prj.clone(), "anna", 200).unwrap();
        store.reserve_ids("Plant").unwrap();
        assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().revision, revision);
    }
    // Files another program changed are a revision of their own.
    let revision = store.get("Plant").unwrap().revision;
    let page = dir.join(format!("Plant/pages/{}.json", prj.pages[0].id));
    let text = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, text.replacen("\"2\"", "\"theirs\"", 1)).unwrap();
    assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().revision, revision + 1);
    assert_eq!(Store::open(&dir).unwrap().get("Plant").unwrap().revision, revision + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_skipped_project_is_tried_again_and_served_once_it_can_be_read() {
    let dir = temp_dir("retry");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", Project::default(), "anna", 100, None).unwrap();
    let mut folders = store.folders().clone();
    folders.create("A").unwrap();
    folders.place("Plant", "A").unwrap();
    store.set_folders(folders).unwrap();
    let whole = std::fs::read(index(&dir, "Plant")).unwrap();
    std::fs::write(index(&dir, "Plant"), "{").unwrap();
    let mut store = Store::open(&dir).unwrap();
    let start = Instant::now();
    store.retry_skipped(start + RETRY.0 * 2);
    assert!(store.skipped().contains_key("Plant"), "still damaged");
    std::fs::write(index(&dir, "Plant"), whole).unwrap();
    store.retry_skipped(start + RETRY.0 * 3);
    assert!(store.get("Plant").is_none(), "not due yet: the wait doubles");
    // A backup is being copied over it: read only once the files stay as they are.
    for i in 5..8 {
        std::fs::write(dir.join("Plant/README"), "x".repeat(i as usize)).unwrap();
        store.retry_skipped(start + RETRY.0 * i);
        assert!(store.get("Plant").is_none(), "its files change");
    }
    store.retry_skipped(start + RETRY.0 * 8);
    assert!(store.get("Plant").is_some() && store.skipped().is_empty());
    assert_eq!(store.folders().of("Plant"), "A");
    let _ = std::fs::remove_dir_all(&dir);
}

/// No test cuts the power: the order of the calls is what makes a confirmed save outlast it.
#[test]
fn a_state_file_is_flushed_before_it_takes_its_place() {
    let fs = fsys::MemoryFs::logged();
    write(&fs, Path::new("/data/Plant.state.json"), "{}").unwrap();
    let calls = fs.calls();
    let placed = calls.iter().position(|call| matches!(call, fsys::Call::Rename(..))).unwrap();
    // Its content; the name it was written under is about to go.
    assert!(fsys::unflushed(&calls[..placed]).iter().all(|open| open == Path::new("/data")) && fsys::unflushed(&calls).is_empty(), "{calls:?}");
}

#[test]
fn the_folders_are_kept_and_a_deleted_project_leaves_them() {
    let dir = temp_dir("folders");
    let mut store = Store::open(&dir).unwrap();
    for name in ["Plant 1", "Plant 2"] {
        store.create(name, Project::default(), "anna", 100, None).unwrap();
    }
    let mut folders = store.folders().clone();
    folders.create("Customers/Customer A").unwrap();
    folders.place("Plant 1", "Customers/Customer A").unwrap();
    folders.place("Plant 2", "Customers").unwrap();
    store.set_folders(folders).unwrap();
    store.delete("Plant 2").unwrap();
    let reloaded = Store::open(&dir).unwrap();
    assert_eq!(reloaded.folders().list(), ["Customers", "Customers/Customer A"]);
    assert_eq!(reloaded.folders().of("Plant 1"), "Customers/Customer A");
    assert!(!reloaded.folders().projects.contains_key("Plant 2"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_last_saves_are_told_with_their_user_after_a_restart_too() {
    use openecraft_core::collab::Target;
    let dir = temp_dir("saves");
    let mut store = Store::open(&dir).unwrap();
    store.create("p", Project::default(), "anna", 100, None).unwrap();
    assert!(store.get("p").unwrap().saves.is_empty());
    let change = |store: &mut Store, user: &str, name: String| {
        let mut prj = store.get("p").unwrap().project.clone();
        prj.info.name = name;
        store.save("p", prj, user, 200).unwrap()
    };
    let revision = change(&mut store, "ben", "changed".into());
    // The same content is no save.
    assert_eq!(change(&mut store, "eve", "changed".into()), revision);
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.get("p").unwrap().saves, [Saved { revision, user: "ben".into(), at: 200, targets: vec![Target::Project] }]);
    let mut store = store;
    for i in 0..KEPT_SAVES {
        change(&mut store, "ben", format!("v{i}"));
    }
    let entry = store.get("p").unwrap();
    assert_eq!((entry.saves.len(), entry.saves.last().unwrap().revision), (KEPT_SAVES, entry.revision));
    let _ = std::fs::remove_dir_all(&dir);
}
