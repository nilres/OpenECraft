//! Tags without a sign, as AutoCAD plans write them: `Q101` stands beside its device on any side, mostly at its left.
//! Each tag goes to one device, those nearest to each other first; what is as near to two is left out.

use crate::page::{holds, union, Page, Rect};
use crate::symbols::{Drawing, Group};
use crate::tags::{between, middle, Block};
use std::collections::{BTreeMap, BTreeSet};

/// Farthest a tag stands from its device.
const REACH: f64 = 15.0;
/// What a tag on another side than the left is counted farther away.
const OTHER_SIDE: f64 = 6.0;
const UNCLEAR: f64 = 1.0;
/// Names of connections stand this close to theirs.
const AT_PIN: f64 = 3.5;
/// The poles of a device: how far apart, and how equal.
const POLES: f64 = 11.0;
const EQUAL: f64 = 0.3;
const SMALL: f64 = 3.5;
/// Parts of a device meet.
const MEET: f64 = 0.05;

fn letters(s: &str) -> &str {
    let s = s.trim_start_matches('-');
    s.trim_end_matches(|c: char| !c.is_ascii_alphabetic()).trim_end_matches(|c: char| c.is_ascii_digit())
}

/// How far the tag is, those at the left before others.
fn cost(tag: Rect, g: Rect) -> f64 {
    let left = tag[0] < g[0] && tag[1] <= g[3] && tag[3] >= g[1];
    between(tag, g) + if left { 0.0 } else { OTHER_SIDE }
}

/// `X1` and `X2`, each at a connection of one symbol, name these.
fn name_connections(blocks: &[Block], g: &Group) -> Vec<usize> {
    let r = g.frame;
    let at = |b: &Block| g.pins.iter().any(|p| crate::tags::from_frame(p.at, b.frame) <= AT_PIN) || between(b.frame, r) <= 0.0;
    let near: Vec<usize> = (0..blocks.len()).filter(|k| at(&blocks[*k])).collect();
    near.iter().copied().filter(|k| near.iter().any(|o| blocks[*o].text != blocks[*k].text && blocks[*o].text.len() == blocks[*k].text.len() && letters(&blocks[*o].text) == letters(&blocks[*k].text))).collect()
}

/// The blocks of the symbols with connections, by the index of the symbol.
pub fn assign(page: &Page, d: &Drawing, groups: &[usize], blocks: &[Block]) -> BTreeMap<usize, usize> {
    let frame = |g: usize| d.groups[g].frame;
    // The frame of a sheet or an area with several devices is none.
    let groups: Vec<usize> = groups.iter().copied().filter(|g| blocks.iter().filter(|b| holds(frame(*g), middle(b.frame), 0.0)).map(|b| &b.text).collect::<BTreeSet<_>>().len() < 2).collect();
    let groups = &groups[..];
    let mut names: Vec<usize> = groups.iter().flat_map(|g| name_connections(blocks, &d.groups[*g])).collect();
    names.sort_unstable();
    // Parts that meet are one device.
    let mut of: Vec<usize> = (0..groups.len()).collect();
    for i in 0..groups.len() {
        for j in 0..i {
            if of[i] != of[j] && between(frame(groups[i]), frame(groups[j])) <= MEET && !crate::terminals::is_circle(page, &d.groups[groups[i]]) && !crate::terminals::is_circle(page, &d.groups[groups[j]]) {
                let (from, to) = (of[i], of[j]);
                of.iter_mut().filter(|o| **o == from).for_each(|o| *o = to);
            }
        }
    }
    let far = |k: usize, device: usize| (0..groups.len()).filter(|i| of[*i] == device).map(|i| cost(blocks[k].frame, frame(groups[i]))).fold(f64::INFINITY, f64::min);
    let mut devices = of.clone();
    devices.sort_unstable();
    devices.dedup();
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for k in (0..blocks.len()).filter(|k| names.binary_search(k).is_err()) {
        pairs.extend(devices.iter().map(|v| (far(k, *v), k, *v)).filter(|p| p.0 <= REACH));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found: BTreeMap<usize, usize> = BTreeMap::new();
    while let Some(&(c, k, v)) = pairs.first() {
        let rival = |p: &&(f64, usize, usize)| p.0 - c < UNCLEAR && (p.2 == v && blocks[p.1].text != blocks[k].text || p.1 == k && p.2 != v && apart(d, groups, &of, p.2, v).is_none());
        if let Some(&(_, other, device)) = pairs.iter().find(rival) {
            // Neither is clear, nor what either could be of.
            pairs.retain(|p| p.1 != k && p.1 != other && p.2 != v && p.2 != device);
            continue;
        }
        found.insert(v, k);
        pairs.retain(|p| p.1 != k && p.2 != v);
    }
    // The other poles of a device stand beside it in a row; the closest first.
    loop {
        let mut near: Vec<(f64, usize, usize)> = devices.iter().filter(|v| !found.contains_key(v)).flat_map(|v| found.iter().filter_map(|(o, k)| Some((apart(d, groups, &of, *o, *v)?, *v, *k))).collect::<Vec<_>>()).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(far, v, k)) = near.first() else { break };
        if near.iter().any(|n| n.1 == v && n.0 - far <= EQUAL && blocks[n.2].text != blocks[k].text) {
            break;
        }
        found.insert(v, k);
    }
    (0..groups.len()).filter_map(|i| Some((groups[i], *found.get(&of[i])?))).collect()
}

/// How far two devices of the same shape stand side by side, as poles are drawn.
fn apart(d: &Drawing, groups: &[usize], of: &[usize], a: usize, b: usize) -> Option<f64> {
    let whole = |v: usize| (0..groups.len()).filter(|i| of[*i] == v).map(|i| d.groups[groups[i]].frame).reduce(union);
    let (r, s) = (whole(a)?, whole(b)?);
    let equal = [1, 3].iter().all(|k| (r[*k] - s[*k]).abs() <= EQUAL) && (r[2] - r[0] - s[2] + s[0]).abs() <= EQUAL;
    // Terminals have a tag each.
    let terminal = r[2] - r[0] <= SMALL && r[3] - r[1] <= SMALL;
    let far = (r[0] - s[0]).abs();
    (equal && !terminal && far <= POLES).then_some(far)
}

#[cfg(test)]
mod tests;
