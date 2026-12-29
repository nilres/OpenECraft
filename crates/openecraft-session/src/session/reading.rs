//! The files another program changed ([`super::Foreign`]) read beside the window (roadmap 3.14), and the changes made here
//! made again on them ([`replay::redo`]): both take as long as an open of the project. The window only puts the result in
//! place, with no edit open ([`Session::settle_beside`]).
//!
//! - Nothing is written into the folder from the start of the read until its result is in place (`Foreign::unread`): a read
//!   makes the files known to the program, and a fold in between would take those of the other program for its own and
//!   write over them.
//! - A fold that finds such files writes nothing: the steps are judged first. Only while they cannot be read does one write
//!   what touches none of them, so every file is compared with what the last fold that wrote it left there
//!   ([`super::Foreign::held`]).
//! - A step made meanwhile is not in the result: a further job makes the changes again on the files read. After
//!   [`REDONE`] of them the window does it, so that a user who does not pause is not kept from the files.
//! - What waits for the files on the window's thread ([`Session::settle_foreign`]) takes the read under way.

use super::*;
use openecraft_core::engine::replay::Report;
use openecraft_core::store::redo;
use openecraft_jobs::Handle;
use std::path::PathBuf;

/// How often a job makes the changes again after steps made meanwhile.
const REDONE: u32 = 3;

/// The files of the project and what is known of them (a split project).
pub(super) struct Files {
    pub(super) project: Arc<Project>,
    pub(super) tracked: Option<Tracked>,
    /// How many of them another program changed.
    pub(super) changed: usize,
}

/// The files with the changes made here.
pub(super) struct Read {
    pub(super) files: Files,
    pub(super) project: Project,
    pub(super) report: Report,
    /// The steps of programs that may not go in now, and what guests are told.
    pub(super) left: redo::Left,
    /// The revision of the session it has the changes of.
    pub(super) rev: u64,
}

/// Where the files are.
#[derive(Clone, PartialEq)]
pub(super) enum Place {
    /// The manifest of a project folder.
    Folder(PathBuf),
    /// The index of a split project.
    Split(PathBuf),
}

pub(super) struct Reading {
    job: Handle<Result<Read, String>>,
    place: Place,
    /// `Foreign::unread` before it.
    unread: bool,
    redone: u32,
}

/// The read of the files a Save of a split project kept ([`Session::read_kept_beside`]).
pub(super) enum Kept {
    Due { files: usize, save: bool },
    Over(KeptRead),
}

/// What came of [`Session::read_kept_beside`].
pub struct KeptRead {
    /// How many files the save kept.
    pub files: usize,
    /// Why they could not be read.
    pub read: Result<(), String>,
    /// A Save asked for meanwhile ([`Session::save_after_read`]) is to be made now.
    pub save: bool,
}

/// What a job needs of the session to make its changes again.
struct Changes {
    held: Arc<Project>,
    now: Arc<Project>,
    seq: u64,
    rev: u64,
    /// The steps that made them, each judged by what the files say now ([`redo::redo`]).
    steps: Vec<openecraft_core::engine::log::Entry>,
    rights: openecraft_core::collab::Rights,
}

impl Changes {
    fn redo(&self, files: Files) -> Read {
        let gate = |before: &Project, after: &mut Project, line: &openecraft_core::engine::journal::Line| gate(&self.rights, before, after, line);
        let (project, report, left) = redo::redo(&files.project, &self.held, &self.now, self.seq, &self.steps, &gate);
        Read { files, project, report, left, rev: self.rev }
    }
}

fn read(fs: &Fs, own_fs: bool, place: &Place) -> Result<Files, String> {
    let (mut project, tracked, changed) = match place {
        Place::Folder(manifest) => {
            let loaded = folding::open_folder(fs, manifest, own_fs)?.load()?;
            (loaded.project, None, loaded.changed.len())
        }
        Place::Split(index) => open_split(index).map(|(project, tracked)| (project, Some(tracked), 0))?,
    };
    project.normalize();
    openecraft_core::line::migrate(&mut project);
    Ok(Files { project: Arc::new(project), tracked, changed })
}

impl Session {
    fn place_of_files(&self) -> Option<Place> {
        match &self.stored {
            Some(_) => self.stored_at.clone().map(Place::Folder),
            None => self.file_name.clone().map(|index| Place::Split(index.into())),
        }
    }

    fn changes_here(&self) -> Option<Changes> {
        let held = self.foreign.as_ref()?.held.clone();
        let seq = self.journal.as_ref().filter(|_| self.stored.is_some()).map_or(0, |j| j.seq());
        Some(Changes { held, now: Arc::new(self.history.committed().clone()), seq, rev: self.history.rev, steps: redo::last_steps(self.history.log()), rights: self.rights.clone() })
    }

    /// The changes made here since `held` made again on `files`, those of the steps that may go in now ([`redo::redo`]).
    pub(super) fn redo_on(&self, files: &Project, held: &Project, seq: u64) -> (Project, Report, redo::Left) {
        redo::redo(files, held, self.history.committed(), seq, self.history.log().entries(), &|before, after, line| gate(&self.rights, before, after, line))
    }

    /// The files of others with the changes made here, read on this thread, or by the job that reads them already.
    pub(super) fn read_now(&mut self) -> Option<Result<Read, String>> {
        let place = self.place_of_files()?;
        let changes = self.changes_here()?;
        if self.reading.as_ref().is_some_and(|reading| reading.place != place) {
            self.leave_reading();
        }
        if let Some(reading) = self.reading.take() {
            reading.job.wait();
            return Some(self.outcome(reading).map(|read| if read.rev == changes.rev { read } else { changes.redo(read.files) }));
        }
        Some(read(&self.file_system(), self.fs.is_some(), &place).map(|files| changes.redo(files)))
    }

    fn outcome(&mut self, reading: Reading) -> Result<Read, String> {
        // After a panic the files may be known to the program: nothing is folded into them before they are read.
        match reading.job.take() {
            Some(Outcome::Done(result)) => {
                if let (Err(_), Some(foreign)) = (&result, &mut self.foreign) {
                    foreign.unread = reading.unread;
                }
                result
            }
            Some(Outcome::Failed(why)) => Err(why),
            Some(Outcome::Cancelled) | None => Err(String::new()),
        }
    }

    /// [`Session::settle_foreign`] beside the window: starts the read, or takes what came of it, then folds. Call it only
    /// where the project may change under the front end. Returns whether the project changed.
    pub(super) fn settle_beside(&mut self) -> bool {
        let Some(runner) = self.runner.clone() else { return self.settle_foreign() };
        self.take_merged();
        if self.folding.is_some() || self.foreign.is_none() || self.has_open_ops() || self.discarded || self.lost {
            return false;
        }
        // An undo since the last commit has no line yet.
        self.feed_journal();
        if self.reading.is_none() {
            self.start_reading(&runner, None, 0);
        }
        // A runner without threads is through already.
        loop {
            if self.reading.as_ref().is_none_or(|reading| !reading.job.is_over()) {
                return false;
            }
            let Some(reading) = self.reading.take() else { return false };
            if self.place_of_files().as_ref() != Some(&reading.place) {
                return false;
            }
            let redone = reading.redone;
            let read = match self.outcome(reading) {
                Ok(read) => read,
                Err(why) => {
                    self.not_read(why);
                    return false;
                }
            };
            if read.rev != self.history.rev && redone < REDONE {
                self.start_reading(&runner, Some(read.files), redone + 1);
                continue;
            }
            let Some(changes) = self.changes_here() else { return false };
            let rev = self.history.rev;
            self.take_read(if read.rev == rev { read } else { changes.redo(read.files) });
            self.fold_beside();
            self.start_save();
            return self.history.rev != rev;
        }
    }

    fn start_reading(&mut self, runner: &Runner, files: Option<Files>, redone: u32) {
        let (Some(place), Some(changes)) = (self.place_of_files(), self.changes_here()) else { return };
        let Some(foreign) = &mut self.foreign else { return };
        let unread = std::mem::replace(&mut foreign.unread, true);
        let (fs, own_fs, at, lang) = (self.file_system(), self.fs.is_some(), place.clone(), openecraft_i18n::lang());
        let job = runner.start("", move |_| {
            openecraft_i18n::with_lang(lang, || {
                let files = match files {
                    Some(files) => files,
                    None => read(&fs, own_fs, &at)?,
                };
                Ok(changes.redo(files))
            })
        });
        self.reading = Some(Reading { job, place, unread, redone });
    }

    /// The files could not be read: tried again after a wait. A Save that waits for them is told why.
    fn not_read(&mut self, why: String) {
        if self.fold_beside_unreadable() {
            return;
        }
        self.retry_fold(why.clone());
        self.kept_over(Err(why.clone()));
        if std::mem::take(&mut self.save_due) {
            (self.saved_beside, self.save_refused, self.save_error) = (Some(false), Some(why), None);
        }
    }

    /// [`Session::take_in_kept`] beside the window for the `files` files the last save kept: [`Session::take_kept_read`]
    /// tells what came of it. False, with nothing done, where the caller has to do it.
    pub fn read_kept_beside(&mut self, files: usize) -> bool {
        if self.foreign.is_none() || self.runner.is_none() {
            return false;
        }
        if self.has_open_ops() {
            self.commit(true);
        }
        self.kept = Some(Kept::Due { files, save: false });
        self.settle_beside();
        true
    }

    /// A Save while the files are read that the last one kept waits for them: [`KeptRead::save`] tells when to make it. False
    /// where none are read.
    pub fn save_after_read(&mut self) -> bool {
        let Some(Kept::Due { save, .. }) = &mut self.kept else { return false };
        *save = true;
        self.commit(true);
        true
    }

    /// What came of [`Session::read_kept_beside`], once.
    pub fn take_kept_read(&mut self) -> Option<KeptRead> {
        match self.kept.take() {
            Some(Kept::Over(read)) => Some(read),
            due => {
                self.kept = due;
                None
            }
        }
    }

    /// Waits for the read of [`Session::read_kept_beside`]. Call it only where the project may change under the front end.
    pub fn finish_kept(&mut self) {
        if matches!(self.kept, Some(Kept::Due { .. })) {
            let read = self.take_in_kept();
            self.kept_over(read);
        }
    }

    pub(super) fn kept_over(&mut self, read: Result<(), String>) {
        if let Some(Kept::Due { files, save }) = self.kept {
            if read.is_err() {
                // Told with it, not as an error of a fold.
                self.save_error = None;
            }
            // Not over files that could not be read.
            let save = save && read.is_ok();
            self.kept = Some(Kept::Over(KeptRead { files, read, save }));
        }
    }

    /// The project is left: nothing reads its files any more. A read that goes on would make files known which the next
    /// session of the folder has not read.
    pub(super) fn leave_reading(&mut self) {
        if let Some(reading) = self.reading.take() {
            reading.job.wait();
        }
    }
}

#[cfg(test)]
mod tests;
