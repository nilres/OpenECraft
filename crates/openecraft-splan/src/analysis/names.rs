//! Which text of a sheet belongs to which wire or device.

use super::bundles::{Entry, Number};
use super::component::{self, is_designation, Origin};
use super::geometry::*;
use super::{ends, place, Arrow, Content, Named, NEAR};
use crate::file::{Kind, Object, Point};
use openecraft_import::model::LossKind;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The texts of a group have the same offset to their wires.
const SAME_OFFSET: f64 = 12.0;

pub(super) struct Drawing<'a> {
    pub objects: &'a [Object],
    /// Object and net of each wire.
    pub wires: &'a [usize],
    pub net: &'a [usize],
    pub texts: &'a [usize],
    pub arrows: Vec<Arrow>,
    pub entries: Vec<Entry>,
    /// Of the sheet.
    pub number: usize,
}

/// `X1`, `-X2.1`: the name of a terminal strip.
pub(crate) fn is_strip(s: &str) -> bool {
    let s = s.trim();
    let Some(rest) = s.strip_prefix('-').unwrap_or(s).strip_prefix('X') else { return false };
    rest.starts_with(|c: char| c.is_ascii_digit()) && rest.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
}

/// An end of a wire that may have a name.
struct End {
    wire: usize,
    at: Point,
    before: Point,
    arrow: bool,
}

pub(super) fn assign(d: Drawing, content: &mut Content) {
    let mut used: HashSet<usize> = HashSet::new();
    let bundled = bundles(&d, content, &mut used);
    potentials(&d, &bundled, content, &mut used);
    designations(&d, content, &mut used);
    component::name_pins(content);
    for &t in d.texts.iter().filter(|t| !used.contains(t)) {
        let middle = Area::of(&d.objects[t].points).middle();
        let nearest = content.components.iter_mut().filter(|c| c.is_device()).map(|c| (c.area.distance(middle), c)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, c)) = nearest.filter(|n| n.0 <= 80.0) {
            c.description.push(d.objects[t].text.trim().into());
        } else {
            content.texts.push(t);
        }
    }
}

/// Names the wires at collecting lines by line and number. Returns the ends of these wires.
fn bundles(d: &Drawing, content: &mut Content, used: &mut HashSet<usize>) -> Vec<(usize, Point)> {
    let mut ends_of: HashMap<(usize, &str), usize> = HashMap::new();
    for e in &d.entries {
        if let Number::Known(_, n) = &e.number {
            *ends_of.entry((e.bundle, n)).or_default() += 1;
        }
    }
    let mut all = Vec::new();
    for e in &d.entries {
        let Some(wire) = d.wires.iter().position(|&w| w == e.wire) else { continue };
        all.push((wire, e.at));
        match &e.number {
            Number::Unclear => content.find(LossKind::Ambiguous, "wire at a collecting line whose number is not clear, not joined", place(e.at)),
            Number::None => content.find(LossKind::Ambiguous, "wire at a collecting line without a number, not joined", place(e.at)),
            Number::Known(text, n) => {
                used.insert(*text);
                if ends_of[&(e.bundle, n.as_str())] < 2 {
                    content.find(LossKind::Ambiguous, "wire at a collecting line whose number is there only once on the sheet, not joined", format!("{n}, {}", place(e.at)));
                }
                content.nets[d.net[wire]].ends.push(Named { at: e.at, name: format!("B{}.{}:{n}", d.number, e.bundle), text: None });
            }
        }
    }
    all
}

/// The text at an arrow names its net. An arrow that ends at a device shows a direction, and a text beside an end without
/// an arrow is a description: both join nothing.
fn potentials(d: &Drawing, bundled: &[(usize, Point)], content: &mut Content, used: &mut HashSet<usize>) {
    let at_pin = |p: Point| content.components.iter().flat_map(|c| &c.pins).any(|pin| length(pin.at, p) <= 4.0);
    let in_bundle = |w: usize, p: Point| bundled.iter().any(|b| b.0 == w && length(b.1, p) < 0.001);
    let mut open: Vec<End> = d.arrows.iter().filter(|a| !at_pin(a.1) && !in_bundle(a.0, a.1)).map(|a| End { wire: a.0, at: a.1, before: a.2, arrow: true }).collect();
    for (wire, &o) in d.wires.iter().enumerate() {
        for (at, before, _) in ends(&d.objects[o]) {
            let on_wire = || d.wires.iter().enumerate().any(|(j, &w)| j != wire && on_line(at, &d.objects[w].points, NEAR));
            if !in_bundle(wire, at) && !d.arrows.iter().any(|a| length(a.1, at) < 2.0) && !at_pin(at) && !on_wire() {
                open.push(End { wire, at, before, arrow: false });
            }
        }
    }
    let numbers = used.clone();
    let mut named = vec![false; open.len()];
    for (e, text) in pairs(d, &open) {
        // The number of a wire names no net. An open end beside it has its text all the same.
        if numbers.contains(&text) && !open[e].arrow {
            named[e] = true;
        }
        if named[e] || used.contains(&text) {
            continue;
        }
        named[e] = true;
        used.insert(text);
        let (end, name) = (&open[e], d.objects[text].text.trim().to_owned());
        if end.arrow {
            content.nets[d.net[end.wire]].ends.push(Named { at: end.at, name, text: Some(text) });
        } else {
            content.find(LossKind::Different, "text beside the open end of a wire without an arrow, not taken as a potential", format!("{name}, {}", place(end.at)));
        }
    }
    // A text that names nothing is free for a device.
    *used = numbers;
    used.extend(content.nets.iter().flat_map(|n| &n.ends).filter_map(|e| e.text));
    for (end, _) in open.iter().zip(named).filter(|(e, named)| e.arrow && !named) {
        content.find(LossKind::Ambiguous, "arrow of a wire without a text", place(end.at));
    }
}

/// Ends and texts that may belong together, the best pair first.
///
/// At arrows side by side a text is often nearer to the next wire than to its own. But all texts of a group have the
/// same offset to their wires: for each text that offset counts which most of its neighbours have to one of theirs.
fn pairs(d: &Drawing, open: &[End]) -> Vec<(usize, usize)> {
    struct Along {
        end: usize,
        offset: f64,
        beside: f64,
        distance: f64,
    }
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    let mut along: BTreeMap<usize, Vec<Along>> = BTreeMap::new();
    for (e, end) in open.iter().enumerate() {
        let vertical = (end.at.0 - end.before.0).abs() < (end.at.1 - end.before.1).abs();
        for (t, text) in d.texts.iter().map(|&t| &d.objects[t]).enumerate() {
            if text.kind != Kind::Text || (!end.arrow && is_strip(&text.text)) {
                continue;
            }
            let q = &text.points;
            let near = q.iter().map(|c| distance(*c, end.at, end.before)).fold(f64::INFINITY, f64::min);
            let distance = sides(q).flat_map(|(a, b)| [distance(end.at, a, b), distance(end.before, a, b)]).fold(near, f64::min);
            let parallel = (text.angle.abs() == 90.0) == vertical;
            if distance > if end.arrow && parallel { 140.0 } else { 40.0 } {
                continue;
            }
            if !parallel {
                pairs.push((distance + 30.0, e, t));
                continue;
            }
            let turn = |p: Point| if vertical { p } else { (p.1, p.0) };
            let (at, before, middle) = (turn(end.at), turn(end.before), turn(Area::of(q).middle()));
            let beside = (at.1.min(before.1) - middle.1).max(middle.1 - at.1.max(before.1)).max(0.0);
            along.entry(t).or_default().push(Along { end: e, offset: at.0 - middle.0, beside, distance });
        }
    }
    let text = |t: usize| &d.objects[d.texts[t]];
    for (&t, own) in &along {
        let middle = Area::of(&text(t).points).middle();
        let neighbours: Vec<&Vec<Along>> = along.iter().filter(|(&n, _)| text(n).angle == text(t).angle && length(Area::of(&text(n).points).middle(), middle) <= 300.0).map(|n| n.1).collect();
        let hits = |offset: f64| neighbours.iter().filter(|n| n.iter().any(|a| (a.offset - offset).abs() <= SAME_OFFSET)).count();
        let best = own.iter().map(|a| (hits(a.offset), a.offset)).reduce(|a, b| if (b.0, -b.1.abs()) > (a.0, -a.1.abs()) { b } else { a });
        let offset = best.map_or(0.0, |b| b.1);
        pairs.extend(own.iter().map(|a| ((a.offset - offset).abs() + a.beside + 0.01 * a.distance, a.end, t)));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    pairs.into_iter().map(|(_, e, t)| (e, d.texts[t])).collect()
}

/// Designations that are only drawn: in the component, or beside an image.
fn designations(d: &Drawing, content: &mut Content, used: &mut HashSet<usize>) {
    let mut findings = Vec::new();
    for c in content.components.iter_mut().filter(|c| c.is_device()) {
        if c.origin != Origin::Image {
            if let Some(found) = c.designation.is_empty().then(|| c.drawn_designation()).flatten() {
                findings.push((LossKind::Different, "device without a designation, named by the text in its drawing", format!("{found}, {}", place(c.middle()))));
                c.designation = found;
            }
            continue;
        }
        let texts = d.texts.iter().filter(|t| !used.contains(t) && is_designation(&d.objects[**t].text));
        let nearest = texts.map(|&t| (c.area.distance(Area::of(&d.objects[t].points).middle()), t)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, t)) = nearest.filter(|n| n.0 <= 80.0) {
            used.insert(t);
            c.designation = d.objects[t].text.trim().into();
        }
        findings.push((LossKind::Different, "device that is an image, named by the text beside it, its connection points by their place", format!("{}, {}", c.designation, place(c.middle()))));
    }
    for (kind, text, place) in findings {
        content.find(kind, text, place);
    }
}
