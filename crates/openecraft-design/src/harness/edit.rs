//! Edits of a stored topology that touch more than one of its objects: a segment split at a point, and two segments joined
//! at the node between them. What is on the segments (protections, fixings) and the routing rules that name them stay where
//! they are along the bundle.

use super::topology::{point_at, polyline_length, Topology};
use super::{space, Wired};
use crate::model::harness::{Node, Place, Segment};
use crate::model::routing3d::RouteStep;
use crate::model::Project;
use openecraft_i18n::tr_fmt;
use openecraft_parts::vec3::{dist, sub, V3};

/// A part of a segment shorter than this (mm) is none.
const SHORTEST: f32 = 1.0;

/// A name `prefix` with the first number free among `taken`.
pub fn free_name<'a>(prefix: &str, taken: impl Iterator<Item = &'a str>) -> String {
    let taken: std::collections::HashSet<&str> = taken.collect();
    (1..).map(|n| format!("{prefix}{n}")).find(|n| !taken.contains(n.as_str())).unwrap_or_default()
}

/// The harness (index) with its topology as it stands in the layout, and where its coordinates start there.
fn laid(prj: &Project, an: &dyn Wired, tag: &str) -> Option<(usize, std::sync::Arc<Topology>, V3)> {
    let at = prj.harnesses.iter().position(|h| h.tag == tag && !h.nodes.is_empty())?;
    let h = &prj.harnesses[at];
    Some((at, an.harness_topology(prj, h), space::origin(&prj.layout, h)))
}

/// Where the curve `points` is cut at the fraction `at` of its length: the inner points of both parts and the point between.
fn cut(points: &[V3], at: f32) -> (Vec<V3>, V3, Vec<V3>) {
    let middle = point_at(points, at);
    let (total, mut run) = (polyline_length(points), 0.0);
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for (k, w) in points.windows(2).enumerate() {
        run += dist(w[0], w[1]);
        // The last point is the node at the end.
        if k + 2 < points.len() && dist(w[1], middle) > 0.01 {
            if run < at * total { before.push(w[1]) } else { after.push(w[1]) }
        }
    }
    (before, middle, after)
}

/// Splits the segment `name` of the harness `tag` at the fraction `at` of its length: a node is put there, the part before
/// it stays the segment, the part after it is a new one. Gives the names of the node and the new segment.
pub fn split(prj: &mut Project, an: &dyn Wired, tag: &str, name: &str, at: f32) -> Result<(String, String), String> {
    let gone = || tr_fmt!("No segment {}", name);
    let (hi, t, origin) = laid(prj, an, tag).ok_or_else(gone)?;
    let drawn = t.segments.iter().find(|s| s.name == name).ok_or_else(gone)?;
    let si = prj.harnesses[hi].segments.iter().position(|s| s.name == name).ok_or_else(gone)?;
    let at = if at.is_finite() { at.clamp(0.0, 1.0) } else { 0.5 };
    if drawn.physical * at.min(1.0 - at) < SHORTEST {
        return Err(tr_fmt!("The segment {} has no length to split there", name));
    }
    let (before, middle, after) = cut(&drawn.points, at);
    let own = |q: V3| sub(q, origin);
    let (node_id, segment_id) = (prj.new_id(), prj.new_id());
    let on = |p: &Place, s: &Segment| *p == Place::Id(s.id) || p.find([(s.id, s.name.as_str())].into_iter()).is_some();
    let old = prj.harnesses[hi].segments[si].clone();
    // A protection over the node goes on behind it as one of its own.
    let beyond = prj.harnesses[hi].protections.iter().filter(|p| on(&p.segment, &old) && p.start.min(p.end) < at && p.start.max(p.end) > at).count();
    let mut ids: Vec<u64> = (0..beyond).map(|_| prj.new_id()).collect();
    let h = &mut prj.harnesses[hi];
    let node = free_name("N", h.nodes.iter().map(|n| n.name.as_str()));
    let segment = free_name("S", h.segments.iter().map(|s| s.name.as_str()));
    h.nodes.push(Node { id: node_id, name: node.clone(), pos: own(middle), ..Default::default() });
    let new = Segment { id: segment_id, name: segment.clone(), start: Place::Id(node_id), end: old.end.clone(), closed: old.closed, points: after.into_iter().map(own).collect(), length: old.length * (1.0 - at) };
    let first = &mut h.segments[si];
    (first.end, first.points, first.length) = (Place::Id(node_id), before.into_iter().map(own).collect(), old.length * at);
    h.segments.insert(si + 1, new);
    let second = Place::Id(segment_id);
    let (front, behind) = (|v: f32| (v / at).clamp(0.0, 1.0), |v: f32| ((v - at) / (1.0 - at)).clamp(0.0, 1.0));
    let mut more = Vec::new();
    for p in h.protections.iter_mut().filter(|p| on(&p.segment, &old)) {
        let (a, b) = (p.start.min(p.end), p.start.max(p.end));
        if a >= at {
            (p.segment, p.start, p.end) = (second.clone(), behind(a), behind(b));
            continue;
        }
        if let Some(id) = (b > at).then(|| ids.pop()).flatten() {
            more.push(crate::model::harness::Protection { id, segment: second.clone(), start: 0.0, end: behind(b), ..p.clone() });
        }
        (p.start, p.end) = (front(a), front(b));
    }
    for mut p in more {
        p.name = free_name("P", h.protections.iter().map(|p| p.name.as_str()));
        h.protections.push(p);
    }
    for f in h.fixings.iter_mut().filter(|f| on(&f.segment, &old)) {
        if f.location > at {
            (f.segment, f.location) = (second.clone(), behind(f.location));
        } else {
            f.location = front(f.location);
        }
    }
    Ok((node, segment))
}

/// Joins the two segments at the node `name` of the harness `tag`; the node goes and becomes a point of the curve. Gives the
/// name of the segment that is left.
pub fn join(prj: &mut Project, an: &dyn Wired, tag: &str, name: &str) -> Result<String, String> {
    let gone = || tr_fmt!("No node {}", name);
    let (hi, t, origin) = laid(prj, an, tag).ok_or_else(gone)?;
    let n = t.nodes.iter().position(|n| n.name == name).ok_or_else(gone)?;
    if !t.nodes[n].connectors.is_empty() {
        return Err(tr_fmt!("The node {} has connectors: its segments end there", name));
    }
    let at: Vec<usize> = (0..t.segments.len()).filter(|&i| t.segments[i].start == n || t.segments[i].end == n).collect();
    let &[a, b] = at.as_slice() else { return Err(tr_fmt!("The node {} does not lie between two segments", name)) };
    let (a, b) = (&t.segments[a], &t.segments[b]);
    if a.start == a.end || b.start == b.end {
        return Err(tr_fmt!("The node {} does not lie between two segments", name));
    }
    // The curve in the direction of the first segment.
    let (a_out, b_out) = (a.end == n, b.start == n);
    let far = if b_out { b.end } else { b.start };
    if far == if a_out { a.start } else { a.end } {
        return Err(tr_fmt!("The two segments at the node {} end at the same node: joined they would be a loop", name));
    }
    let mut rest: Vec<V3> = b.points.clone();
    if b_out != a_out {
        rest.reverse();
    }
    let points: Vec<V3> = if a_out { a.points.iter().chain(&rest[1..]).copied().collect() } else { rest.iter().chain(&a.points[1..]).copied().collect() };
    let whole = a.physical + b.physical;
    let (share, other) = if whole > 0.0 { (a.physical / whole, b.physical / whole) } else { (0.5, 0.5) };
    // Where a place on each of them is on the whole.
    let first = |v: f32| if a_out { v * share } else { other + v * share };
    let second = |v: f32| {
        let v = if b_out == a_out { v } else { 1.0 - v };
        if a_out { share + v * other } else { v * other }
    };
    let set = |s: &super::topology::Segment| prj.harnesses[hi].segments.iter().find(|x| x.id == s.id).is_some_and(|x| x.length > 0.0);
    let length = if set(a) || set(b) { a.length + b.length } else { 0.0 };
    let (kept, lost, node) = (a.id, b.id, t.nodes[n].id);
    let far = Place::Id(t.nodes[far].id);
    let h = &mut prj.harnesses[hi];
    let names: Vec<(u64, String)> = h.segments.iter().map(|s| (s.id, s.name.clone())).collect();
    let on = |p: &Place, id: u64| p.find(names.iter().map(|(i, n)| (*i, n.as_str()))).is_some_and(|k| names[k].0 == id);
    for p in h.protections.iter_mut().filter(|p| p.segment != Place::Unset) {
        if on(&p.segment, lost) {
            let (from, to) = (second(p.start), second(p.end));
            (p.segment, p.start, p.end) = (Place::Id(kept), from.min(to), from.max(to));
        } else if on(&p.segment, kept) {
            (p.start, p.end) = (first(p.start), first(p.end));
        }
    }
    for f in &mut h.fixings {
        if on(&f.segment, lost) {
            (f.segment, f.location) = (Place::Id(kept), second(f.location));
        } else if on(&f.segment, kept) {
            f.location = first(f.location);
        }
    }
    let closed = b.closed;
    let s = h.segments.iter_mut().find(|s| s.id == kept).ok_or_else(gone)?;
    if a_out { s.end = far } else { s.start = far }
    s.points = points[1..points.len() - 1].iter().map(|q| sub(*q, origin)).collect();
    (s.length, s.closed) = (length, s.closed || closed);
    let left = s.name.clone();
    h.segments.retain(|s| s.id != lost);
    h.nodes.retain(|m| m.id != node);
    for r in &mut prj.layout.route_rules {
        if r.steps.iter().any(|s| matches!(s, RouteStep::Segment { segment, .. } if *segment == lost)) {
            r.steps.iter_mut().for_each(|s| {
                if let RouteStep::Segment { segment, .. } = s {
                    *segment = if *segment == lost { kept } else { *segment };
                }
            });
            r.steps.dedup();
        }
    }
    Ok(left)
}

/// Puts the node `id` of the harness `tag` at `to` (layout coordinates); one mounted on a device is taken off it.
pub fn move_node(prj: &mut Project, an: &dyn Wired, tag: &str, id: u64, to: V3) {
    space::mount(prj, an, tag, &[id], false);
    let Some(hi) = prj.harnesses.iter().position(|h| h.tag == tag) else { return };
    let to = sub(to, space::origin(&prj.layout, &prj.harnesses[hi]));
    if let Some(n) = prj.harnesses[hi].nodes.iter_mut().find(|n| n.id == id) {
        n.pos = to;
    }
}

/// Puts the inner point `index` of the curve of the segment `name` at `to` (layout coordinates).
pub fn move_point(prj: &mut Project, tag: &str, name: &str, index: usize, to: V3) {
    let Some(hi) = prj.harnesses.iter().position(|h| h.tag == tag) else { return };
    let to = sub(to, space::origin(&prj.layout, &prj.harnesses[hi]));
    if let Some(q) = prj.harnesses[hi].segments.iter_mut().find(|s| s.name == name).and_then(|s| s.points.get_mut(index)) {
        *q = to;
    }
}

/// A new straight segment between two nodes of the harness `tag`, by their IDs. Gives its name.
pub fn connect(prj: &mut Project, tag: &str, from: u64, to: u64) -> Option<String> {
    let hi = prj.harnesses.iter().position(|h| h.tag == tag)?;
    let id = prj.new_id();
    let h = &mut prj.harnesses[hi];
    let name = free_name("S", h.segments.iter().map(|s| s.name.as_str()));
    h.segments.push(Segment { id, name: name.clone(), start: Place::Id(from), end: Place::Id(to), ..Default::default() });
    Some(name)
}

#[cfg(test)]
mod tests;
