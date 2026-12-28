//! Whether the state of a library item on one side was made from the state on the other side, which it would replace:
//! what a sync and a send do without asking hangs on it (roadmap 3.8). [`standing`] reads only the steps of the
//! histories (the hash before and after each line), never their times.

use super::Side;
use std::collections::BTreeSet;

/// One revision of an item: its line, the state after it and those it was made from.
#[derive(Clone, Debug)]
pub struct Step<'a> {
    pub line: (&'a str, u64),
    pub hash: Option<&'a str>,
    pub prev: Vec<&'a str>,
}

/// The steps of the item `id` of `kind` in the history of `side`.
pub fn steps<'a>(side: &'a Side, kind: &str, id: Option<&String>) -> Vec<Step<'a>> {
    let revisions = id.map(|id| side.history.revisions(kind, id)).unwrap_or_default();
    revisions.iter().map(|r| Step { line: (&r.copy, r.seq), hash: r.hash.as_deref(), prev: r.prev.iter().map(String::as_str).collect() }).collect()
}

/// What the histories say of the new state of an item towards the one it would replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Made from it: nothing is lost.
    Builds,
    /// The replaced side went back to its state from one the other went on to: a decision there.
    Returned,
    /// Neither is shown.
    Uncertain,
}

/// Whose state is replaced, which says how much its history has to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replaced {
    /// A master library's: everybody's, and no undo gives it back.
    Master,
    /// A project's by a sync, which is an undo step. Its own edits taken back do not count, nor does a missing history:
    /// the items a project started with have none.
    Project,
}

/// The states before `state` by `steps`, not looked further back than `end`.
fn before<'a>(steps: &[Step<'a>], state: &str, end: Option<&str>) -> BTreeSet<&'a str> {
    let (mut seen, mut left) = (BTreeSet::new(), sources(steps, state));
    while let Some(at) = left.pop() {
        if seen.insert(at) && Some(at) != end {
            left.extend(sources(steps, at));
        }
    }
    seen
}

fn sources<'a>(steps: &[Step<'a>], state: &str) -> Vec<&'a str> {
    steps.iter().filter(|s| s.hash == Some(state)).flat_map(|s| s.prev.iter().copied().filter(|p| Some(*p) != s.hash)).collect()
}

/// Whether the state `now` of an item was made from the state `there` it would replace, by the revisions `ours` of the side
/// of `now` and `theirs` of the side of `there`. It was, when
///
/// 1. the last revision of `theirs` has its state;
/// 2. every way back from `now` through `ours` leads to `there`, and to none of the states `there` was made from before: an
///    undone sync with an edit after it goes past `there`, although `there` is in the history;
/// 3. no line of `theirs` that `ours` does not know shows a decision for `there` ([`Replaced`]).
pub fn standing(now: &str, there: &str, ours: &[Step], theirs: &[Step], replaced: Replaced) -> Standing {
    let last = theirs.last().map(|s| s.hash == Some(there));
    let decision = match replaced {
        Replaced::Master => master_decided(there, ours, theirs),
        Replaced::Project => project_decided(there, ours, theirs),
    };
    if decision == Some(Standing::Returned) {
        return Standing::Returned;
    }
    let certain = decision.is_none() && last.unwrap_or(replaced == Replaced::Project);
    let way = before(ours, now, Some(there));
    let made_from = before(ours, there, None);
    // A state that came from nowhere (removed and made again) was made from nothing of the other side.
    let from_nowhere = |state: &str| ours.iter().any(|s| s.hash == Some(state) && s.prev.is_empty()) || sources(ours, state).is_empty();
    let mut own = way.iter().copied().filter(|s| *s != there).chain([now]);
    let builds = way.contains(there) && own.all(|s| !made_from.contains(s) && !from_nowhere(s));
    if certain && builds { Standing::Builds } else { Standing::Uncertain }
}

/// None when no revision of the master ever left its state and every line `ours` does not know is a step forward there too.
fn master_decided(there: &str, ours: &[Step], theirs: &[Step]) -> Option<Standing> {
    let known: BTreeSet<(&str, u64)> = ours.iter().map(|s| s.line).collect();
    let mut doubt = theirs.iter().any(|s| s.hash != Some(there) && s.prev.contains(&there));
    for s in theirs.iter().filter(|s| !known.contains(&s.line)) {
        let Some(hash) = s.hash else {
            doubt = true;
            continue;
        };
        for prev in s.prev.iter().filter(|p| **p != hash) {
            match (before(ours, hash, None).contains(prev), before(ours, prev, None).contains(hash)) {
                (true, false) => {}
                (false, true) if hash == there => return Some(Standing::Returned),
                _ => doubt = true,
            }
        }
    }
    doubt.then_some(Standing::Uncertain)
}

/// None when the project never had a state `ours` made from `there`: it would have gone back from it, such as by undoing
/// a sync. A project all of whose lines `ours` knows (sent there) keeps nothing to itself.
fn project_decided(there: &str, ours: &[Step], theirs: &[Step]) -> Option<Standing> {
    let known: BTreeSet<(&str, u64)> = ours.iter().map(|s| s.line).collect();
    if theirs.iter().all(|s| known.contains(&s.line)) {
        return None;
    }
    let made_from = before(ours, there, None);
    let had = before(theirs, there, None).into_iter().chain(theirs.iter().filter(|s| s.prev.contains(&there)).filter_map(|s| s.hash));
    let mut doubt = None;
    for state in had.filter(|s| *s != there && before(ours, s, None).contains(there)) {
        if !made_from.contains(state) {
            return Some(Standing::Returned);
        }
        doubt = Some(Standing::Uncertain);
    }
    doubt
}

/// Whether a project went back from a state of the source (`now` or one before it) and did not come to it again: the user
/// undid a sync, also with edits of their own before or after it. Such an item is never proposed from the source by its
/// date. `ours` are the revisions of the source, `theirs` those of the project, `there` its state. Not when the source went
/// back.
pub fn went_back(now: &str, there: &str, ours: &[Step], theirs: &[Step]) -> bool {
    let mut of_source = before(ours, now, None);
    of_source.insert(now);
    let mut had = before(theirs, there, None);
    had.insert(there);
    // From a state of the source to one the project had before it. Not when the source itself went on from the one to the
    // other. An edit of its own taken back and made again looks the same, and is asked for too.
    let is_back = |from: &str, to: &str| {
        let on_in_source = from != now && of_source.contains(to) && !before(ours, from, None).contains(to);
        of_source.contains(from) && before(theirs, from, None).contains(to) && !on_in_source
    };
    let (mut back, mut on) = (BTreeSet::new(), Vec::new());
    for s in theirs {
        let Some(to) = s.hash.filter(|h| had.contains(h)) else { continue };
        for from in s.prev.iter().copied().filter(|p| *p != to) {
            if is_back(from, to) {
                back.insert(from);
            } else {
                on.push(Step { line: s.line, hash: Some(to), prev: vec![from] });
            }
        }
    }
    let mut came_from = before(&on, there, None);
    came_from.insert(there);
    back.iter().any(|from| !came_from.contains(from))
}

#[cfg(test)]
mod tests;
