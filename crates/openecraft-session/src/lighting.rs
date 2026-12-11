//! The lighting calculations of the open project ([`Results`]): one result per room, made
//! beside the window and kept until the room, its luminaires or their light change. While
//! a room is being calculated again, its result of before stays to be shown, and then the
//! results the calculation gives out round by round: the map refines on screen. The rooms
//! in emergency operation are results of their own ([`Results::update_emergency`]), so are
//! those by day ([`Results::update_daylight`]) and those at the moment of the plot
//! ([`Results::update_moment`]); the luminaires and the daylight together are the sum
//! of two of them ([`Both`]). No UI code.

use openecraft_core::lighting::scene::Scene;
use openecraft_core::lighting::{self, Calculation};
use openecraft_core::model::Project;
use openecraft_jobs::{Ctx, Outcome, Runner, Slots};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The result of a room as a view shows it.
#[derive(Clone)]
pub struct Shown {
    pub result: Arc<Calculation>,
    /// It is the finished result of the room as it is now; otherwise of an earlier state
    /// or of a round of the calculation, while it runs or after it was stopped.
    pub current: bool,
    /// It is of the room as it is now, but of a round before the last.
    pub partial: bool,
}

/// A result that is kept.
struct Kept {
    /// The key of the scene it is of.
    key: u64,
    result: Arc<Calculation>,
    /// The calculation ended with it.
    finished: bool,
}

/// The results of the rooms, by the id of the room.
#[derive(Default)]
pub struct Results {
    /// The last result of each room.
    done: HashMap<u64, Kept>,
    jobs: Slots<u64, Option<Calculation>, Calculation>,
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
        self.update_with(runner, prj, rooms, lighting::scene::scene);
    }

    /// [`Results::update`] for the rooms in emergency operation: results that are kept
    /// apart from those of the usual lighting, in a `Results` of their own.
    pub fn update_emergency(&mut self, runner: Option<&Runner>, prj: &Project, rooms: &[usize]) {
        self.update_with(runner, prj, rooms, lighting::scene::emergency);
    }

    /// [`Results::update`] for the rooms by day, under the overcast sky: daylight
    /// factors, results of their own too.
    pub fn update_daylight(&mut self, runner: Option<&Runner>, prj: &Project, rooms: &[usize]) {
        self.update_with(runner, prj, rooms, lighting::scene::daylight);
    }

    /// [`Results::update`] for the rooms under the sun and the sky of the moment of the
    /// plot: lux, results of their own too. A plot without a place has none.
    pub fn update_moment(&mut self, runner: Option<&Runner>, prj: &Project, rooms: &[usize]) {
        self.update_with(runner, prj, rooms, lighting::scene::moment);
    }

    fn update_with(&mut self, runner: Option<&Runner>, prj: &Project, rooms: &[usize], scene_of: fn(&Project, usize) -> Option<Scene>) {
        self.take();
        for &ri in rooms {
            let Some(scene) = scene_of(prj, ri) else {
                // No scene of the room any more (a plot without a place has no moment):
                // what was found of it is of no state it has.
                if let Some(id) = prj.layout.enclosures.get(ri).map(|e| e.id) {
                    self.jobs.cancel(&id);
                    self.running.remove(&id);
                    self.done.remove(&id);
                    self.keys.remove(&id);
                }
                continue;
            };
            let (id, key) = (prj.layout.enclosures[ri].id, scene.key());
            self.keys.insert(id, key);
            let done = self.done.get(&id).is_some_and(|d| d.key == key && d.finished);
            if done && self.running.get(&id).is_some_and(|k| *k != key) {
                // The room is back as it was: the calculation of the state between is of no use.
                self.jobs.cancel(&id);
                self.running.remove(&id);
            }
            if done || self.running.get(&id) == Some(&key) || self.stopped.contains(&(id, key)) {
                continue;
            }
            match runner {
                None => {
                    self.jobs.cancel(&id);
                    self.running.remove(&id);
                    self.done.insert(id, Kept { key, result: Arc::new(lighting::result::calculate(&scene)), finished: true });
                }
                Some(runner) => {
                    let work = move |ctx: &Ctx<Calculation>| lighting::result::calculate_with(&scene, &|| ctx.cancelled(), &mut |round| ctx.partial(round));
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
        // What the running calculations gave out since the last look: the newest of each.
        for (id, key) in &self.running {
            if let Some(round) = self.jobs.get(id).and_then(|job| job.take_partials().pop()) {
                self.done.insert(*id, Kept { key: *key, result: Arc::new(round), finished: false });
            }
        }
        for (id, outcome) in self.jobs.finished() {
            let Some(key) = self.running.remove(&id) else { continue };
            match outcome {
                Outcome::Done(Some(result)) => {
                    self.done.insert(id, Kept { key, result: Arc::new(result), finished: true });
                }
                Outcome::Done(None) | Outcome::Cancelled | Outcome::Failed(_) => {
                    self.stopped.insert((id, key));
                }
            }
        }
    }

    /// The result of the room with id `room`, if it was ever calculated.
    pub fn get(&self, room: u64) -> Option<Shown> {
        let kept = self.done.get(&room)?;
        let now = self.keys.get(&room).is_none_or(|k| *k == kept.key);
        Some(Shown { result: kept.result.clone(), current: now && kept.finished, partial: now && !kept.finished })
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

/// The rooms with their luminaires and the daylight together: for each the sum of its
/// result by night and its result by day, made anew when one of the two or the light
/// outside changes.
#[derive(Default)]
pub struct Both {
    kept: HashMap<u64, Sum>,
}

struct Sum {
    /// What it is the sum of.
    night: Arc<Calculation>,
    day: Arc<Calculation>,
    /// Illuminance under the open sky, lx.
    outside: f32,
    shown: Shown,
}

impl Both {
    /// Adds up what `night` and `day` have of each room at `outside` lx under the open sky.
    pub fn update(&mut self, night: &Results, day: &Results, outside: f32) {
        self.kept.retain(|id, _| night.done.contains_key(id) && day.done.contains_key(id));
        for id in night.done.keys() {
            let (Some(a), Some(b)) = (night.get(*id), day.get(*id)) else { continue };
            let (current, partial) = (a.current && b.current, (a.current || a.partial) && (b.current || b.partial));
            if let Some(sum) = self.kept.get_mut(id).filter(|s| Arc::ptr_eq(&s.night, &a.result) && Arc::ptr_eq(&s.day, &b.result) && s.outside == outside) {
                (sum.shown.current, sum.shown.partial) = (current, partial && !current);
                continue;
            }
            match lighting::result::with_daylight(&a.result, &b.result, f64::from(outside)) {
                Some(result) => {
                    let shown = Shown { result: Arc::new(result), current, partial: partial && !current };
                    self.kept.insert(*id, Sum { night: a.result, day: b.result, outside, shown });
                }
                // Two states of the room that do not fit: the sum of before stays to be shown.
                None => {
                    if let Some(sum) = self.kept.get_mut(id) {
                        (sum.shown.current, sum.shown.partial) = (false, false);
                    }
                }
            }
        }
    }

    /// Both lights of the room with id `room`, if both were ever calculated.
    pub fn get(&self, room: u64) -> Option<Shown> {
        self.kept.get(&room).map(|s| s.shown.clone())
    }

    /// Forgets every sum.
    pub fn clear(&mut self) {
        self.kept.clear();
    }
}

#[cfg(test)]
mod tests;
