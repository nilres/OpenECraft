//! The autosaved project and parts database: kept in the app's [`Store`] (IndexedDB in
//! the browser, whose local storage is too small for large projects), read back
//! asynchronously at start-up. No UI code; `App` calls it.

use crate::session::Session;
use openecraft_parts::PartsDb;
use openecraft_ui::io::Store;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PROJECT: &str = "project";
const PARTS: &str = "parts_db";

/// The recovery copy of the project of `session` (`prj`, a clone of it). One with a drawing that
/// cannot be read is not kept without it: the start would write it over the folder. Nothing is kept
/// when the folder has every change (`folder`, [`in_folder`]), which the start reads again;
/// otherwise the copy says why there is none (`archive::unpack` gives it).
pub fn packed(prj: &openecraft_core::model::Project, folder: bool) -> String {
    let text = openecraft_core::archive::pack(prj);
    if folder && openecraft_core::archive::not_packed(&text) { String::new() } else { text }
}

/// Whether the project folder has every change of the project.
pub fn in_folder(session: &Session) -> bool {
    session.saves_per_operation() && !session.dirty()
}

pub struct Autosave {
    store: Store,
    /// The stored project is still expected: it replaces the start-up project unless
    /// that was changed or replaced meanwhile.
    awaiting_project: bool,
    /// The stored parts database is still expected; the start-up one, which it replaces
    /// unless the parts were changed meanwhile.
    awaiting_parts: Option<PartsDb>,
    /// The write of the last `save` on another thread.
    writing: Option<std::thread::JoinHandle<()>>,
    /// History state of the project given to the last write, until it is known written.
    handed: Option<u64>,
    /// The last write has no project, as a drawing cannot be read ([`packed`]): no recovery copy.
    without: Arc<AtomicBool>,
    /// History state and time (`now_text`) of the last project known to be written.
    backup: Option<(u64, String)>,
    /// The stored copy could not be read (a newer version's): it is not replaced while
    /// the session is untouched ([`Autosave::keeps_stored`]).
    pub foreign_copy: bool,
    /// Why a stored copy could not be read, until the app tells it.
    pub refused: Option<String>,
    /// History revision of the session when the start-up was done (`Autosave::started`):
    /// replacements of the start-up are not changes of the user.
    start_rev: u64,
}

impl Autosave {
    /// Transfers the outstanding write to the closing worker; never joins on the UI.
    pub fn closing(&mut self) -> (Option<std::thread::JoinHandle<()>>, Store, bool) {
        (self.writing.take(), self.store.clone(), !self.awaiting_project && self.awaiting_parts.is_none())
    }

    /// Starts reading the stored project and parts database (`parts`: the database the
    /// app starts with).
    pub fn start(store: Store, ctx: &egui::Context, parts: &PartsDb) -> Autosave {
        store.load(ctx, PROJECT);
        store.load(ctx, PARTS);
        Autosave { store, awaiting_project: true, awaiting_parts: Some(parts.clone()), writing: None, handed: None, without: Arc::default(), backup: None, foreign_copy: false, refused: None, start_rev: 1 }
    }

    /// Takes values that finished loading. Returns true if the project was replaced.
    pub fn poll(&mut self, session: &mut Session, parts: &mut PartsDb) -> bool {
        let mut replaced = false;
        let waiting = self.awaiting_project || self.awaiting_parts.is_some();
        while let Some((key, value)) = self.store.poll() {
            match key.as_str() {
                PROJECT => {
                    let waited = std::mem::take(&mut self.awaiting_project);
                    let value = value.filter(|v| !v.is_empty());
                    let unpacked = value.as_ref().map(|v| openecraft_core::archive::unpack(&String::from_utf8_lossy(v)));
                    let unreadable = unpacked.as_ref().and_then(|r| r.as_ref().err().cloned());
                    let prj = unpacked.and_then(Result::ok);
                    if let Some(prj) = prj.filter(|_| waited && session.untouched()) {
                        // Unsaved changes at the last close stay unsaved.
                        let unsaved = session.dirty();
                        *session = Session::new(prj, session.file_name.clone());
                        if unsaved {
                            session.mark_unsaved();
                        }
                        // The copy is ours (the eframe copy App::new could not read is replaced by it).
                        self.foreign_copy = false;
                        self.started(session);
                        replaced = true;
                    } else if let Some(error) = unreadable.filter(|_| waited) {
                        self.foreign_copy = true;
                        self.refused.get_or_insert(error);
                        if self.untouched(session) {
                            // Saving the start-up project must not replace the file of the copy.
                            *session = Session::new(session.prj.clone(), None);
                            self.started(session);
                            replaced = true;
                        }
                    }
                }
                PARTS => {
                    let start = self.awaiting_parts.take();
                    let db = value.and_then(|v| PartsDb::from_json(std::str::from_utf8(&v).ok()?));
                    if let Some(db) = db.filter(|_| start.as_ref() == Some(parts)) {
                        *parts = db;
                    }
                }
                _ => {}
            }
        }
        if waiting && !self.awaiting_project && self.awaiting_parts.is_none() {
            // An undo step only when a part gets linked, as before; nothing to link: nothing is written (an edit still
            // open stays open).
            let before: &openecraft_core::model::Project = &session.prj;
            let mut linked = before.clone();
            openecraft_core::parts::link_unassigned_plc_parts(&mut linked, parts, None);
            if !openecraft_core::engine::diff(before, &linked).is_empty() {
                let _ = crate::app::edit_copy(session, "link_unassigned_plc_parts", |prj| {
                    openecraft_core::parts::link_unassigned_plc_parts(prj, parts, None);
                    Ok(())
                });
            }
        }
        replaced
    }

    /// Writes the project and the parts database (not before the stored ones arrived,
    /// which would be overwritten by the start-up values). Returns whether the store
    /// has worked so far: until it does, the caller keeps both in eframe's storage too.
    /// Once it works, they are packed and written on another thread (after the write
    /// before has finished), so that the editor does not wait for it.
    pub fn save(&mut self, session: &Session, parts: &PartsDb) -> bool {
        let project = (!self.awaiting_project && !self.keeps_stored(session)).then(|| session.prj.clone());
        if project.is_some() {
            self.handed = Some(session.history.state());
        }
        let parts = self.awaiting_parts.is_none().then(|| parts.clone());
        let store = self.store.clone();
        let (folder, without) = (in_folder(session), self.without.clone());
        let write = move || {
            if let Some(prj) = project {
                let text = packed(&prj, folder);
                without.store(text.is_empty() || openecraft_core::archive::not_packed(&text), Ordering::Release);
                store.store(PROJECT, text.into_bytes());
            }
            if let Some(parts) = parts {
                store.store(PARTS, parts.to_json().into_bytes());
            }
        };
        self.finish();
        if openecraft_core::analysis::threads() < 2 || !self.store.works() {
            write();
        } else {
            self.writing = Some(std::thread::spawn(write));
        }
        !self.awaiting_project && self.awaiting_parts.is_none() && self.store.works()
    }

    /// The stored copy, which could not be read, stays: nothing replaced or changed the
    /// start-up project yet. Its file name stays stored too.
    pub fn keeps_stored(&self, session: &Session) -> bool {
        self.foreign_copy && self.untouched(session)
    }

    /// The start-up is done: what it opened or replaced is no change of the user.
    pub fn started(&mut self, session: &Session) {
        self.start_rev = session.history.rev;
    }

    fn untouched(&self, session: &Session) -> bool {
        session.history.rev == self.start_rev
    }

    /// The history state and the time of the last project that was actually written to
    /// the store: a recovery copy is claimed only for it. A write under way, one that
    /// failed and the fallback to eframe's storage do not count.
    pub fn backup(&mut self) -> Option<&(u64, String)> {
        if self.writing.as_ref().is_none_or(|w| w.is_finished()) && self.store.stored(PROJECT) {
            if let Some(state) = self.handed.take().filter(|_| !self.without.load(Ordering::Acquire)) {
                self.backup = Some((state, openecraft_ui::io::now_text()));
            }
        }
        self.backup.as_ref()
    }

    /// Waits for the write on another thread (before the app ends).
    pub fn finish(&mut self) {
        if let Some(w) = self.writing.take() {
            let _ = w.join();
        }
    }
}


impl Autosave {
    /// Writes to `store` from now on: for the tests of this crate and of the editor (feature
    /// `test-support`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn use_store_for_test(&mut self, store: Store) {
        self.store = store;
    }
}

#[cfg(test)]
mod tests;
