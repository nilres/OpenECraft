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
