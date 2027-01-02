//! The wiring order of nets with the shortest wires in the panel layout (roadmap F06.13): the connection points of a net as
//! one chain whose wires, led as [`super::wire_connections`] leads them, are together as short as can be, or as the first rule
//! of the project for the net ([`crate::model::wiring_rules`]) says.

use super::wire_connections;
use crate::netlist::{connection_key, order, pin_designation, Connection, Net, Netlist, PinRef};
use crate::issue::{Issue, Severity};
use crate::model::wiring_rules::{Shape, WiringRule};
use crate::model::Project;
use openecraft_i18n::tr_const;
use std::collections::HashMap;

/// The most connection points of a net to order.
pub const MOST_POINTS: usize = 40;
/// Up to this many every order is looked at; above, the best one found by exchanging stretches of the chain.
const EXACT: usize = 11;
/// Pairs of connection points wired in one pass over the project.
const PAIRS_AT_ONCE: usize = 20_000;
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
    let (index, items) = (crate::model::connection::Index::all(prj), super::DeviceItems::new(&prj.layout));
    let mut starting: HashMap<PinRef, Vec<&Connection>> = HashMap::new();
    conns.iter().for_each(|c| starting.entry(c.a).or_default().push(c));
    let mut looked_at: Vec<(&Net, Result<Ordering, &'static str>)> = Vec::new();
    for net in open.nets.iter().filter(|n| !n.fluid && !n.wires.is_empty()) {
        if wires.is_some_and(|w| !net.wires.iter().any(|x| w.contains(&x.1))) {
            continue;
        }
        let points = order::joined(prj, net);
        if points.len() < 3 {
            continue;
        }
        let at: HashMap<PinRef, usize> = points.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        let own: Vec<(&Connection, [usize; 2])> = points.iter().flat_map(|p| starting.get(p).into_iter().flatten()).filter_map(|c| Some((*c, [at[&c.a], *at.get(&c.b)?]))).collect();
        let Some(&(like, _)) = own.first() else { continue };
        let rule = order::rule_of(prj, net, &like.potential);
        let star = rule.is_some_and(|(_, r)| r.shape == Shape::Star);
        let tag = |p: &PinRef| prj.pages[p.page].symbols[p.sym].tag.as_str();
        let first = rule.and_then(|(_, r)| points.iter().position(|p| r.puts_first(tag(p))));
        let places: Vec<Option<usize>> = points.iter().map(|p| items.locate(prj, &prj.pages[p.page].symbols[p.sym]).map(|(e, _)| e)).collect();
        let placed = places.iter().all(Option::is_some);
        let left = if order::drawn(prj, open, net) {
            Some(tr_const!("its targets are drawn"))
        } else if rule.is_some_and(|(_, r)| r.shape == Shape::Drawn) {
            Some(tr_const!("a rule keeps the order of the drawing"))
        } else if wires.is_none() && order::point_of(prj, &index, net).is_some_and(|c| !c.worked_out) {
            Some(tr_const!("it has a wiring order"))
        } else if own.iter().any(|(c, _)| !c.joint.is_empty()) {
            Some(tr_const!("jumpers join its terminals"))
        } else if own.iter().any(|(c, _)| !c.cable.is_empty() || !c.harness.is_empty()) {
            Some(tr_const!("cables or harnesses run on it"))
        } else if first.is_none() && rule.is_some_and(|(_, r)| !r.first.trim().is_empty()) {
            Some(tr_const!("no device its rule puts first is on it"))
        } else if star && first.is_some() {
            // A star from a device the rule names needs no layout; its lengths do.
            None
        } else if points.len() > MOST_POINTS {
            Some(tr_const!("too many connection points"))
        } else if !placed {
            Some(NOT_PLACED)
        } else {
            None
        };
        looked_at.push((net, left.map_or_else(|| {
            let measured = placed && points.len() <= MOST_POINTS;
            Ok(Ordering { points, now: own.iter().map(|(_, p)| *p).collect(), like, rule, first, places, measured })
        }, Err)));
    }
    let to_measure: Vec<&Ordering> = looked_at.iter().filter_map(|(_, o)| o.as_ref().ok()).filter(|o| o.measured).collect();
    let mut measured = distances(prj, &to_measure).into_iter();
    let mut out = Found::default();
    for (net, of) in &looked_at {
        let found = match of {
            Ok(o) => o.better(net, if o.measured { measured.next().flatten() } else { None }),
            Err(reason) => Err(*reason),
        };
        match found {
            Ok(s) => out.shorter.extend(s),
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
    // By net, from the first wire of each connection: all its wires are on one net, and on one that runs through the project
    // they are many.
    let mut on: HashMap<usize, (&str, bool)> = HashMap::new();
    for c in conns {
        let Some(net) = c.wires.first().and_then(|w| open.wire_net.get(&w.1)) else { continue };
        let own = c.joint.is_empty() && c.cable.is_empty() && c.harness.is_empty();
        on.entry(*net).or_insert((&c.potential, true)).1 &= own;
    }
    let (items, index) = (super::DeviceItems::new(&prj.layout), crate::model::connection::Index::all(prj));
    let released = order::Released::new(prj);
    open.nets.iter().filter(|n| !n.fluid && released.of(prj, n).is_none()).filter_map(|net| {
        let at = *net.wires.first()?;
        let (potential, free) = *on.get(open.wire_net.get(&at.1)?)?;
        let (i, rule) = order::rule_of(prj, net, potential).filter(|(_, r)| free && r.shape != Shape::Drawn)?;
        let points = order::joined(prj, net);
        if points.len() < 3 || order::point_of(prj, &index, net).is_some() || order::drawn(prj, open, net) {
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

/// A net whose order is looked for: its connection points, the pairs of them that are joined now and one of its connections;
/// the rule for it, the point that puts first, and the enclosures of the points. `measured`: its wires have lengths.
struct Ordering<'a> {
    points: Vec<PinRef>,
    now: Vec<[usize; 2]>,
    like: &'a Connection,
    rule: Option<(usize, &'a WiringRule)>,
    first: Option<usize>,
    places: Vec<Option<usize>>,
    measured: bool,
}

impl Ordering<'_> {
    /// The order the rule asks for, without one the shortest chain; none where the net is wired so.
    fn better(&self, net: &Net, far: Option<Vec<Vec<f32>>>) -> Result<Option<Shorter>, &'static str> {
        let (n, rule) = (self.points.len(), self.rule.map(|(_, r)| r));
        let star = rule.is_some_and(|r| r.shape == Shape::Star);
        let found = if star { self.star(n, far.as_deref())? } else { self.chain(n, rule.is_some_and(|r| r.by_enclosure), &far.ok_or(NOT_PLACED)?) };
        Ok(found.map(|(order, lengths)| Shorter {
            wire: net.wires[0],
            net: net.name.clone(),
            points: order.into_iter().map(|i| self.points[i]).collect(),
            star,
            rule: self.rule.map(|(i, _)| i),
            lengths,
        }))
    }

    fn star(&self, n: usize, far: Option<&[Vec<f32>]>) -> Result<Option<Ordered>, &'static str> {
        let total = |far: &[Vec<f32>], i: usize| far[i].iter().sum::<f32>();
        let nearest = || far.and_then(|far| (0..n).min_by(|a, b| total(far, *a).total_cmp(&total(far, *b))));
        let hub = self.first.or_else(nearest).ok_or(NOT_PLACED)?;
        if self.now.len() == n - 1 && self.now.iter().all(|p| p.contains(&hub)) {
            return Ok(None);
        }
        let order = [hub].into_iter().chain((0..n).filter(|i| *i != hub)).collect();
        Ok(Some((order, far.map(|far| [along(far, &self.now), total(far, hub)]))))
    }

    fn chain(&self, n: usize, by_enclosure: bool, far: &[Vec<f32>]) -> Option<Ordered> {
        let mut cost = far.to_vec();
        if by_enclosure {
            for (row, here) in cost.iter_mut().zip(&self.places) {
                row.iter_mut().zip(&self.places).filter(|(_, there)| *there != here).for_each(|(l, _)| *l += LEAVES);
            }
        }
        let chain = if n <= EXACT { exact(&cost, self.first) } else { exchanged(&cost, self.first) };
        // As it is: one chain from the first device of the rule, and no longer.
        let ends = |i: usize| self.now.iter().filter(|p| p.contains(&i)).count();
        let fits = self.rule.is_none() || self.now.len() == n - 1 && (0..n).all(|i| ends(i) <= 2) && self.first.is_none_or(|f| ends(f) == 1);
        if fits && length(&cost, &chain) + LEAST_SAVING >= along(&cost, &self.now) {
            return None;
        }
        let lengths = [along(far, &self.now), length(far, &chain)];
        Some((chain, Some(lengths)))
    }
}

/// An order of the points of a net, with the length of its wires before and after ([`Shorter::lengths`]).
type Ordered = (Vec<usize>, Option<[f32; 2]>);

fn along(far: &[Vec<f32>], pairs: &[[usize; 2]]) -> f32 {
    pairs.iter().map(|[a, b]| far[*a][*b]).sum()
}

/// The lengths of the wires between each two connection points of every net; none for a net with a device that is not placed.
/// Many pairs are wired in one pass, since each pass reads the whole project.
fn distances(prj: &Project, nets: &[&Ordering]) -> Vec<Option<Vec<Vec<f32>>>> {
    let mut out: Vec<Option<Vec<Vec<f32>>>> = nets.iter().map(|o| Some(vec![vec![0.0; o.points.len()]; o.points.len()])).collect();
    let mut first = 0;
    while first < nets.len() {
        let (mut last, mut pairs) = (first, 0);
        while last < nets.len() && (last == first || pairs < PAIRS_AT_ONCE) {
            pairs += nets[last].points.len() * (nets[last].points.len() - 1) / 2;
            last += 1;
        }
        measure(prj, &nets[first..last], &mut out[first..last]);
        first = last;
    }
    out
}

/// The pairs wired in one pass, and the net and the two points of each.
type Pass = (Vec<Connection>, Vec<(usize, usize, usize)>);

fn measure(prj: &Project, nets: &[&Ordering], out: &mut [Option<Vec<Vec<f32>>>]) {
    // A pass wires two points of one device once: a pair of the same designations waits for the next pass.
    let mut passes: Vec<Pass> = Vec::new();
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    for (n, net) in nets.iter().enumerate() {
        let names: Vec<String> = net.points.iter().map(|p| pin_designation(prj, *p)).collect();
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                let pass = seen.entry((names[i].clone().min(names[j].clone()), names[i].clone().max(names[j].clone()))).or_default();
                if *pass == passes.len() {
                    passes.push(Default::default());
                }
                let (a, b) = (net.points[i], net.points[j]);
                passes[*pass].0.push(Connection { key: connection_key(prj, a, b), a, b, ..net.like.clone() });
                passes[*pass].1.push((n, i, j));
                *pass += 1;
            }
        }
    }
    for (conns, at) in passes {
        let wired = wire_connections(prj, &conns);
        // Two on one busbar system, or bridged in their device, take no wire.
        for (w, &k) in wired.routed.iter().zip(&wired.routed_at) {
            let (n, i, j) = at[k];
            if let Some(far) = &mut out[n] {
                (far[i][j], far[j][i]) = (w.length, w.length);
            }
        }
        wired.open_at.iter().for_each(|&k| out[at[k].0] = None);
    }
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
