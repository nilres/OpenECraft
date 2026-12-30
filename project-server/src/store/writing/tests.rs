use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-writing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn named(name: &str) -> Project {
    Project { info: openecraft_core::model::ProjectInfo { name: name.into(), ..Default::default() }, ..Default::default() }
}

fn is(store: &Store) -> (u64, String) {
    let entry = store.get("Plant").unwrap();
    (entry.revision, entry.project.info.name.clone())
}

/// A gate that panics once at `point`.
fn panics_at(point: Point) -> Gate {
    let done = AtomicBool::new(false);
    Arc::new(move |at| assert!(at != point || done.swap(true, Ordering::Relaxed), "broken off at {at:?}"))
}

/// A save of "Second" broken off at `point`, with the files read again after it.
fn broken_off(store: &mut Store, point: Point) {
    store.gate = Some(panics_at(point));
    let Begun::Write(write) = store.begin_save("Plant", named("Second"), "anna", 200).unwrap() else { panic!("something to write") };
    store.gate = None;
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write.run())).is_err());
    let read = store.interrupted("Plant").unwrap().read();
    store.reread("Plant", read);
}

#[test]
fn a_save_broken_off_before_its_files_did_not_happen_and_one_after_them_did() {
    for (point, expected) in [(Point::Before, (1, "First")), (Point::Made, (2, "Second"))] {
        let dir = dir(&format!("{point:?}"));
        let mut store = Store::open(&dir).unwrap();
        store.create("Plant", named("First"), "anna", 100, None).unwrap();
        broken_off(&mut store, point);
        let (revision, name) = (expected.0, expected.1.to_string());
        assert_eq!(is(&store), (revision, name.clone()), "{point:?}: memory is what the files hold");
        assert_eq!(is(&Store::open(&dir).unwrap()), (revision, name), "{point:?}: and what a restart serves");
        // The next save works from it, under a number of its own.
        assert_eq!(store.save("Plant", named("Third"), "ben", 300).unwrap(), revision + 1);
        assert_eq!(is(&Store::open(&dir).unwrap()), (revision + 1, "Third".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_save_broken_off_after_an_unrecorded_one_gets_a_number_of_its_own() {
    let dir = dir("unrecorded");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", named("Zero"), "anna", 100, None).unwrap();
    let mut tmp = state_file(&dir, "Plant").into_os_string();
    tmp.push(".tmp");
    std::fs::create_dir_all(Path::new(&tmp).join("x")).unwrap();
    assert!(store.save("Plant", named("First"), "anna", 150).is_err());
    std::fs::remove_dir_all(&tmp).unwrap();
    assert_eq!(is(&store), (2, "First".to_string()));
    broken_off(&mut store, Point::Made);
    assert_eq!(is(&store), (3, "Second".to_string()), "revision 2 is the first one");
    assert_eq!(store.at("Plant", 2).unwrap().info.name, "First");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_broken_off_whose_files_cannot_be_read_is_skipped_and_comes_back() {
    let dir = dir("unreadable");
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", named("First"), "anna", 100, None).unwrap();
    let whole = std::fs::read(index(&dir, "Plant")).unwrap();
    std::fs::write(index(&dir, "Plant"), "{").unwrap();
    let read = store.interrupted("Plant").unwrap().read();
    store.reread("Plant", read);
    assert!(store.get("Plant").is_none() && store.skipped().contains_key("Plant") && store.taken("plant") == Some("Plant"));
    std::fs::write(index(&dir, "Plant"), whole).unwrap();
    for i in 2..5 {
        store.retry_skipped(Instant::now() + RETRY.0 * i * 2);
    }
    assert_eq!(is(&store), (1, "First".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_stays_of_a_create_that_is_broken_off() {
    let dir = dir("create");
    let mut store = Store::open(&dir).unwrap();
    store.gate = Some(panics_at(Point::Made));
    let write = store.begin_create("Plant", named("First"), "anna", 100, None).unwrap();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write.run())).is_err());
    let read = store.interrupted("Plant").unwrap().read();
    store.reread("Plant", read);
    assert!(store.get("Plant").is_none() && !dir.join("Plant").exists());
    store.create("Plant", named("Again"), "anna", 200, None).unwrap();
    assert_eq!(is(&store), (1, "Again".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_skipped_project_is_looked_at_by_one_at_a_time() {
    let dir = dir("one-look");
    std::fs::write(dir.join("Broken.oec"), "{").unwrap();
    let mut store = Store::open(&dir).unwrap();
    let now = Instant::now() + RETRY.0 * 2;
    assert_eq!(store.due_skipped(now).len(), 1);
    assert!(store.due_skipped(now).is_empty(), "under way");
    store.looked("Broken", now, None);
    assert!(store.due_skipped(now).is_empty(), "not due yet");
    assert_eq!(store.due_skipped(now + RETRY.0 * 3).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A store with the demo project, whose first page another program changed: the file of the page and what it has now.
fn changed_elsewhere(name: &str) -> (PathBuf, Store, PathBuf, String) {
    let dir = dir(name);
    let mut store = Store::open(&dir).unwrap();
    store.create("Plant", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
    let page = dir.join("Plant").join(page_name(&store));
    let theirs = rewrite(&page, "Theirs");
    (dir, store, page, theirs)
}

fn page_name(store: &Store) -> String {
    format!("pages/{}.json", store.get("Plant").unwrap().project.pages[0].id)
}

/// Another program sets the description of the page in the file `page`.
fn rewrite(page: &Path, text: &str) -> String {
    let mut read: serde_json::Value = serde_json::from_slice(&std::fs::read(page).unwrap()).unwrap();
    read["description"] = text.into();
    let text = serde_json::to_string_pretty(&read).unwrap();
    std::fs::write(page, &text).unwrap();
    text
}

/// The stored project with the description `text` of its first two pages.
fn described(store: &Store, text: &str) -> Project {
    let mut prj = store.get("Plant").unwrap().project.clone();
    prj.pages[0].description = text.into();
    prj.pages[1].description = text.into();
    prj
}

fn copies(dir: &Path) -> Vec<String> {
    let found = std::fs::read_dir(dir.join(backup::DIR).join("Plant")).into_iter().flatten();
    let mut names: Vec<String> = found.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn the_files_another_program_changed_are_kept_before_a_save_replaces_them() {
    let (dir, mut store, page, theirs) = changed_elsewhere("kept");
    let kept = |copy: &str, store: &Store| std::fs::read_to_string(dir.join(backup::DIR).join("Plant").join(copy).join(page_name(store))).unwrap();
    assert_eq!(store.save("Plant", described(&store, "Ours"), "ben", 200).unwrap(), 2);
    assert!(std::fs::read_to_string(&page).unwrap().contains("Ours"));
    assert_eq!((copies(&dir), kept("changed-2", &store)), (vec!["changed-2".to_string()], theirs.clone()));
    let only = dir.join(backup::DIR).join("Plant").join("changed-2");
    assert_eq!((std::fs::read_dir(&only).unwrap().count(), std::fs::read_dir(only.join("pages")).unwrap().count()), (1, 1), "only what was replaced");
    let note = store.notes()["Plant"].last().unwrap().clone();
    assert!(note.contains(&page_name(&store)) && note.contains(".backups/Plant/changed-2 ") && note.contains(&openecraft_core::document::size_text(theirs.len())), "{note}");
    // A save that replaces nothing keeps nothing; the next change gets a copy of its own, and none goes.
    store.save("Plant", described(&store, "Ours again"), "ben", 300).unwrap();
    assert_eq!(copies(&dir), ["changed-2"]);
    let theirs = rewrite(&page, "Theirs again");
    store.save("Plant", described(&store, "Last"), "ben", 400).unwrap();
    assert_eq!((copies(&dir), kept("changed-4", &store)), (vec!["changed-2".to_string(), "changed-4".to_string()], theirs));
    // They are no project of the server.
    let again = Store::open(&dir).unwrap();
    assert!(again.projects.keys().eq(["Plant"]) && again.skipped().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_whose_copy_of_their_files_fails_replaces_nothing() {
    let (dir, mut store, page, theirs) = changed_elsewhere("no-copy");
    let second = dir.join("Plant").join(format!("pages/{}.json", store.get("Plant").unwrap().project.pages[1].id));
    let as_it_was = std::fs::read(&second).unwrap();
    std::fs::write(dir.join(backup::DIR), "").unwrap();
    let e = store.save("Plant", described(&store, "Ours"), "ben", 200).unwrap_err().to_string();
    assert!(e.contains("could not keep a copy") && e.contains("save it again"), "{e}");
    assert_eq!((std::fs::read_to_string(&page).unwrap(), std::fs::read(&second).unwrap()), (theirs.clone(), as_it_was));
    assert!(store.get("Plant").unwrap().revision == 1 && store.get("Plant").unwrap().project.pages[0].description != "Ours");
    std::fs::remove_file(dir.join(backup::DIR)).unwrap();
    assert_eq!(store.save("Plant", described(&store, "Ours"), "ben", 300).unwrap(), 2);
    assert_eq!(std::fs::read_to_string(dir.join(backup::DIR).join("Plant/changed-2").join(page_name(&store))).unwrap(), theirs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_save_broken_off_between_the_copy_and_the_replacement_loses_neither() {
    let (dir, mut store, page, theirs) = changed_elsewhere("between");
    let project = described(&store, "Ours");
    store.gate = Some(panics_at(Point::Kept));
    let Begun::Write(write) = store.begin_save("Plant", project, "ben", 200).unwrap() else { panic!("something to write") };
    store.gate = None;
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write.run())).is_err());
    let copy = dir.join(backup::DIR).join("Plant/changed-2").join(page_name(&store));
    assert_eq!((std::fs::read_to_string(&page).unwrap(), std::fs::read_to_string(&copy).unwrap()), (theirs.clone(), theirs.clone()));
    // A restart serves what the files hold, as after any save that did not happen.
    let read = store.interrupted("Plant").unwrap().read();
    store.reread("Plant", read);
    for store in [&store, &Store::open(&dir).unwrap()] {
        let pages = &store.get("Plant").unwrap().project.pages;
        assert_eq!((pages[0].description.as_str(), pages[1].description == "Ours"), ("Theirs", false));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_version_written_after_the_copy_gets_a_copy_too() {
    let (dir, mut store, page, theirs) = changed_elsewhere("twice");
    let done = AtomicBool::new(false);
    let written = Arc::new(std::sync::Mutex::new(String::new()));
    store.gate = Some(Arc::new({
        let (page, written) = (page.clone(), written.clone());
        move |at| {
            if at == Point::Kept && !done.swap(true, Ordering::Relaxed) {
                *written.lock().unwrap() = rewrite(&page, "Theirs again");
            }
        }
    }));
    assert_eq!(store.save("Plant", described(&store, "Ours"), "ben", 200).unwrap(), 2);
    let kept = |copy: &str| std::fs::read_to_string(dir.join(backup::DIR).join("Plant").join(copy).join(page_name(&store))).unwrap();
    assert_eq!((kept("changed-2"), kept("changed-2.1")), (theirs, written.lock().unwrap().clone()));
    assert!(std::fs::read_to_string(&page).unwrap().contains("Ours"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file only the server changed when it looked, written by the other program before the save is recorded.
#[test]
fn a_version_written_during_a_save_of_one_page_is_seen_by_the_next_look() {
    use openecraft_core::store::FolderStore;
    let (dir, mut store, page, _) = changed_elsewhere("late");
    // The copy of the first page is the moment in which the second is written.
    let project = described(&store, "Ours");
    let second = dir.join("Plant").join(format!("pages/{}.json", project.pages[1].id));
    let (written, done) = (Arc::new(std::sync::Mutex::new(String::new())), AtomicBool::new(false));
    store.gate = Some(Arc::new({
        let (second, written) = (second.clone(), written.clone());
        move |at| {
            if at == Point::Kept && !done.swap(true, Ordering::Relaxed) {
                *written.lock().unwrap() = rewrite(&second, "Late");
            }
        }
    }));
    store.save("Plant", project, "ben", 200).unwrap();
    let kept: Vec<String> = copies(&dir).iter().filter_map(|copy| std::fs::read_to_string(dir.join(backup::DIR).join("Plant").join(copy).join("pages").join(second.file_name().unwrap())).ok()).collect();
    assert_eq!(kept, [written.lock().unwrap().clone()]);
    assert!([&page, &second].iter().all(|page| std::fs::read_to_string(page).unwrap().contains("Ours")));
    assert!(FolderStore::read(&index(&dir, "Plant")).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_project_leaves_what_the_server_does_not_know_as_it_is() {
    let dir = dir("unknown-folder");
    let mut store = Store::open(&dir).unwrap();
    let other = dir.join("Plant");
    let refused = |store: &mut Store| {
        let e = store.create("Plant", named("First"), "anna", 100, None).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists, "{e}");
        assert!(store.get("Plant").is_none() && !state_file(&dir, "Plant").exists() && !dir.join(NEW).join("Plant").exists());
    };
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("Plant.oecp"), "of somebody else").unwrap();
    refused(&mut store);
    assert_eq!(std::fs::read_to_string(other.join("Plant.oecp")).unwrap(), "of somebody else");
    std::fs::remove_dir_all(&other).unwrap();
    // Neither a file, nor what comes while the project is written.
    std::fs::write(&other, "a file").unwrap();
    refused(&mut store);
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "a file");
    std::fs::remove_file(&other).unwrap();
    store.gate = Some(Arc::new({
        let other = other.clone();
        move |at| if at == Point::Made {
            std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("late.txt"), "late").unwrap();
        }
    }));
    refused(&mut store);
    assert_eq!(std::fs::read_to_string(other.join("late.txt")).unwrap(), "late");
    store.gate = None;
    // An empty folder is nobody's work.
    std::fs::remove_file(other.join("late.txt")).unwrap();
    store.create("Plant", named("First"), "anna", 200, None).unwrap();
    assert_eq!(is(&Store::open(&dir).unwrap()), (1, "First".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that is killed while it writes a new project: the name is free after the start, whatever it left.
#[test]
fn a_create_that_is_killed_does_not_block_its_name() {
    for point in [Some(Point::Before), Some(Point::Made), None] {
        let dir = dir(&format!("killed-create-{point:?}"));
        let mut store = Store::open(&dir).unwrap();
        if let Some(point) = point {
            store.gate = Some(panics_at(point));
            let write = store.begin_create("Plant", openecraft_core::sample::demo_project(), "anna", 100, None).unwrap();
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write.run())).is_err());
        } else {
            // In the middle of the files, and after the state file.
            let pages = dir.join(NEW).join("Plant").join("pages");
            std::fs::create_dir_all(&pages).unwrap();
            std::fs::write(pages.join("999.json"), "{").unwrap();
            std::fs::write(pages.parent().unwrap().join(".oecp-save"), "{\"new\":true,\"index\":\"Plant.oecp\"}").unwrap();
            std::fs::write(state_file(&dir, "Plant"), "{\"revision\": 7}").unwrap();
        }
        assert!(!dir.join("Plant").exists());
        let mut store = Store::open(&dir).unwrap();
        assert!(store.projects.is_empty() && store.skipped().is_empty(), "{point:?}");
        store.create("Plant", named("Again"), "anna", 200, None).unwrap();
        // The next save knows the files where they are now.
        assert_eq!(store.save("Plant", named("Saved"), "anna", 300).unwrap(), 2);
        assert!(store.notes().is_empty() && copies(&dir).is_empty());
        assert_eq!(is(&Store::open(&dir).unwrap()), (2, "Saved".to_string()));
        assert!(!dir.join("Plant/pages/999.json").exists() && !dir.join(NEW).join("Plant").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// What a finished save could not do is told until it can.
#[test]
fn why_a_recorded_save_is_not_finished_is_told_until_it_is() {
    let (dir, mut store, ..) = changed_elsewhere("told");
    let files = store.tracked["Plant"].clone();
    let written = |unfinished: Option<&str>, entry: Entry| Written { name: "Plant".into(), kind: Kind::Finish, entry, files: files.clone(), notes: Vec::new(), made: true, due: false, unfinished: unfinished.map(Into::into), error: None };
    let entry = store.get("Plant").unwrap().clone();
    store.finish(written(Some("no room for a copy"), entry.clone())).unwrap();
    assert!(store.notes()["Plant"].iter().any(|note| note.contains("not in the files yet") && note.contains("no room for a copy")));
    store.finish(written(None, entry)).unwrap();
    assert!(!store.notes().contains_key("Plant"));
    let _ = std::fs::remove_dir_all(&dir);
}
