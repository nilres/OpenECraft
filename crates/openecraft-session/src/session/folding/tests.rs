use super::*;
use openecraft_core::engine::{Origin, PropRef, Value};
use openecraft_core::fsys::{Entry, FileSystem, MemoryFs, Stat};
use openecraft_core::sample::demo_project;
use std::io;
use std::path::Path;
use std::sync::Condvar;
use std::thread::ThreadId;

/// How long a test waits at the gate: one that failed with the gate shut ends, too.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);

/// A folder in memory whose changes by other threads than the window's (the folds) stop at the gate.
#[derive(Debug)]
pub(in crate::session) struct Gated {
    pub(in crate::session) fs: Fs,
    window: ThreadId,
    gate: Mutex<Gate>,
    moved: Condvar,
}

#[derive(Debug, Default)]
pub(in crate::session) struct Gate {
    /// So many changes of the folds pass; none: all.
    pub(in crate::session) pass: Option<usize>,
    /// A change waits at the gate.
    waiting: bool,
    /// Every change fails: of the folds (a full disk), or of everybody (the program was killed).
    pub(in crate::session) full: bool,
    pub(in crate::session) killed: bool,
    /// The program is killed after so many changes, of the folds or of the window.
    pub(in crate::session) kill_after: Option<usize>,
    /// The next change of the folds fails.
    pub(in crate::session) fail_once: bool,
    /// Another program holds this file: it is not renamed.
    pub(in crate::session) held: Option<PathBuf>,
    /// The share: the next file gets its name, but the answer is lost; so many tries to name a manifest fail, as the share is
    /// out of reach; the call does not return.
    pub(in crate::session) unanswered: bool,
    pub(in crate::session) unreachable: usize,
    pub(in crate::session) frozen: bool,
    /// A file read by a job does not come back; or it fails, as the share is out of reach, and is counted.
    pub(in crate::session) stuck: bool,
    pub(in crate::session) lost: Option<usize>,
    /// Another program changes a file of the project before each of the next listings of its pages: a file read is another
    /// one when the fold looks again.
    pub(in crate::session) meddled: usize,
    /// The flush of the journal does not return.
    pub(in crate::session) unflushed: bool,
    /// This folder cannot be listed.
    pub(in crate::session) unlisted: Option<PathBuf>,
}

impl Gated {
    pub(in crate::session) fn new(fs: Fs) -> Arc<Gated> {
        Arc::new(Gated { fs, window: std::thread::current().id(), gate: Mutex::default(), moved: Condvar::new() })
    }

    pub(in crate::session) fn set(&self, f: impl FnOnce(&mut Gate)) {
        f(&mut self.gate.lock().unwrap());
        self.moved.notify_all();
    }

    fn answer(&self) -> io::Result<()> {
        if std::mem::take(&mut self.gate.lock().unwrap().unanswered) {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the share does not answer"));
        }
        Ok(())
    }

    pub(in crate::session) fn reads_lost(&self) -> Option<usize> {
        self.gate.lock().unwrap().lost
    }

    pub(in crate::session) fn open(&self) {
        self.set(|g| g.pass = None);
    }

    /// A test that failed leaves its session with the gate shut: what the session still writes passes.
    fn let_go(&self) {
        if std::thread::current().id() == self.window && std::thread::panicking() {
            let mut g = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            (g.pass, g.frozen, g.stuck, g.unflushed) = (None, false, false, false);
            self.moved.notify_all();
        }
    }

    fn pass(&self) -> io::Result<()> {
        self.let_go();
        let mut g = self.gate.lock().unwrap();
        if std::thread::current().id() != self.window {
            let start = std::time::Instant::now();
            while g.pass == Some(0) {
                g.waiting = true;
                let left = PATIENCE.saturating_sub(start.elapsed());
                if left.is_zero() {
                    eprintln!("the gate stayed shut for {PATIENCE:?}: the change fails, and the gate opens");
                    (g.pass, g.waiting) = (None, false);
                    self.moved.notify_all();
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "the gate of the test stayed shut"));
                }
                // Wakes nobody: several changes that wait here would wake each other for ever.
                g = self.moved.wait_timeout(g, left).unwrap().0;
            }
            g.waiting = false;
            if let Some(n) = &mut g.pass {
                *n -= 1;
            }
            if g.full || std::mem::take(&mut g.fail_once) {
                return Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"));
            }
        }
        match &mut g.kill_after {
            Some(0) => g.killed = true,
            Some(n) => *n -= 1,
            None => {}
        }
        if g.killed { Err(io::Error::other("the program was killed")) } else { Ok(()) }
    }

    /// Waits until the fold of `s`, or the write of its branch, stops at the gate; whether it did, or was over before.
    pub(in crate::session) fn stopped(&self, s: &Session) -> bool {
        let start = std::time::Instant::now();
        while !self.gate.lock().unwrap().waiting {
            assert!(start.elapsed() < PATIENCE, "the job neither came to the gate nor ended in {PATIENCE:?}");
            let branch = s.on_branch.as_ref().and_then(|on| on.writing.as_ref());
            if s.folding.as_ref().is_none_or(|f| f.job.is_over()) && branch.is_none_or(|w| w.job.is_over()) {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }
}

impl Drop for Gated {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(!root().exists(), "a test in memory wrote to the disk: {}", root().display());
        }
    }
}

impl FileSystem for Gated {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.let_go();
        // Poisoned by one of the tests.
        let mut g = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if g.stuck && std::thread::current().id() != self.window {
            g = self.moved.wait_timeout_while(g, PATIENCE, |g| g.stuck).unwrap().0;
        }
        if let Some(n) = &mut g.lost {
            *n += 1;
            return Err(io::ErrorKind::TimedOut.into());
        }
        drop(g);
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.pass()?;
        if self.gate.lock().unwrap().held.as_deref() == Some(from) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "another program has the file"));
        }
        if !from.to_string_lossy().ends_with(openecraft_core::store::layout::SAVING) {
            self.fs.rename(from, to)?;
            return self.answer();
        }
        let mut g = self.moved.wait_timeout_while(self.gate.lock().unwrap(), PATIENCE, |g| g.frozen).unwrap().0;
        if g.unreachable > 0 {
            g.unreachable -= 1;
            // The network name is no longer available.
            return Err(if cfg!(windows) { io::Error::from_raw_os_error(64) } else { io::ErrorKind::TimedOut.into() });
        }
        self.fs.rename(from, to)?;
        drop(g);
        self.answer()
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.pass()?;
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.pass()?;
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        if self.gate.lock().unwrap().unlisted.as_deref() == Some(dir) {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the share does not answer"));
        }
        let pages = manifest().with_file_name("pages");
        let meddles = dir == pages && {
            let mut g = self.gate.lock().unwrap();
            let meddles = g.meddled > 0;
            g.meddled = g.meddled.saturating_sub(1);
            meddles
        };
        if meddles {
            let page = self.fs.list(&pages)?.into_iter().map(|e| e.path).filter(|p| p.extension().is_some_and(|x| x == "json")).max().unwrap();
            let mut bytes = self.fs.read(&page)?;
            bytes.insert(bytes.len() - 1, b' ');
            self.fs.write(&page, &bytes)?;
        }
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        if path.extension().is_some_and(|ext| ext == "jsonl") {
            drop(self.moved.wait_timeout_while(self.gate.lock().unwrap(), PATIENCE, |g| g.unflushed && !g.killed).unwrap());
        }
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.pass()?;
        self.fs.append(path, bytes)
    }
}

pub(in crate::session) fn threads() -> Runner {
    Runner::new(|work| drop(std::thread::spawn(work)), || {})
}

/// Where the projects of the tests in memory lie. A session that takes the computer's disk by mistake writes below the
/// temporary folder, and the test that ends next fails ([`Gated`]).
pub(in crate::session) fn root() -> PathBuf {
    std::env::temp_dir().join(format!("openecraft-in-memory-{}", std::process::id()))
}

pub(in crate::session) fn manifest() -> PathBuf {
    root().join("plant").join("plant.oecproj")
}

fn read(fs: &Fs) -> Project {
    ProjectFolderStore::open_in(fs, &manifest()).unwrap().load().unwrap().project
}

/// The folder opened with threads, folded at every commit.
pub(in crate::session) fn open(fs: Fs) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace_in(Some(fs.clone()), read(&fs), Some(manifest().display().to_string()), None);
    s.set_runner(Some(threads()));
    s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
    s
}

pub(in crate::session) fn gated() -> (Arc<Gated>, Session) {
    let gated = Gated::new(MemoryFs::shared());
    let fs: Fs = gated.clone();
    ProjectFolderStore::create_in(&fs, &manifest(), &demo_project()).unwrap();
    (gated, open(fs))
}

pub(in crate::session) fn rename_page(s: &mut Session, index: usize, name: &str) {
    let op = TypedOp::set(&s.prj, s.prj.pages[index].id, PropRef::PageName, Value::Text(name.into())).unwrap();
    s.edit_ops(Origin::Editor, "rename_page", vec![Op::Typed(op)]).unwrap();
}

pub(in crate::session) fn names(prj: &Project) -> [&str; 2] {
    [&prj.pages[0].name, &prj.pages[1].name]
}

pub(in crate::session) fn lines(fs: &dyn FileSystem) -> usize {
    journal::segments(fs, manifest().parent().unwrap()).unwrap().segments.iter().map(|s| s.lines.len()).sum()
}

#[test]
fn the_window_goes_on_while_a_fold_is_written_and_the_next_one_has_its_edits() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(0));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s), "the edit did not wait for its files");
    assert!(s.is_folding() && s.dirty() && s.fold_due_in().is_none(), "nothing to do until the fold is over");
    rename_page(&mut s, 1, "Second");
    s.commit(true);
    assert_eq!((lines(&*gated.fs), s.store_writes()), (2, 0), "both in the journal, one fold");
    gated.open();
    s.folding.as_ref().unwrap().job.wait();
    // Taken without folding again: the files hold what the fold was of.
    s.take_folded();
    let files: Fs = gated.fs.clone();
    assert_eq!(names(&read(&files)), ["First", s.stored.as_ref().unwrap().pages[1].name.as_str()]);
    assert_eq!(lines(&*gated.fs), 1, "the line of the edit made meanwhile stays");
    assert!(s.dirty() && s.fold_due_in().is_some());
    s.commit(true);
    s.finish_fold();
    assert!(!s.dirty());
    assert_eq!((names(&read(&files)), lines(&*gated.fs), s.store_writes()), (["First", "Second"], 0, 2));
}

#[test]
fn leaving_the_folder_waits_for_the_fold_and_folds_the_rest() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    let opener = std::thread::spawn({
        let gated = gated.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            gated.open();
        }
    });
    drop(s);
    opener.join().unwrap();
    let files: Fs = gated.fs.clone();
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_fold_that_fails_beside_the_window_is_told_and_tried_again() {
    let (gated, mut s) = gated();
    let before = s.prj.pages[0].name.clone();
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "First");
    s.finish_fold();
    assert!(s.dirty() && s.folder_failed());
    assert!(s.take_save_error().is_some_and(|e| !e.is_empty()));
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), (before.as_str(), 1), "the journal has it");
    gated.set(|g| g.full = false);
    rename_page(&mut s, 1, "Second");
    s.finish_fold();
    assert!(!s.dirty() && !s.folder_failed());
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_job_that_panics_loses_nothing() {
    let (gated, mut s) = gated();
    s.set_runner(Some(Runner::inline()));
    // The gate's lock is poisoned: every change of the fold panics.
    let poisoned = gated.clone();
    let _ = std::thread::spawn(move || {
        let _held = poisoned.gate.lock().unwrap();
        panic!("poisoned for the test");
    })
    .join();
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("First".into())).unwrap();
    s.journal = None;
    s.edit_ops(Origin::Editor, "rename_page", vec![Op::Typed(op)]).unwrap();
    assert!(s.dirty() && s.take_save_error().is_some());
    gated.gate.clear_poison();
    s.fold_now();
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), s.dirty()), ("First", false));
}

/// The program ends at every change a fold makes, with an edit made while it was written: the next
/// open has both.
#[test]
fn a_kill_at_any_change_of_a_fold_beside_the_window_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        gated.set(|g| g.pass = Some(changes));
        rename_page(&mut s, 0, "First");
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let s = open(gated.fs.clone());
        assert_eq!(names(&s.prj), ["First", "Second"], "killed after {changes} changes");
        assert!(s.replay_conflicts().is_empty(), "{changes}");
        if !stopped {
            assert!(changes > 4, "the fold made changes");
            return;
        }
    }
}

#[test]
fn a_file_changed_by_another_program_is_found_by_a_fold_beside_the_window() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    let name = format!("\"{}\"", s.prj.pages[0].name);
    assert!(old.contains(&name));
    files.write(&theirs, old.replace(&name, "\"Theirs\"").as_bytes()).unwrap();
    // An edit of the same page beside its name.
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    s.finish_fold();
    assert!(s.dirty() && s.foreign.is_some());
    taken_in(&mut s);
    s.finish_fold();
    let page = &read(&files).pages[0];
    assert_eq!((page.name.as_str(), page.description.as_str(), s.prj.pages[0].name.as_str()), ("Theirs", "Ours", "Theirs"));
}

/// A fold that writes the manifest too must not put the old ID back, wherever it is.
#[test]
fn a_new_project_id_given_during_a_fold_stays_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-new-id-{}", std::process::id()));
    for changes in 0.. {
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("plant").join("plant.oecproj");
        let gated = Gated::new(openecraft_core::fsys::native());
        let fs: Fs = gated.clone();
        ProjectFolderStore::create_in(&fs, &file, &demo_project()).unwrap();
        let mut s = Session::new(Project::default(), None);
        let project = ProjectFolderStore::open_in(&fs, &file).unwrap().load().unwrap().project;
        s.replace_in(Some(fs), project, Some(file.display().to_string()), None);
        s.set_runner(Some(threads()));
        s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
        gated.set(|g| g.pass = Some(changes));
        s.edit(Origin::Editor, "rename", |p| p.info.name = "Renamed".into());
        let stopped = gated.stopped(&s);
        let opener = std::thread::spawn({
            let gated = gated.clone();
            move || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                gated.open();
            }
        });
        let id = s.new_project_id().unwrap();
        opener.join().unwrap();
        s.finish_fold();
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!((manifest["id"].as_str(), manifest["name"].as_str()), (Some(id.as_str()), Some("Renamed")), "after {changes} changes");
        drop(s);
        if !stopped {
            assert!(changes > 4, "the fold made changes");
            break;
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// On the computer's disk the journal is written by a thread of its own beside the folds.
#[test]
fn edits_that_keep_coming_beside_the_folds_all_reach_the_files() {
    let dir = std::env::temp_dir().join(format!("openecraft-session-beside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("plant").join("plant.oecproj");
    let fs = openecraft_core::fsys::native();
    ProjectFolderStore::create_in(&fs, &file, &demo_project()).unwrap();
    let mut s = Session::new(Project::default(), None);
    s.replace(ProjectFolderStore::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
    s.set_runner(Some(threads()));
    s.set_fold_times(FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
    for i in 0..60 {
        rename_page(&mut s, i % 2, &format!("Name {i}"));
        std::thread::sleep(std::time::Duration::from_millis(i as u64 % 5));
    }
    s.finish_fold();
    let kept = openecraft_core::store::journal_history::read(&*fs, file.parent().unwrap());
    let open = journal::segments(&*fs, file.parent().unwrap()).unwrap();
    let mut seqs: Vec<u64> = kept.iter().flat_map(|k| k.lines.iter()).chain(open.segments.iter().flat_map(|k| k.lines.iter())).map(|l| l.seq).collect();
    seqs.sort_unstable();
    seqs.dedup();
    drop(s);
    assert_eq!(names(&ProjectFolderStore::open(&file).unwrap().load().unwrap().project), ["Name 58", "Name 59"]);
    let kept = openecraft_core::store::journal_history::read(&*fs, file.parent().unwrap());
    assert_eq!(kept.iter().map(|k| k.lines.len()).sum::<usize>(), 60, "every line is in the history: {seqs:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Folds only when asked: a save writes what waits.
/// Frames until the files another program changed are in place.
pub(in crate::session) fn taken_in(s: &mut Session) {
    let start = std::time::Instant::now();
    while s.foreign.is_some() {
        assert!(start.elapsed() < PATIENCE, "never read");
        s.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

pub(in crate::session) fn rarely(s: &mut Session) {
    s.set_fold_times(FoldTimes { idle: std::time::Duration::from_secs(3600), longest: std::time::Duration::from_secs(3600) });
}

#[test]
fn a_save_beside_the_window_leaves_the_edits_made_meanwhile_unsaved() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    rename_page(&mut s, 0, "First");
    gated.set(|g| g.pass = Some(0));
    assert!(s.save_beside());
    assert!(gated.stopped(&s) && s.is_saving() && s.dirty());
    assert_eq!(s.take_saved(), None, "not told before it is over");
    rename_page(&mut s, 1, "Second");
    gated.open();
    s.finish_fold();
    assert_eq!((s.take_saved(), s.take_saved(), s.is_saving()), (Some(true), None, false));
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), ("First", 1), "the line of the later edit stays");
    assert!(s.dirty() && s.fold_due_in().is_some(), "changed again");
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty()), (Some(true), false));
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
    // Nothing to fold: every file is compared all the same.
    let seq = journal::folded_seq(&*files, manifest().parent().unwrap()).unwrap();
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty()), (Some(true), false));
    assert_eq!(journal::folded_seq(&*files, manifest().parent().unwrap()).unwrap(), seq);
}

#[test]
fn a_save_waits_for_the_fold_being_written() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s) && !s.is_saving());
    rename_page(&mut s, 1, "Second");
    assert!(s.save_beside());
    assert!(s.is_saving() && !s.folding.as_ref().unwrap().is_save(), "one at a time");
    gated.open();
    s.wait_folded();
    // The next frame starts it.
    s.commit(true);
    assert!(s.is_saving() || s.saved_beside.is_some());
    s.finish_fold();
    assert_eq!((s.take_saved(), s.dirty(), s.store_writes()), (Some(true), false, 2));
    let files: Fs = gated.fs.clone();
    assert_eq!((names(&read(&files)), lines(&*gated.fs)), (["First", "Second"], 0));
}

#[test]
fn a_save_that_fails_beside_the_window_is_never_told_as_saved() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let before = s.prj.pages[0].name.clone();
    rename_page(&mut s, 0, "First");
    gated.set(|g| g.full = true);
    assert!(s.save_beside());
    s.finish_fold();
    assert_eq!(s.take_saved(), Some(false));
    assert!(s.dirty() && s.folder_failed() && s.take_save_error().is_some());
    let files: Fs = gated.fs.clone();
    assert_eq!((read(&files).pages[0].name.as_str(), lines(&*gated.fs)), (before.as_str(), 1), "the journal has it");
    gated.set(|g| g.full = false);
    s.fold_now();
    assert_eq!((read(&files).pages[0].name.as_str(), s.dirty()), ("First", false));
}

/// Files another program changed: one the fold writes over, and one only the save of the whole project looks at.
#[test]
fn a_save_beside_the_window_finds_the_files_another_program_changed() {
    for page in [0, 1] {
        let (gated, mut s) = gated();
        rarely(&mut s);
        let files: Fs = gated.fs.clone();
        let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[page].id));
        let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
        files.write(&theirs, old.replace(&format!("\"{}\"", s.prj.pages[page].name), "\"Theirs\"").as_bytes()).unwrap();
        s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
        assert!(s.save_beside());
        s.finish_fold();
        assert_eq!((s.take_saved(), s.foreign.is_some()), (Some(false), true), "{page}");
        assert_eq!(read(&files).pages[page].name, "Theirs", "kept");
        assert!(s.dirty());
        s.fold_now();
        let read = read(&files);
        assert_eq!((read.pages[page].name.as_str(), read.pages[0].description.as_str(), s.dirty()), ("Theirs", "Ours", false), "{page}");
    }
}

/// A merge of git waits for the fold and the save beside the window. None starts during it, nor after it before the
/// files git changed are read.
#[test]
fn a_merge_of_git_and_the_folds_beside_the_window_never_write_at_once() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s) && s.save_beside());
    let opener = std::thread::spawn({
        let gated = gated.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            gated.open();
        }
    });
    let hold = s.hold_for_merge().unwrap();
    opener.join().unwrap();
    assert!(!s.is_folding() && read(&files).pages[0].name == "First", "both are over");

    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[1].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    let merged = old.replace(&format!("\"{}\"", s.prj.pages[1].name), "\"Theirs\"");
    assert_ne!(merged, old);
    s.edit(Origin::Editor, "describe_page", |p| p.pages[1].description = "Ours".into());
    assert!(!s.save_beside() && !s.is_folding());
    files.write(&theirs, merged.as_bytes()).unwrap();
    drop(hold);
    assert!(s.save_beside());
    s.commit(true);
    assert!(s.is_saving() && s.folding.is_none(), "they are read first");
    assert_eq!(files.read(&theirs).unwrap(), merged.as_bytes(), "not written before it is read");

    taken_in(&mut s);
    s.finish_fold();
    let both = |p: &Project| (p.pages[1].name.clone(), p.pages[1].description.clone());
    assert_eq!((both(&read(&files)), s.dirty()), (("Theirs".to_string(), "Ours".to_string()), false));
    assert_eq!(both(&s.prj), both(&read(&files)));
    rename_page(&mut s, 0, "Next");
    s.finish_fold();
    assert_eq!(names(&read(&files)), ["Next", "Theirs"], "beside the window again");
}

/// The files of another program are read in with nothing open: a Save over them ends the open edit
/// first, so that none of the changes made here counts as written without being so.
#[test]
fn a_save_over_changed_files_ends_the_open_edit() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let files: Fs = gated.fs.clone();
    let theirs = manifest().parent().unwrap().join(format!("pages/{}.json", s.prj.pages[0].id));
    let old = String::from_utf8(files.read(&theirs).unwrap()).unwrap();
    files.write(&theirs, old.replace(&format!("\"{}\"", s.prj.pages[0].name), "\"Theirs\"").as_bytes()).unwrap();
    s.edit(Origin::Editor, "describe_page", |p| p.pages[0].description = "Ours".into());
    let op = TypedOp::set(&s.prj, s.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    s.fold_now();
    assert!(!s.has_open_ops() && s.foreign.is_none() && !s.dirty());
    let read = read(&files);
    assert_eq!((names(&read), read.pages[0].description.as_str()), (["Theirs", "Typed"], "Ours"));
}

/// The program ends at every change a save makes, with an edit made while it was written.
#[test]
fn a_kill_at_any_change_of_a_save_beside_the_window_loses_nothing() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        rarely(&mut s);
        rename_page(&mut s, 0, "First");
        gated.set(|g| g.pass = Some(changes));
        assert!(s.save_beside());
        let stopped = gated.stopped(&s);
        rename_page(&mut s, 1, "Second");
        gated.set(|g| (g.killed, g.pass) = (true, None));
        s.wait_folded();
        std::mem::forget(s);
        let s = open(gated.fs.clone());
        assert_eq!(names(&s.prj), ["First", "Second"], "killed after {changes} changes");
        assert!(s.replay_conflicts().is_empty(), "{changes}");
        if !stopped {
            assert!(changes > 4, "the save made changes");
            return;
        }
    }
}

#[test]
fn a_save_is_left_to_the_caller_where_it_cannot_run_beside_the_window() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    s.set_runner(None);
    assert!(!s.save_beside(), "no runner");
    s.set_runner(Some(threads()));
    let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    s.apply_typed(vec![op]).unwrap();
    assert!(s.save_beside() && !s.has_open_ops(), "an edit still open is saved");
    let file = s.file_name.take();
    s.finish_fold();
    assert_eq!((s.take_saved(), read(&(gated.fs.clone() as Fs)).pages[0].name.as_str()), (Some(true), "Typed"));
    assert!(!s.save_beside(), "no folder of its own");
    s.file_name = file;
}

/// What is typed on after a Save is a step of its own.
#[test]
fn an_edit_that_goes_on_during_a_save_is_the_next_step() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    let name = s.prj.pages[0].name.clone();
    let typed = |s: &mut Session, text: &str| {
        let op = TypedOp::set(&s.prj, s.prj.pages[0].id, PropRef::PageName, Value::Text(text.into())).unwrap();
        s.apply_typed(vec![op]).unwrap();
    };
    typed(&mut s, "Ty");
    gated.set(|g| g.pass = Some(0));
    assert!(s.save_beside() && gated.stopped(&s));
    typed(&mut s, "Typed");
    s.commit(true);
    gated.open();
    s.wait_folded();
    s.take_folded();
    let files: Fs = gated.fs.clone();
    assert_eq!((s.take_saved(), read(&files).pages[0].name.as_str(), s.dirty()), (Some(true), "Ty", true));
    s.undo();
    assert_eq!(s.prj.pages[0].name, "Ty");
    s.undo();
    s.fold_now();
    assert_eq!((s.prj.pages[0].name.as_str(), read(&files).pages[0].name.as_str()), (name.as_str(), name.as_str()));
}

/// The state of the app is stored without waiting for a fold: the journal has the edits, and the next
/// open replays them.
#[test]
fn keeping_the_edits_for_the_next_start_waits_for_no_fold() {
    let (gated, mut s) = gated();
    gated.set(|g| g.pass = Some(1));
    rename_page(&mut s, 0, "First");
    assert!(gated.stopped(&s));
    rename_page(&mut s, 1, "Second");
    s.keep_committed();
    assert!(s.is_folding() && s.dirty());
    assert!(!s.needs_copy());
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| (g.killed, g.pass) = (true, None));
    s.wait_folded();
    std::mem::forget(s);
    assert_eq!(names(&open(gated.fs.clone()).prj), ["First", "Second"]);
}

/// The state is stored before the lines are flushed: a copy stored for that would be written over the folder at the next start,
/// with what was changed until then.
#[test]
fn lines_not_flushed_yet_ask_for_no_copy_of_the_project() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    gated.set(|g| g.unflushed = true);
    rename_page(&mut s, 0, "First");
    s.keep_committed();
    assert!(s.dirty() && !s.needs_copy());
    gated.set(|g| g.unflushed = false);
    rename_page(&mut s, 1, "Later");
    s.journal.as_mut().unwrap().flush().unwrap();
    gated.set(|g| g.killed = true);
    std::mem::forget(s);
    assert_eq!(names(&open(gated.fs.clone()).prj), ["First", "Later"]);
}

#[test]
fn edits_the_journal_does_not_have_are_folded_before_the_next_start() {
    let (gated, mut s) = gated();
    rarely(&mut s);
    // Without a runner the edits are folded, as before.
    s.set_runner(None);
    rename_page(&mut s, 0, "First");
    s.keep_committed();
    assert!(!s.dirty());
    s.set_runner(Some(threads()));
    rename_page(&mut s, 0, "Second");
    s.unfolded_since = Some(0);
    s.keep_committed();
    assert!(!s.dirty(), "a change without a line");
    gated.set(|g| g.full = true);
    rename_page(&mut s, 0, "Third");
    s.fold_beside();
    s.finish_fold();
    assert!(s.folder_failed() && s.needs_copy(), "the folds fail");
    gated.set(|g| g.full = false);
    s.mark_unsaved();
    assert!(s.needs_copy(), "restored with unsaved changes");
}

/// How many symbols, wires, devices and parts a project has.
fn counted(p: &Project) -> [usize; 4] {
    [p.pages.iter().map(|pg| pg.symbols.len()).sum(), p.pages.iter().map(|pg| pg.wires.len()).sum(), p.devices.len(), p.parts.len()]
}

/// A step over the pages 0 and 1, or 0, 1 and 2: a symbol moves from one page to the other.
fn step_over(s: &mut Session, pages: usize, origin: Origin) {
    let mut next = s.prj.project.clone();
    let from = next.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    let to = (from + 1) % next.pages.len();
    let symbol = next.pages[from].symbols.remove(0);
    next.pages[to].symbols.push(symbol);
    if pages == 3 {
        let third = (from + 2) % next.pages.len();
        next.pages[third].name = "Third".into();
    }
    let ops = openecraft_core::engine::diff(&s.prj, &next).into_iter().map(Op::Typed).collect();
    s.edit_ops(origin, "move_placement", ops).unwrap();
}

/// Another program releases page `index` in the files.
fn release(fs: &Fs, index: usize) -> Project {
    let mut theirs = ProjectFolderStore::open_in(fs, &manifest()).unwrap().peek().unwrap().project;
    theirs.pages[index].locked = true;
    let name = format!("pages/{}.json", theirs.pages[index].id);
    fs.write(&manifest().with_file_name(&name), &openecraft_core::storage::split(&theirs).unwrap()[&name]).unwrap();
    theirs
}

/// The program ends at every change between the fold that meets the release and the last write: the files never hold a
/// part of the step, whoever made it, and the step of a person waits.
#[test]
fn a_step_over_several_pages_is_in_the_files_whole_or_not_at_all() {
    for (pages, origin) in [(2, Origin::Editor), (3, Origin::Editor), (2, Origin::Mcp), (3, Origin::Mcp)] {
        for changes in 0.. {
            let (gated, mut s) = gated();
            let files: Fs = gated.fs.clone();
            rarely(&mut s);
            let before = s.prj.project.clone();
            let from = before.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
            let to = (from + 1) % before.pages.len();
            step_over(&mut s, pages, origin);
            rename_page(&mut s, (from + 3) % before.pages.len(), "Free");
            s.journal.as_mut().unwrap().flush().unwrap();
            let theirs = release(&files, to);
            gated.set(|g| g.kill_after = Some(changes));
            s.fold_now();
            s.settle_foreign();
            let killed = gated.gate.lock().unwrap().killed;
            let what = format!("{pages} pages, {origin:?}, killed after {changes}");
            if killed {
                std::mem::forget(s);
            } else {
                assert_eq!(s.replay_conflicts().len(), usize::from(origin == Origin::Editor), "{what}");
                drop(s);
            }
            gated.set(|g| (g.killed, g.kill_after) = (false, None));
            for again in [false, true] {
                if again {
                    let mut s = open(files.clone());
                    s.fold_now();
                    s.settle_foreign();
                    assert_eq!(s.replay_conflicts().len(), usize::from(origin == Origin::Editor), "{what}: it waits after the next open");
                }
                let now = read(&files);
                assert_eq!(counted(&now), counted(&before), "{what}, opened again: {again}");
                assert!(now.pages[to] == theirs.pages[to] && now.pages[from].symbols.len() == before.pages[from].symbols.len(), "{what}, opened again: {again}");
                assert_ne!(now.pages[(from + 2) % before.pages.len()].name, "Third", "{what}, opened again: {again}");
            }
            assert_eq!(read(&files).pages[(from + 3) % before.pages.len()].name, "Free", "{what}: the other step goes in");
            if !killed {
                assert!(changes > 5, "the folds made changes");
                break;
            }
        }
    }
}

/// The same with a release of another page: the step goes in, all of it.
#[test]
fn a_step_beside_a_released_page_is_in_the_files_whole_after_a_kill_at_any_change() {
    for changes in 0.. {
        let (gated, mut s) = gated();
        let files: Fs = gated.fs.clone();
        rarely(&mut s);
        let before = s.prj.project.clone();
        let from = before.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
        step_over(&mut s, 3, Origin::Editor);
        let done = s.prj.project.clone();
        s.journal.as_mut().unwrap().flush().unwrap();
        release(&files, (from + 3) % before.pages.len());
        gated.set(|g| g.kill_after = Some(changes));
        s.fold_now();
        s.settle_foreign();
        let killed = gated.gate.lock().unwrap().killed;
        if killed { std::mem::forget(s) } else { drop(s) }
        gated.set(|g| (g.killed, g.kill_after) = (false, None));
        let now = read(&files);
        let is = |p: &Project| (0..3).all(|i| now.pages[(from + i) % before.pages.len()].symbols.len() == p.pages[(from + i) % before.pages.len()].symbols.len() && now.pages[(from + i) % before.pages.len()].name == p.pages[(from + i) % before.pages.len()].name);
        assert!(is(&before) || is(&done), "killed after {changes}: a part of the step");
        assert_eq!(counted(&now), counted(&before), "killed after {changes}");
        let mut s = open(files.clone());
        s.fold_now();
        drop(s);
        let now = read(&files);
        assert!((0..3).all(|i| now.pages[(from + i) % before.pages.len()].symbols == done.pages[(from + i) % before.pages.len()].symbols), "killed after {changes}: the step is there after the next open");
        if !killed {
            break;
        }
    }
}

#[test]
fn a_program_that_goes_on_writing_neither_loses_the_steps_nor_holds_up_the_close() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    let clock = Arc::new(std::sync::atomic::AtomicU64::new(1_796_306_709_120));
    let read_clock = clock.clone();
    s.set_clock(move || read_clock.load(std::sync::atomic::Ordering::Relaxed));
    rarely(&mut s);
    rename_page(&mut s, 0, "Ours");
    gated.set(|g| g.meddled = usize::MAX);
    let mut waits = Vec::new();
    for _ in 0..3 {
        s.fold_now();
        assert!(s.dirty(), "not told as saved");
        let (at, _) = s.fold_retry.expect("it is tried again");
        waits.push(at - clock.load(std::sync::atomic::Ordering::Relaxed));
    }
    assert!(waits[0] < waits[1] && waits[1] < waits[2], "{waits:?}");
    assert!(s.take_save_error().is_some_and(|e| e.contains("keeps changing")));
    assert_eq!((s.prj.pages[0].name.as_str(), read(&files).pages[0].name == "Ours"), ("Ours", false));
    let start = std::time::Instant::now();
    drop(s);
    assert!(start.elapsed() < PATIENCE, "the close ends");
    gated.set(|g| g.meddled = 0);
    let mut s = open(files.clone());
    assert_eq!(s.prj.pages[0].name, "Ours", "the journal has it");
    s.fold_now();
    assert_eq!(read(&files).pages[0].name, "Ours");
}

#[test]
fn a_program_that_stops_soon_holds_up_nothing() {
    let (gated, mut s) = gated();
    let files: Fs = gated.fs.clone();
    rarely(&mut s);
    rename_page(&mut s, 0, "Ours");
    gated.set(|g| g.meddled = 2);
    s.fold_now();
    assert!(!s.dirty() && s.fold_retry.is_none());
    assert_eq!(read(&files).pages[0].name, "Ours");
}
