use super::super::{Class, PathKind, RouteKind, RoutingPath};
use super::*;
use crate::model::Project;
use crate::panel::{new_enclosure, positions, ItemKind, PanelItem};

const A: V3 = [300.0, 60.0, 80.0];
const B: V3 = [300.0, 700.0, 80.0];

/// A cabinet with duct 3 down its left side, duct 4 down its right one and path 9 between them.
fn cabinet(change: impl FnOnce(&mut RoutingPath)) -> Project {
    let mut prj = Project::default();
    let mut e = new_enclosure(&mut prj, "", "+A");
    let duct = |id: u64, x: f32| PanelItem { id, kind: ItemKind::Duct, x, y: 50.0, w: 60.0, h: 600.0, d: 80.0, ..Default::default() };
    e.items = vec![duct(3, 60.0), duct(4, 450.0)];
    let mut path = RoutingPath { id: 9, points: vec![[400.0, 100.0, 120.0], [400.0, 650.0, 120.0]], width: 50.0, ..Default::default() };
    change(&mut path);
    e.paths = vec![path];
    prj.layout.enclosures.push(e);
    prj
}

/// How far a cable between `ends` runs along the ducts 3 and 4 and path 9; `None`: it finds no way.
fn runs_between(prj: &Project, [a, b]: [V3; 2], through: &[u64], avoid: &[u64], vias: &[(usize, V3)]) -> Option<[f32; 3]> {
    let rules = RoutingRules::default();
    let mut space = Space::build(prj, &[0], &positions(&prj.layout), &rules);
    let places = Places::new(&prj.layout, [3, 4, 9].into_iter());
    let req = Request { kind: RouteKind::Cable, class: Class::Power, ignore: &[], at: [a, b], leave: [[0.0; 3]; 2], out: [0.0; 2], straight: [0.0; 2], area: 50.0, turn: 30.0, half: 4.0, avoid: &[] };
    let steps = Steps { through: through.to_vec(), avoid: avoid.to_vec() };
    let w = way(&mut space, &places, [a, b], vias, &steps, &req, &rules)?;
    assert_eq!((w.points[0], w.points[w.points.len() - 1]), (a, b));
    for v in vias {
        assert!(w.points.windows(2).any(|s| super::super::grid::dist_to_segment(v.1, s[0], s[1]) < 2.0 * space.cell), "{:?}", w.points);
    }
    Some([3, 4, 9].map(|id| space.runs_along(&w.points, id, places.line(id).unwrap(), &req)))
}

fn runs(prj: &Project, through: &[u64], avoid: &[u64], vias: &[(usize, V3)]) -> Option<[f32; 3]> {
    runs_between(prj, [A, B], through, avoid, vias)
}

#[test]
fn a_cable_is_led_through_a_duct_or_path() {
    let prj = cabinet(|_| {});
    for (n, id) in [3, 4, 9].into_iter().enumerate() {
        let along = runs(&prj, &[id], &[], &[]).unwrap_or_else(|| panic!("a way through {id}"));
        assert!(along[n] > 100.0, "through {id}: {along:?}");
    }
    assert!(runs(&prj, &[99], &[], &[]).is_none(), "no such duct");
}

#[test]
fn a_cable_keeps_out_of_a_duct_or_path() {
    let prj = cabinet(|_| {});
    // Right beside duct 3 it runs in the duct by itself.
    let beside = [[170.0, 100.0, 60.0], [170.0, 650.0, 60.0]];
    let free = runs_between(&prj, beside, &[], &[], &[]).unwrap();
    assert!(free[0] > 100.0, "{free:?}");
    let round = runs_between(&prj, beside, &[], &[3], &[]).expect("a way round it");
    assert_eq!(round[0], 0.0, "{round:?}");
    assert_eq!(runs(&prj, &[], &[3, 4, 9], &[]), Some([0.0; 3]), "through the air");
    assert!(runs(&prj, &[3], &[3], &[]).is_none());
}

#[test]
fn a_path_that_refuses_the_cable_takes_it_by_no_rule() {
    for change in [|p: &mut RoutingPath| p.closed = true, |p: &mut RoutingPath| p.kind = PathKind::Wires, |p: &mut RoutingPath| p.classes = vec![Class::Signal]] {
        assert!(runs(&cabinet(change), &[9], &[], &[]).is_none());
    }
}

#[test]
fn a_rule_keeps_the_way_over_a_hinge() {
    let hinge = (usize::MAX, [200.0, 200.0, 200.0]);
    let along = runs(&cabinet(|_| {}), &[4], &[], &[hinge]).expect("over the hinge and through the duct");
    assert!(along[1] > 50.0, "{along:?}");
}
