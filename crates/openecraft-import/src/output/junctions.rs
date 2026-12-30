//! The junctions of the source with the kind and direction their wires give them.

use super::{key, mm, place, At, Writer};
use openecraft_core::geom::P;
use openecraft_core::model::{Junction, JunctionKind, Page, TeeDir, Wire};
use std::collections::{HashMap, HashSet};

pub(super) const DIRECTIONS: [TeeDir; 4] = [TeeDir::Left, TeeDir::Right, TeeDir::Up, TeeDir::Down];

pub(super) fn opposite(d: TeeDir) -> TeeDir {
    match d {
        TeeDir::Left => TeeDir::Right,
        TeeDir::Right => TeeDir::Left,
        TeeDir::Up => TeeDir::Down,
        TeeDir::Down => TeeDir::Up,
    }
}

/// The direction from `q` to `to`, where that is one along an axis.
pub(super) fn direction(q: At, to: At) -> Option<TeeDir> {
    match (to.0 - q.0, to.1 - q.1) {
        (0, 0) => None,
        (x, 0) => Some(if x > 0 { TeeDir::Right } else { TeeDir::Left }),
        (0, y) => Some(if y > 0 { TeeDir::Down } else { TeeDir::Up }),
        _ => None,
    }
}

fn near(a: At, b: At) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

/// `q` is on the wire, a hundredth of a millimetre beside it at most.
pub(super) fn on(q: At, a: P, b: P) -> bool {
    let (a, b) = (key(a), key(b));
    if q.0 < a.0.min(b.0) - 1 || q.0 > a.0.max(b.0) + 1 || q.1 < a.1.min(b.1) - 1 || q.1 > a.1.max(b.1) + 1 {
        return false;
    }
    let [ax, ay, bx, by, x, y] = [a.0, a.1, b.0, b.1, q.0, q.1].map(mm);
    ((bx - ax) * (y - ay) - (by - ay) * (x - ax)).abs() <= 0.011 * (bx - ax).abs().max((by - ay).abs()).max(1.0)
}

impl Writer<'_> {
    pub(super) fn shape_junctions(&mut self) {
        let drawn: Vec<_> = self.src.connections.iter().filter(|c| c.drawn && c.a != c.b).map(|c| (c.a.clone(), c.b.clone())).collect();
        let mut pages_of: HashMap<usize, HashSet<usize>> = HashMap::new();
        if self.src.tees_from_connections {
            for node in &self.pins {
                let page = self.pin_at[node].0;
                pages_of.entry(self.nets.root(node.clone())).or_default().insert(page);
            }
        }
        for number in 0..self.pages.len() {
            if self.pages[number].junctions.is_empty() {
                continue;
            }
            self.split_wires(number);
            let page = &mut self.pages[number];
            follow_wires(page);
            let junctions = std::mem::take(&mut page.junctions);
            page.junctions = junctions.into_iter().filter_map(|j| shaped(j, &page.wires)).collect();
            if self.src.tees_from_connections {
                self.choose_tees(number, &drawn, &pages_of);
            }
        }
    }

    /// Divides the wires a junction lies inside of.
    fn split_wires(&mut self, number: usize) {
        let places: Vec<At> = self.pages[number].junctions.iter().map(|j| key(j.pos)).collect();
        let mut out = Vec::new();
        for wire in std::mem::take(&mut self.pages[number].wires) {
            let source = self.wire_source.get(&wire.id).cloned();
            let mut pieces = vec![wire];
            for &q in &places {
                let mut next = Vec::with_capacity(pieces.len());
                for w in pieces {
                    if !on(q, w.a, w.b) || near(q, key(w.a)) || near(q, key(w.b)) {
                        next.push(w);
                        continue;
                    }
                    let second = Wire { id: self.id(), a: place(q), ..w.clone() };
                    if let Some(source) = &source {
                        self.wire_source.insert(second.id, source.clone());
                    }
                    next.push(Wire { b: place(q), ..w });
                    next.push(second);
                }
                pieces = next;
            }
            out.extend(pieces);
        }
        self.pages[number].wires = out;
    }
}

/// The connection definitions keep their place where their wire was divided: they go to the part that is there.
fn follow_wires(page: &mut Page) {
    let index: HashMap<u64, usize> = page.wires.iter().enumerate().map(|(i, w)| (w.id, i)).collect();
    for def in &mut page.conn_defs {
        let Some(&first) = index.get(&def.line) else { continue };
        let q = key(def.pos);
        let mut part = first;
        while !on(q, page.wires[part].a, page.wires[part].b) {
            // The parts of a wire follow each other.
            if page.wires.get(part + 1).is_none_or(|w| key(w.a) != key(page.wires[part].b)) {
                break;
            }
            part += 1;
        }
        let w = &page.wires[part];
        if !on(q, w.a, w.b) {
            continue;
        }
        let [ax, ay, bx, by, x, y] = [key(w.a).0, key(w.a).1, key(w.b).0, key(w.b).1, q.0, q.1].map(mm);
        let (dx, dy) = (bx - ax, by - ay);
        let square = dx * dx + dy * dy;
        def.line = w.id;
        def.t = if square == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / square).clamp(0.0, 1.0) as f32 };
    }
}

/// `j` as the wires at its place need it: three arms a tee with its stem at the arm without an opposite one, four a
/// crossing, two at a right angle a corner. `None` where only ends meet that need no junction.
fn shaped(j: Junction, wires: &[Wire]) -> Option<Junction> {
    let q = key(j.pos);
    let mut arms = Vec::new();
    let (mut ends_only, mut slanted) = (true, false);
    for w in wires.iter().filter(|w| on(q, w.a, w.b)) {
        let (a, b) = (key(w.a), key(w.b));
        let to = if near(a, q) {
            vec![b]
        } else if near(b, q) {
            vec![a]
        } else {
            ends_only = false;
            vec![a, b]
        };
        for end in to.into_iter().filter(|&end| end != q) {
            match direction(q, end) {
                Some(d) if !arms.contains(&d) => arms.push(d),
                Some(_) => {}
                None => slanted = true,
            }
        }
    }
    let alone = |d: &&TeeDir| !arms.contains(&opposite(**d));
    match arms.len() {
        _ if slanted => Some(j),
        3 => Some(Junction { kind: JunctionKind::Tee, dir: *arms.iter().find(alone)?, variant: 3, ..j }),
        4 => Some(Junction { kind: JunctionKind::Crossing, dir: TeeDir::Up, variant: 2, ..j }),
        2 if arms.iter().all(|d| alone(&d)) => {
            let upright = *arms.iter().find(|d| matches!(d, TeeDir::Up | TeeDir::Down))?;
            Some(Junction { kind: JunctionKind::Corner, dir: upright, variant: if arms.contains(&TeeDir::Left) { 1 } else { 2 }, ..j })
        }
        _ => (!ends_only).then_some(j),
    }
}
