//! Prepare the last autosave and write the cache of a project folder without blocking the
//! closing window.

use crate::{autosave::Autosave, jobs::Job, session::Session};
use openecraft_core::macros::MacroLibrary;
use openecraft_i18n::tr_const;
use openecraft_parts::PartsDb;
use std::collections::HashMap;
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};
use std::time::Duration;

pub const STEPS: [&str; 5] = [
    tr_const!("Waiting for the previous autosave"),
    tr_const!("Saving the recovery project"),
    tr_const!("Saving the parts database"),
    tr_const!("Preparing the macro library"),
    tr_const!("Writing the cache of the project folder"),
];

pub struct Shutdown {
    job: Job<Prepared>,
    step: Arc<AtomicUsize>,
    pub prepared: Option<Prepared>,
    pub error: Option<String>,
}

/// The longest the close waits for the last write of the open cache: it is best effort, and
/// a folder on a share that is slow or stopped answering must not keep the window open. A
/// write not over by then is stopped and the cache before stays; the next open reads the
/// files changed since.
const CACHE_WAIT: Duration = Duration::from_secs(3);

/// The last write of the open cache, given the question whether to stop.
type CacheWrite = Box<dyn FnOnce(&dyn Fn() -> bool) + Send>;

impl Shutdown {
    pub fn start(autosave: &mut Autosave, session: &Session, parts: &PartsDb, macros: &MacroLibrary, ctx: &egui::Context) -> Self {
        // The open cache of a project folder as its last commit left it (`Session::closing_cache_write`).
        let cache = session.closing_cache_write().map(|write| -> CacheWrite {
            Box::new(move |stop| {
                let _ = write.run(stop);
            })
        });
        Self::start_with(autosave, session, parts, macros, ctx, cache, CACHE_WAIT)
    }

    /// [`Shutdown::start`] with the last write of the cache `cache`, waited for at most `wait`.
    fn start_with(autosave: &mut Autosave, session: &Session, parts: &PartsDb, macros: &MacroLibrary, ctx: &egui::Context, cache: Option<CacheWrite>, wait: Duration) -> Self {
        let step = Arc::new(AtomicUsize::new(0));
        let progress = step.clone();
        // A stored copy this version could not read stays (`Autosave::keeps_stored`).
        let project = (!autosave.keeps_stored(session)).then(|| session.prj.clone());
        let (previous, store, ready) = autosave.closing();
        let (parts, macros) = (parts.clone(), macros.clone());
        let job = Job::start(String::new(), ctx, move || {
            if let Some(previous) = previous {
                let _ = previous.join();
            }
            progress.store(1, Ordering::Relaxed);
            let mut prepared = Prepared::default();
            if let Some(project) = project {
                let packed = openecraft_core::archive::pack(&project);
                if ready {
                    store.store("project", packed.as_bytes().to_vec());
                }
                let project_ok = ready && store.works();
                prepared.set_string("project_packed", if project_ok { String::new() } else { packed });
            }
            progress.store(2, Ordering::Relaxed);
            if ready {
                store.store("parts_db", parts.to_json().into_bytes());
            }
            if ready && store.works() {
                prepared.set_string("parts_db", String::new());
            } else {
                prepared.set_string("parts_db", parts.to_json());
            }
            progress.store(3, Ordering::Relaxed);
            prepared.set_string("macros", macros.to_json());
            progress.store(4, Ordering::Relaxed);
            // The last write of the cache, waited for a moment only.
            if let Some(cache) = cache {
                finish_within(cache, wait);
            }
            prepared
        });
        Self { job, step, prepared: None, error: None }
    }

    pub fn step(&self) -> usize {
        self.step.load(Ordering::Relaxed).min(STEPS.len() - 1)
    }

    pub fn poll(&mut self) -> bool {
        if let Some(result) = self.job.take() {
            match result {
                Ok(prepared) => self.prepared = Some(prepared),
                Err(error) => self.error = Some(error),
            }
        }
        self.prepared.is_some()
    }
}

/// Runs `write` beside the closing job and waits for it at most `wait`; then it is asked to
/// stop, and the window closes without it (a write stuck on a share ends with the process).
fn finish_within(write: CacheWrite, wait: Duration) {
    let stop = Arc::new(AtomicBool::new(false));
    let (done, over) = std::sync::mpsc::channel();
    let asked = stop.clone();
    openecraft_ui::io::background(move || {
        write(&|| asked.load(Ordering::Relaxed));
        let _ = done.send(());
    });
    if over.recv_timeout(wait).is_err() {
        stop.store(true, Ordering::Relaxed);
    }
}

/// Values already encoded for eframe's final save, including its recovery fallback.
#[derive(Default)]
pub struct Prepared(HashMap<String, String>);

impl Prepared {
    pub fn apply(&self, storage: &mut dyn eframe::Storage) {
        for (key, value) in &self.0 {
            storage.set_string(key, value.clone());
        }
    }
}

use eframe::Storage;

impl Storage for Prepared {
    fn get_string(&self, key: &str) -> Option<String> { self.0.get(key).cloned() }
    fn set_string(&mut self, key: &str, value: String) { self.0.insert(key.into(), value); }
    fn remove_string(&mut self, key: &str) { self.0.remove(key); }
    fn flush(&mut self) {}
}

#[cfg(test)]
mod tests;
