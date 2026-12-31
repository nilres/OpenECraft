//! The wiring order of nets with the shortest wires in the panel layout (roadmap F06.13): the connection points of a net as
//! one chain whose wires, led as [`super::wire_connections`] leads them, are together as short as can be, or as the first rule
//! of the project for the net ([`crate::model::wiring_rules`]) says.

use super::wire_connections;
use crate::netlist::{chained_pins, connection_key, order, Connection, Net, Netlist, PinRef};
use crate::model::wiring_rules::{Shape, WiringRule};
use crate::model::Project;
use crate::issue::{Issue, Severity};
use openecraft_i18n::tr_const;
use std::collections::HashMap;

/// The most connection points of a net to order.
pub const MOST_POINTS: usize = 40;
/// Up to this many every order is looked at; above, the best one found by exchanging stretches of the chain.
const EXACT: usize = 11;
const NOT_PLACED: &str = tr_const!("not all its devices are placed where wires reach them");
/// A saving below this is none, mm.
const LEAST_SAVING: f32 = 1.0;

/// Added for a wire from one enclosure to another where a rule keeps the devices of each together, mm: more than any wire is long.
const LEAVES: f32 = 100_000.0;

/// A better order of a net: shorter, or as its rule says.
#[derive(Clone, Debug, PartialEq)]
pub struct Shorter {
    /// A wire of the net: its page and its id.
    pub wire: (usize, u64),
    pub net: String,
    pub points: Vec<PinRef>,
    /// All from the first instead of one after the other.
    pub star: bool,
    /// The rule it follows, by its place in the list.
    pub rule: Option<usize>,
    /// The length of its wires together as they are and in this order, mm; none where not every device is placed.
    pub lengths: Option<[f32; 2]>,
}

/// What [`shorter`] found, and the nets of three or more connection points it left as they are with the reason
/// (untranslated).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub shorter: Vec<Shorter>,
    pub left: Vec<(String, &'static str)>,
}

/// Better orders for the nets of `open` the wires `wires` are on, else for every net without a wiring order set by hand: that
/// is changed only where its net is asked for. A net whose targets are drawn ([`order::drawn`]) keeps them.
pub fn shorter(prj: &Project, open: &Netlist, conns: &[Connection], wires: Option<&[u64]>) -> Found {
    let mut out = Found::default();
    let index = crate::model::connection::Index::all(prj);
    let items = super::DeviceItems::new(&prj.layout);
    for net in open.nets.iter().filter(|n| !n.fluid && !n.wires.is_empty()) {
        if wires.is_some_and(|w| !net.wires.iter().any(|x| w.contains(&x.1))) {
            continue;
        }
        let points = chained_pins(prj, net);
        if points.len() < 3 {
            continue;
        }
        let own: Vec<&Connection> = conns.iter().filter(|c| points.contains(&c.a) && points.contains(&c.b)).collect();
        let rule = order::rule_of(prj, net, own.first().map_or("", |c| c.potential.as_str()));
        let left = if order::drawn(prj, open, net) {
            Some(tr_const!("its targets are drawn"))
        } else if rule.is_some_and(|(_, r)| r.shape == Shape::Drawn) {
            Some(tr_const!("a rule keeps the order of the drawing"))
        } else if wires.is_none() && order::point_of(prj, &index, net).is_some_and(|c| !c.worked_out) {
            Some(tr_const!("it has a wiring order"))
        } else if own.iter().any(|c| !c.joint.is_empty()) {
            Some(tr_const!("jumpers join its terminals"))
        } else if own.iter().any(|c| !c.cable.is_empty() || !c.harness.is_empty()) {
            Some(tr_const!("cables or harnesses run on it"))
        } else if points.len() > MOST_POINTS && rule.is_none_or(|(_, r)| r.shape != Shape::Star) {
            Some(tr_const!("too many connection points"))
        } else {
            None
        };
        match left.map_or_else(|| of_net(prj, net, &points, &own, rule, &items), Err) {
            Ok(Some(s)) => out.shorter.push(s),
            Ok(None) => {}
            Err(reason) => out.left.push((net.name.clone(), reason)),
        }
    }
    out
}

/// The nets a rule of the project is for whose order cannot be worked out, those with a stored order left out: a device is not
/// placed, or none the rule puts first is on the net. Jumpers, cables and harnesses say for themselves how a net is wired.
pub fn unordered(prj: &Project, open: &Netlist, conns: &[Connection]) -> Vec<Issue> {
    if prj.wire_settings.wiring_rules.is_empty() {
        return Vec::new();
    }
    let mut on: HashMap<(usize, u64), (&str, bool)> = HashMap::new();
    for c in conns {
        let own = c.joint.is_empty() && c.cable.is_empty() && c.harness.is_empty();
        c.wires.iter().for_each(|w| on.entry(*w).or_insert((&c.potential, true)).1 &= own);
    }
    let (items, index) = (super::DeviceItems::new(&prj.layout), crate::model::connection::Index::all(prj));
    let released = order::Released::new(prj);
    open.nets.iter().filter(|n| !n.fluid && released.of(prj, n).is_none()).filter_map(|net| {
        let at = *net.wires.first()?;
        let points = chained_pins(prj, net);
        let (potential, free) = *on.get(&at)?;
        let (i, rule) = order::rule_of(prj, net, potential).filter(|_| free)?;
        if points.len() < 3 || rule.shape == Shape::Drawn || order::point_of(prj, &index, net).is_some() || order::drawn(prj, open, net) {
            return None;
        }
        let symbols = || points.iter().map(|p| &prj.pages[p.page].symbols[p.sym]);
        let named = !rule.first.trim().is_empty();
        if named && !symbols().any(|s| rule.puts_first(&s.tag)) {
            return Some(crate::issue!(Severity::Warning, Some(at), "Net {} is not wired by rule {}: no device the rule puts first is on it", net.name, i + 1));
        }
        let lost = symbols().find(|s| items.locate(prj, s).is_none()).filter(|_| rule.shape == Shape::Chain || !named)?;
        Some(crate::issue!(Severity::Warning, Some(at), "Net {} is not wired by rule {}: {} is not placed in the panel layout", net.name, i + 1, lost.tag))
    }).collect()
}

/// The lengths of the wires between each two of `points`, wired like `like`; none where not every device is placed.
fn distances(prj: &Project, points: &[PinRef], like: &Connection) -> Option<Vec<Vec<f32>>> {
    let n = points.len();
    let mut far = vec![vec![0.0_f32; n]; n];
    // One by one: the wire between two points of a device counts for every pair.
    for i in 0..n {
        for j in i + 1..n {
            let one = Connection { key: connection_key(prj, points[i], points[j]), a: points[i], b: points[j], ..like.clone() };
            let wired = wire_connections(prj, std::slice::from_ref(&one));
            if !wired.open.is_empty() {
                return None;
            }
            // Two on one busbar system, or bridged in their device, take no wire.
            let l = wired.routed.first().map_or(0.0, |w| w.length);
            (far[i][j], far[j][i]) = (l, l);
        }
    }
    Some(far)
}

fn of_net(prj: &Project, net: &Net, points: &[PinRef], own: &[&Connection], rule: Option<(usize, &WiringRule)>, items: &super::DeviceItems) -> Result<Option<Shorter>, &'static str> {
    let Some(&like) = own.first() else { return Ok(None) };
    let n = points.len();
    let at = |p: PinRef| points.iter().position(|q| *q == p);
    let now: Vec<[usize; 2]> = own.iter().filter_map(|c| Some([at(c.a)?, at(c.b)?])).collect();
    let symbol = |p: PinRef| &prj.pages[p.page].symbols[p.sym];
    let rule_at = rule.map(|(i, _)| i);
    let of_rule = rule.map(|(_, r)| r);
    let first = of_rule.and_then(|r| (0..n).find(|i| r.puts_first(&symbol(points[*i]).tag)));
    if of_rule.is_some_and(|r| !r.first.trim().is_empty()) && first.is_none() {
        return Err(tr_const!("no device its rule puts first is on it"));
    }
    let star = of_rule.is_some_and(|r| r.shape == Shape::Star);
    // A star from a device the rule names needs no layout; its lengths do.
    let far = if star && n > MOST_POINTS { None } else { distances(prj, points, like) };
    let (order, lengths) = if star {
        let hub = match (first, &far) {
            (Some(hub), _) => hub,
            (None, Some(far)) => (0..n).min_by(|a, b| far[*a].iter().sum::<f32>().total_cmp(&far[*b].iter().sum())).unwrap_or(0),
            (None, None) if n > MOST_POINTS => return Err(tr_const!("too many connection points")),
            (None, None) => return Err(NOT_PLACED),
        };
        if now.len() == n - 1 && now.iter().all(|p| p.contains(&hub)) {
            return Ok(None);
        }
        let order: Vec<usize> = [hub].into_iter().chain((0..n).filter(|i| *i != hub)).collect();
        let lengths = far.map(|far| [along(&far, &now), far[hub].iter().sum()]);
        (order, lengths)
    } else {
        let far = far.ok_or(NOT_PLACED)?;
        let mut cost = far.clone();
        if of_rule.is_some_and(|r| r.by_enclosure) {
            let place: Vec<Option<usize>> = points.iter().map(|p| items.locate(prj, symbol(*p)).map(|(e, _)| e)).collect();
            for (i, row) in cost.iter_mut().enumerate() {
                row.iter_mut().enumerate().filter(|(j, _)| place[*j] != place[i]).for_each(|(_, l)| *l += LEAVES);
            }
        }
        let chain = if n <= EXACT { exact(&cost, first) } else { exchanged(&cost, first) };
        // As it is: one chain from the first device of the rule, and no longer.
        let ends = |i: usize| now.iter().filter(|p| p.contains(&i)).count();
        let fits = rule.is_none() || now.len() == n - 1 && (0..n).all(|i| ends(i) <= 2) && first.is_none_or(|f| ends(f) == 1);
        if fits && length(&cost, &chain) + LEAST_SAVING >= along(&cost, &now) {
            return Ok(None);
        }
        let lengths = [along(&far, &now), length(&far, &chain)];
        (chain, Some(lengths))
    };
    Ok(Some(Shorter { wire: net.wires[0], net: net.name.clone(), points: order.into_iter().map(|i| points[i]).collect(), star, rule: rule_at, lengths }))
}

fn along(far: &[Vec<f32>], pairs: &[[usize; 2]]) -> f32 {
    pairs.iter().map(|[a, b]| far[*a][*b]).sum()
}

fn length(far: &[Vec<f32>], chain: &[usize]) -> f32 {
    chain.windows(2).map(|w| far[w[0]][w[1]]).sum()
}

/// The shortest chain through all points: for every set of points and its last one the shortest way.
/// `first`: where it starts.
fn exact(far: &[Vec<f32>], first: Option<usize>) -> Vec<usize> {
    let n = far.len();
    let mut best = vec![vec![(f32::INFINITY, usize::MAX); n]; 1 << n];
    (0..n).filter(|i| first.is_none_or(|f| f == *i)).for_each(|i| best[1 << i][i] = (0.0, usize::MAX));
    for set in 1..1_usize << n {
        for last in (0..n).filter(|l| set & (1 << l) != 0) {
            let (so_far, _) = best[set][last];
            for next in (0..n).filter(|x| set & (1 << x) == 0) {
                let there = &mut best[set | (1 << next)][next];
                if so_far + far[last][next] < there.0 {
                    *there = (so_far + far[last][next], last);
                }
            }
        }
    }
    let mut set = (1 << n) - 1;
    let mut last = (0..n).min_by(|a, b| best[set][*a].0.total_cmp(&best[set][*b].0)).unwrap_or(0);
    let mut chain = Vec::with_capacity(n);
    while last != usize::MAX {
        chain.push(last);
        let from = best[set][last].1;
        set &= !(1 << last);
        last = from;
    }
    chain.reverse();
    chain
}

/// A short chain through many points: from each point on to the nearest one left, then stretches turned round while that
/// shortens it. `first`: where it starts.
fn exchanged(far: &[Vec<f32>], first: Option<usize>) -> Vec<usize> {
    let n = far.len();
    let from = |start: usize| {
        let mut chain = vec![start];
        while chain.len() < n {
            let last = chain[chain.len() - 1];
            let next = (0..n).filter(|i| !chain.contains(i)).min_by(|a, b| far[last][*a].total_cmp(&far[last][*b]));
            chain.extend(next);
        }
        let mut better = true;
        while better {
            better = false;
            for i in usize::from(first.is_some())..n - 1 {
                for j in i + 1..n {
                    let edge = |a: Option<usize>, b: Option<usize>| a.zip(b).map_or(0.0, |(a, b)| far[a][b]);
                    let (left, right) = (i.checked_sub(1).map(|k| chain[k]), chain.get(j + 1).copied());
                    let (a, b) = (Some(chain[i]), Some(chain[j]));
                    if edge(left, b) + edge(a, right) + 0.01 < edge(left, a) + edge(b, right) {
                        chain[i..=j].reverse();
                        better = true;
                    }
                }
            }
        }
        chain
    };
    (0..n).filter(|i| first.is_none_or(|f| f == *i)).map(from).min_by(|a, b| length(far, a).total_cmp(&length(far, b))).unwrap_or_default()
}

#[cfg(test)]
mod tests;
