//! The lines of a page as they are drawn. The program draws no line between two points that face each other, the
//! corners, tees and crossings are symbols, and only some lines are drawn as such.

use crate::graphics::Point;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const TOLERANCE: f64 = 0.02;
/// A place in hundredths of a millimetre.
type Key = (i64, i64);

fn key(p: Point) -> Key {
    ((p.0 * 100.0).round_ties_even() as i64, (p.1 * 100.0).round_ties_even() as i64)
}

#[derive(Default)]
pub struct Wiring {
    pins: Vec<(Key, u8)>,
    next: BTreeMap<Key, BTreeSet<Key>>,
    /// Places a way may lead through.
    open: BTreeSet<Key>,
    at: BTreeMap<Key, Point>,
}

impl Wiring {
    fn edge(&mut self, a: Key, b: Key) {
        self.next.entry(a).or_default().insert(b);
        self.next.entry(b).or_default().insert(a);
    }

    pub(super) fn pin(&mut self, p: Point, direction: u8) {
        let k = key(p);
        self.at.insert(k, p);
        if direction != 0 {
            self.pins.push((k, direction));
        }
    }

    /// A corner, tee or crossing: all of its points are joined.
    pub(super) fn connector(&mut self, points: &[(Point, u8)]) {
        for &(p, direction) in points {
            self.pin(p, direction);
            self.open.insert(key(p));
        }
        for (i, a) in points.iter().enumerate() {
            for b in points.iter().skip(i + 1).filter(|b| key(b.0) != key(a.0)) {
                self.edge(key(a.0), key(b.0));
            }
        }
    }

    pub(super) fn line(&mut self, points: &[Point]) {
        for &p in points {
            self.at.insert(key(p), p);
        }
        for w in points.windows(2) {
            self.edge(key(w[0]), key(w[1]));
        }
        self.open.extend(points.iter().skip(1).take(points.len().saturating_sub(2)).map(|&p| key(p)));
    }

    /// Joins each point with the next one in its direction that faces it.
    pub(super) fn finish(&mut self) {
        let mut edges = Vec::new();
        for &(k, direction) in &self.pins {
            let (dx, dy, facing) = match direction {
                1 => (0.0, -1.0, 4),
                2 => (1.0, 0.0, 8),
                4 => (0.0, 1.0, 1),
                _ => (-1.0, 0.0, 2),
            };
            let p = self.at[&k];
            let mut best: Option<(f64, Key)> = None;
            for &(other, _) in self.pins.iter().filter(|(o, d)| *d == facing && *o != k) {
                let q = self.at[&other];
                let (along, across) = if dx != 0.0 { ((q.0 - p.0) * dx, q.1 - p.1) } else { ((q.1 - p.1) * dy, q.0 - p.0) };
                if across.abs() <= TOLERANCE && along > TOLERANCE && best.is_none_or(|b| along < b.0) {
                    best = Some((along, other));
                }
            }
            edges.extend(best.map(|(_, other)| (k, other)));
        }
        for (a, b) in edges {
            self.edge(a, b);
        }
    }

    /// The lines between two places.
    pub(super) fn edges(&self) -> Vec<(Point, Point)> {
        self.next.iter().flat_map(|(a, to)| to.range((std::ops::Bound::Excluded(*a), std::ops::Bound::Unbounded)).map(|b| (self.at[a], self.at[b]))).collect()
    }

    /// The shortest drawn way from one point to another, past connectors and drawn lines only.
    pub fn way(&self, a: Point, b: Point) -> Option<Vec<Point>> {
        let (from, to) = (key(a), key(b));
        if from == to {
            return Some(vec![a]);
        }
        let mut before = BTreeMap::from([(from, from)]);
        let mut open = VecDeque::from([from]);
        while let Some(k) = open.pop_front() {
            if k == to {
                let mut way = vec![self.at[&k]];
                let mut k = k;
                while k != from {
                    k = before[&k];
                    way.push(self.at.get(&k).copied().unwrap_or(a));
                }
                way.reverse();
                return Some(way);
            }
            if k != from && !self.open.contains(&k) {
                continue;
            }
            for &n in self.next.get(&k).into_iter().flatten() {
                before.entry(n).or_insert_with(|| {
                    open.push_back(n);
                    k
                });
            }
        }
        None
    }
}

/// The way with horizontal and vertical lines only: the short slanted line of a corner symbol becomes a corner where
/// the lines beside it meet.
pub fn right_angled(way: &[Point]) -> Vec<Point> {
    let vertical = |a: Point, b: Point| (a.0 - b.0).abs() <= TOLERANCE;
    let level = |a: Point, b: Point| (a.1 - b.1).abs() <= TOLERANCE;
    let mut p: Vec<Point> = Vec::new();
    for &q in way {
        if p.last().is_none_or(|l| (l.0 - q.0).hypot(l.1 - q.1) > TOLERANCE) {
            p.push(q);
        }
    }
    if p.len() < 2 {
        return p;
    }
    let mut q = vec![p[0]];
    for i in 1..p.len() {
        let (a, b) = (q[q.len() - 1], p[i]);
        if !(vertical(a, b) || level(a, b)) {
            let down_then_across = match (q.len().checked_sub(2), p.get(i + 1)) {
                (Some(before), _) => vertical(q[before], a),
                (None, Some(&after)) => !vertical(b, after),
                (None, None) => true,
            };
            q.push(if down_then_across { (a.0, b.1) } else { (b.0, a.1) });
        }
        q.push(b);
    }
    let mut out = vec![q[0]];
    for w in q.windows(3) {
        if !(vertical(w[0], w[1]) && vertical(w[1], w[2]) || level(w[0], w[1]) && level(w[1], w[2])) {
            out.push(w[1]);
        }
    }
    out.push(q[q.len() - 1]);
    out
}
