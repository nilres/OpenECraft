//! Collecting lines: a thick line at which thin wires with a number end. Only wires of the same number at the same line
//! are joined.
//!
//! A thick line may be a main circuit or a busbar as well. It counts as a collecting line where at least two wires with
//! a number enter it, else it is a wire.

use openecraft_import::union::Groups;
use super::geometry::*;
use super::{place, Content, NEAR};
use crate::file::{Kind, Object, Point};
use openecraft_import::model::LossKind;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// All numbers at one side of a line have the same offset to their wires.
const SAME_OFFSET: f64 = 10.0;

/// The end of a wire at a collecting line.
pub(super) struct Entry {
    pub wire: usize,
    pub at: Point,
    /// Number of the collecting line on the sheet, from 1.
    pub bundle: usize,
    pub number: Number,
}

pub(super) enum Number {
    /// The text that shows it, and the number.
    Known(usize, String),
    Unclear,
    None,
}

/// The number of a wire: `18`, or `18/2` for its second end.
fn number(text: &str) -> Option<&str> {
    let digits = |s: &&str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = text.trim().splitn(2, '/');
    let first = parts.next().filter(digits)?;
    parts.next().is_none_or(|p| digits(&p)).then_some(first)
}

struct Enters {
    wire: usize,
    at: Point,
    line: usize,
    vertical: bool,
    direction: f64,
}

impl Enters {
    /// How far along the wire and across it `p` lies; along is negative behind the line.
    fn offset(&self, p: Point) -> (f64, f64) {
        let (dx, dy) = (p.0 - self.at.0, p.1 - self.at.1);
        if self.vertical { (dy * self.direction, dx) } else { (dx * self.direction, dy) }
    }
}

/// Takes the collecting lines out of `wires`.
pub(super) fn split(objects: &[Object], wires: &mut Vec<usize>, texts: &[usize], dots: &[Point], content: &mut Content) -> Vec<Entry> {
    // The width most wires have; of two as frequent ones that of the first wire.
    let mut widths: Vec<(u8, usize)> = Vec::new();
    for &w in wires.iter() {
        match widths.iter_mut().find(|c| c.0 == objects[w].width) {
            Some(c) => c.1 += 1,
            None => widths.push((objects[w].width, 1)),
        }
    }
    let usual = widths.iter().rev().max_by_key(|c| c.1).map_or(0, |c| u32::from(c.0));
    let (thick, thin): (Vec<usize>, Vec<usize>) = wires.iter().partition(|&&w| usual > 0 && u32::from(objects[w].width) >= 2 * usual);
    if thick.is_empty() {
        return Vec::new();
    }
    let line = |i: usize| objects[i].points.as_slice();
    let ends = |i: usize| [line(i)[0], line(i)[line(i).len() - 1]];
    let mut lines = Groups::new(thick.len());
    for i in 0..thick.len() {
        for j in 0..i {
            if ends(thick[i]).iter().any(|e| on_line(*e, line(thick[j]), NEAR)) || ends(thick[j]).iter().any(|e| on_line(*e, line(thick[i]), NEAR)) {
                lines.join(i, j);
            }
        }
    }
    let mut enters = Vec::new();
    for &wire in &thin {
        let p = line(wire);
        for (at, before) in [(p[0], p[1.min(p.len() - 1)]), (p[p.len() - 1], p[p.len().saturating_sub(2)])] {
            if let Some(k) = thick.iter().position(|&t| on_line(at, line(t), NEAR)) {
                let vertical = (at.0 - before.0).abs() < (at.1 - before.1).abs();
                let ahead = if vertical { before.1 > at.1 } else { before.0 > at.0 };
                enters.push(Enters { wire, at, line: lines.root(k), vertical, direction: if ahead { 1.0 } else { -1.0 } });
            }
        }
    }
    let numbers: Vec<(usize, &str, Point)> = texts.iter().filter(|&&t| objects[t].kind == Kind::Text).filter_map(|&t| Some((t, number(&objects[t].text)?, Area::of(&objects[t].points).middle()))).collect();
    let found = assign(&enters, &numbers, content);

    let mut bundle: BTreeMap<usize, usize> = BTreeMap::new();
    let roots: BTreeSet<usize> = (0..thick.len()).map(|k| lines.root(k)).collect();
    for root in roots {
        let numbered = enters.iter().zip(&found).filter(|(e, n)| e.line == root && matches!(n, Number::Known(..))).count();
        if numbered < 2 {
            continue;
        }
        let parts: Vec<usize> = (0..thick.len()).filter(|&k| lines.root(k) == root).map(|k| thick[k]).collect();
        bundle.insert(root, bundle.len() + 1);
        let touches = parts.iter().flat_map(|&t| line(t)).find(|p| content.component_at(**p).is_some()).copied();
        if let Some(p) = touches.or_else(|| dots.iter().find(|d| parts.iter().any(|&t| on_line(**d, line(t), NEAR))).copied()) {
            content.find(LossKind::Ambiguous, "collecting line that touches a device or a solder point, not joined to it", place(p));
        }
        let crossing = |w: usize| segments(line(w)).any(|(a, b)| parts.iter().any(|&t| segments(line(t)).any(|(c, d)| cross(a, b, c, d))));
        for &w in thin.iter().filter(|&&w| crossing(w)) {
            content.find(LossKind::Note, "wire that crosses a collecting line, not joined to it", place(line(w)[0]));
        }
        wires.retain(|w| !parts.contains(w));
        content.graphics.extend(parts);
    }
    enters.into_iter().zip(found).filter_map(|(e, number)| Some(Entry { wire: e.wire, at: e.at, bundle: *bundle.get(&e.line)?, number })).collect()
}

/// The number of each wire. A number counts only where it is the one text in the window of the wire, and that window the
/// only one it is in: between two wires the place does not say which one is meant.
fn assign(enters: &[Enters], numbers: &[(usize, &str, Point)], content: &Content) -> Vec<Number> {
    let mut sides: BTreeMap<(usize, bool, bool), Vec<usize>> = BTreeMap::new();
    for (i, e) in enters.iter().enumerate() {
        sides.entry((e.line, e.vertical, e.direction > 0.0)).or_default().push(i);
    }
    let mut window: Vec<Vec<usize>> = vec![Vec::new(); enters.len()];
    let mut wires_of: HashMap<usize, usize> = HashMap::new();
    for side in sides.values() {
        let near: Vec<Vec<(usize, f64)>> = side
            .iter()
            .map(|&i| numbers.iter().enumerate().map(|(n, t)| (n, enters[i].offset(t.2))).filter(|(_, o)| (-10.0..=120.0).contains(&o.0) && o.1.abs() <= 60.0).map(|(n, o)| (n, o.1)).collect())
            .collect();
        let same = |offset: i64, across: f64| (across - offset as f64).abs() <= SAME_OFFSET;
        let offsets: BTreeSet<i64> = near.iter().flatten().map(|n| n.1.round_ties_even() as i64).collect();
        let hits = |o: i64| near.iter().filter(|n| n.iter().any(|n| same(o, n.1))).count();
        let Some(best) = offsets.into_iter().rev().max_by_key(|&o| (hits(o), -o.abs())) else { continue };
        for (&i, near) in side.iter().zip(&near) {
            for &(n, _) in near.iter().filter(|n| same(best, n.1)) {
                window[i].push(n);
                *wires_of.entry(n).or_default() += 1;
            }
        }
    }
    // A number in the drawing of a device is a value or a connection point of it.
    let in_device = |n: usize| content.components.iter().any(|c| c.distance(numbers[n].2) <= 1.0);
    window
        .iter()
        .map(|w| match w[..] {
            [] => Number::None,
            [n] if wires_of[&n] == 1 && !in_device(n) => Number::Known(numbers[n].0, numbers[n].1.into()),
            _ => Number::Unclear,
        })
        .collect()
}
