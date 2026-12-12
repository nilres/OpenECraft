//! The session as the host of its project folder for the other programs on this computer
//! that open it (plan 3.26 PR 5, `openecraft_core::store::local`): a command line run or an
//! agent asks it to fold before it reads the files and sends it its transactions, which
//! become steps of this session's history and lines of its journal. Also the flush and
//! fold when the window goes to the background ([`Session::window_focused`]).
//!
//! A session that opens a folder another program hosts (a second editor) follows it as a
//! guest ([`Joined`]) instead of journaling beside it: its transactions go to the host, and
//! the host's come back as changes no undo takes back. When the host goes, the session
//! takes over ([`Session::take_over_host`]): it hosts the folder, replays what the old
//! host's journal holds that it lacks, numbers its lines after every number it saw and
//! journals what the old host never confirmed; or it follows the program that took over first.

use super::Session;
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::{log, replay as engine_replay, Txn};
use openecraft_core::model::Project;
use openecraft_core::store::local::guest::{Event, Guest};
use openecraft_core::store::{journal, local, replay, ProjectFolder};
use openecraft_i18n::{tr, tr_fmt};
use std::path::Path;
use std::sync::Arc;

/// The host a session follows ([`Session::follows_host`]).
pub(crate) struct Joined {
    guest: Guest,
    /// The transactions sent that the host did not confirm yet, by the number of their step in the log.
    unconfirmed: Vec<(u64, Txn)>,
    /// The highest number of the host's journal this session holds: the files read and the transactions after them.
    received: u64,
    /// The highest number of the host's journal this session heard of (also of its own transactions).
    seen: u64,
    /// The host's transactions taken, for files read again that do not hold them yet (read before they came).
    recent: std::collections::VecDeque<Line>,
    /// Events kept for the end of an edit.
    waiting: Vec<Event>,
}

/// The host's transactions a guest keeps for files read again ([`Joined::recent`]).
const RECENT: usize = 4096;

/// The transaction of a step of the log to send or journal: an undo or redo with the command
/// `undo` or `redo`.
pub(super) fn step_txn(entry: &log::Entry) -> Txn {
    match entry.kind {
        log::Kind::Do => entry.txn.clone(),
        log::Kind::Undo => Txn { command: "undo".into(), ..entry.txn.clone() },
        log::Kind::Redo => Txn { command: "redo".into(), ..entry.txn.clone() },
    }
}

/// Whether a guest sends the step: not a change of others or a replacement.
fn sent(txn: &Txn) -> bool {
    txn.ops.iter().all(|op| matches!(op, openecraft_core::engine::Op::Typed(_)))
}

impl Session {
    /// Hosts the project folder `dir` for the journal of this session; none when another
    /// program hosts it or no host can start (no sockets, as in the browser).
    pub(super) fn start_host(&mut self, dir: &Path) -> Option<local::Host> {
        self.requests.clear();
        let journal = self.journal.as_ref()?;
        local::Host::start(openecraft_core::fsys::native(), dir, journal.client(), journal.session(), journal.seq(), "editor", self.wake_fn()).ok().flatten()
    }

    /// Calls the wake of the front end, when it is set ([`Session::set_wake`]).
    fn wake_fn(&self) -> local::Wake {
        let slot = Arc::clone(&self.wake);
        Arc::new(move || {
            if let Some(wake) = slot.lock().ok().and_then(|w| w.clone()) {
                wake();
            }
        })
    }

    /// Follows the program that hosts the folder of `manifest`, sending it `resend` first;
    /// none when no program hosts it or it cannot be joined.
    pub(super) fn join_host(&self, manifest: &Path, resend: Vec<(u64, Txn)>) -> Option<Joined> {
        let dir = manifest.parent()?;
        let Ok(local::Join::Joined(client)) = local::Client::join(&openecraft_core::fsys::Native, dir) else { return None };
        let guest = Guest::start(client, manifest, resend.clone(), self.wake_fn()).ok()?;
        Some(Joined { guest, unconfirmed: resend, received: 0, seen: 0, recent: std::collections::VecDeque::new(), waiting: Vec::new() })
    }

    /// Whether this session follows another program that hosts its folder.
    pub fn follows_host(&self) -> bool {
        self.guest.is_some()
    }

    /// Sends the steps of the log after `journaled` to the host this session follows.
    pub(super) fn send_to_host(&mut self, fresh: &[(u64, Txn)]) {
        let Some(joined) = &mut self.guest else { return };
        for (step, txn) in fresh.iter().filter(|(_, t)| sent(t)) {
            joined.guest.send(*step, txn.clone());
            joined.unconfirmed.push((*step, txn.clone()));
        }
    }

    /// Hands the lines the journal took to the guests of this host, on the disk first when
    /// a guest follows; a line the journal refused, or a flush that failed, makes the guests
    /// read the files again.
    pub(super) fn publish(&mut self, recorded: Vec<(u64, Txn)>, refused: bool) {
        let (Some(host), Some(journal)) = (&self.host, &mut self.journal) else { return };
        if refused || (host.has_guests() && journal.flush().is_err()) {
            return host.reset(journal.seq());
        }
        for (seq, txn) in &recorded {
            host.publish(*seq, txn);
        }
    }

    /// Takes what the host this session follows answered and published: confirmations,
    /// refusals, the host's transactions (changes no undo takes back) and the files read
    /// again. While an edit is open they wait. When the host is gone the session takes over.
    /// Returns whether the project changed.
    fn follow(&mut self, can_commit: bool) -> bool {
        let Some(mut joined) = self.guest.take() else { return false };
        joined.waiting.extend(joined.guest.events());
        if joined.waiting.is_empty() || !can_commit || self.has_open_ops() {
            self.guest = Some(joined);
            return false;
        }
        // The edits of this program before them are sent first.
        self.guest = Some(joined);
        let mut changed = self.commit(true);
        let Some(mut joined) = self.guest.take() else { return changed };
        let mut lines: Vec<Line> = Vec::new();
        for event in std::mem::take(&mut joined.waiting) {
            match event {
                Event::Applied { id, seq } => {
                    joined.unconfirmed.retain(|(step, _)| *step != id);
                    joined.seen = joined.seen.max(seq);
                }
                Event::Refused { ids, why } => {
                    joined.unconfirmed.retain(|(step, _)| !ids.contains(step));
                    self.refused.push(tr_fmt!("{}: the project was read again from the program that has it open", why));
                }
                // Held already: in the files read again, or the guest's own.
                Event::Txn { seq, .. } if seq <= joined.received => {}
                Event::Txn { seq, txn } => {
                    (joined.received, joined.seen) = (seq, joined.seen.max(seq));
                    let line = Line::at(seq, 0, "", &txn, txn.time_ms);
                    joined.recent.push_back(line.clone());
                    if joined.recent.len() > RECENT {
                        joined.recent.pop_front();
                    }
                    lines.push(line);
                }
                Event::Reload { seq, project } => {
                    changed |= self.replay_lines(&std::mem::take(&mut lines)).changed();
                    let mut project = *project;
                    project.normalize();
                    if project != self.prj.project {
                        self.sync(|_| project.clone());
                        changed = true;
                    }
                    // What came after the files were read.
                    joined.recent.retain(|l| l.seq > seq);
                    changed |= self.replay_lines(&joined.recent.iter().cloned().collect::<Vec<_>>()).changed();
                    (joined.received, joined.seen) = (joined.received.max(seq), joined.seen.max(seq));
                }
                Event::Gone(_) => {
                    self.replay_lines(&lines);
                    self.take_over_host(joined);
                    return true;
                }
            }
        }
        changed |= self.replay_lines(&lines).changed();
        if joined.unconfirmed.is_empty() {
            self.mark_saved();
        }
        self.guest = Some(joined);
        changed
    }

    /// Applies `lines` (changes of others) to the project and its undo and redo steps by the
    /// rule of the final values ([`engine_replay`]); what they did to the project.
    fn replay_lines(&mut self, lines: &[Line]) -> engine_replay::Report {
        let mut report = engine_replay::Report::default();
        if lines.is_empty() {
            return report;
        }
        let replay = |p: &Project, report: &mut engine_replay::Report| {
            let mut p = p.clone();
            for line in lines {
                engine_replay::replay(&mut p, line, report);
            }
            p
        };
        replay(&self.prj.project, &mut report);
        if report.changed() {
            self.sync(|p| replay(p, &mut engine_replay::Report::default()));
        }
        report
    }

    /// The host this session followed is gone: it hosts the folder now, or follows the
    /// program that took it over first. A new host reads the files as the base of its
    /// next fold, replays the lines of the old host's journal it lacks (none, when the old
    /// host closed and folded), journals the transactions the old host never confirmed and
    /// numbers its lines after every number it saw, so that no number is given twice.
    pub(super) fn take_over_host(&mut self, joined: Joined) {
        let Joined { guest, unconfirmed, seen, .. } = joined;
        drop(guest);
        let Some(manifest) = self.stored_at.clone() else { return };
        let Some(dir) = manifest.parent().map(Path::to_path_buf) else { return };
        let fs = openecraft_core::fsys::Native;
        self.journal = journal::Journal::open(openecraft_core::fsys::native(), &dir, self.prj.client).ok();
        self.host = self.start_host(&dir);
        if self.host.is_none() {
            if let Some(joined) = self.join_host(&manifest, unconfirmed.clone()) {
                self.journal = None;
                self.guest = Some(joined);
                return;
            }
        }
        // The lines the old host left (a crash), and what it never confirmed.
        let pending = replay::pending(&fs, &dir).ok();
        let own: Vec<Line> = unconfirmed.iter().map(|(_, txn)| Line::at(0, 0, "", txn, txn.time_ms)).collect();
        let mut report = engine_replay::Report::default();
        if let Some(pending) = &pending {
            let all = |p: &Project| {
                let mut p = p.clone();
                pending.replay_over(&mut p);
                p
            };
            let mut probe = self.prj.project.clone();
            report = pending.replay_over(&mut probe);
            if report.changed() {
                self.sync(all);
            }
            self.replayed = pending.segments().to_vec();
        }
        self.replay_lines(&own);
        if let Some(journal) = &mut self.journal {
            journal.go_on_after(seen.max(pending.as_ref().map_or(0, replay::Pending::max_seq)));
            for (_, txn) in &unconfirmed {
                _ = journal.record(txn);
            }
        }
        self.journaled = self.history.log().entries().last().map_or(0, |e| e.seq);
        // The files as they are: the base of the next fold, which compares the whole project.
        if let Ok(loaded) = ProjectFolder::open(&manifest).and_then(|f| f.load()) {
            let mut disk = loaded.project;
            disk.normalize();
            self.stored = Some(disk);
        }
        self.folded_rev = None;
        self.stored_checked = false;
        self.unfolded_since = Some(0);
        self.last_edit = 0;
        if report.changed() {
            self.replay_notes.push(tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed", report.applied + report.merged));
        }
        self.replay_notes.push(tr("The program that had the project open closed: this window writes the project folder now").to_string());
    }

    /// Wakes the front end when another program asks something (a repaint), so that
    /// [`Session::serve_clients`] answers it soon.
    pub fn set_wake(&mut self, wake: local::Wake) {
        if let Ok(mut slot) = self.wake.lock() {
            *slot = Some(wake);
        }
    }

    /// Whether a wake is set ([`Session::set_wake`]).
    pub fn has_wake(&self) -> bool {
        self.wake.lock().is_ok_and(|w| w.is_some())
    }

    /// Whether requests of other programs wait for the end of an edit ([`Session::serve_clients`]).
    pub fn has_requests(&self) -> bool {
        !self.requests.is_empty() || self.guest.as_ref().is_some_and(|j| !j.waiting.is_empty())
    }

    /// Whether this session hosts its folder for other programs on this computer.
    pub fn is_host(&self) -> bool {
        self.host.is_some()
    }

    /// Answers the requests of the other programs that joined this session's folder: a fold
    /// now, or a transaction applied as a step of the history (coming from the program's
    /// origin) and written to the journal before the answer. While an edit is open
    /// (`can_commit` false, or ops of a gesture) they wait; one that waits too long is
    /// withdrawn and not done. A session that follows a host takes what it answered and
    /// published ([`Session::follows_host`]). Returns whether the project changed.
    pub fn serve_clients(&mut self, can_commit: bool) -> bool {
        let followed = self.follow(can_commit);
        if followed {
            self.clamp_page();
        }
        if let Some(host) = &self.host {
            self.requests.extend(host.poll());
        }
        // The other program heard that a withdrawn request is not done.
        self.requests.retain(|r| !r.reply.withdrawn());
        if self.requests.is_empty() || !can_commit || self.has_open_ops() {
            return followed;
        }
        // The edits of this program before them are a step of their own.
        let mut changed = self.commit(true) | followed;
        for local::Incoming { request, reply } in std::mem::take(&mut self.requests) {
            if !reply.take() {
                continue;
            }
            let answer = match request {
                local::Request::Fold => self.fold_for_client(),
                local::Request::Apply(txn) => self.apply_for_client(txn),
                // Answered by the listener.
                local::Request::Since { .. } => local::Answer::Refused(String::new()),
            };
            changed |= matches!(answer, local::Answer::Applied { .. });
            reply.answer(answer);
        }
        if changed {
            self.clamp_page();
        }
        changed
    }

    fn fold_for_client(&mut self) -> local::Answer {
        self.fold_now();
        if self.unfolded() {
            let why = self.save_error.clone().unwrap_or_else(|| tr("The changes could not be written to the files of the project").to_string());
            return local::Answer::Refused(why);
        }
        let Some(dir) = self.stored_at.as_deref().and_then(Path::parent) else { return local::Answer::Folded { seq: 0 } };
        match journal::folded_seq(&openecraft_core::fsys::Native, dir) {
            Ok(seq) => local::Answer::Folded { seq },
            Err(e) => local::Answer::Refused(openecraft_i18n::io_error(&e)),
        }
    }

    /// Applies a transaction of another program as one step, journaled and flushed before
    /// it is confirmed (others act on it). An op whose value changed here meanwhile refuses it whole.
    fn apply_for_client(&mut self, txn: openecraft_core::engine::Txn) -> local::Answer {
        let command = if txn.command.is_empty() { "client" } else { txn.command.as_str() };
        if let Err(e) = self.edit_ops(txn.origin, command, txn.ops) {
            return local::Answer::Refused(e.to_string());
        }
        // A journal that cannot write keeps the line in memory and the folds write the change: applied all the same.
        let seq = self.journal.as_mut().map_or(0, |j| {
            _ = j.flush();
            j.seq()
        });
        local::Answer::Applied { seq }
    }

    /// The window has the focus (`focused`) in this frame. When it loses it (another program
    /// comes to the front, the window is minimised, the page of the browser is hidden) the
    /// journal is flushed to the disk and folded, as on close: the system may end a program
    /// in the background without notice, and a program the user turns to may read the files.
    pub fn window_focused(&mut self, focused: bool) {
        if self.focused && !focused {
            self.suspend();
        }
        self.focused = focused;
    }

    /// Flushes the journal to the disk and folds what the folder lacks (the app goes to the background).
    pub fn suspend(&mut self) {
        if let Some(journal) = &mut self.journal {
            _ = journal.flush();
        }
        self.fold_now();
    }
}

#[cfg(test)]
mod tests;
