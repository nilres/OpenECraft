use super::*;
use crate::harness::topology::{Node, Segment, Source};
use crate::harness::{Fixing, Place, Protection};

fn topology() -> Topology {
    let node = |name: &str, pos: V3, connectors: &[&str]| Node { id: 0, name: name.into(), pos, connectors: connectors.iter().map(|c| c.to_string()).collect(), bend_radius: 0.0 };
    let segment = |name: &str, start: usize, end: usize, points: Vec<V3>| Segment { id: 0, name: name.into(), start, end, closed: false, physical: 100.0, length: 100.0, wires: vec![0], diameter: 8.0, points };
    Topology {
        source: Source::Stored,
        nodes: vec![node("N1", [0.0; 3], &["-K1"]), node("N2", [100.0, 0.0, 0.0], &[]), node("N3", [100.0, 100.0, 0.0], &["-S1"])],
        segments: vec![segment("S1", 0, 1, vec![[0.0; 3], [100.0, 0.0, 0.0]]), segment("S2", 1, 2, vec![[100.0, 0.0, 0.0], [100.0, 100.0, 0.0]])],
        routes: Vec::new(),
        skipped: Vec::new(),
    }
}

#[test]
fn a_part_of_a_polyline_keeps_its_corners() {
    let p = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]];
    assert_eq!(sub_polyline(&p, 0.25, 0.75), vec![[50.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0]]);
}

#[test]
fn segments_protections_fixings_and_nodes_have_shapes() {
    let h = Harness {
        protections: vec![Protection { name: "P1".into(), start: 0.9, end: 0.1, ..Default::default() }, Protection { name: "P2".into(), segment: Place::Name("S2".into()), start: 0.0, end: 1.0, ..Default::default() }],
        fixings: vec![Fixing { name: "F1".into(), segment: Place::Name("S1".into()), location: 0.5, ..Default::default() }, Fixing { name: "F2".into(), segment: Place::Name("gone".into()), ..Default::default() }],
        ..Default::default()
    };
    let shapes = of(&h, &topology());
    assert_eq!(shapes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["S1", "S2", "P1", "P2", "F1", "-K1", "N2", "-S1"], "what sits on no segment has none");
    let form = |name: &str| shapes.iter().find(|s| s.name == name).unwrap().form.clone();
    // Without a segment of its own a protection covers all of them, over the bundle.
    let Form::Tubes(tubes) = form("P1") else { panic!("tubes") };
    assert_eq!((tubes.len(), tubes[0].1, tubes[0].0[0]), (2, 5.5, [10.0, 0.0, 0.0]));
    assert_eq!(form("F1"), Form::Cube([50.0, 0.0, 0.0], 14.0));
    assert_eq!(form("N2"), Form::Cube([100.0, 0.0, 0.0], 8.0));
}
