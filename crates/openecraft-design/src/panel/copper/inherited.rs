//! The holes a copper bar takes over from the bars it touches (F16.17): a query on the places of the bars, never stored,
//! so that a bar moved away loses them. Only a bar that asks for it ([`CopperBar::inherit_holes`]) takes holes over, and
//! only the own holes of the other bar, so that nothing goes round in circles.

use super::{bend_shape, end_hole_distance, min_web, placed, setback, web_between, Section};
use crate::model::manufacturing::{BarHole, BarRules, CopperBar};
use crate::model::Project;
use crate::panel::Enclosure;
use crate::parts::vec3::{add, cross, dot, scale, sub, V3};
use crate::production::dim;
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Largest gap between two faces that touch, and how deep they may lie in each other, mm.
const TOUCH: f32 = 0.1;

/// Two faces are parallel up to this sine of the angle between them (about half a degree).
const PARALLEL: f32 = 0.01;

/// Holes whose centres are this near to each other are one hole, mm.
const SAME: f32 = 1.0;

/// Rounding of places worked out in the enclosure, mm.
const EPS: f32 = 0.01;

/// A hole taken over from another bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InheritedHole {
    /// Where it is on the bar that takes it over.
    pub hole: BarHole,
    /// Name of the bar it comes from.
    pub from: String,
}

/// What a bar takes over from the bars it touches.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inherited {
    pub holes: Vec<InheritedHole>,
    /// The holes that are not taken over and why, and those the bars of a count do not share.
    pub problems: Vec<String>,
}

/// An own hole of a placed bar, in enclosure coordinates.
struct Drilled<'a> {
    id: u64,
    bar: &'a str,
    thickness: f32,
    /// Its centre in the middle of the bar's thickness.
    at: V3,
    along: V3,
    up: V3,
    diameter: f32,
    slot: f32,
}

/// The straight stretch of a segment of a placed bar.
struct Stretch {
    segment: usize,
    /// How far behind the start of the segment (the virtual sharp) it starts.
    skip: f32,
    length: f32,
    start: Section,
}

/// A hole of another bar at a bar's face.
struct Found<'a> {
    hole: BarHole,
    from: &'a str,
    /// The bars of the count it was found at, a bit each.
    copies: u32,
    /// From its edges to the start and the end of the straight stretch.
    room: [f32; 2],
    /// Half its size across the bar.
    half_across: f32,
    /// Round, or a slot along the bar.
    fits_along: bool,
}

impl Found<'_> {
    /// Takes another hole at the same place in, so that the bolts of both go through.
    fn join(&mut self, other: &Found) {
        let ends = |h: &BarHole| {
            let half = h.slot.max(h.diameter) / 2.0;
            (h.at - half, h.at + half)
        };
        let ((a0, a1), (b0, b1)) = (ends(&self.hole), ends(&other.hole));
        self.copies |= other.copies;
        if b0 >= a0 - SAME && b1 <= a1 + SAME {
            return;
        }
        let (start, end) = (a0.min(b0), a1.max(b1));
        (self.hole.at, self.hole.slot) = ((start + end) / 2.0, end - start);
        self.room = [self.room[0].min(other.room[0]), self.room[1].min(other.room[1])];
    }
}

/// The own holes of the placed bars by enclosure, for the enclosures with a bar that takes holes over: made once for all
/// bars that are asked about.
pub struct Neighbours<'a> {
    rules: &'a BarRules,
    enclosures: BTreeMap<&'a str, (&'a Enclosure, Vec<Drilled<'a>>)>,
}

impl<'a> Neighbours<'a> {
    /// Of all enclosures, or of the one of a name.
    pub fn new(prj: &'a Project, enclosure: Option<&str>) -> Self {
        let made = &prj.layout.manufacturing;
        let mut enclosures: BTreeMap<&'a str, (&'a Enclosure, Vec<Drilled<'a>>)> = BTreeMap::new();
        let asking = made.bars.iter().filter(|b| b.inherit_holes && b.place.is_some() && enclosure.is_none_or(|e| e == b.enclosure));
        let mut names: BTreeSet<&str> = asking.map(|b| b.enclosure.as_str()).collect();
        if !names.is_empty() {
            for e in &prj.layout.enclosures {
                if names.remove(e.name.as_str()) {
                    enclosures.insert(&e.name, (e, Vec::new()));
                }
            }
            for b in &made.bars {
                if let Some((e, list)) = enclosures.get_mut(b.enclosure.as_str()) {
                    drill(e, b, &made.bar_rules, list);
                }
            }
        }
        Neighbours { rules: &made.bar_rules, enclosures }
    }

    /// The holes `bar` takes over: those of the other bars of its enclosure whose flat faces touch its own where the hole
    /// is. An own hole at the same place wins; a hole that does not lie whole on the bar, or too close to its edge, a bend
    /// or another hole, is a problem instead. The bars of a count are equal, so each has the holes of all.
    pub fn inherited(&self, bar: &CopperBar) -> Inherited {
        let mut out = Inherited::default();
        let Some((e, drilled)) = self.enclosures.get(bar.enclosure.as_str()).filter(|_| bar.inherit_holes) else { return out };
        let copies = stretches(e, bar, self.rules);
        let mut found = found(bar, &copies, drilled);
        // The largest of several holes at one place first: it lets all their bolts through.
        found.sort_by(|a, b| b.hole.diameter.total_cmp(&a.hole.diameter).then(a.hole.segment.cmp(&b.hole.segment)).then(a.hole.at.total_cmp(&b.hole.at)).then(a.hole.across.total_cmp(&b.hole.across)));
        let own = own_holes(bar, self.rules);
        let mut joined: Vec<Found> = Vec::new();
        for f in found {
            match joined.iter_mut().find(|j| j.fits_along && f.fits_along && same_place(&j.hole, &f.hole)) {
                Some(j) => j.join(&f),
                None => joined.push(f),
            }
        }
        let (mut taken, mut refused): (Vec<Found>, Vec<Found>) = Default::default();
        for f in joined {
            if own.iter().any(|o| same_place(o, &f.hole)) {
                continue;
            }
            if refused.iter().any(|r| r.from == f.from && same_place(&r.hole, &f.hole)) {
                continue;
            }
            match refusal(bar, self.rules, &f, own.iter().chain(taken.iter().map(|t| &t.hole))) {
                Some(problem) => {
                    out.problems.push(problem);
                    refused.push(f);
                }
                None => taken.push(f),
            }
        }
        for t in &taken {
            let n = t.copies.count_ones() as usize;
            if n < copies.len() && !in_line(&copies, t.hole.segment) {
                out.problems.push(tr_fmt!("Copper bar {}: the hole Ø{} taken over from copper bar {} lies on only {} of its {} bars, but all of them get it", bar.name, dim(t.hole.diameter), t.from, n, copies.len()));
            }
        }
        taken.sort_by(|a, b| a.hole.segment.cmp(&b.hole.segment).then(a.hole.at.total_cmp(&b.hole.at)));
        out.holes = taken.into_iter().map(|f| InheritedHole { hole: f.hole, from: f.from.to_string() }).collect();
        out
    }
}

/// The holes one bar takes over ([`Neighbours::inherited`]); for several bars make the [`Neighbours`] once.
pub fn inherited_drilling(prj: &Project, bar: &CopperBar) -> Inherited {
    Neighbours::new(prj, Some(&bar.enclosure)).inherited(bar)
}

/// The holes of a bar with those at its ends, which lie on its first and its last segment.
fn own_holes(bar: &CopperBar, rules: &BarRules) -> Vec<BarHole> {
    let mut v = bar.holes.clone();
    if let (true, Some(last)) = (bar.end_holes > 0.0, bar.segments.len().checked_sub(1)) {
        let d = end_hole_distance(bar, rules);
        // As on the flat bar: on a short one both are in its middle.
        let d = if last == 0 { d.min(bar.segments[0] / 2.0) } else { d };
        v.push(BarHole { segment: 0, at: d, diameter: bar.end_holes, ..Default::default() });
        v.push(BarHole { segment: last, at: bar.segments[last] - d, diameter: bar.end_holes, ..Default::default() });
    }
    v
}

/// The straight stretches of each bar of the count at their place; none for a bar without all its bends.
fn stretches(e: &Enclosure, bar: &CopperBar, rules: &BarRules) -> Vec<Vec<Stretch>> {
    if bar.bends.len() + 1 != bar.segments.len() {
        return Vec::new();
    }
    let back = |i: usize| {
        bar.bends.get(i).map_or(0.0, |b| {
            let (s, r) = bend_shape(bar, b, rules);
            setback(r, s, b.angle)
        })
    };
    let of_one = |pieces: Vec<Vec<Section>>| {
        // `sections` gives a stretch for every segment and a piece for every bend that turns.
        let mut pieces = pieces.into_iter();
        let mut v = Vec::new();
        for (segment, outer) in bar.segments.iter().enumerate() {
            let Some(start) = pieces.next().and_then(|p| p.first().copied()) else { break };
            if bar.bends.get(segment).is_some_and(|b| b.angle != 0.0) {
                pieces.next();
            }
            let skip = if segment > 0 { back(segment - 1) } else { 0.0 };
            let length = outer - skip - back(segment);
            if length > 0.0 {
                v.push(Stretch { segment, skip, length, start });
            }
        }
        v
    };
    placed(e, bar, rules).into_iter().map(of_one).collect()
}

/// Adds the own holes of a placed bar, each bar of its count, where they are in the enclosure. One in a bend is on no
/// flat face.
fn drill<'a>(e: &Enclosure, bar: &'a CopperBar, rules: &BarRules, out: &mut Vec<Drilled<'a>>) {
    let own = own_holes(bar, rules);
    if own.is_empty() {
        return;
    }
    for s in stretches(e, bar, rules).iter().flatten() {
        for h in own.iter().filter(|h| h.segment == s.segment && h.diameter > 0.0 && h.across.abs() < bar.width / 2.0) {
            let x = h.at - s.skip;
            if (0.0..=s.length).contains(&x) {
                let at = add(s.start.at, add(scale(s.start.along, x), scale(s.start.across, h.across)));
                out.push(Drilled { id: bar.id, bar: &bar.name, thickness: bar.thickness, at, along: s.start.along, up: s.start.up, diameter: h.diameter, slot: h.slot });
            }
        }
    }
}

/// The holes of the other bars that are at a flat face of this one, also in part.
fn found<'a>(bar: &CopperBar, copies: &[Vec<Stretch>], drilled: &[Drilled<'a>]) -> Vec<Found<'a>> {
    let round = |v: f32| {
        let v = (v * 100.0).round() / 100.0;
        if v == 0.0 { 0.0 } else { v }
    };
    let mut out = Vec::new();
    for (k, s) in copies.iter().enumerate().flat_map(|(k, c)| c.iter().map(move |s| (k, s))) {
        for h in drilled.iter().filter(|h| h.id != bar.id) {
            let tilt = cross(s.start.up, h.up);
            let v = sub(h.at, s.start.at);
            if dot(tilt, tilt) > PARALLEL * PARALLEL || (dot(v, s.start.up).abs() - (bar.thickness + h.thickness) / 2.0).abs() > TOUCH {
                continue;
            }
            let (x, across) = (dot(v, s.start.along), dot(v, s.start.across));
            let (r, run) = (h.diameter / 2.0, (h.slot - h.diameter).max(0.0) / 2.0);
            let (run_x, run_y) = (run * dot(h.along, s.start.along).abs(), run * dot(h.along, s.start.across).abs());
            // From the middle line of the hole to the face.
            let dx = ((-x).max(x - s.length) - run_x).max(0.0);
            let dy = (across.abs() - bar.width / 2.0 - run_y).max(0.0);
            if dx.hypot(dy) >= r - EPS {
                continue;
            }
            out.push(Found {
                hole: BarHole { segment: s.segment, at: round(s.skip + x), diameter: h.diameter, across: round(across), slot: if run > 0.0 { h.slot } else { 0.0 } },
                from: h.bar,
                copies: 1 << k,
                room: [x - run_x - r, s.length - x - run_x - r],
                half_across: run_y + r,
                fits_along: run_y <= PARALLEL * run,
            });
        }
    }
    out
}

/// The hole `h` is at the place of `of` (anywhere in it for a slot).
fn same_place(of: &BarHole, h: &BarHole) -> bool {
    let run = (of.slot - of.diameter).max(0.0) / 2.0;
    of.segment == h.segment && ((h.at - of.at).abs() - run).max(0.0).hypot(h.across - of.across) <= SAME
}

/// The bars of a count lie behind each other at this segment: a hole through one goes on through the others.
fn in_line(copies: &[Vec<Stretch>], segment: usize) -> bool {
    let [a, b, ..] = copies else { return true };
    a.iter().zip(b).filter(|(a, _)| a.segment == segment).all(|(a, b)| {
        let d = sub(b.start.at, a.start.at);
        let beside = sub(d, scale(a.start.up, dot(d, a.start.up)));
        dot(beside, beside) <= SAME * SAME
    })
}

/// Why a hole of another bar is not taken over, by the rules of the bar's own holes.
fn refusal<'h>(bar: &CopperBar, rules: &BarRules, f: &Found, mut others: impl Iterator<Item = &'h BarHole>) -> Option<String> {
    let (h, web) = (&f.hole, min_web(bar, rules));
    let (segment, at) = (h.segment + 1, dim(h.at));
    if !f.fits_along {
        return Some(tr_fmt!("Copper bar {}: slot {} x {} mm of copper bar {} is not taken over, it does not run along the bar (segment {}, {} mm)", bar.name, dim(h.diameter), dim(h.slot), f.from, segment, at));
    }
    // A bend at the start and the end of the segment, otherwise the end of the bar.
    let bends = [h.segment > 0, segment < bar.segments.len()];
    let edge = bar.width / 2.0 - h.across.abs() - f.half_across;
    if edge < -EPS || (0..2).any(|k| !bends[k] && f.room[k] < -EPS) {
        return Some(tr_fmt!("Copper bar {}: hole Ø{} of copper bar {} is not taken over, it does not lie whole on the bar (segment {}, {} mm)", bar.name, dim(h.diameter), f.from, segment, at));
    }
    let size = |h: &BarHole| [h.diameter, h.slot];
    let close = edge < web - EPS
        || (0..2).any(|k| bends[k] && f.room[k] < bar.thickness - EPS)
        || others.any(|o| o.segment == h.segment && web_between(o.at - h.at, o.across - h.across, size(o), size(h)) < web - EPS);
    close.then(|| tr_fmt!("Copper bar {}: hole Ø{} of copper bar {} is not taken over, it is too close to an edge, a bend or another hole (segment {}, {} mm)", bar.name, dim(h.diameter), f.from, segment, at))
}

#[cfg(test)]
mod tests;
