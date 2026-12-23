//! The routing network of the mounting plate of an enclosure (roadmap 2.27): its cable
//! ducts by themselves and the routing paths drawn between them, as a graph that is built
//! once and searched for every wire and hose. Nothing of it is stored.

use super::{closest_on_segment, direct_route, item_box, manhattan, DuctRun, Enclosure, EnclosureExt, Face, ItemKind, Layout, PanelItem, Route, WireEnd, DUCT_PROFILE};
use crate::geom::{p, P};
use crate::model::potentials::PotentialKind;
use crate::model::routing3d::{Class, RouteKind, RoutingPath};
use crate::model::Project;
use crate::parts::vec3::{add, dist, path_length, scale, segment_in_box, segments_closest, sub, V3};
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// A routing path joins a cable duct or another path it comes this near to, mm.
pub const JOIN: f32 = 5.0;

/// What is laid: it takes only the routing paths meant for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    pub kind: RouteKind,
    pub class: Class,
}

impl Carried {
    pub const TUBE: Carried = Carried { kind: RouteKind::Tube, class: Class::Fluid };

    /// A wire on `net`, or a core of `cable`.
    pub fn laid(prj: &Project, cable: &str, net: &str) -> Carried {
        Carried { kind: if cable.is_empty() { RouteKind::Wire } else { RouteKind::Cable }, class: class_of_net(prj, net) }
    }

    fn may_use(self, path: &RoutingPath) -> bool {
        path.kind.accepts(self.kind) && (path.classes.is_empty() || path.classes.contains(&self.class))
    }
}

/// Class of a connection from its potential (kind and voltage).
pub fn class_of_net(prj: &Project, net: &str) -> Class {
    let Some(p) = prj.potential(net) else { return Class::Control };
    let volts: f32 = p.voltage.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().unwrap_or(0.0);
    let ac = p.voltage.to_ascii_uppercase().contains("AC");
    match p.kind {
        PotentialKind::L | PotentialKind::N | PotentialKind::Pe => Class::Power,
        PotentialKind::Signal => Class::Signal,
        _ if (ac && volts > 50.0) || volts > 120.0 => Class::Power,
        _ => Class::Control,
    }
}

/// What an edge runs along.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Over the plate: into a duct, from one duct or path to another.
    Across,
    Duct(usize),
    /// A path, and the duct this stretch of it runs along inside: it fills that duct.
    Path(usize, Option<usize>),
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    to: usize,
    len: f32,
    way: Way,
}

/// The ducts and open routing paths of an enclosure as a graph.
pub struct Network<'a> {
    enclosure: &'a Enclosure,
    ducts: Vec<&'a PanelItem>,
    paths: Vec<&'a RoutingPath>,
    /// Points on the centre lines; the first two stand for the ends of a wire.
    nodes: Vec<P>,
    /// Height of the nodes of paths above the plate.
    heights: Vec<Option<f32>>,
    edges: Vec<Vec<Edge>>,
    /// The nodes of each duct along its axis.
    on_duct: Vec<Vec<usize>>,
}

fn axis(duct: &PanelItem, q: P) -> f32 {
    if duct.horizontal() { q.x } else { q.y }
}

/// The stretch of `duct` from `a` to `b` along its axis, the lower end first.
fn stretch(duct: &PanelItem, a: P, b: P) -> (f32, f32) {
    let (s, t) = duct.center_line();
    let (s, t) = (axis(duct, s), axis(duct, t));
    let (a, b) = (axis(duct, a), axis(duct, b));
    (a.min(b).max(s.min(t)), a.max(b).min(s.max(t)))
}

impl<'a> Network<'a> {
    pub fn new(e: &'a Enclosure) -> Network<'a> {
        let ducts: Vec<&PanelItem> = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).collect();
        let paths = if ducts.is_empty() { Vec::new() } else { e.paths.iter().filter(|x| !x.closed && x.points.len() > 1).collect() };
        let mut net = Network { enclosure: e, on_duct: vec![Vec::new(); ducts.len()], ducts, paths, nodes: vec![P::default(); 2], heights: vec![None; 2], edges: vec![Vec::new(); 2] };
        for di in 0..net.ducts.len() {
            let (s, t) = net.ducts[di].center_line();
            net.duct_node(di, s);
            net.duct_node(di, t);
        }
        net.join_ducts();
        net.join_paths();
        for di in 0..net.ducts.len() {
            let duct = net.ducts[di];
            let mut list = std::mem::take(&mut net.on_duct[di]);
            list.sort_by(|&x, &y| axis(duct, net.nodes[x]).total_cmp(&axis(duct, net.nodes[y])));
            for w in list.windows(2) {
                net.edge(w[0], w[1], net.nodes[w[0]].dist(net.nodes[w[1]]), Way::Duct(di));
            }
            net.on_duct[di] = list;
        }
        net
    }

    fn node(&mut self, q: P, height: Option<f32>) -> usize {
        self.nodes.push(q);
        self.heights.push(height);
        self.edges.push(Vec::new());
        self.nodes.len() - 1
    }

    fn duct_node(&mut self, di: usize, q: P) -> usize {
        let n = self.node(q, None);
        self.on_duct[di].push(n);
        n
    }

    fn edge(&mut self, a: usize, b: usize, len: f32, way: Way) {
        self.edges[a].push(Edge { to: b, len, way });
        self.edges[b].push(Edge { to: a, len, way });
    }

    /// Junctions between ducts (crossing, T or touching at the ends).
    fn join_ducts(&mut self) {
        for i in 0..self.ducts.len() {
            for j in i + 1..self.ducts.len() {
                let (ra, rb) = (self.ducts[i].rect().expand(1.0), self.ducts[j].rect().expand(1.0));
                let overlap = ra.min.x <= rb.max.x && rb.min.x <= ra.max.x && ra.min.y <= rb.max.y && rb.min.y <= ra.max.y;
                if !overlap {
                    continue;
                }
                let (ai, aj) = (self.ducts[i].center_line(), self.ducts[j].center_line());
                // Closest pair of points between the two centre lines (good enough for
                // axis parallel ducts).
                let candidates = [aj.0, aj.1, closest_on_segment(ai.0, aj.0, aj.1), closest_on_segment(ai.1, aj.0, aj.1)];
                let mut best: Option<(P, P, f32)> = None;
                for c in candidates {
                    let on_i = closest_on_segment(c, ai.0, ai.1);
                    let on_j = closest_on_segment(on_i, aj.0, aj.1);
                    let dist = manhattan(on_i, on_j);
                    if best.map(|bst| dist < bst.2).unwrap_or(true) {
                        best = Some((on_i, on_j, dist));
                    }
                }
                if let Some((pi, pj, dist)) = best {
                    let (ni, nj) = (self.duct_node(i, pi), self.duct_node(j, pj));
                    self.edge(ni, nj, dist, Way::Across);
                }
            }
        }
    }

    /// The paths with their corners, joined where they lie in a duct (or beside it by less
    /// than [`JOIN`]) and where they meet each other.
    fn join_paths(&mut self) {
        let e = self.enclosure;
        let boxes: Vec<(V3, V3)> = self.ducts.iter().map(|d| item_box(e, d)).map(|(lo, hi)| (lo.map(|v| v - JOIN), hi.map(|v| v + JOIN))).collect();
        // Of each path the stretches that run along a duct inside it, by their way along the path.
        let mut inside: Vec<Vec<(f32, f32, usize)>> = vec![Vec::new(); self.paths.len()];
        // Of each path its nodes with their way along it.
        let mut stops: Vec<Vec<(f32, usize)>> = vec![Vec::new(); self.paths.len()];
        let starts: Vec<Vec<f32>> = self.paths.iter().map(|x| x.points.windows(2).scan(0.0, |at, s| { let start = *at; *at += dist(s[0], s[1]); Some(start) }).collect()).collect();
        for pi in 0..self.paths.len() {
            let points = &self.paths[pi].points;
            for (k, s) in points.windows(2).enumerate() {
                let (a, d) = (s[0], sub(s[1], s[0]));
                let len = dist(s[0], s[1]);
                let corner = self.path_node(a);
                stops[pi].push((starts[pi][k], corner));
                for (di, bx) in boxes.iter().enumerate() {
                    let Some((t0, t1)) = segment_in_box(s[0], s[1], *bx) else { continue };
                    let (c0, c1) = self.ducts[di].center_line();
                    let flat = |q: V3| { let q = e.over_plate(q).0; [q.x, q.y, 0.0] };
                    let (fa, fb) = (flat(s[0]), flat(s[1]));
                    let nearest = segments_closest(fa, sub(fb, fa), [c0.x, c0.y, 0.0], [c1.x - c0.x, c1.y - c0.y, 0.0]).0.clamp(t0, t1);
                    // Along the duct it can be left at either end of the stretch.
                    let mut joined: Vec<P> = Vec::new();
                    for t in [nearest, t0, t1] {
                        let q = add(a, scale(d, t));
                        let on_duct = closest_on_segment(e.over_plate(q).0, c0, c1);
                        if joined.iter().any(|x| x.same(on_duct)) {
                            continue;
                        }
                        joined.push(on_duct);
                        let (np, nd) = (self.path_node(q), self.duct_node(di, on_duct));
                        stops[pi].push((starts[pi][k] + t * len, np));
                        self.edge(np, nd, manhattan(self.nodes[np], on_duct), Way::Across);
                    }
                    let on = |t: f32| closest_on_segment(e.over_plate(add(a, scale(d, t))).0, c0, c1);
                    if let Some((t0, t1)) = segment_in_box(s[0], s[1], item_box(e, self.ducts[di])).filter(|&(t0, t1)| !on(t0).same(on(t1))) {
                        inside[pi].push((starts[pi][k] + t0 * len, starts[pi][k] + t1 * len, di));
                    }
                }
                for pj in 0..pi {
                    for (l, o) in self.paths[pj].points.windows(2).enumerate() {
                        let other = sub(o[1], o[0]);
                        let (t, u) = segments_closest(a, d, o[0], other);
                        let (q, r) = (add(a, scale(d, t)), add(o[0], scale(other, u)));
                        let gap = dist(q, r);
                        if gap < JOIN {
                            let (nq, nr) = (self.path_node(q), self.path_node(r));
                            stops[pi].push((starts[pi][k] + t * len, nq));
                            stops[pj].push((starts[pj][l] + u * dist(o[0], o[1]), nr));
                            self.edge(nq, nr, gap, Way::Across);
                        }
                    }
                }
            }
            let last = self.path_node(points[points.len() - 1]);
            stops[pi].push((path_length(points), last));
        }
        for (pi, mut list) in stops.into_iter().enumerate() {
            let drawn = path_length(&self.paths[pi].points);
            let factor = if self.paths[pi].length > 0.0 && drawn > 0.0 { self.paths[pi].length / drawn } else { 1.0 };
            list.sort_by(|x, y| x.0.total_cmp(&y.0));
            for w in list.windows(2) {
                let middle = (w[0].0 + w[1].0) / 2.0;
                let duct = inside[pi].iter().find(|x| x.0 <= middle && middle <= x.1).map(|x| x.2);
                self.edge(w[0].1, w[1].1, (w[1].0 - w[0].0) * factor, Way::Path(pi, duct));
            }
        }
    }

    fn path_node(&mut self, q: V3) -> usize {
        let (q, above) = self.enclosure.over_plate(q);
        self.node(q, Some(above))
    }

    /// The shortest way from `from` to `to` for what is `carried` (`None`: through the
    /// ducts only), see [`super::route_weighted`].
    pub fn route(&self, from: WireEnd, to: WireEnd, carried: Option<Carried>, cost: &dyn Fn(u64, f32, f32) -> f32) -> Route {
        self.search(from, to, carried, cost).unwrap_or_else(|| direct_route(self.enclosure, from, to))
    }

    fn search(&self, from: WireEnd, to: WireEnd, carried: Option<Carried>, cost: &dyn Fn(u64, f32, f32) -> f32) -> Option<Route> {
        if self.ducts.is_empty() {
            return None;
        }
        let base = self.nodes.len();
        // Entries: a wire leaves its device into the nearest duct in its direction (not
        // across the plate to some farther duct).
        let mut entries: Vec<P> = Vec::new();
        let mut chains: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut own: HashMap<usize, Vec<Edge>> = HashMap::new();
        let mut link = |a: usize, b: usize, len: f32, way: Way| {
            own.entry(a).or_default().push(Edge { to: b, len, way });
            own.entry(b).or_default().push(Edge { to: a, len, way });
        };
        for (end, w) in [(0usize, from), (1usize, to)] {
            let all: Vec<(usize, P, f32)> = self
                .ducts
                .iter()
                .enumerate()
                .map(|(di, d)| {
                    let (s, t) = d.center_line();
                    let c = closest_on_segment(w.pos, s, t);
                    (di, c, manhattan(w.pos, c))
                })
                .collect();
            let ahead: Vec<(usize, P, f32)> = all.iter().copied().filter(|e| w.ahead(e.1)).collect();
            let near = if ahead.is_empty() { all } else { ahead };
            let nearest = near.iter().map(|e| e.2).fold(f32::INFINITY, f32::min);
            for (di, c, dist) in near.into_iter().filter(|e| e.2 <= nearest + 1.0) {
                let n = base + entries.len();
                entries.push(c);
                link(end, n, dist, Way::Across);
                let k = chains.iter().position(|x| x.0 == di).unwrap_or_else(|| {
                    chains.push((di, self.on_duct[di].clone()));
                    chains.len() - 1
                });
                let at = axis(self.ducts[di], c);
                let place = |i: usize| axis(self.ducts[di], if i < base { self.nodes[i] } else { entries[i - base] });
                let behind = chains[k].1.partition_point(|&i| place(i).total_cmp(&at).is_le());
                chains[k].1.insert(behind, n);
            }
        }
        let pos = |i: usize| match i {
            0 => from.pos,
            1 => to.pos,
            i if i < base => self.nodes[i],
            i => entries[i - base],
        };
        // The ducts entered are chained anew, their edges in the network left out.
        for (di, list) in &chains {
            for w in list.windows(2) {
                link(w[0], w[1], pos(w[0]).dist(pos(w[1])), Way::Duct(*di));
            }
        }
        let open = |way: Way| match way {
            Way::Across => true,
            Way::Duct(di) => !chains.iter().any(|c| c.0 == di),
            Way::Path(pi, _) => carried.is_some_and(|c| c.may_use(self.paths[pi])),
        };
        // Dijkstra on the weighted lengths, the first node among equals; `real` keeps the
        // real length of the path.
        let n = base + entries.len();
        let mut dist = vec![f32::INFINITY; n];
        let mut real = vec![0.0f32; n];
        let mut prev = vec![(usize::MAX, Way::Across); n];
        let mut done = vec![false; n];
        let mut queue = BinaryHeap::from([Reverse((0u32, 0usize))]);
        dist[0] = 0.0;
        while let Some(Reverse((_, u))) = queue.pop() {
            if u == 1 {
                break;
            }
            if std::mem::replace(&mut done[u], true) {
                continue;
            }
            let fixed = self.edges.get(u).into_iter().flatten().filter(|e| open(e.way));
            for e in fixed.chain(own.get(&u).into_iter().flatten()) {
                let weight = match e.way {
                    Way::Duct(di) | Way::Path(_, Some(di)) => {
                        let (from, to) = stretch(self.ducts[di], pos(u), pos(e.to));
                        e.len * cost(self.ducts[di].id, from, to).max(1.0)
                    }
                    _ => e.len,
                };
                if dist[u] + weight < dist[e.to] {
                    dist[e.to] = dist[u] + weight;
                    real[e.to] = real[u] + e.len;
                    prev[e.to] = (u, e.way);
                    // Not negative: the bits order as the numbers do.
                    queue.push(Reverse((dist[e.to].to_bits(), e.to)));
                }
            }
        }
        if !dist[1].is_finite() {
            return None;
        }
        let mut path = vec![(1usize, Way::Across)];
        while path[path.len() - 1].0 != 0 {
            let last = path.len() - 1;
            let (before, way) = prev[path[last].0];
            path[last].1 = way;
            path.push((before, Way::Across));
        }
        path.reverse();
        let mut runs: Vec<DuctRun> = Vec::new();
        for w in path.windows(2) {
            let (Way::Duct(di) | Way::Path(_, Some(di))) = w[1].1 else { continue };
            let (from, to) = stretch(self.ducts[di], pos(w[0].0), pos(w[1].0));
            let run = DuctRun { duct: self.ducts[di].id, from, to };
            match runs.last_mut() {
                Some(last) if last.duct == run.duct && (last.to - run.from).abs() < 0.01 => last.to = run.to,
                Some(last) if last.duct == run.duct && (run.to - last.from).abs() < 0.01 => last.from = run.from,
                _ => runs.push(run),
            }
        }
        let mut points: Vec<P> = Vec::new();
        let mut space: Vec<V3> = Vec::new();
        for &(i, way) in &path {
            let q = pos(i);
            let height = self.heights.get(i).copied().flatten().unwrap_or(DUCT_PROFILE.1 / 2.0);
            if let (Some(&last), Some(&low)) = (points.last(), space.last()) {
                // Orthogonal legs for the way into / out of the duct.
                if !matches!(way, Way::Path(..)) && last.x != q.x && last.y != q.y {
                    points.push(p(q.x, last.y));
                    space.push([q.x, last.y, low[2]]);
                }
            }
            if points.last().map(|l: &P| !l.same(q)).unwrap_or(true) {
                points.push(q);
            }
            if space.last().is_none_or(|l| crate::parts::vec3::dist(*l, [q.x, q.y, height]) > 0.01) {
                space.push([q.x, q.y, height]);
            }
        }
        if !path.iter().any(|s| matches!(s.1, Way::Path(..))) {
            space.clear();
        }
        Some(Route { points, plate_length: real[1], via_ducts: true, runs, space, looped: false })
    }
}

/// The networks of the enclosures of a layout, each built when it is first asked for.
pub struct Networks<'a> {
    pub layout: &'a Layout,
    of: Vec<OnceCell<Network<'a>>>,
}

impl<'a> Networks<'a> {
    pub fn new(layout: &'a Layout) -> Networks<'a> {
        Networks { layout, of: layout.enclosures.iter().map(|_| OnceCell::new()).collect() }
    }

    pub fn of(&self, enclosure: usize) -> &Network<'a> {
        self.of[enclosure].get_or_init(|| Network::new(&self.layout.enclosures[enclosure]))
    }
}

#[cfg(test)]
mod tests;
