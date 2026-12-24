//! The search of the routing networks (roadmap 2.27): the shortest ways through a graph, for the
//! ducts and paths of an enclosure ([`crate::panel::network`]) and for the plant network
//! (`openecraft_core::field`). It holds no network: the caller gives the edges of a node, which leaves
//! out what is closed or not admitted, and says which of two equal ways is taken.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The length of a way, as it is added up and compared. Lengths are not negative.
pub trait Length: Copy {
    type Key: Ord;
    /// Of a node no way leads to.
    const UNREACHED: Self;
    fn plus(self, step: Self) -> Self;
    /// What decides between two ways.
    fn key(self) -> Self::Key;
}

/// Whole numbers (micrometres): ways of the same length are equal in whatever order they are added up.
impl Length for u64 {
    type Key = u64;
    const UNREACHED: u64 = u64::MAX;

    fn plus(self, step: u64) -> u64 {
        self.saturating_add(step)
    }

    fn key(self) -> u64 {
        self
    }
}

/// An edge to the node `to`, with what the caller knows it by.
#[derive(Clone, Copy, Debug)]
pub struct Edge<L, E> {
    pub to: usize,
    pub length: L,
    pub by: E,
}

/// The shortest ways from the start: the length to each node, and the node and edge before it
/// (none at the start and where no way leads).
#[derive(Debug)]
pub struct Reached<L, E> {
    pub length: Vec<L>,
    pub before: Vec<Option<(usize, E)>>,
}

/// The shortest ways (Dijkstra) from the `seeds`, each with the length it starts with, over the
/// `edges` of each of `nodes` nodes, up to the node `stop` or to all. Where two ways to a node are
/// equally long, `ahead(new, old)` tells whether the edge found later takes the place of the one
/// found first.
pub fn reach<L: Length, E: Copy, I: Iterator<Item = Edge<L, E>>>(nodes: usize, seeds: &[(usize, L)], stop: Option<usize>, edges: impl Fn(usize) -> I, ahead: impl Fn(E, E) -> bool) -> Reached<L, E> {
    let mut r = Reached { length: vec![L::UNREACHED; nodes], before: vec![None; nodes] };
    let mut done = vec![false; nodes];
    let mut queue = BinaryHeap::new();
    for &(node, length) in seeds {
        r.length[node] = length;
        queue.push(Reverse((length.key(), node)));
    }
    while let Some(Reverse((_, node))) = queue.pop() {
        if stop == Some(node) {
            break;
        }
        if std::mem::replace(&mut done[node], true) {
            continue;
        }
        for e in edges(node) {
            let length = r.length[node].plus(e.length);
            let (new, old) = (length.key(), r.length[e.to].key());
            if new < old {
                (r.length[e.to], r.before[e.to]) = (length, Some((node, e.by)));
                queue.push(Reverse((new, e.to)));
            } else if new == old && !done[e.to] && r.before[e.to].is_some_and(|(_, by)| ahead(e.by, by)) {
                r.before[e.to] = Some((node, e.by));
            }
        }
    }
    r
}

#[cfg(test)]
mod tests;
