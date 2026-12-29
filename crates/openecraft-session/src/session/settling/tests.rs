use super::*;
use crate::session::folding::{gated, names, open, rarely, rename_page, threads};
use openecraft_core::store::fold;
use std::time::{Duration, Instant};

/// Frames of the editor until nothing is left to wait for.
fn until_settled(s: &mut Session) {
    let start = Instant::now();
    while !s.settle(true, true) {
        assert!(start.elapsed() < Duration::from_secs(30), "waited in vain");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Another program has the turn of the folder: what leaves the project waits in the frames, not on the window's thread.
#[test]
fn the_window_does_not_wait_for_the_lock_before_the_project_is_left() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-settle-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("plant.oecproj");
    ProjectFolderStore::create(&manifest, &openecraft_core::sample::demo_project()).unwrap();
    let load = || ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let mut s = Session::new(Project::default(), None);
    s.replace(load(), Some(manifest.display().to_string()), None);
    s.set_runner(Some(threads()));
    rarely(&mut s);
    assert!(s.is_settled());
    let held = fold::turn(&openecraft_core::fsys::Native, &dir).unwrap();
    rename_page(&mut s, 0, "First");
    assert!(!s.is_settled() && !s.settle(true, true) && s.folding.is_some());
    rename_page(&mut s, 1, "Meanwhile");
    assert!(!s.settle(true, true));
    drop(held);
    until_settled(&mut s);
    // What came since goes with the last fold.
    s.stop_settling();
    until_settled(&mut s);
    assert!(!s.dirty() && !s.leaves_unsaved());
    assert_eq!(names(&load()), ["First", "Meanwhile"]);
    // A job that rewrites the folder starts without a fold.
    let writes = s.store_writes();
    let hold = s.hold_files().unwrap();
    assert_eq!(s.store_writes(), writes);
    assert!(!s.is_settled(), "leaving waits for that job");
    drop(hold);
    assert!(s.is_settled());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another program, or the user, does not pause: only what was there when the project was to be left is waited for.
#[test]
fn a_step_before_every_frame_does_not_hold_up_leaving() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_page(&mut s, 0, "First");
    gated.set(|g| g.pass = Some(1));
    assert!(!s.settle(true, true) && s.folding.is_some());
    let (start, mut n) = (Instant::now(), 0);
    let mut step = |s: &mut Session| {
        n += 1;
        rename_page(s, 1, &format!("Step {n}"));
        s.settle(true, true)
    };
    assert!(!step(&mut s) && !step(&mut s), "the fold is slow");
    gated.set(|g| g.pass = None);
    while !step(&mut s) {
        assert!(start.elapsed() < Duration::from_secs(30), "waited in vain");
        std::thread::sleep(Duration::from_millis(1));
    }
    let writes = s.store_writes();
    assert!(writes <= 2, "one fold is enough, a second one if a step came before the first was taken");
    // None is started for the later ones while other projects are waited for.
    s.set_fold_times(FoldTimes { idle: Duration::ZERO, longest: Duration::ZERO });
    assert!(step(&mut s) && step(&mut s) && s.folding.is_none() && s.store_writes() == writes);
    drop(s);
    let left = open(gated.fs.clone());
    assert_eq!(names(&left.prj), ["First", &format!("Step {n}")], "with the last fold");
}

/// Only the project that is left ends what the user is doing, once.
#[test]
fn an_edit_under_way_goes_on_while_a_project_is_left() {
    let begin = |s: &mut Session, name: &str| s.prj.test_edit().pages[1].name = name.into();
    for leaves in [false, true] {
        let (_gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 0, "First");
        begin(&mut s, "Begun");
        s.settle(leaves, false);
        assert_eq!((s.has_open_ops(), s.is_left()), (!leaves, leaves));
        if leaves {
            begin(&mut s, "Begun again");
        }
        let start = Instant::now();
        while !s.settle(leaves, false) {
            assert!(start.elapsed() < Duration::from_secs(30), "waited in vain");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(s.has_open_ops(), "it holds up nothing and goes on");
    }
}

/// It failed beside the window: what asks next is not made to wait for another try, the last one is made on leaving.
#[test]
fn a_fold_that_failed_is_not_tried_again_on_the_windows_thread() {
    let (gated, mut s) = gated();
    s.set_clock(|| 1);
    rarely(&mut s);
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "First");
    until_settled(&mut s);
    assert!(s.folder_failed() && s.dirty() && s.leaves_unsaved());
    gated.set(|g| g.full = false);
    let writes = s.store_writes();
    assert!(!s.fold_committed());
    assert_eq!(s.store_writes(), writes);
    s.keep_committed();
    assert!(s.store_writes() == writes && s.needs_copy(), "the copy stored has it");
    drop(s);
    assert_eq!(names(&open(gated.fs.clone()).prj)[0], "First");
}

#[test]
fn a_session_without_a_folder_or_a_runner_has_nothing_to_wait_for() {
    let mut s = Session::new(openecraft_core::sample::demo_project(), None);
    s.set_runner(Some(threads()));
    rename_page(&mut s, 0, "First");
    assert!(s.is_settled() && s.dirty());
    let (_gated, mut s) = gated();
    rarely(&mut s);
    s.set_runner(None);
    rename_page(&mut s, 0, "First");
    assert!(s.is_settled() && s.fold_committed());
}

/// The write of a branch does not come back: nothing that needs its file waits for it on the window's thread.
#[test]
fn a_branch_is_settled_once_its_file_has_the_steps_or_failed() {
    let (gated, mut s) = gated();
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    assert!(s.is_settled());
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    assert!(!s.settle(true, true) && s.is_folding());
    gated.open();
    until_settled(&mut s);
    s.stop_settling();
    assert!(s.is_settled() && !s.dirty());
    // A write that fails is told; it does not keep the window waiting.
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "Second");
    until_settled(&mut s);
    s.stop_settling();
    assert!(s.is_settled() && s.dirty());
    gated.set(|g| g.full = false);
    s.leave_branch().unwrap();
    s.enter_branch("b").unwrap();
    assert_eq!(names(&s.prj)[0], "Second");
}

/// After a sync of the library: the fold is started and not waited for.
#[test]
fn a_fold_is_started_without_a_wait() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    s.fold_soon();
    assert!(s.folding.is_some());
    rename_page(&mut s, 1, "Second");
    s.fold_soon();
    gated.open();
    s.finish_fold();
    s.fold_soon();
    s.finish_fold();
    assert_eq!(names(&open(gated.fs.clone()).prj), ["First", "Second"]);
    // One that failed a moment ago is not tried again.
    s.set_clock(|| 1);
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "Third");
    until_settled(&mut s);
    s.stop_settling();
    let writes = s.store_writes();
    gated.set(|g| g.full = false);
    s.fold_soon();
    s.fold_settled();
    assert!(s.folding.is_none() && s.store_writes() == writes && s.folder_failed());
}
