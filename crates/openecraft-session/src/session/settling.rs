//! What needs the files of the project folder as they are to be, before the project is left or a job rewrites the folder,
//! waits for them beside the window (roadmap 3.14): the front end asks in its frames ([`Session::settle`]) and goes on once
//! nothing is left to write or to read. Another program that writes the folder may hold a fold up for ten seconds.

use super::*;

/// The state of the project the folder is to have before it is left.
pub(super) struct Settling {
    /// The revision of the project when this was asked for: what is changed since goes with the last fold.
    at: u64,
    /// This project is left, not only another one.
    leaves: bool,
}

impl Session {
    /// Whether nothing is left that the window would wait for: the folder has every committed change, those up to the first
    /// [`Session::settle`] once that was called, and the project what another program changed there. Also where no more can
    /// be done beside the window: without a runner, after a fold or read that failed a moment ago, where the user is to answer
    /// first, and for a session that follows a host or has lost its folder; one whose host went takes the folder over first.
    /// On a branch: whether its file has every step, or could not be written.
    pub fn is_settled(&self) -> bool {
        if self.runner.is_none() || self.lost || self.discarded {
            return true;
        }
        if self.is_taking() {
            // Its result comes in once the edit ends.
            return self.has_open_ops() && self.settling.as_ref().is_some_and(|settling| !settling.leaves);
        }
        if self.guest.is_some() {
            return true;
        }
        if self.files_held() {
            // A merge of git may wait for the user, one that runs is asked to stop ([`Session::wait_for_files`]).
            return self.merging.is_some();
        }
        let has_mark = self.folder_has_mark();
        if self.save_due || self.save_as_due.is_some() || self.folding.as_ref().is_some_and(|folding| folding.is_asked_for() || !has_mark) {
            return false;
        }
        if self.on_branch.is_some() {
            return self.is_branch_settled();
        }
        // The files of others come in once the edit ends: another project that is left does not wait for that.
        let editing = self.has_open_ops() && self.settling.as_ref().is_some_and(|settling| !settling.leaves);
        if self.reading.is_some() {
            return editing;
        }
        if self.failed_just_now() || has_mark {
            return true;
        }
        if self.merging.is_some() || self.foreign.is_some() {
            return editing;
        }
        let fed = self.stored.is_none() || self.journaled == self.history.log().entries().last().map_or(0, |e| e.seq);
        fed && !(self.unfolded_since.is_some() && self.unfolded())
    }

    /// Goes on beside the window with what [`Session::is_settled`] lacks, and gives that. The first call sets what is waited
    /// for; where the project is left (`leaves`) an edit still open ends then. Later ones end none while the user edits
    /// (`can_commit` as for [`Session::commit`]). Call it only where the project may change under the front end.
    pub fn settle(&mut self, leaves: bool, can_commit: bool) -> bool {
        if self.settling.as_ref().is_none_or(|settling| leaves && !settling.leaves) {
            self.commit(leaves || can_commit);
            if self.stored.is_some() {
                self.feed_journal();
            }
            self.settling = Some(Settling { at: self.history.rev, leaves });
        }
        if self.is_settled() {
            return true;
        }
        if self.files_held() {
            return false;
        }
        self.commit(can_commit);
        self.serve_clients(can_commit);
        // Takes what came of a fold, also while the user edits.
        self.flush_store();
        if self.folding.is_none() && self.foreign.is_none() && !self.is_settled() && self.unfolded() {
            self.fold_beside();
        }
        self.is_settled()
    }

    /// [`Session::settle`] was called for a project that is left.
    pub fn is_left(&self) -> bool {
        self.settling.as_ref().is_some_and(|settling| settling.leaves)
    }

    /// The project stays, or is left now: folds are made when they are due again.
    pub fn stop_settling(&mut self) {
        self.settling = None;
    }

    /// [`Session::fold_now`] for what waited for the files ([`Session::settle`]): a fold that failed a moment ago is not tried
    /// again on the window's thread.
    pub fn fold_settled(&mut self) {
        if !self.failed_just_now() {
            self.fold_now();
        }
    }

    /// [`Session::fold_committed`] beside the window: the fold is started, unless one is written, and not waited for. On this
    /// thread without a runner.
    pub fn fold_soon(&mut self) {
        if self.runner.is_none() {
            self.fold_committed();
            return;
        }
        if self.stored.is_none() || self.lost {
            return;
        }
        self.feed_journal();
        self.take_folded();
        if self.unfolded_since.is_some() && self.foreign.is_none() && self.unfolded() && !self.failed_just_now() {
            self.fold_beside();
        }
    }

    /// The files have the project as it was at the first [`Session::settle`], so that the steps made since, by guests too, hold up
    /// nothing: no fold is started for them before the project is left.
    pub(super) fn folder_has_mark(&self) -> bool {
        self.foreign.is_none() && self.settling.as_ref().is_some_and(|settling| self.folded_rev.is_some_and(|rev| rev >= settling.at))
    }

    /// A fold or a read of the files failed, and it is not time for the next try: none is made on the window's thread
    /// meanwhile, which might wait for another program once more.
    pub(super) fn failed_just_now(&self) -> bool {
        self.runner.is_some() && self.fold_retry.is_some() && !self.fold_due((self.clock)())
    }
}

#[cfg(test)]
mod tests;
