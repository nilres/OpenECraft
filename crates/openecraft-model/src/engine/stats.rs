//! Counters of what a step costs the engine: pages and device rows compared, projects cloned, ids of the
//! devices synced over the whole project. The tests count them (not time them) to show that a step costs
//! in proportion to its change.

use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<Counts> = const { Cell::new(Counts { pages_compared: 0, pages_read: 0, projects_cloned: 0, pages_cloned: 0, fields_cloned: 0, rows_compared: 0, ids_synced: 0, ids_counted: 0, refs_settled: 0, steps_searched: 0, cores_searched: 0 }) };
}

/// What was done since [`reset`] on this thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Pages compared with their other state to find a change.
    pub pages_compared: usize,
    /// Of these the ones compared by what they hold: not the same shared page on both sides.
    pub pages_read: usize,
    /// Whole projects cloned by a step (a working copy, a copy to restore).
    pub projects_cloned: usize,
    /// Single pages cloned beside that.
    pub pages_cloned: usize,
    /// The fields beside the pages, device rows and parts cloned to find what a step did to them.
    pub fields_cloned: usize,
    /// Rows of the device table and of the device ids looked at to find a change.
    pub rows_compared: usize,
    /// Walks of the whole project that sync the ids of the devices and structure levels (`Project::sync_device_ids`), as a
    /// commit counts them.
    pub ids_synced: usize,
    /// Walks of the whole project that count what uses the ids (`id_use::IdUse::of`): one, then the edits of pages keep it.
    pub ids_counted: usize,
    /// Walks of the whole project that settle the references to devices and cables (`Project::settle_device_refs`), as a
    /// step counts them.
    pub refs_settled: usize,
    /// Steps whose objects were searched on every page, not on the pages the ops name alone (`Project::apply_step_on`).
    pub steps_searched: usize,
    /// Searches of the whole project, with its netlists, for cables that miss a cable gland after an edit
    /// (`routing3d::glands::follow`).
    pub cores_searched: usize,
}

fn update(f: impl FnOnce(&mut Counts)) {
    COUNTS.with(|c| {
        let mut v = c.get();
        f(&mut v);
        c.set(v);
    });
}

/// Starts counting from zero.
pub fn reset() {
    COUNTS.with(|c| c.set(Counts::default()));
}

pub fn counts() -> Counts {
    COUNTS.with(Cell::get)
}

pub fn compared(pages: usize) {
    update(|c| c.pages_compared += pages);
}

pub fn read(pages: usize) {
    update(|c| c.pages_read += pages);
}

pub fn cloned_project() {
    update(|c| c.projects_cloned += 1);
}

pub fn cloned_fields() {
    update(|c| c.fields_cloned += 1);
}

pub fn cloned_pages(pages: usize) {
    update(|c| c.pages_cloned += pages);
}

pub fn rows_compared(rows: usize) {
    update(|c| c.rows_compared += rows);
}

pub fn synced_ids() {
    update(|c| c.ids_synced += 1);
}

pub fn counted_ids() {
    update(|c| c.ids_counted += 1);
}

pub fn settled_refs() {
    update(|c| c.refs_settled += 1);
}

pub fn searched_step() {
    update(|c| c.steps_searched += 1);
}

pub fn searched_cores() {
    update(|c| c.cores_searched += 1);
}
