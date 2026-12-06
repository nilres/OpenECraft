use super::super::*;
use openecraft_core::model::PageKind;
use openecraft_core::sample::demo_project;
use openecraft_core::store::layout::ProjectFolder;
use std::path::PathBuf;
use std::process::Command;

const STEPS: usize = 3;
const BULK: usize = 300;

/// The project after `k` commits of the child: 1 edits a page, 2 adds `BULK` pages, 3 removes
/// a third of them again.
fn state(k: usize) -> Project {
    let mut prj = demo_project();
    if k >= 1 {
        prj.pages[0].name.push_str(" (edit 1)");
    }
    if k >= 2 {
        for n in 0..BULK {
            let id = prj.new_id();
            prj.pages.push(Page::new(id, &format!("bulk {n}"), "crash test", PageKind::Schematic));
        }
    }
    if k >= 3 {
        let first = prj.pages.len() - BULK;
        let mut i = 0;
        prj.pages.retain(|_| {
            i += 1;
            i - 1 < first || !(i - 1 - first).is_multiple_of(3)
        });
        prj.pages[0].name.push_str(" (edit 3)");
    }
    prj
}

/// The role of the child: runs the commit loop until the fault point kills it. Does nothing in a normal run.
#[test]
fn crash_child() {
    let Ok(dir) = std::env::var("OECDB_CRASH_DIR") else { return };
    let mut store = SqliteStore::create(&Path::new(&dir).join("p.oecdb"), &state(0)).unwrap();
    store.flush().unwrap();
    println!("done 0");
    for k in 1..=STEPS {
        store.commit(&Changeset::between(Some(&state(k - 1)), &state(k)).unwrap()).unwrap();
        store.flush().unwrap();
        println!("done {k}");
    }
}

/// Runs the child with the abort at `point` of write number `write` (1 is the creation of the
/// database); returns the last commit it reported done.
fn run_child(test: &str, dir: &Path, point: &str, write: usize) -> usize {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env("OECDB_CRASH_DIR", dir)
        .env("OECDB_ABORT", format!("{point}:{write}"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the child was to abort at {point}:{write}");
    // A libtest panic exits with 101; an abort has no such code on Unix and Windows.
    assert_ne!(out.status.code(), Some(101), "the child panicked: {err}");
    assert!(err.contains(&format!("abort {point}")), "the fault point {point}:{write} never fired: {err}");
    let text = String::from_utf8_lossy(&out.stdout);
    // The harness may print its own text before the first line.
    text.lines().filter_map(|l| l.rsplit_once("done ")?.1.parse().ok()).max().expect("the child reported no commit")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-crash-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A kill inside the write of commit `k` (write `k + 1`), before or after its transaction commits.
fn kill_at(point: &str, k: usize) {
    let dir = temp_dir(&format!("{point}-{k}"));
    let done = run_child("sqlite::crash::tests::crash_child", &dir, point, k + 1);
    assert_eq!(done, k - 1, "commit {k} was acknowledged before its write ended");
    let path = dir.join("p.oecdb");
    let db = Connection::open(&path).unwrap();
    let check: String = db.pragma_query_value(None, "integrity_check", |r| r.get(0)).unwrap();
    assert_eq!(check, "ok");
    drop(db);
    let store = SqliteStore::open(&path).unwrap();
    // All or nothing: a kill before the commit leaves the state before, one after it the state after.
    let want = if point == "before_commit" { k - 1 } else { k };
    assert!(store.load().unwrap().project == state(want), "{point} in commit {k} must leave state {want}");
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kill_during_a_commit_leaves_the_state_before() {
    for k in 1..=STEPS {
        kill_at("before_commit", k);
    }
}

#[test]
fn a_kill_after_a_commit_leaves_the_state_after() {
    for k in 1..=STEPS {
        kill_at("after_commit", k);
    }
}

/// The role of the child of the folder test: the same commits, through a project folder.
#[test]
fn crash_folder_child() {
    let Ok(dir) = std::env::var("OECDB_CRASH_DIR") else { return };
    crate::register();
    let folder = ProjectFolder::create_at(&Path::new(&dir).join("p").join("P.oecproj"), &state(0)).unwrap();
    println!("done 0");
    for k in 1..=STEPS {
        folder.commit(&Changeset::between(Some(&state(k - 1)), &state(k)).unwrap()).unwrap();
        println!("done {k}");
    }
}

/// A kill inside the write of commit `k` of a project folder: it opens with the project before
/// or after the commit, never with a mix.
fn kill_folder_at(point: &str, k: usize) {
    let dir = temp_dir(&format!("folder-{point}-{k}"));
    let done = run_child("sqlite::crash::tests::crash_folder_child", &dir, point, k + 1);
    assert_eq!(done, k - 1, "commit {k} was acknowledged before its write ended");
    let manifest = dir.join("p").join("P.oecproj");
    crate::register();
    let want = if point == "before_commit" { k - 1 } else { k };
    assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == state(want), "{point} in commit {k} must leave state {want}");
    openecraft_core::store::database().unwrap().close(&dir.join("p").join("project.oecdb"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kill_during_a_save_of_a_folder_leaves_the_project_before() {
    for k in 1..=STEPS {
        kill_folder_at("before_commit", k);
    }
}

#[test]
fn a_kill_after_a_save_of_a_folder_leaves_the_project_after() {
    for k in 1..=STEPS {
        kill_folder_at("after_commit", k);
    }
}

/// A kill while the folder is made leaves no database in place: the folder holds no project, not an empty one.
#[test]
fn a_kill_while_a_folder_is_made_leaves_no_database() {
    let dir = temp_dir("folder-create");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "sqlite::crash::tests::crash_folder_child", "--nocapture", "--test-threads=1"])
        .env("OECDB_CRASH_DIR", &dir)
        .env("OECDB_ABORT", "before_commit:1")
        .output()
        .unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("abort before_commit"));
    assert!(!dir.join("p").join("project.oecdb").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
