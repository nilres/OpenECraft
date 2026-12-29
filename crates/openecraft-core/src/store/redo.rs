//! Changes made again on files another program changed: which of them may still go in. What they were made on is not what
//! the files say now, where a person may have released or protected something, or changed what a program may do. Every
//! step is judged by the project as it is when its turn comes, and one that may not go in is left out whole.
//!
//! A step of a person becomes a conflict with its reason ([`LeftOut`]), which waits for them; one of a program is refused.

use crate::engine::journal::{Line, LineOp};
use crate::engine::replay::{self, Conflict, LeftOut, Report};
use crate::engine::{self, log, meet, Op, Origin, PropRef, TypedOp, Value};
use crate::model::protection::{self, SET_PROTECTION};
use crate::model::{released, Project};
use super::local::LeftOutStep;
use openecraft_i18n::{tr, tr_fmt};

/// Why a step may not go in beside what is released or protected, from the project before it, the one after it and its
/// line: `signoff::gate`, which lies above the store. It may change the project after the step by what it records.
pub type Gate<'a> = dyn Fn(&Project, &mut Project, &Line) -> Option<String> + 'a;

/// What [`judged`] took out of the lines.
#[derive(Debug, Default, PartialEq)]
pub struct Left {
    /// The steps of persons, as conflicts that wait.
    pub conflicts: Vec<Conflict>,
    /// The steps of programs, each with its command and the reason.
    pub refused: Vec<String>,
    /// Those of both that a guest sent, which is told ([`super::local::Answer::Gap`]).
    pub told: Vec<LeftOutStep>,
}

impl Left {
    pub fn is_empty(&self) -> bool {
        self.conflicts.is_empty() && self.refused.is_empty()
    }
}

/// Why a change of the released pages `names` waits.
pub fn released_text(names: &[String]) -> String {
    tr_fmt!("The pages {} are released: start the next revision to change them", names.join(", "))
}

/// The command of steps that cannot be told apart.
pub const SEVERAL: &str = "several_steps";

/// Whether the step of `line` waits for a person when it may not go in: one of a person, or several that cannot be told
/// apart, where one may be a person's.
fn waits(line: &Line) -> bool {
    line.front_end == Origin::Editor || line.command == SEVERAL
}

/// Takes the lines away that took each other back: a step and its undo.
pub(super) fn cancel(lines: &mut Vec<Line>) {
    let mut kept: Vec<Line> = Vec::new();
    for line in std::mem::take(lines) {
        let back = (line.command == "undo").then(|| kept.iter().rposition(|k| k.client == line.client && k.command != "undo")).flatten();
        let inverse = |k: &Line| -> Option<Vec<LineOp>> { k.ops.iter().rev().map(|op| if let LineOp::Typed(op) = op { Some(LineOp::Typed(op.inverse())) } else { None }).collect() };
        match back.filter(|i| inverse(&kept[*i]).as_ref() == Some(&line.ops)) {
            Some(i) => _ = kept.remove(i),
            None => kept.push(line),
        }
    }
    *lines = kept;
}

/// Whether `line` takes the release of a page back: it knew of it.
fn unlocks(line: &Line, id: u64) -> bool {
    line.ops.iter().any(|op| matches!(op, LineOp::Typed(TypedOp::SetProp { object, prop: PropRef::PageLocked, before: Value::Flag(true), .. }) if *object == id))
}

/// Why the step of `line` from `before` to `after` may not go in.
fn refused(before: &Project, after: &mut Project, line: &Line, gate: &Gate) -> Option<String> {
    let taken_back = |now: &crate::model::Page| !now.locked && unlocks(line, now.id);
    let names = released::changed(before, after, |now| !now.is_some_and(taken_back));
    if !names.is_empty() {
        return Some(released_text(&names));
    }
    // As the undo of the history is judged: it may bring a protection back.
    let command = if matches!(line.command.as_str(), "undo" | "redo") { SET_PROTECTION } else { line.command.as_str() };
    protection::refused(before, after, command).or_else(|| gate(before, after, line))
}

/// Leaves only those `lines` that may be made on `p`, one after the other. What a step that stays has to change beside
/// its ops now (an acceptance that no longer holds) is added to it.
pub fn judged(p: &Project, lines: &mut Vec<Line>, gate: &Gate) -> Left {
    let mut left = Left::default();
    let mut now = p.clone();
    let mut out: Vec<TypedOp> = Vec::new();
    lines.retain_mut(|line| {
        let (mut next, mut report) = (now.clone(), Report::default());
        replay::replay(&mut next, line, &mut report);
        let builds = |c: &Conflict| out.iter().any(|op| meet(op, &c.line));
        let reason = if report.conflicts.iter().any(builds) {
            Some(tr("It builds on a change that was left out").to_string())
        } else if report.changed() {
            let made = next.clone();
            let reason = refused(&now, &mut next, line, gate);
            if reason.is_none() {
                line.ops.extend(engine::diff(&made, &next).into_iter().map(LineOp::Typed));
            }
            reason
        } else {
            None
        };
        let Some(reason) = reason else {
            now = next;
            return true;
        };
        let ops: Vec<TypedOp> = line.ops.iter().filter_map(|op| if let LineOp::Typed(op) = op { Some(op.clone()) } else { None }).collect();
        out.extend(ops.iter().cloned());
        if !line.sent.is_empty() {
            left.told.push(LeftOutStep { sent: line.sent.clone(), reason: reason.clone() });
        }
        if !waits(line) {
            left.refused.push(tr_fmt!("{} was not made again on the files another program changed: {}", line.command, reason));
        } else if let Some(first) = ops.first().cloned() {
            let step = LeftOut { command: line.command.clone(), author: line.author.clone(), reason, ops };
            left.conflicts.push(Conflict::left_out(line.seq, left.conflicts.len(), first, step));
        }
        false
    });
    left
}

/// The notes for the user of what [`redo`] or a replay of the journal left out: the `conflicts` found and the steps of
/// programs `refused`.
pub fn notes(conflicts: &[Conflict], refused: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    let mut reasons: Vec<(&str, usize)> = Vec::new();
    for step in conflicts.iter().filter_map(|c| c.step.as_ref()) {
        match reasons.iter_mut().find(|(r, _)| *r == step.reason) {
            Some((_, n)) => *n += 1,
            None => reasons.push((&step.reason, 1)),
        }
    }
    let values = conflicts.iter().filter(|c| c.step.is_none()).count();
    if values > 0 {
        notes.push(super::replay::conflicts_note(values));
    }
    notes.extend(reasons.into_iter().map(|(reason, n)| tr_fmt!("Steps left out as another program changed the project meanwhile: {}. {}", n, reason)));
    notes.extend(refused.iter().cloned());
    notes
}

/// How many steps are looked back for the project `before` ([`steps`]).
const STEPS: usize = 500;

/// The entries of `log` that [`redo`] may look at, for a job.
pub fn last_steps(log: &log::Log) -> Vec<log::Entry> {
    let all = log.entries();
    all[all.len().saturating_sub(STEPS + 1)..].to_vec()
}

/// The steps of `log` that made `now` of `before`, without those taken back again. None where the log does not tell: it
/// does not reach back, or holds a change that is no step.
fn steps(log: &[log::Entry], before: &Project, now: &Project, seq: u64) -> Option<Vec<Line>> {
    let mut at = now.clone();
    let mut from = log.len();
    while !counted_out(engine::diff(before, &at)).is_empty() {
        from = from.checked_sub(1).filter(|from| log.len() - from <= STEPS)?;
        let txn = &log[from].txn;
        if !txn.ops.iter().all(|op| matches!(op, Op::Typed(_))) {
            return None;
        }
        at.apply_step(&txn.inverse().ops).ok()?;
    }
    let mut kept: Vec<&log::Entry> = Vec::new();
    for e in &log[from..] {
        // An undo takes the step away that it takes back.
        let back = (e.kind == log::Kind::Undo).then(|| kept.iter().rposition(|k| k.txn.client == e.txn.client)).flatten();
        match back.filter(|i| kept[*i].txn.inverse().ops == e.txn.ops) {
            Some(i) => _ = kept.remove(i),
            None => kept.push(e),
        }
    }
    Some(kept.into_iter().map(|e| line_of(e, seq)).collect())
}

/// The step of the log entry `e` as a line, with the values of what it set whole.
fn line_of(e: &log::Entry, seq: u64) -> Line {
    let mut line = Line::at(seq, 0, "", &e.txn, e.txn.time_ms);
    line.ops = e.txn.ops.iter().map(|op| if let Op::Typed(op) = op { LineOp::Typed(op.clone()) } else { LineOp::of(op) }).collect();
    line.author.clone_from(&e.txn.author);
    // An event handler of a plugin or a stored script made it, no person.
    if e.txn.cause.is_some() && line.front_end == Origin::Editor {
        line.front_end = Origin::Plugin;
    }
    match e.kind {
        log::Kind::Do => {}
        log::Kind::Undo => line.command = "undo".into(),
        log::Kind::Redo => line.command = "redo".into(),
    }
    line
}

/// `ops` without those of the counters of the working copy.
fn counted_out(ops: Vec<TypedOp>) -> Vec<TypedOp> {
    ops.into_iter().filter(|op| !matches!(op, TypedOp::SetField { after, .. } if matches!(after.name(), "next_id" | "client"))).collect()
}

/// `files` with the pages another program removed that were edited here since `before`, as they were before: the edit
/// brings its page back.
fn with_edited_pages(files: &Project, before: &Project, now: &Project) -> Project {
    let mut out = files.clone();
    for (i, page) in before.pages.as_arcs().iter().enumerate() {
        let edited = || now.pages.iter().find(|pg| pg.id == page.id).is_some_and(|pg| *pg != **page);
        if !files.pages.iter().any(|pg| pg.id == page.id) && edited() {
            let at = i.min(out.pages.len());
            out.pages.as_arcs_mut().insert(at, page.clone());
        }
    }
    out
}

/// [`super::replay::redo`] of what may still go in: `log` is the log of the session, whose last steps made `now` of
/// `before`. Gives the project, what the replay did with the steps of persons left out among its conflicts, and the
/// steps of programs refused with what guests are told.
pub fn redo(files: &Project, before: &Project, now: &Project, seq: u64, log: &[log::Entry], gate: &Gate) -> (Project, Report, Left) {
    let files = &with_edited_pages(files, before, now);
    let mut whole = super::replay::redo(files, before, now, seq);
    let program = log.iter().rev().take(STEPS).map(|e| line_of(e, seq)).find(|l| l.front_end != Origin::Editor);
    // Judged at once first: nearly always all of it may go in.
    let all = Line { ops: engine::diff(files, &whole.0).into_iter().map(LineOp::Typed).collect(), ..program.clone().unwrap_or_else(|| Line::at(seq, 0, "", &engine::Txn::new(engine::ClientId(0), Origin::Editor, "", 0, Vec::new()), 0)) };
    let mut after = whole.0.clone();
    let named = Line { command: String::new(), ..all.clone() };
    if !whole.1.changed() || (refused(files, &mut after, &named, gate).is_none() && same_acceptances(&after, &whole.0)) {
        if !whole.1.conflicts.is_empty() {
            let own = are_programs(steps(log, before, now, seq).as_deref());
            whole.1.conflicts.iter_mut().for_each(|c| c.program = own);
        }
        return (whole.0, whole.1, Left::default());
    }
    let told = steps(log, before, now, seq);
    let own = are_programs(told.as_deref());
    // Steps that cannot be told apart are judged as a program's when one of them is, and wait for a person.
    let mut lines = told.unwrap_or_else(|| vec![Line { command: SEVERAL.into(), ops: counted_out(engine::diff(before, now)).into_iter().map(LineOp::Typed).collect(), ..all }]);
    let mut next = super::replay::carried_on(files, now);
    let mut left = judged(&next, &mut lines, gate);
    let taken = super::replay::taken(files, &lines, seq);
    let mut report = Report::default();
    for line in &lines {
        replay::replay(&mut next, line, &mut report);
    }
    report.settle(&next);
    report.conflicts.extend(taken);
    report.conflicts.iter_mut().for_each(|c| c.program = own);
    report.conflicts.append(&mut left.conflicts);
    (next, report, left)
}

/// Whether the steps of `log` that made `now` of `before` are all known and of programs: these may decide the conflicts of
/// them ([`Conflict::program`]), a person those of any others.
pub fn of_programs(log: &[log::Entry], before: &Project, now: &Project) -> bool {
    are_programs(steps(log, before, now, 0).as_deref())
}

fn are_programs(steps: Option<&[Line]>) -> bool {
    steps.is_some_and(|steps| !steps.is_empty() && steps.iter().all(|line| line.front_end != Origin::Editor))
}

/// Whether the sign-off rules took no acceptance away.
fn same_acceptances(a: &Project, b: &Project) -> bool {
    a.check_settings.accepted.len() == b.check_settings.accepted.len()
}

#[cfg(test)]
mod tests;
