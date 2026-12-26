//! Prevent errors (F15.2): a kind of message the check scheme the project uses sets to
//! [`CheckType::Prevent`] refuses an edit that makes such a message. [`prevented`] is the guard
//! at the commit points beside `protection::refused` (`Plugins::run_txn`, `Session::commit`);
//! a refused step is never written, so undo stays as it was.

use crate::host::{is_failure, run_checks};
use crate::Check;
use openecraft_core::analysis::QueryDb;
use openecraft_core::error_kind::{coded, ErrorKind};
use openecraft_core::issue::Issue;
use openecraft_core::model::checks::CheckType;
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// The checks of `checks` with a kind of message set to prevent errors in the scheme `prj` uses; none when it sets none.
pub fn guarding<'a>(checks: impl IntoIterator<Item = &'a Check>, prj: &Project) -> Vec<&'a Check> {
    match prj.checks().scheme {
        Some(scheme) if scheme.types.values().any(|t| *t == CheckType::Prevent) => checks.into_iter().filter(|c| scheme.prevents(&c.name)).collect(),
        _ => Vec::new(),
    }
}

/// Why the step from `before` to `after` is refused: it makes a message of a kind set to prevent errors that `before`
/// did not have, named with its page, device tag and position (error kind `conflict`). Messages already there and
/// accepted ones block nothing, nor does a step that changes the check settings themselves.
pub fn prevented<'a>(checks: impl IntoIterator<Item = &'a Check>, before: &Project, after: &Project) -> Option<String> {
    let checks = guarding(checks, after);
    if checks.is_empty() || before.check_settings != after.check_settings || before.checks().scheme != after.checks().scheme {
        return None;
    }
    // shortcut: both projects run the guarding checks whole; ask the queries of 2.4 for what changed when an edit gets slow.
    // The 3D routing is not searched (the slowest part of an analysis): both sides take the same empty one, so it makes no new message.
    let found = |prj: &Project| -> Vec<Issue> {
        let an = QueryDb::default().analyse_kept(prj, &openecraft_core::routing3d::Routing::default());
        let settings = prj.checks();
        let issues = run_checks(checks.iter().copied(), prj, &an);
        issues.into_iter().filter(|i| !i.accepted && !is_failure(i) && settings.check_type(&i.code()) == CheckType::Prevent).collect()
    };
    let new = found(after);
    if new.is_empty() {
        return None;
    }
    let old: BTreeSet<String> = found(before).iter().map(Issue::finding_key).collect();
    let issue = new.into_iter().find(|i| !old.contains(&i.finding_key()))?;
    Some(coded(ErrorKind::Conflict, notice(after, &issue)))
}

/// The refusal of `issue`: its page, the tag of its device and its position where its target has them (one sentence each,
/// so that the translations agree).
fn notice(prj: &Project, issue: &Issue) -> String {
    let message = issue.message();
    let Some((page, symbol)) = issue.target.and_then(|(pg, id)| prj.pages.get(pg).map(|page| (page, page.symbols.iter().find(|s| s.id == id)))) else {
        return tr_fmt!("Refused: the check scheme prevents this error: {}", message);
    };
    let Some(s) = symbol else {
        return tr_fmt!("Refused: the check scheme prevents this error on page {}: {}", page.name, message);
    };
    let (x, y) = (format!("{:.1}", s.pos.x), format!("{:.1}", s.pos.y));
    let tag = s.device.id().and_then(|d| prj.names.tag_of(d)).map_or_else(|| s.tag.clone(), |t| t.to_string());
    match Some(tag).filter(|t| !t.is_empty()) {
        Some(tag) => tr_fmt!("Refused: the check scheme prevents this error of {} on page {} at {}, {}: {}", tag, page.name, x, y, message),
        None => tr_fmt!("Refused: the check scheme prevents this error on page {} at {}, {}: {}", page.name, x, y, message),
    }
}

#[cfg(test)]
mod tests;
