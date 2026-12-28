//! One lock per project: while one is written, the others are served. The order is always the lock of the project, then
//! that of the server (`routes::lock_server`), which is held for a moment only and never while something is waited for: its
//! guard cannot be kept across an `await`. A request takes the lock of one project at most, so no two wait for each other.

use openecraft_core::collab::name_key;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Mutex as Lock, OwnedMutexGuard, Semaphore, SemaphorePermit};

/// How many projects are written at the same time: each write holds the files of its project in memory.
const WRITES: usize = 4;

#[derive(Clone)]
pub struct ProjectLocks {
    /// The locks someone has or waits for, by the name as `Store::taken` compares it. A name nobody
    /// uses any more goes with the next look, also one no project has.
    names: Arc<Mutex<HashMap<String, Weak<Lock<()>>>>>,
    writes: Arc<Semaphore>,
}

impl Default for ProjectLocks {
    fn default() -> ProjectLocks {
        ProjectLocks { names: Arc::default(), writes: Arc::new(Semaphore::new(WRITES)) }
    }
}

impl ProjectLocks {
    fn of(&self, name: &str) -> Arc<Lock<()>> {
        let mut names = self.names.lock().unwrap_or_else(|e| e.into_inner());
        names.retain(|_, lock| lock.strong_count() > 0);
        let key = name_key(name);
        if let Some(lock) = names.get(&key).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(Lock::new(()));
        names.insert(key, Arc::downgrade(&lock));
        lock
    }

    /// Waits until nobody else changes the project `name`, in the order asked.
    pub async fn lock(&self, name: &str) -> OwnedMutexGuard<()> {
        self.of(name).lock_owned().await
    }

    /// Waits until the files of a project may be written. Who has it waits for no lock of a project.
    pub async fn write(&self) -> Option<SemaphorePermit<'_>> {
        self.writes.acquire().await.ok()
    }

    /// Waits for the changes under way, `limit` at most. Returns the names of the projects still being changed then.
    pub async fn finish(&self, limit: Duration) -> Vec<String> {
        let end = tokio::time::Instant::now() + limit;
        let all: Vec<(String, Arc<Lock<()>>)> = {
            let names = self.names.lock().unwrap_or_else(|e| e.into_inner());
            names.iter().filter_map(|(name, lock)| Some((name.clone(), lock.upgrade()?))).collect()
        };
        let mut left = Vec::new();
        for (name, lock) in all {
            if tokio::time::timeout_at(end, lock.lock()).await.is_err() {
                left.push(name);
            }
        }
        left.sort();
        left
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.names.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests;
