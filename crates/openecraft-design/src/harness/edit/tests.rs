use super::*;
use crate::harness::{topology, Harness, HarnessWire};
use crate::model::harness::{Fixing, Protection};
use crate::model::routing3d::{RouteRule, Take};
use crate::netlist::{Connection, Netlist};
use crate::panel::RoutedWire;
use crate::routing3d::Routing;
use std::sync::Arc;

/// An analysis of a project without connections.
#[derive(Default)]
struct Empty(Netlist, Routing);

impl Wired for Empty {
    fn connections(&self) -> &[Connection] {
        &[]
    }

    fn open(&self) -> &Netlist {
        &self.0
    }

    fn wiring(&self) -> &[RoutedWire] {
        &[]
    }

    fn routing(&self) -> &Routing {
        &self.1
    }

    fn harness_wires(&self, _: &Project, _: &Harness) -> Arc<Vec<HarnessWire>> {
        Arc::default()
    }

    fn harness_topology(&self, prj: &Project, h: &Harness) -> Arc<Topology> {
        Arc::new(topology::build(prj, self, h, &[]))
    }
}

/// -WH1 with one segment S1 from N1 to N2: 100 mm to the right, 100 mm down; with protections and fixings on it.
fn project() -> Project {
    let node = |id: u64, name: &str, pos: V3, connector: &str| Node { id, name: name.into(), pos, connectors: vec![connector.into()], ..Default::default() };
    let s1 = || Place::Id(3);
    let h = Harness {
        id: 10,
        tag: "-WH1".into(),
        nodes: vec![node(1, "N1", [0.0; 3], "-K1"), node(2, "N2", [100.0, 100.0, 0.0], "-K2")],
        segments: vec![Segment { id: 3, name: "S1".into(), start: Place::Id(1), end: Place::Id(2), points: vec![[100.0, 0.0, 0.0]], length: 400.0, ..Default::default() }],
        protections: vec![
            Protection { id: 4, name: "P1".into(), segment: s1(), start: 0.0, end: 0.5, ..Default::default() },
            Protection { id: 5, name: "P2".into(), segment: s1(), start: 0.8, end: 1.0, ..Default::default() },
            Protection { id: 6, name: "P3".into(), start: 0.0, end: 1.0, ..Default::default() },
        ],
        fixings: vec![Fixing { id: 7, name: "F1".into(), segment: s1(), location: 0.125, ..Default::default() }, Fixing { id: 8, name: "F2".into(), segment: s1(), location: 0.625, ..Default::default() }],
        ..Default::default()
    };
    let mut prj = Project { harnesses: vec![h], next_id: 100, ..Default::default() };
    prj.layout.route_rules.push(RouteRule { id: 20, steps: vec![RouteStep::Segment { take: Take::Through, segment: 3 }], ..Default::default() });
    prj
}

#[test]
fn a_split_keeps_what_is_on_the_segment_in_its_place() {
    let mut prj = project();
    let an = Empty::default();
    assert_eq!(split(&mut prj, &an, "-WH1", "S1", 0.25).unwrap(), ("N3".to_string(), "S2".to_string()));
    let h = &prj.harnesses[0];
    assert_eq!(h.nodes[2].pos, [50.0, 0.0, 0.0]);
    let (a, b) = (&h.segments[0], &h.segments[1]);
    assert_eq!((a.id, &a.start, &a.end, a.length, a.points.len()), (3, &Place::Id(1), &Place::Id(h.nodes[2].id), 100.0, 0));
    assert_eq!((&b.start, &b.end, b.length, b.points.as_slice()), (&Place::Id(h.nodes[2].id), &Place::Id(2), 300.0, &[[100.0, 0.0, 0.0]][..]));
    // P1 goes over the new node: a part of it stays on each side.
    let on = |p: &Protection| (p.name.clone(), p.segment.clone(), (p.start * 1000.0).round(), (p.end * 1000.0).round());
    let second = Place::Id(b.id);
    assert_eq!(h.protections.iter().map(on).collect::<Vec<_>>(), [("P1".into(), Place::Id(3), 0.0, 1000.0), ("P2".into(), second.clone(), 733.0, 1000.0), ("P3".into(), Place::Unset, 0.0, 1000.0), ("P4".into(), second.clone(), 0.0, 333.0)]);
    assert_eq!((h.fixings[0].segment.clone(), h.fixings[0].location), (Place::Id(3), 0.5));
    assert_eq!((h.fixings[1].segment.clone(), h.fixings[1].location), (second, 0.5));
    let mut ids: Vec<u64> = h.nodes.iter().map(|n| n.id).chain(h.segments.iter().map(|s| s.id)).chain(h.protections.iter().map(|p| p.id)).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 3 + 2 + 4, "every one has an ID of its own");
}

#[test]
fn joining_takes_a_split_back() {
    for turned in [false, true] {
        let mut prj = project();
        let an = Empty::default();
        let (node, new) = split(&mut prj, &an, "-WH1", "S1", 0.25).unwrap();
        if turned {
            // The second part drawn the other way round.
            let s = prj.harnesses[0].segments.iter_mut().find(|s| s.name == new).unwrap();
            std::mem::swap(&mut s.start, &mut s.end);
            s.points.reverse();
            let id = s.id;
            prj.harnesses[0].fixings.iter_mut().filter(|f| f.segment == Place::Id(id)).for_each(|f| f.location = 1.0 - f.location);
        }
        let lost = prj.harnesses[0].segments[1].id;
        prj.layout.route_rules[0].steps.push(RouteStep::Segment { take: Take::Through, segment: lost });
        assert_eq!(join(&mut prj, &an, "-WH1", &node).unwrap(), "S1");
        let (h, was) = (&prj.harnesses[0], &project().harnesses[0]);
        assert_eq!(h.nodes, was.nodes);
        let s = &h.segments[0];
        assert_eq!((h.segments.len(), &s.start, &s.end, s.length), (1, &Place::Id(1), &Place::Id(2), 400.0), "{turned}");
        assert_eq!(s.points, [[50.0, 0.0, 0.0], [100.0, 0.0, 0.0]]);
        for (f, was) in h.fixings.iter().zip(&was.fixings) {
            assert!((f.location - was.location).abs() < 1e-4 && f.segment == was.segment, "{turned} {f:?}");
        }
        assert_eq!(prj.layout.route_rules[0].steps, [RouteStep::Segment { take: Take::Through, segment: 3 }]);
    }
}

#[test]
fn what_cannot_be_split_or_joined_is_refused() {
    let mut prj = project();
    let an = Empty::default();
    assert!(split(&mut prj, &an, "-WH1", "S9", 0.5).is_err());
    assert!(split(&mut prj, &an, "-WH1", "S1", 0.0).is_err());
    assert!(join(&mut prj, &an, "-WH1", "N1").unwrap_err().contains("connectors"));
    assert!(join(&mut prj, &an, "-WH1", "N9").is_err());
    let (node, _) = split(&mut prj, &an, "-WH1", "S1", 0.5).unwrap();
    let (from, to) = (prj.harnesses[0].nodes[2].id, 1);
    assert_eq!(connect(&mut prj, "-WH1", from, to).as_deref(), Some("S3"));
    assert!(join(&mut prj, &an, "-WH1", &node).unwrap_err().contains("between two"));
    assert_eq!(prj.harnesses[0].segments.len(), 3);
    // Two ways between the same two nodes are not joined to a loop.
    prj.harnesses[0].segments.remove(1);
    assert!(join(&mut prj, &an, "-WH1", &node).unwrap_err().contains("loop"));
}

#[test]
fn nodes_and_points_are_put_where_they_are_dropped() {
    let mut prj = project();
    let an = Empty::default();
    move_node(&mut prj, &an, "-WH1", 1, [5.0, 6.0, 7.0]);
    move_point(&mut prj, "-WH1", "S1", 0, [90.0, 1.0, 2.0]);
    move_point(&mut prj, "-WH1", "S1", 9, [0.0; 3]);
    assert_eq!(prj.harnesses[0].nodes[0].pos, [5.0, 6.0, 7.0]);
    assert_eq!(prj.harnesses[0].segments[0].points, [[90.0, 1.0, 2.0]]);
}
