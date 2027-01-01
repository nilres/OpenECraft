//! The wires and cables in the weight of the enclosures (roadmap F16.18), added to that of what
//! is mounted in them ([`crate::panel::weight`]).

use super::{device_of, RouteKind, Routing, V3};
use crate::model::{Cable, Project};
use crate::panel::{self, Layout, OpenWire, RoutedWire, Weight};
use crate::parts::vec3::dist;
use std::collections::{HashMap, HashSet};

/// Adds the cables to `all`, the weights of the enclosures by index, each with its length there: the cores and the reserve
/// are in the cable. Nothing is estimated: a cable of unknown weight or without a route is named, a single wire counted,
/// in every enclosure it runs through or ends in.
pub fn add<'a>(prj: &Project, wiring: &'a [RoutedWire], open: &'a [OpenWire], routing: &'a Routing, all: &mut [Weight]) {
    let cables: HashMap<&str, &Cable> = prj.cables.iter().rev().map(|c| (c.tag.as_str(), c)).collect();
    let places = Places::new(&prj.layout);
    // Each cable once in an enclosure.
    let mut named: HashSet<(usize, &'a str)> = HashSet::new();
    let mut missing = |all: &mut [Weight], at: usize, tag: &'a str| {
        if let Some(w) = all.get_mut(at).filter(|_| named.insert((at, tag))) {
            w.cables_missing.push(tag.to_string());
        }
    };
    let mut laid: HashSet<&str> = HashSet::new();
    for i in routing.items.iter().filter(|i| i.kind == RouteKind::Cable && i.core.is_none()) {
        laid.insert(&i.key);
        let ends = i.ends.iter().filter_map(|e| e.enclosure);
        let routed = i.routed() && i.length > 0.0 && i.length.is_finite();
        let mut shares = if routed { places.shares(&i.stretches(), i.enclosures.first().copied()) } else { Vec::new() };
        // A cable that stays on a door has no way through the enclosure.
        if shares.is_empty() {
            shares.extend(ends.clone().next().map(|k| (k, 1.0)));
        }
        let whole: f32 = shares.iter().map(|s| s.1).sum();
        match cables.get(i.key.as_str()).and_then(|c| kg_per_metre(prj, c)).filter(|_| routed) {
            Some(kg) => {
                for (k, share) in shares {
                    if let Some(w) = all.get_mut(k) {
                        w.cables += kg * i.length / 1000.0 * share / whole;
                    }
                }
            }
            None => shares.iter().map(|s| s.0).chain(ends).for_each(|k| missing(all, k, &i.key)),
        }
    }
    for w in wiring {
        for (k, mm) in wire_shares(w) {
            if !w.cable.is_empty() {
                // The 3D routing knows no such cable: both its ends are at one device, for example.
                if !laid.contains(w.cable.as_str()) {
                    missing(all, k, &w.cable);
                }
            } else if let Some(x) = all.get_mut(k) {
                x.wires.0 += 1;
                x.wires.1 += mm / 1000.0;
            }
        }
    }
    let devices = panel::DeviceItems::new(&prj.layout);
    for w in open.iter().filter(|w| !laid.contains(w.cable.as_str())) {
        let mut at: Vec<usize> = [&w.from, &w.to].into_iter().flat_map(|p| devices.enclosures(prj, device_of(p))).collect();
        at.sort_unstable();
        at.dedup();
        for k in at {
            if !w.cable.is_empty() {
                missing(all, k, &w.cable);
            } else if let Some(x) = all.get_mut(k) {
                x.wires.0 += 1;
            }
        }
    }
}

/// What a metre of a cable weighs: its property `cable.weight` (kg/km), else its part where that is sold by the metre. The
/// weight of a part sold by anything else is that of a piece of unknown length.
fn kg_per_metre(prj: &Project, c: &Cable) -> Option<f32> {
    let known = |kg: &f32| *kg > 0.0 && kg.is_finite();
    let own = c.own(prj, "cable.weight").and_then(|v| v.trim().replace(',', ".").parse::<f32>().ok()).map(|v| v / 1000.0);
    own.filter(known).or_else(|| panel::part_by_number(prj, &c.part).filter(|p| p.quantity_unit == "m").map(|p| p.weight).filter(known))
}

/// The enclosures a wire runs through with its length in each: that of the further ones, the rest (its ends, the reserve)
/// in the first.
fn wire_shares(w: &RoutedWire) -> Vec<(usize, f32)> {
    let legs: Vec<(usize, f32)> = w.legs.iter().map(|l| (l.enclosure, l.route.plate_length + l.passage_length)).collect();
    let rest = (w.length - legs.iter().map(|l| l.1).sum::<f32>()).max(0.0);
    std::iter::once((w.enclosure, rest)).chain(legs).collect()
}

/// Where the enclosures of a layout are, to share the routes among them.
struct Places<'a> {
    layout: &'a Layout,
    pos: Vec<V3>,
    /// The line-up of each enclosure.
    lineup: Vec<Vec<usize>>,
}

impl<'a> Places<'a> {
    fn new(layout: &'a Layout) -> Self {
        let mut lineup = vec![Vec::new(); layout.enclosures.len()];
        for l in panel::lineups(layout) {
            for &k in &l {
                lineup[k].clone_from(&l);
            }
        }
        Places { layout, pos: panel::positions(layout), lineup }
    }

    /// The enclosures and rooms a cable with these stretches ([`super::RoutedItem::stretches`]) and this first enclosure
    /// runs through, with the length of its way in each.
    fn shares(&self, stretches: &[(Option<usize>, &[V3])], first: Option<usize>) -> Vec<(usize, f32)> {
        let mut by: Vec<(usize, f32)> = Vec::new();
        let mut put = |k: usize, mm: f32| match by.iter_mut().find(|b| b.0 == k) {
            _ if mm <= 0.0 => {}
            Some(b) => b.1 += mm,
            None => by.push((k, mm)),
        };
        for (leg, points) in stretches {
            let Some(start) = leg.or(first).filter(|k| *k < self.pos.len()) else { continue };
            let lineup = &self.lineup[start];
            let span = |k: usize| (self.pos[k][0], self.pos[k][0] + self.layout.enclosures[k].width);
            for s in points.windows(2) {
                let length = dist(s[0], s[1]);
                let (from, to) = (s[0][0].min(s[1][0]), s[0][0].max(s[1][0]));
                // A stretch across the walls of a line-up is shared by the widths it crosses.
                let within = |k: usize| (to.min(span(k).1) - from.max(span(k).0)).max(0.0);
                if to - from > 0.01 && lineup.iter().any(|&k| within(k) > 0.0) {
                    lineup.iter().for_each(|&k| put(k, length * within(k) / (to - from)));
                } else {
                    let at = lineup.iter().copied().find(|&k| (span(k).0..=span(k).1).contains(&from));
                    put(at.unwrap_or(start), length);
                }
            }
        }
        by
    }
}

#[cfg(test)]
mod tests;
