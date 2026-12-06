//! The engine owns a project and changes it only by applying transactions
//! of typed operations (`docs/roadmap/plans/2-3-operations.md`). `Op::Typed` (`object.rs`)
//! creates, deletes, sets, moves and reorders the pages and what they hold, addressed by
//! hidden id, and sets the other fields of the project; [`diff`] finds the ops between two
//! states. `Ctx` is what a command works on: its methods make typed ops.

mod ctx;
mod log;
mod object;
mod op;
pub mod stats;
mod tables;
mod txn;

use std::collections::BTreeMap;

use crate::model::Project;

pub use ctx::{diff, diff_pages, project_ops, Ctx};
pub use tables::table_ops;
pub use object::{copy_objects, find, page_ops, page_props, ObjectKind, Object, Place, PropRef, TypedOp, Value, PROJECT};
pub use log::{Entry, Kind, Log};
pub use op::{renamed_tags, Change, EngineError, FieldValue, Op, Patch};
pub use txn::{ClientId, Origin, Txn};

pub struct Engine {
    prj: Project,
    log: Log,
    /// Applied transactions of each client, newest last; undo applies their inverse.
    undo: BTreeMap<ClientId, Vec<Txn>>,
    redo: BTreeMap<ClientId, Vec<Txn>>,
    /// Most steps kept in an undo stack, and twice that in the log.
    limit: usize,
    /// Commands that must not set the pages, device rows or parts whole (debug and test builds).
    typed: &'static [&'static str],
}

impl Engine {
    pub fn new(prj: Project) -> Engine {
        Engine { prj, log: Log::default(), undo: BTreeMap::new(), redo: BTreeMap::new(), limit: usize::MAX, typed: &[] }
    }

    /// Keeps at most `steps` undo steps per client (the oldest are dropped).
    pub fn with_limit(mut self, steps: usize) -> Engine {
        self.limit = steps;
        self.log.limit = steps.saturating_mul(2);
        self
    }

    /// Replaces the list of typed commands: in debug and test builds a transaction of one
    /// of them that sets the pages, device rows or parts whole panics (the commands of
    /// `openecraft_api::builtin::TYPED`).
    pub fn with_typed(mut self, typed: &'static [&'static str]) -> Engine {
        self.typed = typed;
        self
    }

    pub fn set_typed(&mut self, typed: &'static [&'static str]) {
        self.typed = typed;
    }

    pub fn project(&self) -> &Project {
        &self.prj
    }

    pub fn log(&self) -> &Log {
        &self.log
    }

    /// Applies all ops or none. Returns the sequence number of the log entry, or
    /// `None` for an empty transaction (not logged, redo stays).
    pub fn apply(&mut self, txn: Txn) -> Result<Option<u64>, EngineError> {
        if txn.ops.is_empty() {
            return Ok(None);
        }
        self.check_typed(&txn);
        self.run(&txn)?;
        Ok(Some(self.record(txn)))
    }

    /// Like [`Engine::apply`] for ops that were applied to a working copy of the project,
    /// `working`, as well: what the working copy holds beyond the ops (the fixups that
    /// follow a change, such as the ids of new devices) joins the transaction as typed ops
    /// ([`diff`]), so that the step undoes it too. `None` when nothing changed.
    pub fn apply_over(&mut self, txn: Txn, working: &Project) -> Result<Option<u64>, EngineError> {
        self.apply_over_in(txn, working, None)
    }

    /// [`Engine::apply_over`] where `working` is known to differ from the engine's project beyond
    /// the ops only in the pages `pages`, the fields beside the pages, device rows and
    /// parts: only those are compared (a cost in proportion to them, [`diff_pages`]). `None`
    /// compares the whole project.
    pub fn apply_over_in(&mut self, mut txn: Txn, working: &Project, pages: Option<&[u64]>) -> Result<Option<u64>, EngineError> {
        self.check_typed(&txn);
        // Ops on what pages hold change the devices of those pages only: their tags before the ops (a tag an op took away
        // may lose its id in `working`) and after them are the rows compared. Other ops compare the device tables whole.
        let tags = pages.filter(|_| txn.ops.iter().all(on_page)).map(|pages| ctx::page_tags(&self.prj, pages));
        self.run(&txn)?;
        let beyond = match pages {
            Some(pages) => ctx::diff_pages_with(&self.prj, working, pages, tags),
            None => diff(&self.prj, working),
        };
        let n = txn.ops.len();
        for op in beyond {
            // `diff` checked its ops against the engine's own project, so they fit.
            op.apply(&mut self.prj).expect("the ops of diff fit the project they were found on");
            txn.ops.push(Op::Typed(op));
        }
        self.prj.bind_shown(&op::renamed_tags(&txn.ops[n..]));
        Ok((!txn.ops.is_empty()).then(|| self.record(txn)))
    }

    /// Debug and test builds: a typed command must not set the pages, device rows or parts whole.
    fn check_typed(&self, txn: &Txn) {
        debug_assert!(
            !(self.typed.contains(&txn.command.as_str()) && txn.ops.iter().any(|o| matches!(o, Op::Typed(t) if t.is_whole_objects()))),
            "command {} is typed but set the pages, devices or parts whole",
            txn.command
        );
    }

    /// Logs an applied transaction and makes it the newest undo step of its client.
    fn record(&mut self, txn: Txn) -> u64 {
        self.redo.remove(&txn.client);
        let seq = self.log.push(Kind::Do, txn.clone());
        let stack = self.undo.entry(txn.client).or_default();
        stack.push(txn);
        if stack.len() > self.limit {
            stack.remove(0);
        }
        seq
    }

    /// Joins the newest undo step of `client` into the one before it, so that undo takes
    /// both back at once (a group of changes, `History::begin_group`).
    pub fn join_last(&mut self, client: ClientId) {
        if let Some(stack) = self.undo.get_mut(&client).filter(|s| s.len() > 1) {
            let last = stack.pop().expect("two steps");
            stack.last_mut().expect("one step").ops.extend(last.ops);
        }
    }

    pub fn undo_steps(&self, client: ClientId) -> usize {
        self.undo.get(&client).map_or(0, Vec::len)
    }

    pub fn redo_steps(&self, client: ClientId) -> usize {
        self.redo.get(&client).map_or(0, Vec::len)
    }

    pub fn can_undo(&self, client: ClientId) -> bool {
        self.undo.get(&client).is_some_and(|s| !s.is_empty())
    }

    pub fn can_redo(&self, client: ClientId) -> bool {
        self.redo.get(&client).is_some_and(|s| !s.is_empty())
    }

    /// Takes back the last transaction of `client`; `Ok(None)` when there is none.
    /// Fails, leaving everything as it was, when another client changed what it touched.
    /// The step then stays on top of the stack (and so blocks the older ones of this
    /// client) until the other change is undone: the barrier a later rebase may replace.
    pub fn undo(&mut self, client: ClientId, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let Some(txn) = self.undo.get(&client).and_then(|s| s.last()).cloned() else { return Ok(None) };
        let mut inv = txn.inverse();
        inv.time_ms = time_ms;
        self.run(&inv)?;
        self.undo.get_mut(&client).and_then(Vec::pop);
        self.redo.entry(client).or_default().push(txn);
        Ok(Some(self.log.push(Kind::Undo, inv)))
    }

    pub fn redo(&mut self, client: ClientId, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let Some(txn) = self.redo.get(&client).and_then(|s| s.last()).cloned() else { return Ok(None) };
        let mut again = txn.clone();
        again.time_ms = time_ms;
        self.run(&again)?;
        self.redo.get_mut(&client).and_then(Vec::pop);
        self.undo.entry(client).or_default().push(txn);
        Ok(Some(self.log.push(Kind::Redo, again)))
    }

    /// Changes the project by `f` and rewrites the steps of `client` the same way, so that
    /// undo and redo keep what `f` did (changes of other users of a shared project). The
    /// other clients' steps are dropped: they cannot be undone across it. Logged as one
    /// `Op::Rebase`.
    pub fn rebase(&mut self, client: ClientId, origin: Origin, time_ms: u64, f: impl Fn(&Project) -> Project) {
        // The states before each undo step and after each redo step, newest first.
        let mut backwards = vec![self.prj.clone()];
        for t in self.undo.get(&client).into_iter().flatten().rev() {
            let mut p = backwards.last().cloned().unwrap_or_default();
            // Steps were applied to exactly these states, so the checks hold.
            let inv = t.inverse();
            inv.ops.iter().for_each(|o| _ = o.apply(&mut p));
            p.bind_shown(&op::renamed_tags(&inv.ops));
            backwards.push(p);
        }
        let mut forwards = vec![self.prj.clone()];
        for t in self.redo.get(&client).into_iter().flatten().rev() {
            let mut p = forwards.last().cloned().unwrap_or_default();
            t.ops.iter().for_each(|o| _ = o.apply(&mut p));
            p.bind_shown(&op::renamed_tags(&t.ops));
            forwards.push(p);
        }
        let (backwards, forwards): (Vec<_>, Vec<_>) = (backwards.iter().map(&f).collect(), forwards.iter().map(&f).collect());
        let steps = |txns: Option<&mut Vec<Txn>>, states: &[Project], newest_first: bool| {
            let Some(txns) = txns else { return };
            let n = txns.len();
            for (i, t) in txns.iter_mut().enumerate() {
                // `states` run away from the current project: step i of n lies between entries n-i-1 and n-i.
                let (from, to) = if newest_first { (&states[n - i], &states[n - i - 1]) } else { (&states[n - i - 1], &states[n - i]) };
                t.ops = diff(from, to).into_iter().map(Op::Typed).collect();
            }
        };
        steps(self.undo.get_mut(&client), &backwards, true);
        steps(self.redo.get_mut(&client), &forwards, false);
        self.undo.retain(|c, _| *c == client);
        self.redo.retain(|c, _| *c == client);
        let after = backwards[0].clone();
        let patch = Patch::between(&self.prj, &after).unwrap_or_default();
        self.prj = after;
        self.log.push(Kind::Do, Txn::new(client, origin, "rebase", time_ms, vec![Op::Rebase(Box::new(patch))]));
    }

    /// Replaces the project. No step can be undone across it: the stacks and the log start
    /// anew, with this one entry (`Op::ReplaceProject`).
    pub fn replace(&mut self, client: ClientId, origin: Origin, command: &str, time_ms: u64, prj: Project) {
        self.prj = prj;
        self.undo.clear();
        self.redo.clear();
        self.log.clear();
        self.log.push(Kind::Do, Txn::new(client, origin, command, time_ms, vec![Op::ReplaceProject]));
    }

    /// Applies the ops in order; when one fails, takes back the earlier ones (an op that
    /// fails has changed nothing).
    fn run(&mut self, txn: &Txn) -> Result<(), EngineError> {
        for (i, op) in txn.ops.iter().enumerate() {
            if let Err(e) = op.apply(&mut self.prj) {
                txn.ops[..i].iter().rev().for_each(|o| _ = o.inverse().apply(&mut self.prj));
                return Err(e);
            }
        }
        self.prj.bind_shown(&op::renamed_tags(&txn.ops));
        // Whole fields that came back one by one agree on the texts of the devices only now.
        if !txn.ops.iter().all(on_page) {
            self.prj.settle_device_refs();
        }
        Ok(())
    }
}

/// Whether `op` changes what pages hold, or their properties, and nothing beside them (no page added, removed or moved).
fn on_page(op: &Op) -> bool {
    match op {
        Op::Typed(TypedOp::Create { at, .. } | TypedOp::Delete { at, .. }) => at.parent != PROJECT,
        Op::Typed(TypedOp::SetProp { .. } | TypedOp::Update { .. }) => true,
        Op::Typed(TypedOp::Move { from, to, .. }) => from.parent != PROJECT && to.parent != PROJECT,
        Op::Typed(TypedOp::Reorder { parent, .. }) => *parent != PROJECT,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
