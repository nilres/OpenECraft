#![allow(unused_imports)]
use openecraft_core::routing3d::queries::*;
// uses of the module
use openecraft_core::routing3d::{Job, Routing, RoutedItem, RouteKind, ROUTING_THREADS};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, RoutedWire};
use openecraft_query::{Db, Durability, Error, Query};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use openecraft_core::netlist::{Connection, NetQueries, Netlist};
use openecraft_core::sample::EXAMPLES;

fn inputs(prj: &Project) -> (Vec<RoutedWire>, Vec<Connection>, Netlist) {
    let mut q = NetQueries::default();
    q.sync(prj);
    let (nl, open) = q.netlists(prj);
    let conns = Vec::clone(&q.connections(prj, &nl, &open));
    let (wiring, _) = panel::virtual_wiring(prj, &conns);
    (wiring, conns, open)
}

/// The routing by components and by the router on the whole project, with the wires.
fn both(prj: &Project, queries: &mut RouteQueries) -> ((Routing, Vec<RoutedWire>), (Routing, Vec<RoutedWire>)) {
    let (wiring, conns, open) = inputs(prj);
    let jobs = openecraft_core::routing3d::jobs(prj, &wiring, &conns, &open);
    let mut old = wiring.clone();
    let oracle = openecraft_core::routing3d::route_straight_out(prj, &mut old, jobs.clone(), &|_, _| {}, openecraft_core::parallel::threads().min(ROUTING_THREADS));
    let mut new = wiring;
    let routing = queries.routing(prj, &mut new, jobs, &|_, _| {});
    ((routing, new), (oracle, old))
}

fn jobs_of(prj: &Project) -> Vec<Job> {
    let (w, c, o) = inputs(prj);
    openecraft_core::routing3d::jobs(prj, &w, &c, &o)
}

/// The project with the devices of its smallest group of routes moved to an enclosure
/// of their own outside every room, so that it has one more component.
fn split(prj: &Project) -> Project {
    let mut parent: BTreeMap<u64, u64> = BTreeMap::new();
    fn root(p: &mut BTreeMap<u64, u64>, x: u64) -> u64 {
        let q = *p.entry(x).or_insert(x);
        if q == x {
            return x;
        }
        let r = root(p, q);
        p.insert(x, r);
        r
    }
    for j in &jobs_of(prj) {
        let ids: Vec<u64> = j.ends.iter().filter_map(|e| e.item).collect();
        for id in &ids {
            let (a, b) = (root(&mut parent, ids[0]), root(&mut parent, *id));
            parent.insert(a.max(b), a.min(b));
        }
    }
    let mut groups: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for k in parent.keys().copied().collect::<Vec<_>>() {
        groups.entry(root(&mut parent, k)).or_default().push(k);
    }
    let smallest = groups.into_values().min_by_key(|g| g.len()).expect("a project with routes");
    let mut prj = prj.clone();
    let from = prj.layout.enclosures.iter().position(|e| e.items.iter().any(|i| smallest.contains(&i.id))).unwrap();
    let mut other = prj.layout.enclosures[from].clone();
    (other.id, other.name, other.bayed_to, other.room) = (prj.new_id(), "+SPLIT".into(), 0, 0);
    other.items.clear();
    let items = std::mem::take(&mut prj.layout.enclosures[from].items);
    let (moved, kept): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| smallest.contains(&i.id));
    prj.layout.enclosures[from].items = kept;
    other.items = moved;
    prj.layout.enclosures.push(other);
    prj
}

fn components_of(prj: &Project) -> usize {
    let jobs = jobs_of(prj);
    components(prj, &jobs).0.into_iter().collect::<BTreeSet<_>>().len()
}

/// A routing as a set of what it holds, bundles by the keys of their items.
fn canon(r: &Routing) -> Vec<String> {
    let mut out: Vec<String> = r.items.iter().map(|i| format!("{i:?}")).collect();
    out.extend(r.bundles.iter().map(|b| format!("bundle {:?} {:?} {:?}", b.items.iter().map(|&i| &r.items[i].key).collect::<Vec<_>>(), b.points, b.ties)));
    out.extend(r.branches.iter().map(|b| format!("branch {:?} {:?}", b.at, b.bundles.iter().map(|&i| &r.bundles[i].points).collect::<Vec<_>>())));
    out.extend(r.shields.iter().map(|s| format!("{s:?}")));
    out.extend(r.paths.iter().map(|p| format!("{p:?}")));
    out.extend(r.changes.iter().map(|c| format!("{c:?}")));
    out.extend(r.problems.iter().map(|p| format!("problem {p:?}")));
    out[r.items.len()..].sort();
    out
}

/// Asserts equality, naming what differs first.
fn same(a: &Routing, b: &Routing, what: &str) {
    assert_eq!(a.items.len(), b.items.len(), "{what}: items");
    for (x0, y0) in a.items.iter().zip(&b.items) {
        let (x, y) = (format!("{x0:?}"), format!("{y0:?}"));
        let at = x.chars().zip(y.chars()).position(|(p, q)| p != q).unwrap_or(0);
        assert!(x == y, "{what}: item differs at {at}: {} / {}", &x[at.saturating_sub(150)..(at + 100).min(x.len())], &y[at.saturating_sub(150)..(at + 100).min(y.len())]);
    }
    assert_eq!(canon(a), canon(b), "{what}");
    assert!(a == b, "{what}: same content, other order");
}

#[test]
fn the_components_route_as_the_router_does_on_the_samples() {
    let mut routed = 0;
    for e in EXAMPLES.iter() {
        let prj = (e.build)();
        if jobs_of(&prj).is_empty() {
            continue;
        }
        routed += 1;
        let (new, old) = both(&prj, &mut RouteQueries::default());
        same(&new.0, &old.0, e.key);
        assert!(new.1 == old.1, "{}: wires", e.key);
    }
    assert!(routed >= 8, "samples with 3D routes: {routed}");
}

#[test]
fn several_components_route_as_the_router_does() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    assert_eq!(components_of(&prj), 2);
    let (new, old) = both(&prj, &mut RouteQueries::default());
    assert!(new.1 == old.1, "wires");
    assert!(new.0.items == old.0.items);
    assert!(canon(&new.0) == canon(&old.0));
}

#[test]
fn a_routing_path_and_a_reservation_route_their_component_only() {
    let mut prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let mut q = RouteQueries::default();
    both(&prj, &mut q);
    let runs = q.recomputed("routing_component");
    let id = prj.new_id();
    let e = prj.layout.enclosures.last_mut().unwrap();
    e.paths.push(openecraft_core::routing3d::RoutingPath { id, points: vec![[100.0, 100.0, 150.0], [100.0, 500.0, 150.0]], width: 40.0, ..Default::default() });
    let (new, old) = both(&prj, &mut q);
    assert_eq!(q.recomputed("routing_component"), runs + 1);
    assert!(new.1 == old.1 && new.0.items == old.0.items);
    prj.layout.enclosures.last_mut().unwrap().reservations.push(openecraft_core::routing3d::Reservation { id: id + 1, max: [50.0; 3], ..Default::default() });
    both(&prj, &mut q);
    assert_eq!(q.recomputed("routing_component"), runs + 2);
}

#[test]
fn moving_a_part_routes_its_component_only() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let mut q = RouteQueries::default();
    let first = both(&prj, &mut q).0;
    assert_eq!(q.recomputed("routing_component"), 2);
    // The same project again: nothing runs.
    assert!(both(&prj, &mut q).0 == first);
    assert_eq!(q.recomputed("routing_component"), 2);
    // A device of the split enclosure moves: it alone is routed again.
    let jobs = jobs_of(&prj);
    let mut moved = prj.clone();
    let split_at = moved.layout.enclosures.len() - 1;
    let id = moved.layout.enclosures[split_at].items.iter().find(|i| jobs.iter().any(|j| j.ends.iter().any(|e| e.item == Some(i.id)))).unwrap().id;
    moved.layout.enclosures[split_at].items.iter_mut().find(|i| i.id == id).unwrap().x += 40.0;
    let after = both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 3);
    same(&after.0 .0, &after.1 .0, "moved");
    // And the other enclosure: only its component again.
    let id = moved.layout.enclosures[0].items.iter().find(|i| jobs.iter().any(|j| j.ends.iter().any(|e| e.item == Some(i.id)))).unwrap().id;
    moved.layout.enclosures[0].items.iter_mut().find(|i| i.id == id).unwrap().x += 40.0;
    both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 4);
}


#[test]
fn a_component_that_is_gone_takes_its_input_and_results_along() {
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let mut q = RouteQueries::default();
    both(&split(&prj), &mut q);
    let (inputs, results) = (q.db.inputs(), q.db.memos());
    let (new, old) = both(&prj, &mut q);
    same(&new.0, &old.0, "joined again");
    let mut fresh = RouteQueries::default();
    both(&prj, &mut fresh);
    assert_eq!((q.db.inputs(), q.db.memos()), (fresh.db.inputs(), fresh.db.memos()));
    assert!(q.db.inputs() < inputs && q.db.memos() < results);
}

/// Reads the length of a route only, as a check or a report would.
const DEPENDENT: Query<(u64, String), u32> = Query { name: "dependent", run: dependent };

fn dependent(db: &Db, arg: (u64, String)) -> Result<u32, Error> {
    Ok(db.get(&LENGTH, arg)?.unwrap_or(0))
}

fn read_lengths(q: &RouteQueries, keys: &[String]) -> Vec<u32> {
    keys.iter().map(|k| *q.db.get(&DEPENDENT, (q.owner[k], k.clone())).unwrap()).collect()
}

#[test]
fn a_route_that_stays_as_it_is_stops_what_reads_its_length() {
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let mut q = RouteQueries::default();
    both(&prj, &mut q);
    let keys: Vec<String> = jobs_of(&prj).into_iter().map(|j| j.key).collect();
    let before: Vec<_> = keys.iter().map(|k| (q.route(k), q.route_length(k))).collect();
    let lengths_before = read_lengths(&q, &keys);
    let (routes, lengths, readers) = (q.recomputed("route"), q.recomputed("route_length"), q.recomputed("dependent"));
    assert_eq!((routes, lengths, readers), (keys.len(), keys.len(), keys.len()));
    // The device the last route ends at moves: the routes before it stay as they were.
    let last = jobs_of(&prj).pop().unwrap();
    let id = last.ends.iter().find_map(|e| e.item).unwrap();
    let mut moved = prj.clone();
    let it = moved.layout.enclosures.iter_mut().flat_map(|e| &mut e.items).find(|i| i.id == id).unwrap();
    it.x += 40.0;
    both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 2);
    let after: Vec<_> = keys.iter().map(|k| (q.route(k), q.route_length(k))).collect();
    let changed = before.iter().zip(&after).filter(|(b, a)| b.0 != a.0).count();
    assert!(changed >= 1 && changed < keys.len(), "{changed} of {} routes changed", keys.len());
    assert_eq!(q.recomputed("route") - routes, keys.len(), "every route reads its component");
    assert_eq!(q.recomputed("route_length") - lengths, changed, "the lengths of the routes that did not change are not read again");
    // What reads a length runs again only where the length differs, not where only the points do.
    let lengths_after = read_lengths(&q, &keys);
    let differs = lengths_before.iter().zip(&lengths_after).filter(|(b, a)| b != a).count();
    assert!(differs >= 1, "a length changed");
    assert_eq!(q.recomputed("dependent") - readers, differs, "readers of equal lengths are not run again");
    assert!(differs <= changed);
}

#[test]
fn the_routing_is_the_same_on_every_build() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let (wiring, conns, open) = inputs(&prj);
    let jobs = openecraft_core::routing3d::jobs(&prj, &wiring, &conns, &open);
    let run = |q: &mut RouteQueries, prj: &Project| {
        let mut w = wiring.clone();
        (q.routing(prj, &mut w, jobs.clone(), &|_, _| {}), w)
    };
    let first = run(&mut RouteQueries::default(), &prj);
    assert!(run(&mut RouteQueries::default(), &prj) == first, "repeated");
    // Every component routed again on a warm database: parts moved, then back.
    let mut moved = prj.clone();
    for e in &mut moved.layout.enclosures {
        e.items.iter_mut().for_each(|i| i.x += 40.0);
    }
    let mut q = RouteQueries::default();
    assert!(run(&mut q, &prj) == first, "warm");
    run(&mut q, &moved);
    assert!(run(&mut q, &prj) == first, "moved and back");
}

#[test]
fn a_route_that_cannot_be_laid_costs_its_own_component_the_straight_ways_out_only() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let (wiring, conns, open) = inputs(&prj);
    let jobs = openecraft_core::routing3d::jobs(&prj, &wiring, &conns, &open);
    let (of_job, _) = components(&prj, &jobs);
    let run = |jobs: Vec<Job>| {
        let mut w = wiring.clone();
        RouteQueries::default().routing(&prj, &mut w, jobs, &|_, _| {})
    };
    let clean = run(jobs.clone());
    let mut broken = jobs.clone();
    // The first route ends at a place no route can come to.
    broken[0].ends.iter_mut().for_each(|e| e.point = e.point.map(|p| [p[0] + 1.0e6, p[1], p[2]]));
    let routing = run(broken);
    assert!(routing.items.iter().any(|i| !i.routed()), "one route is stuck");
    let others: Vec<&Job> = jobs.iter().enumerate().filter(|(n, _)| of_job[*n] != of_job[0]).map(|(_, j)| j).collect();
    assert!(!others.is_empty());
    for j in &others {
        assert!(routing.item(&j.key) == clean.item(&j.key), "{}: the other component keeps its straight ways out", j.key);
    }
}
