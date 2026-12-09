//! Undo / redo of a project edited in place: every committed change of the project
//! (from the canvas, the property panel, dialogs, ...) becomes one undo step. A thin
//! wrapper over the [`Engine`]: `track` finds what changed by comparison and applies it
//! as one transaction of typed ops (`engine::diff`, `docs/roadmap/plans/2-3-operations.md`).

use crate::changes::ChangeSet;
use crate::engine::{ClientId, Engine, Log, Op, Origin, Txn};
use crate::model::Project;

pub const MAX_STEPS: usize = 200;
/// Revisions whose change sets are kept (`History::changes_since`).
const MAX_CHANGES: usize = 512;

pub struct History {
    /// Owns the committed project, the steps and the log.
    engine: Engine,
    /// Ids of the states around the steps, parallel to the engine's stacks (oldest first).
    undo: Vec<u64>,
    redo: Vec<u64>,
    /// Id of the committed state: undo and redo bring back the id of the state they
    /// restore, so a state can be recognised (e.g. the saved one).
    state: u64,
    next_state: u64,
    /// Incremented on every change; used to invalidate caches.
    pub rev: u64,
    /// What each revision after the first changed, oldest first, and the log entry last looked at.
    changes: Vec<(u64, ChangeSet)>,
    seen: u64,
    /// Recorded with the next steps in the log; the front end sets them.
    pub client: ClientId,
    pub origin: Origin,
    /// The core has no clock on wasm: the front end sets the time of the next steps.
    pub time_ms: u64,
    /// Changes are grouped ([`History::begin_group`]): `Some(true)` once the group
    /// has its undo step.
    group: Option<bool>,
    /// The working project holds nothing but the next ops beyond the committed one, apart from
    /// the fields beside its objects ([`History::set_known`]).
    known: bool,
    /// Most undo steps kept (`settings::UNDO_STEPS`).
    limit: usize,
}

impl History {
    pub fn new(prj: &Project) -> History {
        History {
            engine: Engine::new(prj.clone()).with_limit(MAX_STEPS + 1),
            undo: Vec::new(),
            redo: Vec::new(),
            state: 1,
            next_state: 2,
            rev: 1,
            changes: Vec::new(),
            seen: 0,
            client: ClientId::default(),
            origin: Origin::default(),
            time_ms: 0,
            group: None,
            known: false,
            limit: MAX_STEPS,
        }
    }

    /// The most undo steps kept.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Changes the most undo (and redo) steps kept (the front ends give
    /// `settings::undo_steps`); steps beyond it are dropped now, those furthest from the
    /// current state first.
    pub fn set_limit(&mut self, steps: usize) {
        let steps = steps.max(1);
        if steps == self.limit {
            return;
        }
        self.limit = steps;
        // One step more in the engine: a change that joins the last step (a group, an
        // amend) must find it there, also at a limit of one.
        self.engine.set_limit(steps + 1);
        self.cap();
    }

    /// Keeps the steps within the limit, in the engine and in the states around them.
    fn cap(&mut self) {
        for ids in [&mut self.undo, &mut self.redo] {
            let over = ids.len().saturating_sub(self.limit);
            ids.drain(..over);
        }
        self.engine.trim(self.client, self.limit);
    }

    /// Call once per frame. `can_commit` is false while the user is still dragging
    /// or typing, so that a whole gesture becomes one undo step.
    /// Returns whether a change was committed.
    pub fn track(&mut self, prj: &Project, can_commit: bool) -> bool {
        self.track_as(prj, can_commit, "")
    }

    /// Like [`History::track`], naming the command that made the step in the log.
    pub fn track_as(&mut self, prj: &Project, can_commit: bool, command: &str) -> bool {
        if !can_commit {
            return false;
        }
        let ops: Vec<Op> = crate::engine::diff(self.engine.project(), prj).into_iter().map(Op::Typed).collect();
        if ops.is_empty() {
            return false;
        }
        let txn = Txn::new(self.client, self.origin, command, self.time_ms, ops);
        let done = self.engine.apply(txn).is_ok();
        self.stepped(done)
    }

    /// The commands whose steps must not set the pages, device rows or parts whole (see [`Engine::with_typed`]).
    pub fn set_typed(&mut self, typed: &'static [&'static str]) {
        self.engine.set_typed(typed);
    }

    /// Makes `ops`, which were applied to `prj` already, one undo step named `command`
    /// (what `prj` holds beyond them is part of it, see [`Engine::apply_over`]). Returns
    /// whether a change was committed; a failing op changes nothing.
    ///
    /// After [`History::set_known`] the project is not compared whole: only the pages the ops
    /// name (and the fields beside the objects) are, so the cost is in proportion to the step.
    pub fn track_ops(&mut self, prj: &Project, ops: Vec<Op>, command: &str) -> bool {
        let known = std::mem::take(&mut self.known);
        let pages = known.then(|| ChangeSet::of_ops_in(&ops, prj).only_pages()).flatten();
        let txn = Txn::new(self.client, self.origin, command, self.time_ms, ops);
        let done = matches!(self.engine.apply_over_in(txn, prj, pages.as_deref()), Ok(Some(_)));
        self.stepped(done)
    }

    /// Tells that the project handed to the next [`History::track_ops`] was not written to since the
    /// last step except by the ops of that call (and by fixups that change the fields beside
    /// its pages, device rows and parts). Used up by that call, so a stale claim is no danger. The front
    /// end that knows its writes (`Session`) sets it; without it the whole project is compared.
    pub fn set_known(&mut self, known: bool) {
        self.known = known;
    }

    /// Moves the states on after a step was applied (or not).
    fn stepped(&mut self, done: bool) -> bool {
        if !done {
            return false;
        }
        if self.group == Some(true) {
            // A later change of the group: its undo step stays the one before the group.
            self.engine.join_last(self.client);
            self.cap();
            self.state = self.new_state();
            self.redo.clear();
            self.rev += 1;
            self.record();
            return true;
        }
        if self.group.is_some() {
            self.group = Some(true);
        }
        let state = self.new_state();
        self.undo.push(std::mem::replace(&mut self.state, state));
        self.redo.clear();
        self.cap();
        self.rev += 1;
        self.record();
        true
    }

    /// Starts over with `prj` (opened or loaded again): undo must not bring back the
    /// project before. `rev` goes on, so that caches are rebuilt.
    pub fn replace(&mut self, prj: &Project, command: &str) {
        self.engine.replace(self.client, self.origin, command, self.time_ms, prj.clone());
        self.undo.clear();
        self.redo.clear();
        self.state = self.new_state();
        self.rev += 1;
        // A new project: everything changed, and the log was cleared.
        self.seen = self.engine.log().entries().last().map_or(0, |e| e.seq);
        self.push_changes(ChangeSet::all());
    }

    /// Keeps what the newest log entry changed under the new revision.
    fn record(&mut self) {
        let last = self.engine.log().entries().last();
        let set = match last {
            Some(e) if e.seq != self.seen => ChangeSet::of_ops_in(&e.txn.ops, self.engine.project()),
            _ => ChangeSet::default(),
        };
        self.seen = last.map_or(0, |e| e.seq);
        self.push_changes(set);
    }

    /// Keeps `set` as what the current revision changed.
    fn push_changes(&mut self, set: ChangeSet) {
        self.changes.push((self.rev, set));
        if self.changes.len() > MAX_CHANGES {
            self.changes.remove(0);
        }
    }

    /// The inputs changed since revision `rev` (by `track`, undo, redo and rebase): none when
    /// `rev` is the current one, everything when the history no longer holds that far back.
    pub fn changes_since(&self, rev: u64) -> ChangeSet {
        if rev >= self.rev {
            return ChangeSet::default();
        }
        if self.changes.first().is_none_or(|(first, _)| *first > rev + 1) {
            return ChangeSet::all();
        }
        let mut set = ChangeSet::default();
        self.changes.iter().filter(|(r, _)| *r > rev).for_each(|(_, c)| set.extend(c));
        set
    }

    /// The changes committed until [`History::end_group`] become one undo step (the
    /// requests of an AI assistant with many tool calls each).
    pub fn begin_group(&mut self) {
        self.group = Some(false);
    }

    pub fn end_group(&mut self) {
        self.group = None;
    }

    pub fn in_group(&self) -> bool {
        self.group.is_some()
    }

    /// Makes `prj` part of the committed state without an undo step of its own: changes
    /// that follow from the last one (pages of report blocks that follow the project),
    /// so that undo takes both back at once. A new state (it is not the one saved).
    pub fn amend(&mut self, prj: &Project) {
        let ops: Vec<Op> = crate::engine::diff(self.engine.project(), prj).into_iter().map(Op::Typed).collect();
        let joins = self.engine.undo_steps(self.client) > 0;
        let txn = Txn::new(self.client, self.origin, "amend", self.time_ms, ops);
        if !matches!(self.engine.apply(txn), Ok(Some(_))) {
            return;
        }
        if !joins {
            // Nothing to join: the change is the first step.
            self.stepped(true);
            return;
        }
        self.engine.join_last(self.client);
        self.cap();
        self.state = self.new_state();
        self.redo.clear();
        self.rev += 1;
        self.record();
    }

    fn new_state(&mut self) -> u64 {
        self.next_state += 1;
        self.next_state - 1
    }

    /// The project as last committed.
    pub fn committed(&self) -> &Project {
        self.engine.project()
    }

    /// The transactions applied so far (steps, undos, redos and rebases), oldest first.
    pub fn log(&self) -> &Log {
        self.engine.log()
    }

    /// Id of the committed state.
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Applies `f` to the project and all undo / redo steps (changes of other users
    /// of a shared project, which undo must not take back).
    pub fn rebase(&mut self, prj: &mut Project, f: impl Fn(&Project) -> Project) {
        self.engine.rebase(self.client, self.origin, self.time_ms, &f);
        // Every state changes: none of them is a state seen before.
        let mut next = self.next_state;
        for id in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            *id = next;
            next += 1;
        }
        self.next_state = next;
        self.state = self.new_state();
        *prj = f(prj);
        self.rev += 1;
        self.record();
    }

    pub fn can_undo(&self) -> bool {
        self.engine.can_undo(self.client)
    }

    pub fn can_redo(&self) -> bool {
        self.engine.can_redo(self.client)
    }

    /// Steps that can be undone (the undo list of the quick access row).
    pub fn undo_steps(&self) -> usize {
        self.engine.undo_steps(self.client)
    }

    pub fn redo_steps(&self) -> usize {
        self.engine.redo_steps(self.client)
    }

    pub fn undo(&mut self, prj: &mut Project) {
        // Fails only when the engine's project was changed behind its back: nothing to undo then.
        if let Ok(Some(_)) = self.engine.undo(self.client, self.time_ms) {
            if self.group.is_some() {
                self.group = Some(false);
            }
            if let Some(id) = self.undo.pop() {
                self.redo.push(std::mem::replace(&mut self.state, id));
            }
            self.cap();
            self.restore(prj);
        }
    }

    pub fn redo(&mut self, prj: &mut Project) {
        if let Ok(Some(_)) = self.engine.redo(self.client, self.time_ms) {
            if self.group.is_some() {
                self.group = Some(false);
            }
            if let Some(id) = self.redo.pop() {
                self.undo.push(std::mem::replace(&mut self.state, id));
            }
            self.cap();
            self.restore(prj);
        }
    }

    /// Drops what was changed in `prj` since the last commit, as an undo does: `prj` back to the
    /// committed project under a new revision whose change set names what came back, so that
    /// caches built from the dropped changes are built again.
    pub fn drop_uncommitted(&mut self, prj: &mut Project) {
        let set = crate::engine::Patch::between(self.engine.project(), prj).map_or_else(ChangeSet::default, |p| ChangeSet::of_patch(&p));
        self.revert_to_committed(prj);
        self.push_changes(set);
    }

    /// Puts `prj` back to the committed project, dropping what was changed since.
    pub fn revert(&self, prj: &mut Project) {
        // Undo takes objects away, not their ids: the counter goes on after them.
        let floor = crate::model::IdFloor(prj.id_floor.0.max(prj.next_id));
        let (cache, client, clients) = (prj.symbol_cache.clone(), prj.client, std::mem::take(&mut prj.clients));
        *prj = self.engine.project().clone();
        (prj.id_floor, prj.symbol_cache, prj.client) = (floor, cache, client);
        // A client number taken is never given back: the working copy keeps creating its
        // objects as it (`crate::working_copy`).
        for c in clients.0 {
            if prj.clients.get(c.number).is_none() {
                prj.clients.add(c);
            }
        }
    }

    /// Sets `prj` to the committed project, keeping the fields that take no part in comparison and the client of the working copy.
    fn restore(&mut self, prj: &mut Project) {
        self.revert_to_committed(prj);
        self.record();
    }

    /// Reverts `prj` to the committed project under a new revision, its device references settled.
    fn revert_to_committed(&mut self, prj: &mut Project) {
        self.revert(prj);
        // Ops put texts back; a symbol whose device row came back later is bound again.
        prj.settle_device_refs();
        self.rev += 1;
    }
}
