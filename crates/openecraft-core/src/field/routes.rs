//! The routes of the field cables (roadmap 2.27), in the steps the queries of the analysis
//! keep apart: the cables with their ends ([`jobs`]), the network split into the parts that
//! hang together ([`split`]), each with all its routes depend on, and the routes of one part
//! ([`lay`]), found with the search of the cabinets ([`crate::shortest`]). A cable fills the
//! segments of its own part only, so the parts are planned one without the other.

use super::{place_of, Field, SegmentUse};
use crate::model::Project;
use crate::netlist::Connection;
use crate::routing3d::{self, Class};
use crate::shortest::{reach, Edge};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A cable to plan.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Job {
    pub cable: String,
    pub class: Class,
    /// Device tags of both ends.
    pub ends: [String; 2],
    /// Places (indices) of both ends, and whether they are enclosures.
    pub places: [Option<(usize, bool)>; 2],
    pub diameter: f32,
    pub shielded: bool,
}

/// The cables with at least one end placed, in the order they are laid: power first, thick
/// cables before thin ones. Of the field it reads the tags of the places only.
pub(crate) fn jobs(prj: &Project, conns: &[Connection]) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();
    for c in &prj.cables {
        let cores: Vec<&Connection> = conns.iter().filter(|x| x.cable == c.tag).collect();
        let Some((a, b)) = routing3d::cable_end_tags(prj, c, &cores) else { continue };
        let places = [place_of(prj, &a), place_of(prj, &b)];
        if places == [None, None] {
            continue;
        }
        jobs.push(Job {
            cable: c.tag.clone(),
            class: routing3d::class_of_cable(prj, c, &cores),
            ends: [a, b],
            places,
            diameter: routing3d::cable_diameter(c),
            shielded: routing3d::is_shielded(c),
        });
    }
    jobs.sort_by(|a, b| a.class.cmp(&b.class).then(b.diameter.total_cmp(&a.diameter)).then(crate::model::natural_cmp(&a.cable, &b.cable)));
    jobs
}

/// A segment as the search reads it.
#[derive(Clone, Debug, PartialEq)]
struct Way {
    id: u64,
    a: u64,
    b: u64,
    /// Length in metres, a free run weighted.
    cost: f32,
    classes: u8,
    capacity: Option<f32>,
}

/// A cable from node to node.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    cable: String,
    class: Class,
    /// Cross-section, mm².
    area: f32,
    /// The nodes to pass, both ends included.
    stops: Vec<u64>,
    avoid: Vec<u64>,
}

/// A part of the network that hangs together, with the cables that start in it: all their
/// routes depend on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Part {
    ways: Vec<Way>,
    runs: Vec<Run>,
}

/// The parts of the network that have cables, by their smallest node ID.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Split {
    pub parts: BTreeMap<u64, Arc<Part>>,
    /// The part and the place in it of each job; none for a cable with an end not placed.
    pub at: Vec<Option<(u64, usize)>>,
}

/// The nodes joined by `links`, each with the smallest one it hangs together with.
pub(crate) fn groups(links: impl Iterator<Item = (u64, u64)>) -> HashMap<u64, u64> {
    fn root(up: &mut HashMap<u64, u64>, mut n: u64) -> u64 {
        loop {
            let above = *up.entry(n).or_insert(n);
            if above == n {
                return n;
            }
            let next = up[&above];
            up.insert(n, next);
            n = next;
        }
    }
    let mut up = HashMap::new();
    for (a, b) in links {
        let (a, b) = (root(&mut up, a), root(&mut up, b));
        up.insert(a.max(b), a.min(b));
    }
    let nodes: Vec<u64> = up.keys().copied().collect();
    nodes.into_iter().map(|n| (n, root(&mut up, n))).collect()
}

/// Splits the network without its closed segments into its parts.
pub(crate) fn split(f: &Field, jobs: &[Job]) -> Split {
    let group = groups(f.segments.iter().filter(|s| !s.closed).map(|s| (s.a, s.b)));
    let mut parts: BTreeMap<u64, Part> = BTreeMap::new();
    let mut at = Vec::with_capacity(jobs.len());
    for job in jobs {
        let [Some((a, _)), Some((b, _))] = job.places else {
            at.push(None);
            continue;
        };
        let (a, b) = (f.places[a].node, f.places[b].node);
        let def = f.routes.iter().find(|r| r.cable == job.cable);
        let stops = std::iter::once(a).chain(def.into_iter().flat_map(|d| d.via.iter().copied())).chain([b]).collect();
        let key = *group.get(&a).unwrap_or(&a);
        let part = parts.entry(key).or_default();
        at.push(Some((key, part.runs.len())));
        part.runs.push(Run {
            cable: job.cable.clone(),
            class: job.class,
            area: std::f32::consts::PI * (job.diameter / 2.0).powi(2),
            stops,
            avoid: def.map(|d| d.avoid.clone()).unwrap_or_default(),
        });
    }
    for s in f.segments.iter().filter(|s| !s.closed) {
        let Some(part) = parts.get_mut(&group[&s.a]) else { continue };
        part.ways.push(Way { id: s.id, a: s.a, b: s.b, cost: f.segment_length(s).max(0.001) * s.kind.factor(), classes: s.classes, capacity: s.capacity(f.rules.fill) });
    }
    Split { parts: parts.into_iter().map(|(key, part)| (key, Arc::new(part))).collect(), at }
}

/// The routes through a part and what they fill.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Laid {
    /// The nodes and segments of each cable in order; none without an allowed way.
    pub routes: Vec<Option<(Vec<u64>, Vec<u64>)>>,
    pub segments: Vec<SegmentUse>,
}

/// The ways of a part as a graph.
struct Graph<'a> {
    part: &'a Part,
    /// Node IDs, ascending.
    nodes: Vec<u64>,
    /// Of each node the ways at it, each with the node at its other end.
    at: Vec<Vec<(usize, &'a Way)>>,
}

impl<'a> Graph<'a> {
    fn new(part: &'a Part) -> Graph<'a> {
        let mut nodes: Vec<u64> = part.ways.iter().flat_map(|w| [w.a, w.b]).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let mut g = Graph { part, at: vec![Vec::new(); nodes.len()], nodes };
        for w in &g.part.ways {
            if let (Some(a), Some(b)) = (g.index(w.a), g.index(w.b)) {
                g.at[a].push((b, w));
                g.at[b].push((a, w));
            }
        }
        g
    }

    fn index(&self, node: u64) -> Option<usize> {
        self.nodes.binary_search(&node).ok()
    }

    /// The shortest way between two nodes over the segments `cost` allows, its nodes after the
    /// first and its segments. Of equally long ways the one whose segment at the node with the
    /// larger ID has the smaller ID, and so on back to the other end: neither the order of the
    /// records nor the direction of the cable decides.
    fn shortest(&self, from: u64, to: u64, cost: &dyn Fn(&Way) -> Option<u64>) -> Option<(Vec<u64>, Vec<u64>)> {
        if from == to {
            return Some(Default::default());
        }
        let (start, end) = (self.index(from.min(to))?, self.index(from.max(to))?);
        let edges = |n: usize| self.at[n].iter().filter_map(|&(to, w)| Some(Edge { to, length: cost(w)?, by: w.id }));
        let found = reach(self.nodes.len(), &[(start, 0u64)], Some(end), edges, |new, old| new < old);
        let (mut nodes, mut segments) = (vec![self.nodes[end]], Vec::new());
        let mut n = end;
        while n != start {
            let (before, segment) = found.before[n]?;
            nodes.push(self.nodes[before]);
            segments.push(segment);
            n = before;
        }
        if from < to {
            nodes.reverse();
            segments.reverse();
        }
        nodes.remove(0);
        Some((nodes, segments))
    }
}

/// Lays the cables of a part one after the other: a segment the next one would overfill
/// counts twenty times its length.
pub(crate) fn lay(part: &Part) -> Laid {
    let graph = Graph::new(part);
    let capacity: HashMap<u64, Option<f32>> = part.ways.iter().rev().map(|w| (w.id, w.capacity)).collect();
    let mut used: BTreeMap<u64, SegmentUse> = BTreeMap::new();
    let mut routes = Vec::with_capacity(part.runs.len());
    for run in &part.runs {
        let cost = |w: &Way| {
            if (w.classes != 0 && w.classes & run.class.bit() == 0) || run.avoid.contains(&w.id) {
                return None;
            }
            let full = w.capacity.is_some_and(|cap| used.get(&w.id).map_or(0.0, |u| u.area) + run.area > cap);
            // Whole micrometres: equal ways are equal in whatever order they are added up.
            Some((w.cost * if full { 20.0 } else { 1.0 } * 1e6) as u64)
        };
        let mut route = Some((vec![run.stops[0]], Vec::new()));
        for stop in run.stops.windows(2) {
            route = route.and_then(|(mut nodes, mut segments)| {
                let (n, s) = graph.shortest(stop[0], stop[1], &cost)?;
                nodes.extend(n);
                segments.extend(s);
                Some((nodes, segments))
            });
        }
        for &s in route.iter().flat_map(|(_, segments)| segments) {
            let u = used.entry(s).or_insert_with(|| SegmentUse { segment: s, cables: Vec::new(), area: 0.0, capacity: capacity.get(&s).copied().flatten(), classes: 0 });
            if !u.cables.contains(&run.cable) {
                u.cables.push(run.cable.clone());
                u.area += run.area;
                u.classes |= run.class.bit();
            }
        }
        routes.push(route);
    }
    Laid { routes, segments: used.into_values().collect() }
}

#[cfg(test)]
mod tests;
