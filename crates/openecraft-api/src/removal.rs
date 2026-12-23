//! Before-removal checks of plugins (roadmap 2.47): a step that deletes objects is shown to them at the commit points
//! beside `protection::refused` (`Plugins::run_txn`, `Session::commit`, the tools of the command line). Undo, redo, a
//! replay and a merge do not ask.

use crate::RemovalCheck;
use openecraft_core::changes::{ObjectChange, Objects};
use openecraft_core::engine::{diff, Op};
use openecraft_core::error_kind::{coded, ErrorKind};
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet};

/// What the checks answered to a step.
#[derive(Debug, Default, PartialEq)]
pub struct Asked {
    /// Why the step is refused: the first check that does.
    pub refused: Option<String>,
    /// The checks that failed or took too long, each as a message: they refuse nothing.
    pub failed: Vec<String>,
}

/// Asks `checks` about the step from `before` to `after`; none is called when it deletes no object of its kinds.
pub fn ask<'a>(checks: impl IntoIterator<Item = &'a RemovalCheck>, before: &Project, after: &Project) -> Asked {
    let mut checks = checks.into_iter().peekable();
    let mut asked = Asked::default();
    if checks.peek().is_none() {
        return asked;
    }
    // shortcut: the projects are compared, only where a plugin has a check; take the ops of the step when that gets slow.
    let ops: Vec<Op> = diff(before, after).into_iter().map(Op::Typed).collect();
    let removed = removed(&ops, after);
    for c in checks {
        let of: BTreeMap<&'static str, BTreeSet<u64>> = removed.iter().filter(|(kind, _)| c.kinds.is_empty() || c.kinds.iter().any(|k| k == *kind)).map(|(k, ids)| (*k, ids.clone())).collect();
        if of.is_empty() {
            continue;
        }
        let title = crate::params::text(&c.title);
        match (c.run)(before, &of) {
            Ok(None) => {}
            Ok(Some(reason)) => {
                asked.refused = Some(coded(ErrorKind::Refused, tr_fmt!("Refused by {}: {}", title, reason)));
                return asked;
            }
            Err(e) => asked.failed.push(tr_fmt!("{} could not check what was deleted: {}", title, e)),
        }
    }
    asked
}

/// The ids of the objects `ops` delete, by kind; one deleted and created again under its id is not gone.
fn removed(ops: &[Op], after: &Project) -> BTreeMap<&'static str, BTreeSet<u64>> {
    let objects = Objects::of_ops_in(ops, after);
    let mut out = BTreeMap::new();
    for ((change, kind), ids) in &objects.ids {
        if *change == ObjectChange::Deleted {
            let created = objects.ids.get(&(ObjectChange::Created, *kind));
            let gone: BTreeSet<u64> = ids.iter().filter(|id| created.is_none_or(|c| !c.contains(id))).copied().collect();
            if !gone.is_empty() {
                out.insert(*kind, gone);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
