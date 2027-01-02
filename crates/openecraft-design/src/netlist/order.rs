//! The wiring order of a net (roadmap F06.13): which of its connection points are joined one to another, stored at a
//! definition point on the net ([`ConnDef::order`]). It counts before the order of the drawing; targets that are drawn
//! ([`drawn`]) win over it (decision D-H8).

use super::{chained_pins, junctions, pin_designation, shields_apart, sourced_pairs, Connection, Net, Netlist, PinRef};
use crate::model::connection::{Index, PinKey};
use crate::model::potentials::PotentialKind;
use crate::model::wiring_rules::WiringRule;
use crate::model::revision::State;
use crate::model::{ConnDef, Project};
use std::collections::HashMap;

pub(super) fn key(prj: &Project, p: PinRef) -> PinKey {
    PinKey(prj.pages[p.page].symbols[p.sym].id, p.pin)
}

/// The definition point that says how `net` is wired: of several the first ([`crate::wirenum::points_in`]).
pub fn point_of<'a>(prj: &Project, index: &Index<'a>, net: &Net) -> Option<&'a ConnDef> {
    crate::wirenum::points_in(prj, index, net).into_iter().find(|c| !c.order.is_empty())
}

/// The drawing says which connection points of `net` of `open` are joined: by directed connection symbols, on a page or a wire
/// whose drawn targets are used, or by cables that name their source and target. A wiring order does not count there.
pub fn drawn(prj: &Project, open: &Netlist, net: &Net) -> bool {
    let traced = net.wires.iter().any(|&(pi, id)| {
        let pg = &prj.pages[pi];
        pg.values.use_drawn_wire_targets() || pg.wires.iter().any(|w| w.id == id && w.explicit_junctions == Some(true))
    });
    let pages: std::collections::BTreeSet<usize> = net.wires.iter().map(|w| w.0).collect();
    let on = net.wires.first().and_then(|w| open.wire_net.get(&w.1));
    let directed = || pages.iter().flat_map(|&pi| &prj.pages[pi].symbols).any(|s| {
        prj.symbol(&s.sym).is_some_and(|d| d.directed_junction && (0..d.pins.len()).any(|i| on.is_some() && open.connection_point_net.get(&(s.id, i)) == on))
    });
    traced || directed() || !junctions::Tees::of_pages(prj, &pages).on_net(prj, net).is_empty() || sourced_pairs(prj, net).is_some()
}

/// The connection points of `net` its wiring order joins, in schematic order: cable shields hang on them and pass none on.
pub fn joined(prj: &Project, net: &Net) -> Vec<PinRef> {
    shields_apart(prj, chained_pins(prj, net)).0
}

/// The orders of the last release ([`crate::model::revision::Revision::wiring`]): while its pages are released a net is wired in
/// them, so that a device moved in the panel layout does not change it.
#[derive(Default, PartialEq)]
pub struct Released {
    orders: Vec<Vec<PinKey>>,
    /// The order each connection point is in.
    of_point: HashMap<PinKey, usize>,
}

impl Released {
    pub fn new(prj: &Project) -> Released {
        let orders = prj.revisions.iter().rev().find(|r| r.state == State::Released && !r.wiring.is_empty()).map(|r| r.wiring.clone()).unwrap_or_default();
        let of_point = orders.iter().enumerate().flat_map(|(i, n)| n.iter().map(move |k| (*k, i))).collect();
        Released { orders, of_point }
    }

    /// The order `net` was released in; none while one of its pages can be changed.
    pub fn of(&self, prj: &Project, net: &Net) -> Option<&[PinKey]> {
        if self.orders.is_empty() || net.wires.is_empty() || net.wires.iter().any(|w| !prj.pages[w.0].locked) {
            return None;
        }
        net.pins.iter().find_map(|p| self.of_point.get(&key(prj, *p))).map(|&i| self.orders[i].as_slice())
    }
}

/// The connection points `usual` of a net in the order `order`; those it leaves out follow as they are.
pub fn ordered(prj: &Project, order: &[PinKey], usual: Vec<PinRef>) -> Vec<PinRef> {
    let place: HashMap<PinKey, usize> = order.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    let mut out = usual;
    // Stable: those left out keep their order behind the others.
    out.sort_by_cached_key(|p| place.get(&key(prj, *p)).copied().unwrap_or(usize::MAX));
    out
}

/// The pairs `points` are joined in: one to the next, or with `star` the first to every other.
pub fn pairs(points: &[PinRef], star: bool) -> Vec<[PinRef; 2]> {
    match points {
        [first, rest @ ..] if star => rest.iter().map(|p| [*first, *p]).collect(),
        _ => points.windows(2).map(|w| [w[0], w[1]]).collect(),
    }
}

/// How `net` is wired now, for showing and changing it: its connection points in their order and whether all are joined to the
/// first. Without an order of its own, the order its `connections` run in where they form one chain, else that of the drawing.
pub fn current(prj: &Project, connections: &[Connection], net: &Net) -> (Vec<PinRef>, bool) {
    let usual = joined(prj, net);
    let index = Index::new(prj, net.wires.iter().map(|w| w.0));
    if let Some(c) = point_of(prj, &index, net) {
        return (ordered(prj, &c.order, usual), c.star);
    }
    let wired: Vec<[PinRef; 2]> = connections.iter().map(|c| [c.a, c.b]).filter(|[a, b]| usual.contains(a) && usual.contains(b)).collect();
    let next = |at: PinRef, from: Option<PinRef>| wired.iter().filter_map(|&[a, b]| if a == at { Some(b) } else if b == at { Some(a) } else { None }).filter(|p| Some(*p) != from).collect::<Vec<_>>();
    if let Some(&hub) = usual.iter().find(|p| usual.len() > 3 && next(**p, None).len() == usual.len() - 1) {
        return ([hub].into_iter().chain(usual.iter().copied().filter(|p| *p != hub)).collect(), true);
    }
    let Some(&start) = usual.iter().find(|p| next(**p, None).len() == 1) else { return (usual, false) };
    let (mut chain, mut from) = (vec![start], None);
    while let [p] = next(chain[chain.len() - 1], from)[..] {
        if chain.contains(&p) {
            break;
        }
        from = chain.last().copied();
        chain.push(p);
    }
    if chain.len() == usual.len() { (chain, false) } else { (usual, false) }
}

/// The connection point of `net` a text names: its designation (`-K1:A1`), or `<symbol id>:<pin index>` where several share one.
pub fn named(prj: &Project, net: &Net, text: &str) -> Option<PinKey> {
    let pins = joined(prj, net);
    let by_name = pins.iter().copied().find(|p| pin_designation(prj, *p) == text);
    by_name.or_else(|| pins.iter().copied().find(|p| text.parse::<PinKey>().is_ok_and(|k| k == key(prj, *p)))).map(|p| key(prj, p))
}

/// The first rule of the project for `net` with its place in the list; `potential`: that of its connections.
pub fn rule_of<'a>(prj: &'a Project, net: &Net, potential: &str) -> Option<(usize, &'a WiringRule)> {
    let rules = &prj.wire_settings.wiring_rules.0;
    if rules.is_empty() {
        return None;
    }
    let name = if potential.is_empty() { net.name.as_str() } else { potential };
    let kind = match prj.potential(name) {
        Some(d) => d.kind,
        None if crate::potentials::is_protective(prj, name) => PotentialKind::Pe,
        None => PotentialKind::Other,
    };
    rules.iter().enumerate().find(|(_, r)| r.is_for(name, kind))
}
