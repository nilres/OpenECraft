//! Save as a project folder beside the window (roadmap 3.14).
//!
//! A job of the runner writes the project as it is now into the new folder; the session stays on
//! its place of before until the folder is whole ([`Session::save_as_beside`]). Then it moves there
//! ([`Session::move_to`]).
//!
//! - What the folder of before lacks is folded into it first, as for a Save as on the window's thread.
//! - The edits made meanwhile go into the journal of the folder of before, so that a crash loses none.
//!   At the move they become lines of the journal of the new folder too, and the next fold writes them.
//! - The manifest is the last file written: a folder without it is no project. One that could not be
//!   written whole is removed, and the session stays where it was.
//! - The session does not move while an edit is open, a job changes the files of its folder, or it
//!   answers other programs. What replaces or leaves the project waits ([`Session::finish_fold`]).

use super::folding::{Folded, Folding};
use super::*;
use openecraft_core::fsys::FileSystem;
use std::path::{Path, PathBuf};

/// The new folder of a Save as.
#[derive(Clone)]
pub(super) struct Place {
    manifest: PathBuf,
    /// The project ID it gets.
    id: String,
    /// The last step of the history the job writes.
    step: u64,
}

/// A Save as asked for.
pub(super) struct Due {
    place: Place,
    /// The fold into the folder of before was started, or was not needed.
    folded: bool,
}

/// Writes `prj` as the project folder of `manifest`. After an error nothing of it is left, unless
/// something was in the folder before.
fn write_new(fs: &Fs, manifest: &Path, prj: &Project) -> Result<ProjectFolderStore, String> {
    let dir = manifest.parent().unwrap_or(Path::new(""));
    let (there, free) = (fs.exists(dir), is_free(&**fs, dir));
    ProjectFolderStore::create_in(fs, manifest, prj).inspect_err(|_| {
        if free {
            // The manifest first, so that what cannot be removed is no project.
            _ = fs.remove_file(manifest);
            remove_content(&**fs, dir);
            if !there {
                _ = fs.remove_dir(dir);
            }
        }
    })
}

fn is_free(fs: &dyn FileSystem, dir: &Path) -> bool {
    fs.list(dir).map_or(true, |entries| entries.is_empty())
}

fn remove_content(fs: &dyn FileSystem, dir: &Path) {
    for entry in fs.list(dir).unwrap_or_default() {
        if entry.stat.is_dir {
            remove_content(fs, &entry.path);
            _ = fs.remove_dir(&entry.path);
        } else {
            _ = fs.remove_file(&entry.path);
        }
    }
}

impl Session {
    /// Saves the project as the project folder of the manifest `path` beside the window; the project
    /// moves there once the folder is written, and [`Session::take_saved_as`] tells what came of it.
    /// False, with nothing done, where the caller has to save itself: without a runner, for another kind of
    /// file or a place where something is already, with an edit open, for a branch, a session that
    /// follows a host, and where files of the folder have to be read or written first.
    pub fn save_as_beside(&mut self, path: &str) -> bool {
        self.take_merged();
        let manifest = PathBuf::from(path);
        let here = self.runner.is_some() && self.on_branch.is_none() && self.guest.is_none() && self.unhosted.is_none();
        let settled = !self.files_held() && !self.lost && self.foreign.is_none() && !self.has_open_ops() && !self.is_saving();
        if !here || !settled || !layout::is_manifest(&manifest) || self.stored_at.as_ref() == Some(&manifest) || !manifest.parent().is_some_and(|dir| is_free(&*self.file_system(), dir)) {
            return false;
        }
        // A project of its own, as `Session::id_for_save` has it.
        let before = &self.prj.info.id;
        let id = if self.file_name.is_none() && !before.is_empty() { before.clone() } else { openecraft_core::uuid::v7() };
        self.saved_as = None;
        self.save_as_due = Some(Due { place: Place { manifest, id, step: 0 }, folded: false });
        self.start_save_as();
        true
    }

    /// Starts the Save as asked for once no fold is written and no edit is open.
    pub(super) fn start_save_as(&mut self) {
        if self.folding.is_some() || self.has_open_ops() {
            return;
        }
        let Some(mut due) = self.save_as_due.take() else { return };
        self.feed_journal();
        if !due.folded {
            due.folded = true;
            if self.unfolded() && self.foreign.is_none() {
                self.save_as_due = Some(due);
                self.fold_beside();
                // Written already (a runner without threads), or not started: go on.
                if self.folding.is_none() {
                    self.start_save_as();
                }
                return;
            }
        }
        let mut place = due.place;
        place.step = self.last_step();
        let mut prj = self.history.committed().clone();
        prj.info.id.clone_from(&place.id);
        let committed = Arc::new(prj);
        let runner = self.runner.clone().unwrap_or_else(Runner::inline);
        if let Some(drawings) = &self.drawings {
            // The job reads those of the pages not loaded from the folder of before.
            drawings.set_folding(true);
        }
        let (fs, manifest, written) = (self.file_system(), place.manifest.clone(), committed.clone());
        let writer = self.writer.lend();
        let lang = openecraft_i18n::lang();
        let job = runner.start("", move |_| {
            let store = openecraft_i18n::with_lang(lang, || write_new(&fs, &manifest, &written));
            let result = store.map(|store| (store, openecraft_core::store::Saved::default(), fs.barrier()));
            Folded { result: result.map_err(Into::into), seq: None, writer, saved: false }
        });
        self.folding = Some(Folding::of_place(job, committed, self.history.rev, place));
        self.take_folded();
    }

    /// The number of the last step of the history.
    fn last_step(&self) -> u64 {
        self.history.log().entries().last().map_or(0, |e| e.seq)
    }

    /// The manifest a Save as beside the window writes, until the project moved there.
    pub fn saving_to(&self) -> Option<&Path> {
        let place = self.save_as_due.as_ref().map(|due| &due.place).or_else(|| self.folding.as_ref()?.place());
        place.map(|place| place.manifest.as_path())
    }

    /// Refuses what needs the folder of the project while it is saved to another.
    pub(super) fn not_moving(&self) -> Result<(), String> {
        if self.saving_to().is_some() { Err(openecraft_i18n::tr("The project is being saved.").into()) } else { Ok(()) }
    }

    /// Whether the project may not move to the folder of its Save as now.
    pub(super) fn stays_for_now(&self) -> bool {
        self.serving || self.has_open_ops() || self.files_held()
    }

    /// What came of [`Session::save_as_beside`], once: the file the project is in now, or why it is
    /// still where it was.
    pub fn take_saved_as(&mut self) -> Option<Result<String, String>> {
        self.saved_as.take()
    }

    /// The job of the Save as is over: the project moves to its folder, or stays with the error.
    pub(super) fn placed(&mut self, place: Place, committed: Arc<Project>, rev: u64, result: Result<u64, String>) {
        self.saved_as = Some(match result {
            Ok(mark) => {
                self.move_to(&place, committed, rev, mark);
                Ok(place.manifest.display().to_string())
            }
            Err(why) if why.is_empty() => Err(openecraft_i18n::tr("Cancelled").into()),
            Err(why) => Err(why),
        });
    }

    /// The project goes on in the folder of `place`, which holds `written`: the project of the revision
    /// `rev`. The steps made since are written into its journal and folded into its files.
    fn move_to(&mut self, place: &Place, written: Arc<Project>, rev: u64, mark: u64) {
        self.feed_journal();
        if self.unfolded_since != Some(0) {
            // The journal of the folder of before has every step: nothing waits for its files.
            self.unfolded_since = None;
        }
        // With the last steps of its guests.
        self.leave_host();
        let steps: Vec<_> = self.history.log().entries().iter().filter(|e| e.seq > place.step).map(|e| (e.seq, local::step_txn(e))).collect();
        let same = self.history.rev == rev;
        self.take_project_id(place.id.clone());
        self.file_name = Some(place.manifest.display().to_string());
        self.work_on_copy();
        let mut base = Arc::unwrap_or_clone(written);
        base.go_on_as(&self.prj.working_copy());
        let from = self.drawings.take();
        self.attach(from, Some(base));
        // A folder this session wrote first is no older project.
        self.agree_raise();
        if same {
            // The state of the moment: the file system confirms the folder like every fold.
            self.unconfirmed = Some((self.history.state(), mark));
            self.poll_disk();
            return;
        }
        // No state of the project is in the files; the fold compares the whole project.
        self.saved = None;
        if !steps.is_empty() {
            self.record_steps(steps, false);
        }
        (self.unfolded_since, self.last_edit) = (Some(0), 0);
        if self.unfolded() {
            self.fold_beside();
        }
    }
}

#[cfg(test)]
mod tests;
