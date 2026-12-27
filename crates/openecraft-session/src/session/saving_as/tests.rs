use super::*;
use crate::session::folding::{gated, lines, manifest, names, open, rarely, rename_page, threads, Gated};
use openecraft_core::engine::{Origin, PropRef, Value};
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

/// The files in `dir` and its folders.
fn files(fs: &dyn FileSystem, dir: &Path) -> Vec<PathBuf> {
    fs.list(dir).unwrap().into_iter().flat_map(|e| if e.stat.is_dir { files(fs, &e.path) } else { vec![e.path] }).collect()
}

/// The files are written and the job that gives the manifest its name is over; the project has yet to move.
fn named(s: &mut Session) {
    s.wait_folded();
    s.take_folded();
    if let Some(naming) = &s.naming {
        naming.job.wait();
    }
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
    named(&mut s);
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
fn the_files_of_a_save_as_are_on_the_disk_before_the_manifest_gets_its_name() {
    use openecraft_core::fsys::{unflushed, Call};
    let memory = Arc::new(MemoryFs::logged());
    let fs: Fs = memory.clone();
    ProjectFolderStore::create_in(&fs, &manifest(), &demo_project()).unwrap();
    let mut s = opened(&fs, &manifest());
    s.set_runner(Some(threads()));
    memory.calls();
    assert!(save_as(&mut s) && s.finish_save_as());
    let calls = memory.calls();
    let copy = |calls: &[Call]| -> Vec<PathBuf> { unflushed(calls).into_iter().filter(|path| path.starts_with(target().parent().unwrap())).collect() };
    let placed = calls.iter().position(|call| matches!(call, Call::Rename(_, to) if *to == target())).expect("its name comes last");
    assert_eq!(copy(&calls[..placed]), Vec::<PathBuf>::new(), "every file and folder before the name");
    let written = calls[..placed].iter().filter(|call| matches!(call, Call::Create(path) if path.starts_with(target().parent().unwrap().join("pages")))).count();
    assert!(written >= demo_project().pages.len());
    let flushed = calls[placed..].iter().any(|call| *call == Call::Flush(target().parent().unwrap().to_path_buf()));
    assert!(flushed, "then the name");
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
    s.finish_save_as();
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
    s.finish_save_as();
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
    named(&mut s);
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
    assert!(!is_there(&gated), "no program opens the folder before the project is there");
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

/// The share does not answer for a moment, so that nobody can tell what is in the folder.
#[test]
fn a_project_that_is_there_already_outlives_a_save_as_to_its_folder() {
    let (gated, mut s) = gated();
    let fs: Fs = gated.clone();
    let dir = target().parent().unwrap().to_path_buf();
    ProjectFolderStore::create_in(&fs, &target(), &demo_project()).unwrap();
    let there = gated.fs.list(&dir).unwrap().len();
    gated.set(|g| g.unlisted = Some(dir.clone()));
    assert!(!save_as(&mut s), "left to the caller");
    let write = || write_new(&Arc::new(NewFolder::new(fs.clone(), &target())), &target(), &s.prj.project);
    assert!(write().is_err());
    gated.set(|g| g.unlisted = None);
    assert!(write().is_err());
    // Without the look into the folder: nothing of others is written over.
    let folder = NewFolder::new(fs.clone(), &target());
    let index = dir.join("project.json");
    let before = gated.fs.read(&index).unwrap();
    assert!(folder.write(&index, b"x").is_err() && folder.write_atomic(&index, b"x").is_err() && folder.remove_file(&index).is_err());
    // The file beside it that was to take its place.
    folder.clear();
    assert_eq!(gated.fs.read(&index).unwrap(), before);
    assert_eq!(gated.fs.list(&dir).unwrap().len(), there);
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

#[test]
fn a_save_as_that_fails_removes_only_the_files_it_wrote() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let dir = target().parent().unwrap().to_path_buf();
    gated.fs.create_dir_all(&dir).unwrap();
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s));
    // One of the job's own in a folder, which a sync client writes over.
    let replaced = loop {
        assert!(gated.stopped(&s), "no file in a folder: {:?}", files(&*gated.fs, &dir));
        if let Some(file) = files(&*gated.fs, &dir).into_iter().find(|f| f.parent() != Some(&dir) && f.extension().is_none_or(|e| e != "tmp")) {
            break file;
        }
        gated.set(|g| g.pass = Some(1));
    };
    let theirs = [dir.join("notes.txt"), replaced.with_file_name("notes.txt")];
    for path in theirs.iter().chain([&replaced]) {
        gated.fs.write(path, b"theirs").unwrap();
    }
    gated.set(|g| (g.fail_once, g.pass) = (true, None));
    s.finish_fold();
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    for path in theirs.iter().chain([&replaced]) {
        assert_eq!(gated.fs.read(path).unwrap(), b"theirs", "{}", path.display());
    }
    let left = files(&*gated.fs, &dir);
    assert_eq!(left.len(), 3, "{left:?}");
}

#[test]
fn a_project_put_there_before_the_move_is_not_written_over() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    gated.fs.write(&target(), b"theirs").unwrap();
    s.serving = false;
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && s.file_name.as_deref() == manifest().to_str());
    assert_eq!(gated.fs.read(&target()).unwrap(), b"theirs");
    let start = std::time::Instant::now();
    while gated.fs.list(target().parent().unwrap()).unwrap().len() > 1 {
        assert!(start.elapsed() < Duration::from_secs(20), "the job's files go");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(gated.fs.read(&target()).unwrap(), b"theirs");
}

/// Another program changed the page edited here in the folder of before.
#[test]
fn the_new_folder_has_what_another_program_changed_in_the_folder_before() {
    for (at_once, readable) in [(false, true), (true, true), (true, false)] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let files: Fs = gated.fs.clone();
        let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
        let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
        let new = if readable { old.replace(&format!("\"{}\"", s.prj.pages[0].name), "\"Theirs\"") } else { "{".into() };
        assert_ne!(old, new);
        files.write(&theirs, new.as_bytes()).unwrap();
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        s.commit(true);
        assert!(save_as(&mut s));
        if !at_once {
            s.wait_folded();
            s.commit(true);
            assert!(s.foreign.is_some() && s.is_saving() && s.folding.is_none(), "waits for the files");
            s.serve_clients(true);
            assert!(s.foreign.is_none() && s.folding.is_some());
        }
        s.finish_save_as();
        if !readable {
            assert!(matches!(s.take_saved_as(), Some(Err(_))) && !gated.fs.exists(target().parent().unwrap()));
            assert_eq!((s.file_name.as_deref(), s.prj.pages[0].description.as_str()), (manifest().to_str(), "Ours"));
            continue;
        }
        assert!(matches!(s.take_saved_as(), Some(Ok(_))));
        for page in [&load(&files, &target()).pages[0], &s.prj.pages[0]] {
            assert_eq!((page.name.as_str(), page.description.as_str()), ("Theirs", "Ours"), "{at_once}");
        }
    }
}

/// The log of the history dropped the first steps made during the job; the program ends before the fold after the move.
#[test]
fn the_journal_of_the_new_folder_has_every_step_of_a_long_save_as() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.history.set_limit(2);
    gated.set(|g| g.pass = Some(0));
    assert!(save_as(&mut s) && gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    for i in 0..20 {
        rename_page(&mut s, 0, &format!("First {i}"));
        s.commit(true);
    }
    assert!(s.history.log().entries()[0].seq > 2, "the first ones are gone");
    gated.open();
    named(&mut s);
    gated.set(|g| g.pass = Some(0));
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && gated.stopped(&s));
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    assert_eq!(names(&opened(&gated.fs.clone(), &target()).prj), ["First 19", "Second"]);
}

fn aside() -> PathBuf {
    PathBuf::from(format!("{}{}", target().display(), layout::SAVING))
}

/// A session whose Save as is written while `gate` keeps the manifest from its name, tried for `patience`.
fn unnamed(patience: Duration, gate: impl FnOnce(&mut crate::session::folding::Gate)) -> (Arc<Gated>, Session) {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.save_as_patience = Some(patience);
    gated.set(gate);
    assert!(save_as(&mut s));
    s.wait_folded();
    s.commit(true);
    (gated, s)
}

const LONG: Duration = Duration::from_secs(60);

/// A share that does not answer: the call is made beside the window, which goes on in the folder of before; what needs
/// the files there does not give up the copy.
#[test]
fn a_share_that_does_not_answer_holds_neither_the_window_nor_ends_the_save_as() {
    let start = std::time::Instant::now();
    let (gated, mut s) = unnamed(LONG, |g| g.frozen = true);
    rename_page(&mut s, 0, "First");
    s.commit(true);
    for _ in 0..3 {
        s.finish_fold();
    }
    s.fold_now();
    assert!(start.elapsed() < openecraft_base::timing::limit(Duration::from_secs(4)), "{:?}", start.elapsed());
    assert!(s.is_saving() && s.take_saved_as().is_none() && s.file_name.as_deref() == manifest().to_str());
    assert_eq!(load(&gated.fs, &manifest()).pages[0].name, "First", "the folder of before is written as ever");
    assert!(s.fold_due_in().is_none_or(|wait| !wait.is_zero()), "no frame after frame");
    gated.set(|g| g.frozen = false);
    assert!(s.finish_save_as());
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(load(&gated.fs, &target()).pages[0].name, "First");
}

/// A sync client or a virus scanner looks at the new files.
#[test]
fn a_save_as_waits_for_a_program_that_holds_the_manifest() {
    let (gated, mut s) = unnamed(LONG, |g| g.held = Some(aside()));
    s.finish_fold();
    assert!(gated.fs.is_file(&aside()) && s.is_saving() && s.take_saved_as().is_none(), "the copy stays");
    gated.set(|g| g.held = None);
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert!(!gated.fs.exists(&aside()));
}

#[test]
fn a_manifest_held_for_good_ends_the_save_as_with_the_error() {
    let (gated, mut s) = unnamed(Duration::from_millis(600), |g| g.held = Some(aside()));
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && !s.is_saving());
    assert_eq!(s.file_name.as_deref(), manifest().to_str());
    is_cleared(&gated);
}

/// What the program knew of the files it removed again does not keep the next Save as from writing them.
#[test]
fn a_save_as_to_the_folder_of_one_that_failed_writes_every_file() {
    let (gated, mut s) = unnamed(Duration::from_millis(600), |g| g.held = Some(aside()));
    named(&mut s);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Err(_))));
    is_cleared(&gated);
    gated.set(|g| g.held = None);
    s.save_as_patience = Some(LONG);
    assert!(save_as(&mut s));
    assert!(s.finish_save_as() && matches!(s.take_saved_as(), Some(Ok(_))));
    assert!(gated.fs.is_file(&target().with_file_name("journal").join("folded.json")));
}

/// Nobody waits for the job that removes the files.
fn is_cleared(gated: &Gated) {
    let start = std::time::Instant::now();
    while gated.fs.exists(target().parent().unwrap()) {
        assert!(start.elapsed() < Duration::from_secs(20), "nothing is left");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The share is dead by the time the files are to be removed.
#[test]
fn the_error_of_a_save_as_does_not_wait_until_its_files_are_removed() {
    let (gated, mut s) = unnamed(Duration::from_millis(800), |g| g.held = Some(aside()));
    gated.set(|g| g.stuck = true);
    assert!(s.finish_save_as() && !s.is_saving(), "the window may close");
    assert!(matches!(s.take_saved_as(), Some(Err(_))) && gated.fs.is_file(&aside()));
    gated.set(|g| g.stuck = false);
    is_cleared(&gated);
    // Out of reach: not asked for every file.
    let gated = Gated::new(MemoryFs::shared());
    let folder = Arc::new(NewFolder::new(gated.clone(), &target()));
    write_new(&folder, &target(), &demo_project()).unwrap();
    gated.set(|g| g.lost = Some(0));
    folder.clear();
    assert_eq!(gated.reads_lost(), Some(1));
}

/// The files of the folder of before cannot be read once the copy has its name.
#[test]
fn a_copy_left_without_the_changes_of_another_program_is_named() {
    let (gated, mut s) = unnamed(LONG, |g| g.frozen = true);
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    gated.fs.write(&theirs, b"{").unwrap();
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    s.commit(true);
    s.fold_now();
    assert!(s.foreign.is_some() && s.is_saving());
    gated.set(|g| g.frozen = false);
    assert!(s.finish_save_as() && is_there(&gated));
    let why = s.take_saved_as().unwrap().unwrap_err();
    assert!(why.contains(&target().display().to_string()) && why.contains("stays where it was"), "{why}");
    assert_eq!((s.file_name.as_deref(), s.prj.pages[0].description.as_str()), (manifest().to_str(), "Ours"));
}

/// The window waits a few seconds before the project is left, and says when that was not enough.
#[test]
fn leaving_the_project_waits_for_a_manifest_held_but_not_for_good() {
    let (gated, mut s) = unnamed(LONG, |g| g.held = Some(aside()));
    rename_page(&mut s, 0, "First");
    let start = std::time::Instant::now();
    assert!(!s.finish_save_as() && s.is_saving());
    assert!(start.elapsed() >= LEAVING && start.elapsed() < openecraft_base::timing::limit(LEAVING * 2), "{:?}", start.elapsed());
    // Left all the same.
    drop(s);
    assert_eq!(names(&load(&gated.fs, &manifest()))[0], "First");
    gated.set(|g| g.held = None);
}

#[test]
fn a_share_out_of_reach_for_a_moment_does_not_end_the_save_as() {
    let (gated, mut s) = unnamed(LONG, |g| g.unreachable = 2);
    assert!(s.finish_save_as());
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

/// An edit keeps the project where it is once the new folder is a project: another program is faster there.
#[test]
fn what_another_program_changed_in_the_new_folder_before_the_move_stays() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    assert!(save_as(&mut s));
    named(&mut s);
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.take_named();
    assert!(s.is_saving() && is_there(&gated));
    let mut other = opened(&gated.fs, &target());
    rename_page(&mut other, 1, "Theirs");
    other.fold_now();
    drop(other);
    s.commit(true);
    s.commit(true);
    assert!(matches!(s.take_saved_as(), Some(Ok(_))));
    s.serve_clients(true);
    s.fold_now();
    assert_eq!(names(&s.prj), ["Typed", "Theirs"]);
    assert_eq!(names(&load(&gated.fs, &target())), ["Typed", "Theirs"]);
}

/// A window that closes waits for the file, which another program holds for a moment only.
#[cfg(windows)]
#[test]
fn closing_waits_for_a_manifest_held_for_a_moment() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("openecraft-session-save-as-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Session::new(demo_project(), None);
    s.set_runner(Some(threads()));
    let copy = dir.join("copy.oecproj");
    s.serving = true;
    assert!(s.save_as_beside(copy.to_str().unwrap()));
    s.wait_folded();
    let file = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join(format!("copy.oecproj{}", layout::SAVING))).unwrap();
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        drop(file);
    });
    s.serving = false;
    assert!(s.finish_save_as());
    holder.join().unwrap();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && copy.is_file());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_manifest_renamed_without_an_answer_of_the_share_is_a_success() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    s.serving = false;
    gated.set(|g| g.unanswered = true);
    s.finish_save_as();
    assert!(matches!(s.take_saved_as(), Some(Ok(_))) && s.file_name.as_deref() == target().to_str());
    assert_eq!(names(&load(&gated.fs, &target())), names(&demo_project()));
}

/// The program ends before the move: the files it wrote are no project, and the next Save as says what they are.
#[test]
fn the_rest_of_a_save_as_is_named_when_its_folder_is_chosen_again() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.serving = true;
    assert!(save_as(&mut s));
    s.wait_folded();
    std::mem::forget(s);
    let mut s = open(gated.fs.clone());
    assert!(!is_there(&gated) && !save_as(&mut s), "left to the caller");
    let why = ProjectFolderStore::create_in(&gated.fs, &target(), &demo_project()).err().unwrap();
    assert!(why.contains("did not finish"), "{why}");
}
