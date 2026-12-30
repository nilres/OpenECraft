//! The fold of the journal into the files of the project folder (plan 3.26), written beside the
//! window (roadmap 3.14).
//!
//! A fold starts on the thread of the session, which takes what it is of ([`Fold`]): the project as
//! committed, the project the folder holds, what changed between them and the last number of the
//! journal. The write is a job of the runner of the session ([`Session::set_runner`]); without one it
//! runs at once (the browser, the tests). What came of it is taken by the session
//! at its next look ([`Session::take_folded`]).
//!
//! - One fold at a time: none starts while another is written.
//! - The transactions committed meanwhile go into the next segment of the journal, above the number
//!   the fold writes: the next fold has them, and so has a replay after a crash.
//! - What replaces, closes or reads the folder waits for the fold first ([`Session::finish_fold`],
//!   [`Session::wait_folded`]).
//! - No drawing is dropped meanwhile (`FolderGraphics::set_folding`).
//! - A fold that fails, or whose job panics, leaves the journal as it was and is tried again.
//! - An explicit Save is such a job too ([`Session::save_beside`]): the fold, then a save of the whole
//!   project it was of.
//! - A Save as ([`Session::save_as_beside`]), and the Save of a project in a file, takes the same place: no fold is
//!   written while its job runs.

use super::*;
use openecraft_core::changes::ChangeSet;
use openecraft_core::error_kind::{kind_of, ErrorKind};
use openecraft_core::store::Saved;
use openecraft_jobs::Handle;
use std::path::PathBuf;

/// How often a Save is started again for files another program changed just before they were written.
const SAVE_TRIES: u32 = 3;

/// So many folds in a row that meet files another program changed are followed by a wait.
const MET: u32 = 3;

/// What a fold writes and how, taken from the session as it starts.
struct Fold {
    fs: Fs,
    manifest: PathBuf,
    /// The folder is on a file system of its own (the browser's): see [`Session::folder`].
    own_fs: bool,
    /// The project the folder holds, compared with its files since it was attached (`checked`).
    base: Arc<Project>,
    checked: bool,
    committed: Arc<Project>,
    /// What changed between both; none: the whole project is compared.
    touched: Option<ChangeSet>,
    /// The counter of the working copy, on a project without anything else, and the key of its record.
    counter: Option<(Project, String)>,
    journal: Option<Lines>,
    /// Files kept as another program's lack changes: their lines stay until those are made again ([`Foreign::held`]).
    held: Option<Arc<Project>>,
    /// The segments of other sessions replayed on opening.
    replayed: Vec<String>,
    lease: Option<(openecraft_core::store::lease::Held, u64)>,
    writer: Writer,
    /// The folder lacks something; else only the save is written.
    due: bool,
    /// An explicit Save: every file is compared with the project after the fold.
    save: bool,
    /// Another program had changed files: nothing was written.
    stopped: bool,
    /// The files another program changed cannot be read: only what is as it was read is written, all of it or nothing.
    unreadable: bool,
}

/// The lines of the journal a fold holds.
struct Lines {
    client: u16,
    session: String,
    /// The number of the last one.
    seq: u64,
    /// Their flush, asked for.
    flush: journal::Flushing,
}

/// What came of a fold.
pub(super) struct Folded {
    /// The folder as written, with the mark of its changes (`FileSystem::barrier`); none after a Save as.
    pub(super) result: Result<Option<(ProjectFolderStore, Saved, u64)>, fold::Stopped>,
    /// The folded number, if it was to be written.
    pub(super) seq: Option<u64>,
    pub(super) writer: Writer,
    /// The save of the whole project after it wrote everything and kept no file of another program.
    pub(super) saved: bool,
    /// How many files of another program only that save found, and kept.
    pub(super) kept: usize,
    /// [`Foreign::held`] after it, while files of another program are kept.
    pub(super) held: Option<Arc<Project>>,
    /// Why an explicit Save was not made and of what kind that is, which the job's thread knows.
    pub(super) failed: Option<(ErrorKind, String)>,
    /// What a Save as wrote.
    pub(super) placed: saving_as::Written,
    /// Nothing was written, as another program had changed files.
    pub(super) stopped: bool,
}

/// A fold being written, with the state of the session it is of.
pub(super) struct Folding {
    job: Handle<Folded>,
    committed: Arc<Project>,
    rev: u64,
    state: u64,
    /// The last number of the journal.
    line: u64,
    /// `Session::unfolded_since` of the transactions it holds.
    since: Option<u64>,
    /// [`Fold::due`] and [`Fold::save`].
    due: bool,
    save: bool,
    /// No fold, but a Save as to this place.
    place: Option<saving_as::Place>,
}

impl Folding {
    /// The job of a Save as writes `committed`, the project of the revision `rev`, into `place`.
    pub(super) fn of_place(job: Handle<Folded>, committed: Arc<Project>, rev: u64, place: saving_as::Place) -> Folding {
        Folding { job, committed, rev, state: 0, line: 0, since: None, due: false, save: false, place: Some(place) }
    }

    pub(super) fn place(&self) -> Option<&saving_as::Place> {
        self.place.as_ref()
    }

    pub(super) fn place_mut(&mut self) -> Option<&mut saving_as::Place> {
        self.place.as_mut()
    }

    /// It writes changes the journal does not have.
    pub(super) fn without_lines(&self) -> bool {
        self.since == Some(0)
    }

    /// It is an explicit Save.
    pub(super) fn is_save(&self) -> bool {
        self.save
    }

    /// A Save, or a Save as.
    pub(super) fn is_asked_for(&self) -> bool {
        self.save || self.place.is_some()
    }

    /// `Project::retry_graphics` of the project the folder holds once the fold is over.
    pub(super) fn retry_graphics(&mut self, page: u64) {
        Arc::make_mut(&mut self.committed).retry_graphics(page);
    }
}

impl Fold {
    /// Writes the files of the transactions since the last fold, with the last folded
    /// sequence number, as one step (`fold`); then the folded segments of the journal go.
    fn write(mut self) -> Folded {
        // Every line of the transactions folded is in the journal before its number is.
        let lines = self.journal.take().map(|l| (l.client, l.session, l.seq, l.flush.wait()));
        let dir = self.manifest.parent().unwrap_or(std::path::Path::new("")).to_path_buf();
        // Below the lines of another program that has the folder open: they are not in these files.
        let seq = lines.as_ref().filter(|_| self.held.is_none()).map(|(client, session, seq, _)| {
            let floor = journal::live_floor(&*self.fs, &dir, Some((*client, session.as_str())));
            floor.map_or(*seq, |first| (*seq).min(first - 1))
        });
        let mut result = self.commit(seq).map(|(store, saved)| {
            let mark = self.fs.barrier();
            if let (Some((client, session, _, flushed)), Some(seq), 0) = (&lines, seq, saved.foreign) {
                // Lines not flushed may still be written into a segment: a later fold drops it.
                if *flushed {
                    journal::drop_folded(&*self.fs, &dir, *client, session, seq);
                }
                replay::drop_replayed(&*self.fs, &dir, &self.replayed, seq);
            }
            (store, saved, mark)
        });
        let mut kept = 0;
        let mut failed = result.as_ref().err().map(|stopped| (kind_of(&stopped.error), stopped.error.clone()));
        let saved = match &mut result {
            Ok((store, folded, mark)) if self.save && folded.foreign == 0 => {
                // The user's, whatever the last step was.
                self.writer.set_origin(openecraft_core::engine::Origin::Editor);
                self.writer.command = "save".into();
                let saved = store.save_with(&self.committed, Some(&mut self.writer));
                *mark = self.fs.barrier();
                failed = saved.as_ref().err().map(|why| (kind_of(why), why.clone()));
                kept = saved.as_ref().map_or(0, |saved| saved.foreign);
                saved.is_ok_and(|saved| saved.foreign == 0)
            }
            _ => false,
        };
        Folded { result: result.map(Some), seq, writer: self.writer, saved, kept, held: self.held, failed: failed.filter(|_| self.save), placed: Default::default(), stopped: self.stopped }
    }

    fn commit(&mut self, seq: Option<u64>) -> Result<(ProjectFolderStore, Saved), fold::Stopped> {
        // The record of the counter before the files that hold the new ids: without it they are not written.
        if let Some((prj, key)) = &self.counter {
            working_copy::keep_here(prj, key)?;
        }
        let mut store = open_folder(&self.fs, &self.manifest, self.own_fs)?;
        if let Some((lease, folded)) = self.lease.take() {
            // Before a save, and when it is due: the renewal checks the lease too.
            lease.renew_if_due(folded).map_err(|e| e.to_string())?;
            store.stage_under(lease);
        }
        if !self.due {
            return Ok((store, Saved::default()));
        }
        // No wait in the browser, see `replace_in`.
        let retry = if self.own_fs { fold::Retry { tries: 1, ..Default::default() } } else { fold::Retry::default() };
        // The folder as read may name other rows than the project has (an older format, rows that loading joined): the first write puts them right.
        let stale = !self.checked && store.pages_stale(&self.base)?;
        let changes = match &self.touched {
            Some(set) if !stale => store.touched(&self.base, &self.committed, set)?,
            _ => store.changes(Some(&self.base), &self.committed, stale)?,
        };
        // Nothing of a step goes to the files before it is known that another program changed none: what the files say then
        // decides whether the step may go in, all of it or nothing ([`Session::read_foreign`]).
        let mut store = if self.unreadable { store.whole() } else { store.as_read() };
        match store.commit_folded(&changes, seq, &retry, Some(&mut self.writer)) {
            Ok(saved) => {
                if saved.foreign > 0 || self.held.is_some() {
                    let held = self.held.as_ref().unwrap_or(&self.base);
                    let present = |path: &str| store.read_file(path).is_ok_and(|file| file.is_some());
                    self.held = Some(Arc::new(replay::as_written(held, &self.base, &self.committed, &changes, store.kept(), &present)));
                }
                Ok((store, saved))
            }
            Err(stopped) if !stopped.journaled && kind_of(&stopped.error) == ErrorKind::ChangedElsewhere && self.manifest_is_there() => {
                self.stopped = true;
                Ok((store, Saved { foreign: 1, ..Saved::default() }))
            }
            Err(stopped) => Err(stopped),
        }
    }

    /// The folder was not renamed or moved, which is an error of the same kind.
    fn manifest_is_there(&self) -> bool {
        self.fs.is_file(&self.manifest)
    }
}

/// See [`Session::folder`].
pub(super) fn open_folder(fs: &Fs, manifest: &std::path::Path, own_fs: bool) -> Result<ProjectFolderStore, String> {
    let store = ProjectFolderStore::open_in(fs, manifest)?;
    Ok(if own_fs { store.without_copies() } else { store })
}

impl Session {
    /// Folds what the folder lacks and waits for it.
    pub(super) fn fold(&mut self) {
        self.finish_fold();
        self.start_fold(&Runner::inline(), false);
        self.finish_fold();
    }

    /// Folds what the folder lacks beside the window, unless a fold is written already.
    pub(super) fn fold_beside(&mut self) {
        if self.folding.is_none() {
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.start_fold(&runner, false);
            self.take_folded();
        }
    }

    /// Saves the project folder beside the window (Save): what the folder lacks is folded, then every
    /// file is compared with the project, as [`Session::fold_now`] and a whole save do. It starts once
    /// the fold being written is over; [`Session::take_saved`] tells what came of it. False, with
    /// nothing done, where the caller has to save itself: without a runner or a folder this session
    /// writes, and where the project or the user's answer is needed first
    /// (a newer file format), and while a job or a merge of git
    /// changes the folder. Files another program changed are read first ([`Session::settle_beside`]). An edit still open ends here, as it does for a Save on the window's thread that reads files
    /// another program changed: what is shown is saved, and what the user goes on typing is the next step.
    ///
    /// A session that follows a host writes nothing: the host folds, after the steps sent to it before. When it goes
    /// meanwhile, this session saves as the next host, or asks that one. A host that has not let this computer in is not
    /// asked: the Save is refused ([`Session::not_sent`]).
    pub fn save_beside(&mut self) -> bool {
        self.take_merged();
        if self.guest.is_some() && self.on_branch.is_none() && !self.files_held() && !self.lost {
            self.commit(true);
            self.feed_journal();
            if self.refuse_unsent_save() {
                return true;
            }
            if let Some(joined) = &mut self.guest {
                joined.ask_fold();
            }
            return true;
        }
        let here = self.runner.is_some() && self.stored.is_some() && self.on_branch.is_none() && self.guest.is_none();
        let own = self.stored_at.as_deref() == self.file_name.as_deref().map(std::path::Path::new);
        if !here || !own || self.files_held() || self.lost {
            return false;
        }
        self.commit(true);
        // The edit may need the newest file format.
        if self.raised_from().is_some() {
            return false;
        }
        (self.raise.held, self.raise.told, self.discarded) = (false, false, false);
        (self.save_tries, self.save_refused) = (0, None);
        // Files that could not be read are tried again at once, as after an edit.
        if let Some((at, _)) = &mut self.fold_retry {
            *at = 0;
        }
        self.save_due = true;
        self.start_save();
        true
    }

    /// Starts the save asked for ([`Session::save_beside`]) unless a fold is written already.
    pub(super) fn start_save(&mut self) {
        if !self.save_due || self.folding.is_some() || self.foreign.is_some() && self.runner.is_some() && !self.lost {
            return;
        }
        self.save_due = false;
        self.feed_journal();
        if self.foreign.is_none() && !self.lost {
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.start_fold(&runner, true);
        }
        if self.folding.is_none() {
            self.saved_beside = Some(false);
        }
        self.take_folded();
    }

    /// A save asked for with [`Session::save_beside`] is not over, or the caller has yet to make it again.
    pub fn is_saving(&self) -> bool {
        self.saves_here() || self.guest.as_ref().is_some_and(local::Joined::is_saving)
    }

    /// [`Session::is_saving`] without a save the host this session follows makes: nothing here waits for that one, as the
    /// host may be a window of this program, and it has the steps.
    pub fn saves_here(&self) -> bool {
        self.save_due || self.save_unmade() || self.kept.is_some() || self.saving_to().is_some() || self.folding.as_ref().is_some_and(Folding::is_save)
    }

    /// [`Session::take_saved`] has a false to give: the caller saves again itself, best with no edit open.
    pub fn save_unmade(&self) -> bool {
        self.saved_beside == Some(false)
    }

    /// After a save beside the window that kept files another program changed ([`Session::take_saved`]): takes them in and
    /// starts the save again. Files that cannot be read refuse it ([`Session::take_save_refused`]). False where none waits
    /// to be read, or it cannot run beside the window.
    pub fn save_again_beside(&mut self) -> bool {
        if self.foreign.is_none() {
            return false;
        }
        self.fold_now();
        if let Some(why) = self.fold_error.clone().filter(|_| self.foreign.is_some()) {
            (self.saved_beside, self.save_refused, self.save_error) = (Some(false), Some(why), None);
            return true;
        }
        self.save_beside()
    }

    /// What came of [`Session::save_beside`], once: true when the files have the project as it was
    /// then; false when it failed or kept files another program changed: the caller saves again
    /// itself, which settles such files and tells the error.
    pub fn take_saved(&mut self) -> Option<bool> {
        self.saved_beside.take()
    }

    /// Waits up to `limit` until the host this session follows answered its Save: for an agent that reads the files next.
    /// Not for a host of this program, which answers on this thread.
    pub fn wait_for_host(&mut self, limit: std::time::Duration) {
        if let Some(joined) = &mut self.guest {
            joined.wait_folded(limit);
        }
    }

    /// After a false of [`Session::take_saved`]: why the caller tells it and does not save again itself. The host this session
    /// follows did not save: it has the steps and tries again. Or another program writes the folder (`fold::turn`), for which
    /// the window would wait.
    pub fn take_save_refused(&mut self) -> Option<String> {
        self.save_refused.take()
    }

    /// What follows from a Save that was not made: another try, the reason to tell, or the caller makes it again. True when
    /// the error is dealt with.
    fn save_failed(&mut self, failed: Option<(ErrorKind, String)>) -> bool {
        match failed {
            // Changed at the last look before the write: the next try finds the files so and keeps them.
            Some((ErrorKind::ChangedElsewhere, _)) if self.save_tries < SAVE_TRIES => {
                self.save_tries += 1;
                self.save_due = true;
                true
            }
            Some((ErrorKind::ChangedElsewhere | ErrorKind::Locked, why)) => {
                (self.saved_beside, self.save_refused) = (Some(false), Some(why));
                true
            }
            _ => {
                self.saved_beside = Some(false);
                false
            }
        }
    }

    /// A Save whose files another program changed goes on once the project has them ([`Session::settle_beside`]).
    fn save_after_foreign(&mut self, save: bool) {
        if save && self.runner.is_some() && self.save_tries < SAVE_TRIES {
            self.save_tries += 1;
            (self.saved_beside, self.save_due) = (None, true);
        }
    }

    fn start_fold(&mut self, runner: &Runner, save: bool) {
        // A job or a merge of git changes the files of the folder: the next fold after it has the changes, once the files
        // git merged are read.
        self.take_merged();
        if self.files_held() || self.foreign.as_ref().is_some_and(|foreign| foreign.unread) || self.hold_raise() {
            return;
        }
        let (Some(base), Some(manifest)) = (self.stored.clone(), self.stored_at.clone()) else { return };
        // Neither host nor guest of a folder on a share: no lease fences a write.
        if let Some(why) = self.unhosted.as_ref().map(local::Unhosted::why) {
            return self.retry_fold(why);
        }
        // Before the lines they came from count as folded.
        if let Err(e) = self.keep_undecided() {
            return self.retry_fold(e);
        }
        let due = !save || self.unfolded();
        let journal = self.journal.as_mut().filter(|_| due).map(|j| {
            j.new_segment();
            Lines { client: j.client(), session: j.session().to_string(), seq: j.seq(), flush: j.flush_beside() }
        });
        // The revision line names the last step of the fold that changed library items.
        self.writer.follow(self.history.log(), openecraft_core::engine::Origin::Editor);
        self.writer.client = self.prj.client;
        // The only copy of the project a fold makes: the files are written from it, then it is `stored`.
        let committed = Arc::new(self.history.committed().clone());
        let fold = Fold {
            fs: self.file_system(),
            manifest,
            own_fs: self.fs.is_some(),
            base,
            checked: self.stored_checked,
            committed: committed.clone(),
            touched: self.folded_rev.map(|rev| self.history.changes_since(rev)),
            counter: self.working.as_ref().map(|(key, _)| {
                let mut counted = Project::default();
                counted.go_on_as(&self.prj.working_copy());
                (counted, key.clone())
            }),
            journal,
            held: self.foreign.as_ref().map(|foreign| foreign.held.clone()),
            replayed: self.replayed.clone(),
            lease: self.lease.clone().map(|lease| (lease, self.lease_folded)),
            writer: self.writer.lend(),
            due,
            save,
            stopped: false,
            unreadable: self.unreadable,
        };
        if let Some(drawings) = &self.drawings {
            drawings.set_folding(true);
        }
        let (rev, state, line) = (self.history.rev, self.history.state(), self.journal.as_ref().map_or(0, Journal::seq));
        let since = self.unfolded_since.take();
        let lang = openecraft_i18n::lang();
        let job = runner.start("", move |_| openecraft_i18n::with_lang(lang, || fold.write()));
        self.folding = Some(Folding { job, committed, rev, state, line, since, due, save, place: None });
    }

    /// A fold or a save is being written beside the window, or waits for its turn.
    pub fn is_folding(&self) -> bool {
        self.save_due || self.save_as_due.is_some() || self.folding.is_some() || self.naming.is_some() || self.is_writing_branch()
    }

    /// Waits until the files of the folder are those of the last fold: before they are read
    /// where the session cannot take what came of it ([`Session::finish_fold`]).
    pub fn wait_folded(&self) {
        if let Some(folding) = &self.folding {
            folding.job.wait();
        }
    }

    /// Waits for the fold being written, if any, and for a save asked for, and takes what came of
    /// them: before the folder is read, written by something else or left. After a Save as the
    /// folder is the new one, with an edit still open committed before; one whose manifest another
    /// program holds goes on, and the folder stays the one of before, which is written as ever.
    pub fn finish_fold(&mut self) {
        self.finish_branch();
        loop {
            self.wait_folded();
            if self.saving_to().is_some() && self.has_open_ops() {
                self.commit(true);
            }
            self.take_outcome();
            if self.save_as_due.is_some() {
                // It starts once the folder is taken over, which only the frames go on with.
                self.finish_taking();
            }
            if !self.save_due && self.save_as_due.is_none() && self.folding.is_none() {
                if !self.finish_naming(saving_as::STAYING) {
                    return;
                }
                continue;
            }
            if self.foreign.is_some() && std::mem::take(&mut self.save_due) {
                // The files are read where the project may change: the caller saves again.
                self.saved_beside = Some(false);
                continue;
            }
            self.start_save();
            // With an edit committed above.
            if let Some(due) = self.save_as_for_foreign() {
                self.settle_foreign();
                self.save_as_settled(due);
            }
            self.start_save_as();
        }
    }

    /// Leaves what a library sync takes for the fold that writes it (`Writer::note_sync`), not for
    /// one being written.
    pub fn note_sync(&mut self, notes: Vec<openecraft_core::store::history::Synced>) {
        self.finish_fold();
        self.writer.note_sync(notes);
    }

    /// Takes what came of the fold beside the window once it is over; that of a Save as waits until
    /// the project may move.
    pub(super) fn take_folded(&mut self) {
        if self.folding.as_ref().is_none_or(|folding| folding.place.is_none()) || !self.stays_for_now() {
            self.take_outcome();
        }
    }

    fn take_outcome(&mut self) {
        let Some(outcome) = self.folding.as_ref().and_then(|f| f.job.take()) else { return };
        let Some(Folding { committed, rev, state, line, since, due, save, place, .. }) = self.folding.take() else { return };
        if let Some(drawings) = &self.drawings {
            drawings.set_folding(false);
        }
        let Folded { result, seq, writer, saved: written, kept, held, failed, placed, stopped } = match outcome {
            Outcome::Done(folded) => folded,
            Outcome::Cancelled => Folded { result: Err(String::new().into()), seq: None, writer: self.writer.lend(), saved: false, kept: 0, held: None, failed: None, placed: Default::default(), stopped: false },
            Outcome::Failed(why) => {
                // How far it came is not known: the next one compares the whole project.
                (self.folded_rev, self.stored_checked) = (None, false);
                Folded { result: Err(why.into()), seq: None, writer: self.writer.lend(), saved: false, kept: 0, held: None, failed: None, placed: Default::default(), stopped: false }
            }
        };
        self.writer.take_back(writer);
        if let Some(place) = place {
            return self.placed(place, committed, rev, placed, result.map(|_| ()).map_err(|stopped| stopped.error));
        }
        let mut told = false;
        if save {
            if written {
                self.saved_beside = Some(true);
            } else {
                told = self.save_failed(failed);
            }
            if !due && !written && kept == 0 {
                // Nothing was to fold: the folder is no more compared with the project than before.
                self.unfolded_since = since.or(self.unfolded_since);
                return;
            }
        }
        let (store, saved, mark) = match result {
            Ok(Some(written)) => written,
            Ok(None) => return,
            Err(fold::Stopped { error, journaled }) => {
                // The next fold finishes this step first: its changes count from here, also when
                // an undo takes these back meanwhile.
                if journaled {
                    self.stored = Some(committed);
                    (self.folded_rev, self.stored_checked, self.folded_line) = (Some(rev), true, line);
                }
                self.unfolded_since = since.or(self.unfolded_since);
                self.retry_fold(error);
                if told {
                    self.save_error = None;
                }
                return;
            }
        };
        if stopped {
            // The files are read before the next fold; what changed here since the last one is made again on them.
            let held = self.stored.clone().unwrap_or_default();
            let foreign = self.foreign.get_or_insert(Foreign { held, files: saved.foreign, unread: true, met: true });
            (foreign.unread, foreign.met) = (true, true);
            self.lined = (self.lined || self.in_folder().is_some()) && since != Some(0) && self.unfolded_since != Some(0);
            (self.saved, self.unconfirmed) = (None, None);
            self.unfolded_since = since.or(self.unfolded_since).or(Some(0));
            self.save_after_foreign(save);
            // One that goes on writing is waited for, longer each time: a read that succeeds forgets the wait.
            self.met += 1;
            if self.met >= MET {
                self.fold_retry = (self.met > MET).then(|| (1, self.met - MET));
                self.retry_fold(openecraft_i18n::tr("Another program keeps changing the files of the project: the changes made here are in the operation journal and go into the files once it stops").to_string());
            }
            return;
        }
        self.store_writes += 1;
        let written_of = committed.clone();
        let base = self.stored.replace(committed);
        (self.folded_rev, self.stored_checked) = (Some(rev), true);
        if let Some((_, registered)) = &mut self.working {
            *registered = false;
        }
        (self.fold_retry, self.fold_error, self.met) = (None, None, 0);
        if saved.foreign > 0 || self.foreign.is_some() {
            let (files, unread, met) = self.foreign.as_ref().map_or((0, false, false), |foreign| (foreign.files, foreign.unread, foreign.met));
            self.foreign = Some(Foreign { held: held.or(base).unwrap_or_default(), files: files.max(saved.foreign), unread, met });
            // Unsaved at any state until the files have the changes.
            self.lined = (self.lined || self.in_folder().is_some()) && since != Some(0) && self.unfolded_since != Some(0);
            (self.saved, self.unconfirmed) = (None, None);
            self.unfolded_since = since.or(self.unfolded_since).or(Some(0));
            self.save_after_foreign(save);
            return;
        }
        // Letting a large project go takes a while: beside the window too.
        if let Some(runner) = &self.runner {
            runner.start::<_, ()>("", move |_| drop(base));
        }
        if let Some(seq) = seq {
            self.lease_folded = seq;
            if let Some(host) = &self.host {
                host.set_folded(seq);
            }
            self.replayed.clear();
            if let Err(e) = self.settle_undecided() {
                self.replay_notes.push(e);
            }
        }
        self.folded_line = line;
        if kept > 0 {
            // Files the fold had no change for: the save found them.
            self.foreign = Some(Foreign { held: written_of, files: kept, unread: true, met: false });
            // The fold before wrote all lines.
            (self.saved, self.unconfirmed, self.lined) = (None, None, true);
            self.save_after_foreign(save);
            return;
        }
        // On a file system that confirms later (the browser's) the folder is saved once it did.
        self.unconfirmed = Some((state, mark));
        self.poll_disk();
        self.write_open_cache(&store);
    }
}

#[cfg(test)]
pub(super) use tests::{gated, lines, manifest, names, open, rarely, rename_page, root, taken_in, threads, Gate, Gated};

#[cfg(test)]
mod tests;
