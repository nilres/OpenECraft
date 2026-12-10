//! The lighting calculations of the open project ([`Results`]): one result per room, made
//! beside the window and kept until the room, its luminaires or their light change. While
//! a room is being calculated again, its result of before stays to be shown. No UI code.

use openecraft_core::lighting::{self, Calculation};
use openecraft_core::model::Project;
use openecraft_jobs::{Ctx, Outcome, Runner, Slots};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The result of a room as a view shows it.
#[derive(Clone)]
pub struct Shown {
    pub result: Arc<Calculation>,
    /// It is of the room as it is now; otherwise of an earlier state, while the new one
    /// is calculated or after the calculation was stopped.
    pub current: bool,
}

/// The results of the rooms, by the id of the room.
#[derive(Default)]
pub struct Results {
    /// The last result of each room with the key of the scene it is of.
    done: HashMap<u64, (u64, Arc<Calculation>)>,
    jobs: Slots<u64, Option<Calculation>>,
    /// The key of the scene each job calculates.
    running: HashMap<u64, u64>,
    /// The key each room has now.
    keys: HashMap<u64, u64>,
    /// Scenes whose calculation was stopped or failed: not started again by themselves.
    stopped: HashSet<(u64, u64)>,
}

impl Results {
    /// Takes the results that are ready and starts the calculation of every room of
    /// `rooms` (indices) that has none of its present state; with a `runner` beside the
    /// window, without one here and now.
    pub fn update(&mut self, runner: Option<&Runner>, prj: &Project, rooms: &[usize]) {
        self.take();
        for &ri in rooms {
            let Some(scene) = lighting::scene::scene(prj, ri) else { continue };
            let (id, key) = (prj.layout.enclosures[ri].id, scene.key());
            self.keys.insert(id, key);
            if self.done.get(&id).is_some_and(|d| d.0 == key) || self.running.get(&id) == Some(&key) || self.stopped.contains(&(id, key)) {
                continue;
            }
            match runner {
                None => {
                    self.jobs.cancel(&id);
                    self.running.remove(&id);
                    self.done.insert(id, (key, Arc::new(lighting::result::calculate(&scene))));
                }
                Some(runner) => {
                    let work = move |ctx: &Ctx| (!ctx.cancelled()).then(|| lighting::result::calculate(&scene));
                    self.jobs.start(runner, id, openecraft_i18n::tr("Calculating the lighting"), work);
                    self.running.insert(id, key);
                }
            }
        }
        // A runner without threads (the browser) is done already.
        self.take();
    }

    /// Takes the results that are ready, without looking at the project.
    pub fn poll(&mut self) {
        self.take();
    }

    fn take(&mut self) {
        for (id, outcome) in self.jobs.finished() {
            let Some(key) = self.running.remove(&id) else { continue };
            match outcome {
                Outcome::Done(Some(result)) => {
                    self.done.insert(id, (key, Arc::new(result)));
                }
                Outcome::Done(None) | Outcome::Cancelled | Outcome::Failed(_) => {
                    self.stopped.insert((id, key));
                }
            }
        }
    }

    /// The result of the room with id `room`, if it was ever calculated.
    pub fn get(&self, room: u64) -> Option<Shown> {
        let (key, result) = self.done.get(&room)?;
        Some(Shown { result: result.clone(), current: self.keys.get(&room).is_none_or(|k| k == key) })
    }

    /// How many rooms are being calculated.
    pub fn running(&self) -> usize {
        self.running.len()
    }

    /// What the status bar says while rooms are calculated.
    pub fn label(&self) -> Option<String> {
        self.running.keys().next().and_then(|id| self.jobs.get(id)).map(|h| h.label.clone())
    }

    /// Rooms wait for [`Results::restart`]: their calculation was stopped or failed.
    pub fn stopped(&self) -> bool {
        self.keys.iter().any(|(id, key)| self.stopped.contains(&(*id, *key)))
    }

    /// Stops every running calculation; the results of before stay.
    pub fn stop(&mut self) {
        let ids: Vec<u64> = self.running.keys().copied().collect();
        for id in ids {
            self.jobs.cancel(&id);
            if let Some(key) = self.running.remove(&id) {
                self.stopped.insert((id, key));
            }
        }
    }

    /// Lets the stopped rooms be calculated with the next [`Results::update`].
    pub fn restart(&mut self) {
        self.stopped.clear();
    }

    /// Forgets the rooms that are not among `rooms` (ids): they are gone, or of another project.
    pub fn keep(&mut self, rooms: &HashSet<u64>) {
        let gone: Vec<u64> = self.running.keys().filter(|id| !rooms.contains(id)).copied().collect();
        for id in gone {
            self.jobs.cancel(&id);
            self.running.remove(&id);
        }
        self.done.retain(|id, _| rooms.contains(id));
        self.keys.retain(|id, _| rooms.contains(id));
        self.stopped.retain(|(id, _)| rooms.contains(id));
    }

    /// Forgets everything (another project).
    pub fn clear(&mut self) {
        self.stop();
        *self = Results::default();
    }
}

#[cfg(test)]
mod tests;
