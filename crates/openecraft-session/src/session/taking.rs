//! Hosting a project folder or joining its host, and reading what the host before left: all of it that waits for the disk, a
//! share or the network. A session that opens a folder does it on its thread; one whose host went, or that could neither host
//! nor join a share, in a job beside the window (roadmap 3.14).
//!
//! Until the job is over the session stays what it was: a guest whose host is gone, or [`Unhosted`]. It writes nothing to the
//! folder, keeps its steps and answers nobody: what another program asks the new host waits in its listener. The window
//! then puts the result in place, with no edit open. The claim comes before the read, so that nobody writes the files
//! meanwhile. A program that ends in between leaves the lines of the old host in the journal: they are replayed at the next open.
//! A result nobody takes is dropped by its job, and the lock or the lease goes with it.

use super::local::{Joined, Left, Unhosted};
use super::*;
use openecraft_core::engine::journal::Line;
use openecraft_core::store::{journal_history, local, share, undecided};
use openecraft_i18n::io_error;
use openecraft_jobs::Handle;
use std::io;
use std::path::{Path, PathBuf};

/// How long a session waits between two asks for a host that holds the folder but has not written its session file yet.
const ANNOUNCE_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// How long a guest waits before it asks again for a folder it could not take over (milliseconds).
pub(super) const RETAKE: u64 = 500;

/// When the next try is due that was set to `at`, `wait` after the time then: now, where the clock was set back since.
pub(super) fn due_at(at: u64, now: u64, wait: u64) -> u64 {
    if at > now.saturating_add(wait) { now } else { at }
}

/// What asks for the folder.
pub(super) struct Ask {
    manifest: PathBuf,
    pub(super) dir: PathBuf,
    client: u16,
    author: String,
    options: Option<share::Options>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    wake: local::Wake,
}

/// What came of [`Ask::claim`].
pub(super) enum Claim {
    Host(Box<local::Host>),
    /// Another program hosts the folder, whose files hold the lines up to the number `folded`.
    Client { client: local::Client, folded: u64, share: bool },
    /// Another program holds the folder but does not say where it listens.
    Silent,
    /// No program hosts it and this one cannot (no sockets, no journal).
    Alone,
    /// The share can neither be hosted nor its host be joined now, and why.
    Failed(String),
}

/// What a new host reads: the files, and what the host before left in the journal and the history.
pub(super) struct Old {
    pub(super) disk: Option<Project>,
    pub(super) pending: Option<replay::Pending>,
    pub(super) kept: Vec<Line>,
    pub(super) folded: u64,
    /// Whether another program changed files since the last fold, or that is not known: the lines are judged then.
    pub(super) changed: bool,
    /// The conflicts that wait in the folder.
    pub(super) waiting: Result<Vec<Conflict>, String>,
}

/// What a job of [`Session::start_taking`] brings.
pub(super) struct Taken {
    /// First: the listener ends before the journal does, when nobody takes them.
    claim: Claim,
    journal: Option<Journal>,
    unopened: Option<io::Error>,
    /// The lines of the history before the claim.
    kept: Vec<Line>,
    /// Of a new host, or one alone.
    old: Option<Result<Old, String>>,
}

pub(super) struct Taking {
    job: Handle<Taken>,
    manifest: PathBuf,
}

impl Ask {
    fn open_journal(&self) -> io::Result<Journal> {
        let mut journal = Journal::open(openecraft_core::fsys::native(), &self.dir, self.client)?;
        journal.set_author(&self.author);
        Ok(journal)
    }

    /// Hosts the folder for `journal`, or joins the program that hosts it. One that took the lock writes its session file a
    /// moment later: asked `tries` times.
    pub(super) fn claim(&self, journal: &mut Option<Journal>, tries: usize) -> Claim {
        let fs = &openecraft_core::fsys::Native;
        let options = self.options.clone().or_else(|| share::on_share(fs, &self.dir).then(share::Options::default));
        if let Some(options) = options {
            return self.claim_share(journal, &options, tries);
        }
        for left in (0..tries).rev() {
            let Some(journal) = &*journal else {
                return if local::is_hosted(fs, &self.dir) { Claim::Silent } else { Claim::Alone };
            };
            match local::Host::start(openecraft_core::fsys::native(), &self.dir, journal.client(), journal.session(), journal.seq(), "editor", self.wake.clone()) {
                Ok(Some(host)) => return Claim::Host(Box::new(host)),
                Ok(None) => {}
                Err(_) => return Claim::Alone,
            }
            match local::Client::join(fs, &self.dir) {
                Ok(local::Join::Joined(client)) => return self.joined(client, false),
                // The host closed meanwhile: this session may host now.
                Ok(local::Join::Alone) => {}
                // Its session file is not written yet.
                Err(_) if left > 0 => std::thread::sleep(ANNOUNCE_WAIT),
                Err(_) => {}
            }
        }
        Claim::Silent
    }

    /// [`Ask::claim`] of a folder on a network share: hosts it under the lease, whose folds are staged in its fence
    /// ([`Session::host_under_lease`]), or joins its host over the network. Only a host that has not written where it is
    /// reached yet is asked again, `tries` times; a share that cannot be read is not (each try waits for the share).
    /// shortcut: a guest whose host went without handing over asks again and again until the lease runs out (2 minutes),
    /// then takes over
    fn claim_share(&self, journal: &mut Option<Journal>, options: &share::Options, tries: usize) -> Claim {
        if journal.is_none() {
            match self.open_journal() {
                Ok(opened) => *journal = Some(opened),
                Err(e) => return Claim::Failed(io_error(&e)),
            }
        }
        let mut why = String::new();
        for left in (0..tries).rev() {
            let Some(journal) = &*journal else { return Claim::Alone };
            let me = share::Me { client: journal.client(), session: journal.session(), seq: journal.seq(), app: "editor" };
            let clock = Arc::clone(&self.clock);
            match share::open(openecraft_core::fsys::native(), &self.dir, &me, options, Arc::new(move || clock()), self.wake.clone()) {
                Ok(share::Opened::Host(host)) => return Claim::Host(host),
                Ok(share::Opened::Guest(client)) => return self.joined(client, true),
                // The host has not written where it is reached yet.
                Err(share::Unopened::NotAnnounced(not)) => {
                    why = not;
                    if left > 0 {
                        std::thread::sleep(ANNOUNCE_WAIT);
                    }
                }
                Err(share::Unopened::Failed(failed)) => return Claim::Failed(failed),
            }
        }
        Claim::Failed(why)
    }

    fn joined(&self, client: local::Client, share: bool) -> Claim {
        Claim::Client { client, folded: journal::folded_seq(&openecraft_core::fsys::Native, &self.dir).unwrap_or(0), share }
    }

    /// Takes the folder over from a host that went, or joins the one that did first. `asks`: some steps may be in the files.
    fn take(&self, asks: bool) -> Taken {
        let fs = &openecraft_core::fsys::Native;
        if local::Client::join_to_read(fs, &self.dir).is_err() {
            return Taken { claim: Claim::Silent, journal: None, unopened: None, kept: Vec::new(), old: None };
        }
        let kept = if asks { journal_history::kept_after(fs, &self.dir, self.client, 0) } else { Vec::new() };
        let (mut journal, unopened) = match self.open_journal() {
            Ok(journal) => (Some(journal), None),
            Err(e) => (None, Some(e)),
        };
        let claim = self.claim(&mut journal, 1);
        let old = match &claim {
            Claim::Host(host) => Some(self.read_old(Some(host), asks)),
            Claim::Alone => Some(self.read_old(None, asks)),
            _ => None,
        };
        Taken { claim, journal, unopened, kept, old }
    }

    /// Reads what the new host `host` (none: no program hosts the folder) goes on from. An error on a share that does not give
    /// the lines of the host before, or take the record of how far they were read: this one must not host then.
    pub(super) fn read_old(&self, host: Option<&local::Host>, asks: bool) -> Result<Old, String> {
        let fs = &openecraft_core::fsys::Native;
        // Read as the host: nobody writes them now. The load finishes a fold the old host was
        // ended in. The files as they are: the base of the next fold, which compares the whole project.
        let disk = ProjectFolderStore::open(&self.manifest).and_then(|f| f.load()).ok().map(|loaded| {
            let mut disk = loaded.project;
            disk.normalize();
            disk
        });
        let pending = match host {
            // On a share also those of a host asleep that still holds them.
            Some(host) if host.on_share() => Some(share::taken_over_lines(fs, &self.dir, host).map_err(|e| io_error(&e))?),
            _ => replay::pending(fs, &self.dir).ok(),
        };
        // The journal before the history: a fold of a host between moved the lines from one to the other.
        let kept = if asks { journal_history::kept_after(fs, &self.dir, self.client, 0) } else { Vec::new() };
        let changed = changed_elsewhere(&openecraft_core::fsys::native(), &self.manifest);
        Ok(Old { disk, pending, kept, folded: journal::folded_seq(fs, &self.dir).unwrap_or(0), changed, waiting: undecided::read(fs, &self.dir) })
    }
}

impl Session {
    pub(super) fn ask_for(&self, manifest: &Path) -> Option<Ask> {
        Some(Ask {
            manifest: manifest.to_path_buf(),
            dir: manifest.parent()?.to_path_buf(),
            client: self.prj.client,
            author: self.writer.author.clone(),
            options: self.share.clone(),
            clock: Arc::clone(&self.clock),
            wake: self.wake_fn(),
        })
    }

    /// A guest whose host is gone takes the folder over beside the window, or follows the program that did first. Called
    /// in every frame with no edit open, its steps fed, until that is over. Returns whether the project may have changed.
    pub(super) fn take_over_beside(&mut self, mut joined: Joined) -> bool {
        joined.settle();
        let Some(taken) = self.take_step(!joined.unconfirmed.is_empty()) else {
            self.stay_without_host(joined);
            return false;
        };
        self.guest_taken(joined, taken);
        true
    }

    fn guest_taken(&mut self, joined: Joined, taken: Option<Taken>) {
        let saving = joined.is_saving();
        let left = Left::of(&joined);
        if !taken.is_some_and(|taken| self.put_taken(left, taken)) {
            self.retake_at = Some((self.clock)().saturating_add(RETAKE));
            return self.stay_without_host(joined);
        }
        if self.guest.is_none() && self.unhosted.is_none() {
            self.replay_notes.push(openecraft_i18n::tr("The program that had the project open closed: this window writes the project folder now").to_string());
        }
        self.save_taken_over(saving);
    }

    /// Starts the job, unless it runs or it is not time for it yet; once it is over what it brought (none: it ended in a panic).
    fn take_step(&mut self, asks: bool) -> Option<Option<Taken>> {
        if self.taking.is_none() {
            let now = (self.clock)();
            if self.retake_at.is_some_and(|at| now < due_at(at, now, RETAKE)) {
                return None;
            }
            self.start_taking(asks);
        }
        // Over already with a runner without threads.
        let taking = self.taking.take_if(|taking| taking.job.is_over())?;
        self.taken_of(taking)
    }

    /// None for a folder the session left.
    fn taken_of(&self, taking: Taking) -> Option<Option<Taken>> {
        if self.stored_at.as_ref() != Some(&taking.manifest) {
            return None;
        }
        Some(match taking.job.take() {
            Some(Outcome::Done(taken)) => Some(taken),
            _ => None,
        })
    }

    fn start_taking(&mut self, asks: bool) {
        let (Some(runner), Some(manifest)) = (self.runner.clone(), self.stored_at.clone()) else { return };
        let Some(ask) = self.ask_for(&manifest) else { return };
        self.retake_at = None;
        let lang = openecraft_i18n::lang();
        let job = runner.start("", move |_| openecraft_i18n::with_lang(lang, || ask.take(asks)));
        self.taking = Some(Taking { job, manifest });
    }

    /// Puts what the job brought in place, with the steps `left` holds by now. False where another program holds the folder and
    /// does not say where it listens, or the lease was lost since: nothing changed.
    fn put_taken(&mut self, mut left: Left, taken: Taken) -> bool {
        let Some(ask) = self.stored_at.clone().and_then(|manifest| self.ask_for(&manifest)) else { return false };
        if matches!(&taken.claim, Claim::Host(host) if host.lost()) {
            return false;
        }
        let Taken { claim, journal, unopened, kept, old } = taken;
        left.confirm(kept);
        match claim {
            Claim::Silent => return false,
            Claim::Failed(why) => {
                _ = self.unhost(left.unconfirmed, why);
                self.unhosted_after(left.seen);
                return true;
            }
            Claim::Client { client, folded, share } => {
                match self.follow_client(client, &ask.manifest, &ask.dir, folded, left.unconfirmed.clone()) {
                    Ok(next) => {
                        (self.journal, self.unhosted) = (None, None);
                        self.guest = Some(*next);
                    }
                    Err(e) if share => {
                        _ = self.unhost(left.unconfirmed, io_error(&e));
                        self.unhosted_after(left.seen);
                    }
                    Err(_) => return false,
                }
                return true;
            }
            Claim::Host(host) => self.host_with(*host, &ask.dir),
            Claim::Alone => {}
        }
        (self.journal, self.journal_unopened) = (journal, unopened);
        match old {
            Some(Ok(old)) => self.take_over_from(left, old),
            Some(Err(why)) => self.give_up_share(left.unconfirmed, left.seen, why),
            None => {}
        }
        true
    }

    /// [`Session::retry_hosting`] beside the window, with the steps the session holds once the job is over.
    pub(super) fn retry_beside(&mut self, can_commit: bool) -> bool {
        if !can_commit || self.has_open_ops() {
            return false;
        }
        // A takeover would end a Save as in its midst.
        let due = self.saving_to().is_none() && self.unhosted.as_ref().is_some_and(|u| u.is_due((self.clock)()));
        if self.taking.is_none() && !due {
            return false;
        }
        let Some(taken) = self.take_step(true) else { return false };
        self.commit(true);
        let Some(held) = self.unhosted.as_ref().map(Unhosted::held) else { return false };
        let left = self.unhosted_left(held);
        let (resend, seen) = (left.unconfirmed.clone(), left.seen);
        if !taken.is_some_and(|taken| self.put_taken(left, taken)) {
            _ = self.unhost(resend, String::new());
            self.unhosted_after(seen);
        }
        true
    }

    /// The takeover under way is waited for, as the project is left or saved as another: a guest takes its result, which has its
    /// steps then; that of a session without a host is dropped, and the folder with it. No edit is open.
    pub(super) fn finish_taking(&mut self) {
        let Some(taking) = self.taking.take() else { return };
        taking.job.wait();
        if self.guest.is_some() {
            self.feed_journal();
        }
        let Some(mut joined) = self.guest.take() else { return };
        joined.settle();
        match self.taken_of(taking) {
            Some(taken) => self.guest_taken(joined, taken),
            None => self.stay_without_host(joined),
        }
    }

    /// The folder is claimed and read, or will be with the next frame: the window would wait for it.
    pub(super) fn is_taking(&self) -> bool {
        self.taking.is_some() || self.retake_at.is_none() && self.guest.as_ref().is_some_and(Joined::is_orphan)
    }

    /// When a folder that could not be taken over is asked for again.
    pub(super) fn retake_at(&self, now: u64) -> Option<u64> {
        self.retake_at.filter(|_| self.taking.is_none() && self.guest.is_some()).map(|at| due_at(at, now, RETAKE))
    }

    /// Whether the job is over and its result waits for the end of an edit.
    pub(super) fn has_taken(&self) -> bool {
        self.taking.as_ref().is_some_and(|taking| taking.job.is_over())
    }
}
