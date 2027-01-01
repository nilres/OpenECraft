//! The nailboard of a harness with a stored topology (roadmap 2.42): its segments flat on the board in their formboard
//! lengths, each straight on from the branch before, with their protections and fixings, a nail at every node and the pin
//! table of every connector beside its node.
//!
//! The bundle is a tree from the node with the most branches. Every branch has a sector of the board as wide as it has
//! ends, and runs in its middle; what hangs on it stays in the sector, so no two segments cross. A segment that closes a
//! loop is drawn as a dashed line between its nodes.

use super::{dir, nail, table_size, Branch, HEADER, MARGIN, SCALES};
use crate::geom::{p, P};
use crate::harness::topology::Topology;
use crate::harness::{self, Harness, HarnessWire};
use crate::render::{Draw, Ink, VAnchor};
use crate::symbols::Anchor;
use openecraft_i18n::{tr, tr_fmt};

/// Shortest segment on the sheet, mm; a shorter one is drawn with a break mark.
const MIN_SEGMENT: f32 = 14.0;
/// Between the first nodes of two bundles that are not connected, mm on the sheet.
const APART: f32 = 60.0;
/// The sheets tried, A3 to A0 landscape, mm.
const SHEETS: [(f32, f32); 4] = [super::SHEET, (594.0, 420.0), (841.0, 594.0), (1189.0, 841.0)];
/// A line of the list of protections and fixings, mm.
const ROW: f32 = 3.6;
/// Columns of that list.
const COLUMNS: usize = 3;
/// The smallest sheet and scale have at most this share of the segments with a break mark.
const BROKEN: f32 = 0.34;

/// A segment on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub name: String,
    /// Indices of [`Bundle::nodes`], `start` nearer to the first node.
    pub start: usize,
    pub end: usize,
    /// Formboard length, mm.
    pub length: f32,
    pub diameter: f32,
    /// Direction in degrees (0 = right, counter-clockwise on the sheet).
    pub angle: f32,
    /// It closes a loop: its direction and its length are not those on the board.
    pub loops: bool,
    /// Name and the part covered, 0 to 1 from `start`.
    pub protections: Vec<(String, f32, f32)>,
    /// Name and place, 0 to 1 from `start`.
    pub fixings: Vec<(String, f32)>,
}

/// The bundle of a stored topology on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub nodes: Vec<String>,
    /// Those of the tree first, each after the one it hangs on, then those that close a loop.
    pub segments: Vec<Segment>,
    /// The first node of each connected part.
    pub roots: Vec<usize>,
    /// The node of each [`super::Nailboard::branches`]; none: no node has the connector.
    pub at: Vec<Option<usize>>,
    /// The protections and fixings in words.
    pub list: Vec<String>,
}

/// The bundle and its connectors.
pub(super) fn of(h: &Harness, t: &Topology, wires: &[HarnessWire]) -> (Bundle, Vec<Branch>) {
    let n = t.nodes.len();
    let mut ways: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, s) in t.segments.iter().enumerate().filter(|(_, s)| s.start != s.end) {
        ways[s.start].push(i);
        ways[s.end].push(i);
    }
    let far = |s: usize, from: usize| if t.segments[s].start == from { t.segments[s].end } else { t.segments[s].start };
    // The tree: per node the segment and node it hangs on and its distance, in the order of the walk.
    let mut up: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut reach = vec![0.0f32; n];
    let (mut order, mut roots, mut seen) = (Vec::new(), Vec::new(), vec![false; n]);
    while order.len() < n {
        let root = (0..n).filter(|i| !seen[*i]).max_by(|a, b| ways[*a].len().cmp(&ways[*b].len()).then(b.cmp(a))).expect("a node is left");
        seen[root] = true;
        roots.push(root);
        let mut next = order.len();
        order.push(root);
        while let Some(&at) = order.get(next) {
            next += 1;
            for &s in &ways[at] {
                let to = far(s, at);
                if !seen[to] {
                    seen[to] = true;
                    up[to] = Some((s, at));
                    reach[to] = reach[at] + t.segments[s].length;
                    order.push(to);
                }
            }
        }
    }
    let up = &up;
    let below = |at: usize| order.iter().copied().filter(move |&x| up[x].is_some_and(|(_, a)| a == at));
    let mut ends = vec![0usize; n];
    for &at in order.iter().rev() {
        ends[at] = ends[at].max(1);
        if let Some((_, a)) = up[at] {
            ends[a] += ends[at];
        }
    }
    // The sector of each node: from, to in degrees.
    let mut sector = vec![(0.0f32, 0.0f32); n];
    let share = |width: f32, whole: usize, part: usize| width * part as f32 / whole.max(1) as f32;
    for &at in &order {
        if up[at].is_none() {
            // The first branch to the left, as the star has it.
            let first = below(at).next().map_or(0.0, |b| share(360.0, ends[at], ends[b]));
            sector[at] = (180.0 - first / 2.0, 540.0 - first / 2.0);
        }
        let (mut from, to) = sector[at];
        let width = to - from;
        for b in below(at) {
            let w = share(width, ends[at], ends[b]);
            // Over half a turn what hangs on it could come back to its own line.
            let (middle, half) = (from + w / 2.0, w.min(180.0) / 2.0);
            sector[b] = (middle - half, middle + half);
            from += w;
        }
    }
    let angle = |at: usize| (sector[at].0 + sector[at].1) / 2.0 % 360.0;
    let segment = |s: usize, start: usize, end: usize, loops: bool| {
        let seg = &t.segments[s];
        let turned = seg.start != start;
        let place = |v: f32| if turned { 1.0 - v.clamp(0.0, 1.0) } else { v.clamp(0.0, 1.0) };
        let covers = |p: &&harness::Protection| t.covered(&p.segment).contains(&s);
        Segment {
            name: seg.name.clone(),
            start,
            end,
            length: seg.length,
            diameter: seg.diameter,
            angle: if loops { 0.0 } else { angle(end) },
            loops,
            protections: h.protections.iter().filter(covers).map(|p| (p.name.clone(), place(p.start).min(place(p.end)), place(p.start).max(place(p.end)))).collect(),
            fixings: h.fixings.iter().filter(|f| t.segment_index(&f.segment) == Some(s)).map(|f| (f.name.clone(), place(f.location))).collect(),
        }
    };
    let mut segments: Vec<Segment> = order.iter().filter_map(|&at| up[at].map(|(s, a)| segment(s, a, at, false))).collect();
    let tree: Vec<usize> = up.iter().flatten().map(|(s, _)| *s).collect();
    segments.extend((0..t.segments.len()).filter(|s| !tree.contains(s) && t.segments[*s].start != t.segments[*s].end).map(|s| segment(s, t.segments[s].start, t.segments[s].end, true)));

    let mut branches = super::connectors(wires);
    let at: Vec<Option<usize>> = branches.iter().map(|b| t.node_of(&b.device)).collect();
    for (b, at) in branches.iter_mut().zip(&at) {
        match at {
            Some(at) => {
                b.length = reach[*at];
                b.assumed = false;
                // Of a connector in the middle of the bundle: across it.
                b.angle = (angle(*at) + if up[*at].is_some() && below(*at).next().is_some() { 90.0 } else { 0.0 }) % 360.0;
            }
            None => b.assumed = true,
        }
    }
    let mut list: Vec<String> = Vec::new();
    let with_part = |text: String, part: &str| if part.is_empty() { text } else { format!("{text}, {part}") };
    for p in &h.protections {
        let share = (p.end.clamp(0.0, 1.0) - p.start.clamp(0.0, 1.0)).abs();
        let mm: f32 = t.covered(&p.segment).iter().map(|&s| t.segments[s].length * share).sum();
        list.push(with_part(format!("{}: {} {mm:.0} mm", p.name, p.kind.title()), &p.part));
    }
    list.extend(h.fixings.iter().map(|f| with_part(format!("{}: {}", f.name, f.kind.title()), &f.part)));
    (Bundle { nodes: t.nodes.iter().map(|n| n.name.clone()).collect(), segments, roots, at, list }, branches)
}

/// Where everything is at scale `1 : n`, the first node at the origin.
struct Placed {
    nodes: Vec<P>,
    /// The top left corner of the table of each branch, and where it belongs.
    tables: Vec<(P, P)>,
    lo: P,
    hi: P,
}

fn drawn(s: &Segment, n: f32) -> f32 {
    (s.length / n).max(MIN_SEGMENT)
}

/// Whether the line from `a` to `b` passes the rectangle from `lo` to `hi`.
fn crosses(a: P, b: P, lo: P, hi: P) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (from, d, lo, hi) in [(a.x, b.x - a.x, lo.x, hi.x), (a.y, b.y - a.y, lo.y, hi.y)] {
        if d.abs() < 1e-6 {
            if from < lo || from > hi {
                return false;
            }
        } else {
            let (u, v) = ((lo - from) / d, (hi - from) / d);
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
        }
    }
    t0 <= t1
}

fn place(bundle: &Bundle, branches: &[Branch], n: f32) -> Placed {
    let mut nodes = vec![p(0.0, 0.0); bundle.nodes.len()];
    let mut lines: Vec<(P, P)> = Vec::new();
    let mut low = 0.0f32;
    for (k, &root) in bundle.roots.iter().enumerate() {
        // The parts that are not connected below each other.
        let mut own = vec![root];
        nodes[root] = p(0.0, 0.0);
        for s in bundle.segments.iter().filter(|s| !s.loops) {
            if own.contains(&s.start) {
                let d = dir(s.angle);
                nodes[s.end] = p(nodes[s.start].x + d.x * drawn(s, n), nodes[s.start].y + d.y * drawn(s, n));
                own.push(s.end);
            }
        }
        if k > 0 {
            let top = own.iter().map(|i| nodes[*i].y).fold(f32::MAX, f32::min);
            own.iter().for_each(|i| nodes[*i].y += low + APART - top);
        }
        low = own.iter().map(|i| nodes[*i].y).fold(low, f32::max);
    }
    lines.extend(bundle.segments.iter().map(|s| (nodes[s.start], nodes[s.end])));
    let mut taken: Vec<(P, P)> = Vec::new();
    let tables = branches
        .iter()
        .zip(&bundle.at)
        .map(|(b, at)| {
            let (w, h) = table_size(b);
            // A connector without a node stands below the bundle.
            let node = at.map_or(p(0.0, low + APART / 2.0), |i| nodes[i]);
            let free = |t: P| {
                let (lo, hi) = (p(t.x - 1.0, t.y - 1.0), p(t.x + w + 1.0, t.y + h + 1.0));
                !taken.iter().any(|(a, b)| lo.x < b.x && a.x < hi.x && lo.y < b.y && a.y < hi.y) && !lines.iter().any(|(a, b)| crosses(*a, *b, lo, hi))
            };
            let table = |turn: f32, out: f32| {
                let d = dir(b.angle + turn);
                let e = p(node.x + d.x * out, node.y + d.y * out);
                // The side of the table that faces the node.
                p(e.x - w / 2.0 + d.x * (w / 2.0), e.y - h / 2.0 + d.y * (h / 2.0))
            };
            let tried = (0..120).flat_map(|k| [0.0, 180.0, 45.0, -45.0, 90.0, -90.0].map(|turn| table(turn, 4.0 + 5.0 * k as f32)));
            let t = tried.clone().find(|t| free(*t)).unwrap_or_else(|| table(0.0, 4.0));
            taken.push((t, p(t.x + w, t.y + h)));
            (t, node)
        })
        .collect::<Vec<_>>();
    let corners = nodes.iter().map(|q| (*q, *q)).chain(taken.iter().copied());
    let (mut lo, mut hi) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
    for (a, b) in corners {
        lo = p(lo.x.min(a.x - 3.0), lo.y.min(a.y - 3.0));
        hi = p(hi.x.max(b.x + 3.0), hi.y.max(b.y + 3.0));
    }
    Placed { nodes, tables, lo, hi }
}

fn list_height(bundle: &Bundle) -> f32 {
    if bundle.list.is_empty() { 0.0 } else { ROW * bundle.list.len().div_ceil(COLUMNS) as f32 + 3.0 }
}

/// The sheet and the scale (1 : n): the smallest sheet on which the board fits with few segments not to scale.
pub(super) fn sheet(bundle: &Bundle, branches: &[Branch]) -> ((f32, f32), f32) {
    let laid = SCALES.map(|n| (n, place(bundle, branches, n)));
    let list = list_height(bundle);
    let tree: Vec<&Segment> = bundle.segments.iter().filter(|s| !s.loops).collect();
    let fits = |(w, h): (f32, f32), pl: &Placed| pl.hi.x - pl.lo.x <= w - 2.0 * MARGIN && pl.hi.y - pl.lo.y <= h - 2.0 * MARGIN - HEADER - list;
    let broken = |n: f32| tree.iter().filter(|s| s.length / n < MIN_SEGMENT).count() as f32 / tree.len().max(1) as f32;
    let best = |most: f32| SHEETS.into_iter().find_map(|s| laid.iter().find(|(n, pl)| fits(s, pl) && broken(*n) <= most).map(|(n, _)| (s, *n)));
    best(BROKEN).or_else(|| best(1.0)).unwrap_or((SHEETS[SHEETS.len() - 1], SCALES[SCALES.len() - 1]))
}

/// Draws the bundle with its tables below the header of the sheet.
pub(super) fn draw(d: &mut dyn Draw, bundle: &Bundle, branches: &[Branch], (w, h): (f32, f32), n: f32) {
    let pl = place(bundle, branches, n);
    let list = list_height(bundle);
    let (fw, fh) = (w - 2.0 * MARGIN, h - 2.0 * MARGIN - HEADER - list);
    let off = p(MARGIN + (fw - (pl.hi.x - pl.lo.x)) / 2.0 - pl.lo.x, MARGIN + HEADER + (fh - (pl.hi.y - pl.lo.y)) / 2.0 - pl.lo.y);
    let on = |q: P| p(q.x + off.x, q.y + off.y);
    for s in &bundle.segments {
        let (a, b) = (on(pl.nodes[s.start]), on(pl.nodes[s.end]));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let long = dx.hypot(dy).max(1e-3);
        let along = p(dx / long, dy / long);
        let across = p(-along.y, along.x);
        let at = |t: f32, side: f32| p(a.x + dx * t + across.x * side, a.y + dy * t + across.y * side);
        let half = (s.diameter / n).max(1.0) / 2.0;
        if s.loops {
            d.line(a, b, 0.35, Ink::Wire, true);
        } else {
            for side in [half, -half] {
                d.line(at(0.0, side), at(1.0, side), 0.35, Ink::Wire, false);
            }
            if s.length / n < MIN_SEGMENT {
                for k in [-0.8, 0.8] {
                    let t = 0.5 + k / long;
                    d.line(at(t - 1.0 / long, half + 1.5), at(t + 1.0 / long, -half - 1.5), 0.3, Ink::Line, false);
                }
            }
        }
        for (k, (name, from, to)) in s.protections.iter().enumerate() {
            let o = half + 0.8 * (k + 1) as f32;
            for side in [o, -o] {
                d.line(at(*from, side), at(*to, side), 0.25, Ink::Line, false);
            }
            d.line(at(*from, o), at(*from, -o), 0.25, Ink::Line, false);
            d.line(at(*to, o), at(*to, -o), 0.25, Ink::Line, false);
            d.text(at((from + to) / 2.0, -(half + 3.0 + 2.2 * k as f32 + 0.8 * s.protections.len() as f32)), name, 1.8, Anchor::Center, VAnchor::Middle, Ink::Text);
        }
        for (name, t) in &s.fixings {
            d.line(at(*t, half + 1.5), at(*t, -half - 1.5), 0.7, Ink::Line, false);
            d.text(at(*t, half + 3.0), name, 1.8, Anchor::Center, VAnchor::Middle, Ink::Text);
        }
        let side = half + 3.0 + 0.8 * s.protections.len() as f32 + if s.fixings.is_empty() { 0.0 } else { 2.2 };
        let (length, ink) = if s.length > 0.0 { (format!("{} {:.0} mm", s.name, s.length), Ink::Text) } else { (format!("{} ?", s.name), Ink::Error) };
        d.text(at(0.5, side), &length, 2.2, Anchor::Center, VAnchor::Middle, ink);
        d.text(at(0.5, side + 2.6), &format!("Ø {:.1}", s.diameter), 1.8, Anchor::Center, VAnchor::Middle, Ink::Text);
    }
    for (b, (t, node)) in branches.iter().zip(&pl.tables) {
        let (tw, th) = table_size(b);
        let (t, node) = (on(*t), on(*node));
        let near = p(node.x.clamp(t.x, t.x + tw), node.y.clamp(t.y, t.y + th));
        d.line(node, near, 0.18, Ink::Line, true);
        super::draw_table(d, b, t);
    }
    for q in &pl.nodes {
        nail(d, on(*q));
    }
    let top = h - MARGIN - list + 3.0;
    let rows = bundle.list.len().div_ceil(COLUMNS).max(1);
    for (i, text) in bundle.list.iter().enumerate() {
        d.text(p(MARGIN + (i / rows) as f32 * fw / COLUMNS as f32, top + ROW * (i % rows) as f32), text, 2.0, Anchor::Left, VAnchor::Middle, Ink::Text);
    }
}

/// What the board does not show as it is.
pub(super) fn notes(bundle: &Bundle, branches: &[Branch], n: f32) -> Vec<String> {
    let mut out = Vec::new();
    if bundle.segments.iter().any(|s| !s.loops && s.length / n < MIN_SEGMENT) {
        out.push(tr("// branch not to scale").to_string());
    }
    if bundle.segments.iter().any(|s| s.loops) {
        out.push(tr("- - closes a loop, not to scale").to_string());
    }
    let without: Vec<&str> = branches.iter().zip(&bundle.at).filter(|(_, at)| at.is_none()).map(|(b, _)| b.device.as_str()).collect();
    if !without.is_empty() {
        out.push(tr_fmt!("Without a node: {}", without.join(", ")));
    }
    out
}

#[cfg(test)]
pub(super) use tests::clear;

#[cfg(test)]
mod tests;
