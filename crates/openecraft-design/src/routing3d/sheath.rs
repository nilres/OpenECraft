//! Where the sheath of a stripped cable ends ([`crate::model::routing3d::RouteControl::strip`]):
//! its cores run on the way the cable comes.

use super::grid::Space;
use super::manual::Hand;
use super::{Job, RoutedItem};
use crate::parts::vec3::{dist, norm, sub, V3};
use std::collections::{BTreeMap, BTreeSet};

/// The direction (a unit vector) the cable runs in where its sheath ends at its end `end`,
/// without the short piece from the cells of the automatic routing to that point.
pub(super) fn direction(space: &Space, cable: &RoutedItem, end: usize) -> Option<V3> {
    let mut points: Vec<V3> = cable.points.clone();
    if end == 0 {
        points.reverse();
    }
    let at = points.pop()?;
    let cell = |q: V3| points.len() > 1 && (0..3).all(|k| (q[k] - at[k]).abs() <= space.cell / 2.0 + 0.1) && space.is_centre(q);
    let to = points.last().copied().filter(|q| cell(*q)).unwrap_or(at);
    let before = points.iter().rev().find(|q| dist(**q, to) > 1.0)?;
    Some(norm(sub(to, *before)))
}

/// `order` (indices of `jobs`, [`super::manual::order`]) with each cable before its cores: what is
/// laid by hand first, as far as it waits for no cable the automatic routing lays, then the
/// cables of the cores laid by hand with those cores, then the others.
pub(super) fn cables_first(jobs: &[Job], order: &[usize], hands: &BTreeMap<String, Hand>) -> Vec<usize> {
    if jobs.iter().all(|j| j.core.is_none()) {
        return order.to_vec();
    }
    let at: BTreeMap<&str, usize> = jobs.iter().enumerate().map(|(i, j)| (j.key.as_str(), i)).collect();
    let by_hand: BTreeSet<&str> = super::manual::by_hand(hands).map(|(k, _)| k.as_str()).collect();
    let mine = |i: usize| by_hand.contains(jobs[i].key.as_str());
    let before = |i: usize| {
        let leader = hands.get(&jobs[i].key).and_then(|h| h.leader.as_deref());
        [leader, jobs[i].core.as_ref().map(|c| c.cable.as_str())].into_iter().flatten().filter_map(|k| at.get(k).copied())
    };
    // A route with all it waits for, the farthest first.
    let with_those_before = |i: usize| {
        let mut waits = vec![i];
        let mut n = 0;
        while n < waits.len() {
            let more: Vec<usize> = before(waits[n]).filter(|k| !waits.contains(k)).collect();
            waits.extend(more);
            n += 1;
        }
        waits.reverse();
        waits
    };
    let (first, rest): (Vec<Vec<usize>>, Vec<Vec<usize>>) = order.iter().map(|&i| with_those_before(i)).partition(|w| w.iter().all(|&k| mine(k)));
    let mut seen = BTreeSet::new();
    first.into_iter().chain(rest).flatten().filter(|&k| seen.insert(k)).collect()
}

#[cfg(test)]
mod tests;
