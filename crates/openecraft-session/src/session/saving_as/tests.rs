use super::*;
use crate::session::folding::{gated, lines, manifest, names, open, rarely, rename_page, threads, Gated};
use openecraft_core::engine::{PropRef, Value};
use openecraft_core::fsys::MemoryFs;
use openecraft_core::sample::demo_project;

fn target() -> PathBuf {
    PathBuf::from("/projects/copy/copy.oecproj")
}

fn load(fs: &Fs, manifest: &Path) -> Project {
    ProjectFolderStore::open_in(fs, manifest).unwrap().load().unwrap().project
}

fn opened(fs: &Fs, manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace_in(Some(fs.clone()), load(fs, manifest), Some(manifest.display().to_string()), None);
    s
}

fn save_as(s: &mut Session) -> bool {
    s.save_as_beside(&target().display().to_string())
}

fn is_there(gated: &Gated) -> bool {
    gated.fs.is_file(&target())
}

#[test]
fn the_window_goes_on_while_the_new_folder_is_written_and_the_edits_go_there_too() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let id = s.prj.info.id.clone();
    rename_page(&mut s, 0, "First");
    s.fold_now();
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s));
    assert!(gated.stopped(&s) && s.is_saving() && s.is_folding() && s.dirty());
    assert!(s.take_saved_as().is_none() && s.saving_to() == Some(target().as_path()));
    assert!(s.has_folder_of(&target()) && s.has_folder_of(&manifest()), "no other window opens either");
    assert!(!save_as(&mut s) && s.hold_files().is_err(), "one at a time");
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert_eq!((s.file_name.as_deref(), s.prj.info.id.as_str(), lines(&*gated.fs)), (manifest().to_str(), id.as_str(), 1), "still in the folder before, whose journal has the edit");
    gated.open();
    s.wait_folded();
    s.commit(true);
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())));
    assert_eq!((s.take_saved_as(), s.saving_to(), s.file_name.as_deref()), (None, None, target().to_str()));
    let files: Fs = gated.fs.clone();
    s.finish_fold();
    assert!(!s.dirty() && !s.is_folding());
    let copy = load(&files, &target());
    assert_eq!((names(&copy), &copy.info.id), (["First", "Second"], &s.prj.info.id));
    assert_ne!(copy.info.id, id);
    rename_page(&mut s, 1, "Third");
    s.fold_now();
    s.undo();
    s.undo();
    s.fold_now();
    drop(s);
    let copy = load(&files, &target());
    let before = opened(&files, &manifest());
    assert_eq!((copy.pages[0].name.as_str(), before.prj.info.id.as_str()), ("First", id.as_str()));
    assert_eq!(copy.pages[1].name, demo_project().pages[1].name, "the undo steps moved along");
    assert_eq!(names(&before.prj), ["First", "Second"], "what was edited before the move is in the folder before too");
}

#[test]
fn a_project_without_a_folder_gets_its_first_one_beside_the_window() {
    let gated = Gated::new(MemoryFs::shared());
    let mut project = demo_project();
    project.info.id = "of its own".into();
    let mut s = Session::new(project, None);
    s.fs = Some(gated.clone());
    s.set_runner(Some(threads()));
    gated.set(|g| g.pass = Some(1));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    s.keep_committed();
    assert!(s.is_saving() && s.needs_copy(), "storing the state of the app does not wait");
    gated.open();
    s.finish_fold();
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())));
    let files: Fs = gated.fs.clone();
    let copy = load(&files, &target());
    assert_eq!((copy.pages[0].name.as_str(), copy.info.id.as_str(), s.dirty()), ("First", "of its own", false));
}

#[test]
fn a_new_folder_that_cannot_be_written_leaves_the_project_where_it_was() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let id = s.prj.info.id.clone();
    gated.set(|g| g.pass = Some(6));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    // The disk is full for this write only: what was written can be removed.
    let before = gated.fs.list(target().parent().unwrap()).unwrap().len();
    assert!(before > 0);
    gated.set(|g| (g.fail_once, g.pass) = (true, None));
    s.finish_fold();
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    assert_eq!((s.file_name.as_deref(), s.prj.info.id.as_str(), s.saving_to()), (manifest().to_str(), id.as_str(), None));
    assert!(!gated.fs.exists(target().parent().unwrap()), "nothing is left");
    s.fold_now();
    assert!(!s.dirty());
    assert!(save_as(&mut s), "tried again at the same place");
    s.finish_fold();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    let files: Fs = gated.fs.clone();
    assert_eq!((load(&files, &manifest()).pages[0].name.as_str(), load(&files, &target()).pages[0].name.as_str()), ("First", "First"));
}

/// The program ends at every change the job and the fold after it make, with an edit made meanwhile.
#[test]
fn a_kill_at_any_change_of_a_save_as_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 0, "First");
        gated.set(|g| g.pass = Some(changes));
        assert!(save_as(&mut s));
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let files: Fs = gated.fs.clone();
        assert_eq!(names(&open(files.clone()).prj), ["First", "Second"], "killed after {changes} changes");
        if is_there(&gated) {
            assert_eq!(load(&files, &target()).pages[0].name, "First", "a folder with a manifest is whole, {changes}");
        }
        if !stopped {
            assert!(changes > 10, "the job made changes");
            return;
        }
    }
}

/// Killed after the move, before the new folder has the edits in its files: its journal has them.
#[test]
fn a_kill_after_the_move_finds_the_edits_in_the_journal_of_the_new_folder() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 0, "First");
    gated.open();
    s.wait_folded();
    gated.set(|g| g.pass = Some(0));
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && gated.stopped(&s), "the fold into the new folder");
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    let files: Fs = gated.fs.clone();
    assert_eq!(opened(&files, &target()).prj.pages[0].name, "First");
    assert_eq!(opened(&files, &manifest()).prj.pages[0].name, "First");
}

#[test]
fn the_project_moves_once_the_edit_is_over_and_closing_waits() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    gated.open();
    s.wait_folded();
    s.take_folded();
    assert!(s.is_saving() && s.has_open_ops(), "not under the hands of the user");
    s.replace(Project::default(), None, None);
    assert_eq!(s.take_saved_as(), Some(Ok(target().display().to_string())), "another project was opened");
    let files: Fs = gated.fs.clone();
    assert_eq!(load(&files, &target()).pages[0].name, "Typed");
    // Closed while it is written.
    let mut s = open(files.clone());
    s.replace_in(Some(gated.clone()), load(&files, &target()), Some(target().display().to_string()), None);
    let last = PathBuf::from("/projects/last/last.oecproj");
    assert!(s.save_as_beside(last.to_str().unwrap()));
    rename_page(&mut s, 1, "Second");
    drop(s);
    assert_eq!(names(&load(&files, &last)), ["Typed", "Second"]);
}

#[test]
fn a_save_as_is_left_to_the_caller_where_it_cannot_run_beside_the_window() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    assert!(!s.save_as_beside("/projects/copy/copy.oec") && !s.save_as_beside(manifest().to_str().unwrap()), "a file, its own folder");
    gated.fs.create_dir_all(Path::new("/projects/full")).unwrap();
    gated.fs.write(Path::new("/projects/full/other.txt"), b"x").unwrap();
    assert!(!s.save_as_beside("/projects/full/full.oecproj"), "something is there");
    s.set_runner(None);
    assert!(!save_as(&mut s), "no runner");
    s.set_runner(Some(threads()));
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    assert!(!save_as(&mut s), "an edit is open");
    s.commit(true);
    s.create_branch("variant").unwrap();
    s.enter_branch("variant").unwrap();
    assert!(!save_as(&mut s) && s.saving_to().is_none(), "a branch");
}
