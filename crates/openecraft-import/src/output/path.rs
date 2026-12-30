//! The way of a wire past the nets it does not belong to.

use super::{hundredths, mm, At};
use std::collections::{HashMap, HashSet};

/// What a line on a sheet belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Owner {
    /// A wire the source draws: only its own.
    Wire(u64),
    Net(usize),
}

/// The places and lines of a sheet that are taken.
#[derive(Default)]
pub(super) struct Taken {
    pub places: HashMap<At, HashSet<Owner>>,
    pub lines: Vec<(At, At, Owner)>,
}

/// `q` is inside the horizontal or vertical line `a`–`b`.
pub(super) fn inside(q: At, a: At, b: At) -> bool {
    if q == a || q == b {
        return false;
    }
    let between = |v: i64, a: i64, b: i64| a.min(b) < v && v < a.max(b);
    (a.0 == b.0 && b.0 == q.0 && between(q.1, a.1, b.1)) || (a.1 == b.1 && b.1 == q.1 && between(q.0, a.0, b.0))
}

/// The lines touch otherwise than with their ends.
pub(super) fn overlap(a: At, b: At, c: At, d: At) -> bool {
    if inside(a, c, d) || inside(b, c, d) || inside(c, a, b) || inside(d, a, b) {
        return true;
    }
    let share = |a: i64, b: i64, c: i64, d: i64| a.min(b).max(c.min(d)) < a.max(b).min(c.max(d));
    (a.0 == b.0 && b.0 == c.0 && c.0 == d.0 && share(a.1, b.1, c.1, d.1)) || (a.1 == b.1 && b.1 == c.1 && c.1 == d.1 && share(a.0, b.0, c.0, d.0))
}

/// Without doubled places, and without those in the middle of a straight line where `straight`.
pub(super) fn clean(points: impl IntoIterator<Item = At>, straight: bool) -> Vec<At> {
    let mut out: Vec<At> = Vec::new();
    for q in points {
        if out.last() == Some(&q) {
            continue;
        }
        while let ([.., a, b], true) = (out.as_slice(), straight) {
            if !((a.0 == b.0 && b.0 == q.0) || (a.1 == b.1 && b.1 == q.1)) {
                break;
            }
            out.pop();
        }
        out.push(q);
    }
    out
}

impl Taken {
    fn free(&self, q: At, net: Owner) -> bool {
        self.places.get(&q).is_none_or(|of| of.iter().all(|&o| o == net)) && !self.lines.iter().any(|&(a, b, o)| o != net && inside(q, a, b))
    }

    fn line_free(&self, a: At, b: At, net: Owner) -> bool {
        !self.places.iter().any(|(&q, of)| inside(q, a, b) && of.iter().any(|&o| o != net)) && !self.lines.iter().any(|&(c, d, o)| o != net && overlap(a, b, c, d))
    }

    /// The first way from `a` to `b` that touches no other net. No corner is at a place of `avoid`; where that is
    /// given, no part runs along a line of the same net either.
    pub fn way(&self, a: At, b: At, net: Owner, avoid: Option<&HashSet<At>>) -> Option<Vec<At>> {
        let mut ways = Vec::new();
        if a.0 == b.0 || a.1 == b.1 {
            ways.push(vec![a, b]);
        }
        ways.push(vec![a, (a.0, b.1), b]);
        ways.push(vec![a, (b.0, a.1), b]);
        for k in [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0] {
            let half = |a: i64, b: i64| hundredths((mm(a) + mm(b)) / 2.0 + k);
            let (x, y) = (half(a.0, b.0), half(a.1, b.1));
            ways.push(vec![a, (a.0, y), (b.0, y), b]);
            ways.push(vec![a, (x, a.1), (x, b.1), b]);
        }
        ways.into_iter().map(|way| clean(way, true)).find(|way| {
            let corners = &way[1..way.len().max(2) - 1];
            let lines = || way.windows(2).map(|l| (l[0], l[1]));
            if let Some(avoid) = avoid {
                let along = |(a, b)| self.lines.iter().any(|&(c, d, o)| o == net && overlap(a, b, c, d));
                if corners.iter().any(|q| avoid.contains(q)) || lines().any(along) {
                    return false;
                }
            }
            corners.iter().all(|&q| self.free(q, net)) && lines().all(|(a, b)| self.line_free(a, b, net))
        })
    }
}
