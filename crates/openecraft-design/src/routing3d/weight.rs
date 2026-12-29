//! The weight of the routed wires and cables in the enclosures (roadmap F16.18), added to that of
//! what is mounted in them ([`crate::panel::weight`]).

use super::{RouteKind, Routing, V3};
use crate::model::Project;
use crate::netlist::Connection;
use crate::panel::weight::once;
use crate::panel::{part_by_number, positions, RoutedWire, Weight};
use std::collections::HashMap;

/// What a wire or cable weighs.
#[derive(Clone, Copy)]
enum Mass {
    PerMetre(f32),
    /// Sold by the piece: the whole of it.
    Piece(f32),
}

/// Adds the weight of the routed wires and cables to `all`, the weights of the enclosures by index. Each counts in an
/// enclosure with its length there; nothing is estimated: without the weight of its part it is counted in
/// [`Weight::unweighed`]. A wire weighs what the part of its definition point does and is as long as the point says, else
/// as routed; a cable its property `cable.weight` (kg/km), else its part. The wires of a harness with a part of its own
/// are left out.
pub fn add(prj: &Project, conns: &[Connection], wiring: &[RoutedWire], routing: &Routing, all: &mut [Weight]) {
    let mut count = |shares: &[(usize, f32)], metres: f32, part: &str, mass: Option<Mass>| {
        let whole: f32 = shares.iter().map(|s| s.1).sum();
        if whole <= 0.0 || !metres.is_finite() {
            return;
        }
        for &(ei, share) in shares.iter().filter(|s| s.1 > 0.0 && prj.layout.enclosures.get(s.0).is_some_and(|e| !e.is_room())) {
            let Some(w) = all.get_mut(ei) else { continue };
            let share = share / whole;
            match mass {
                Some(Mass::PerMetre(kg)) => w.connections += kg * metres * share,
                Some(Mass::Piece(kg)) => w.connections += kg * share,
                None => {
                    w.unweighed.0 += 1;
                    w.unweighed.1 += metres * share;
                    if !part.is_empty() {
                        once(&mut w.without_weight, part);
                    }
                }
            }
        }
    };
    let part_mass = |number: &str, metered: bool| {
        let p = part_by_number(prj, number).filter(|p| p.weight > 0.0)?;
        Some(if metered || p.quantity_unit == "m" { Mass::PerMetre(p.weight) } else { Mass::Piece(p.weight) })
    };
    let mut named = single_wires(prj, conns);
    for w in wiring.iter().filter(|w| w.cable.is_empty() && w.length > 0.0) {
        let c = named.get_mut(&ends(&w.from, &w.to)).and_then(Vec::pop);
        if c.is_some_and(|c| in_made_harness(prj, c)) {
            continue;
        }
        let (part, set) = c.map_or(("", 0.0), |c| (c.part.as_str(), c.length));
        count(&wire_shares(w), if set > 0.0 { set } else { w.length / 1000.0 }, part, part_mass(part, false));
    }
    let pos = positions(&prj.layout);
    for i in routing.items.iter().filter(|i| i.kind == RouteKind::Cable && i.core.is_none() && i.routed()) {
        let Some(c) = prj.cable(&i.key) else { continue };
        let own = c.values.get("cable.weight").and_then(|v| v.trim().replace(',', ".").parse::<f32>().ok()).filter(|v| *v > 0.0 && v.is_finite());
        // The bill of materials takes the metres of a cable with a length, whatever its part is sold by.
        let mass = own.map(|v| Mass::PerMetre(v / 1000.0)).or_else(|| part_mass(&c.part, c.length > 0.0));
        count(&cable_shares(prj, &pos, &i.stretches(), i.enclosures.first().copied()), i.length / 1000.0, &c.part, mass);
    }
}

fn ends(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.into(), b.into()) } else { (b.into(), a.into()) }
}

fn in_made_harness(prj: &Project, c: &Connection) -> bool {
    !c.harness.is_empty() && prj.harnesses.iter().any(|h| h.tag == c.harness && !h.part.is_empty())
}

/// The connections made with single wires by their ends, the last of parallel ones first out; empty where none says more
/// of its wire than the wiring does.
fn single_wires<'a>(prj: &Project, conns: &'a [Connection]) -> HashMap<(String, String), Vec<&'a Connection>> {
    let mut out: HashMap<_, Vec<&Connection>> = HashMap::new();
    let single = |c: &&Connection| c.cable.is_empty() && c.joint.is_empty();
    if conns.iter().filter(single).any(|c| !c.part.is_empty() || c.length > 0.0 || in_made_harness(prj, c)) {
        for c in conns.iter().rev().filter(single) {
            let [a, b] = [c.a, c.b].map(|p| crate::netlist::pin_designation(prj, p));
            out.entry(ends(&a, &b)).or_default().push(c);
        }
    }
    out
}

/// The enclosures a wire runs through with its length in each: the stretches on the plates of the further ones, the rest
/// (its ends, the reserve) in the first.
fn wire_shares(w: &RoutedWire) -> Vec<(usize, f32)> {
    let legs: Vec<(usize, f32)> = w.legs.iter().map(|l| (l.enclosure, l.route.plate_length.max(0.0))).collect();
    let rest = (w.length - legs.iter().map(|l| l.1).sum::<f32>()).max(0.0);
    std::iter::once((w.enclosure, rest)).chain(legs).collect()
}

/// The enclosures a cable with these stretches ([`crate::routing3d::RoutedItem::stretches`]) and this first enclosure runs through, with the
/// length of its way in each; a room is one of them.
fn cable_shares(prj: &Project, pos: &[V3], stretches: &[(Option<usize>, &[V3])], first: Option<usize>) -> Vec<(usize, f32)> {
    let mut out: Vec<(usize, f32)> = Vec::new();
    for (leg, points) in stretches {
        let Some(start) = leg.or(first) else { continue };
        let lineup = crate::panel::lineup_of(&prj.layout, start);
        for s in points.windows(2) {
            let length = (0..3).map(|k| (s[1][k] - s[0][k]).powi(2)).sum::<f32>().sqrt();
            let (from, to) = (s[0][0].min(s[1][0]), s[0][0].max(s[1][0]));
            // A stretch across the walls of a line-up is shared by the widths it crosses.
            let within = |k: usize| (to.min(pos[k][0] + prj.layout.enclosures[k].width) - from.max(pos[k][0])).max(0.0);
            if to - from > 0.01 && lineup.iter().any(|&k| within(k) > 0.0) {
                out.extend(lineup.iter().map(|&k| (k, length * within(k) / (to - from))));
            } else {
                let at = lineup.iter().copied().find(|&k| (pos[k][0]..=pos[k][0] + prj.layout.enclosures[k].width).contains(&from));
                out.push((at.unwrap_or(start), length));
            }
        }
    }
    let mut by: Vec<(usize, f32)> = Vec::new();
    for (k, l) in out.into_iter().filter(|s| s.1 > 0.0) {
        match by.iter_mut().find(|b| b.0 == k) {
            Some(b) => b.1 += l,
            None => by.push((k, l)),
        }
    }
    by
}

#[cfg(test)]
mod tests;
