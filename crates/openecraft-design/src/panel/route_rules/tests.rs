use super::*;
use crate::geom::p;
use crate::model::routing3d::{Class, PathKind, RouteStep, RoutingPath, RuleTarget};
use crate::panel::network::{Carried, Network};
use crate::panel::{Enclosure, EnclosureExt, PanelItem, Route, WireEnd};

const WIRE: Carried = Carried { kind: RouteKind::Wire, class: Class::Control };

fn duct(id: u64, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Duct, x, y, w, h, d: 60.0, ..Default::default() }
}

/// A frame of ducts: 1 at the top, 2 at the bottom, 3 on the left (the short way), 4 on the
/// right (the long one), and 5, which ends blind at the top one.
fn frame() -> Enclosure {
    let items = vec![duct(1, 0.0, 100.0, 600.0, 40.0), duct(2, 0.0, 500.0, 600.0, 40.0), duct(3, 0.0, 100.0, 40.0, 440.0), duct(4, 560.0, 100.0, 40.0, 440.0), duct(5, 300.0, 140.0, 40.0, 200.0)];
    Enclosure { width: 700.0, height: 700.0, items, ..Default::default() }
}

fn way(e: &Enclosure, steps: &Steps) -> Option<Route> {
    Network::new(e).led(WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)), Some(WIRE), &|_, _, _| 1.0, steps)
}

fn ducts(r: &Route) -> Vec<u64> {
    r.runs.iter().map(|d| d.duct).collect()
}

fn steps(through: &[u64], avoid: &[u64]) -> Steps {
    Steps { through: through.to_vec(), avoid: avoid.to_vec() }
}

fn rule(id: u64, wire: &str, steps: &[(Take, u64)]) -> RouteRule {
    RouteRule { id, applies_to: RuleTarget::Wire(wire.into()), steps: steps.iter().map(|&(take, object)| RouteStep { take, object }).collect() }
}

#[test]
fn a_way_is_led_through_a_duct_or_round_it() {
    let e = frame();
    let short = way(&e, &Steps::default()).unwrap();
    assert_eq!(ducts(&short), [1, 3, 2]);
    assert_eq!(short, Network::new(&e).route(WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)), Some(WIRE), &|_, _, _| 1.0));
    for led in [steps(&[4], &[]), steps(&[], &[3]), steps(&[1, 4, 2], &[3])] {
        let long = way(&e, &led).unwrap();
        assert_eq!(ducts(&long), [1, 4, 2], "{led:?}");
        // Into the duct, along the three ducts, out of the last.
        assert!((long.plate_length - (40.0 + 480.0 + 400.0 + 480.0 + 40.0)).abs() < 0.5, "{led:?}: {}", long.plate_length);
        assert_eq!((long.points[0], long.points[long.points.len() - 1]), (p(100.0, 80.0), p(100.0, 560.0)));
    }
}

#[test]
fn a_way_does_not_only_dip_into_a_duct() {
    let e = frame();
    assert!(way(&e, &steps(&[5], &[])).is_none(), "it ends blind: there is no way on out of it");
    assert_eq!(way(&e, &steps(&[4, 3], &[])).map(|r| ducts(&r)), Some(vec![1, 3, 2, 4, 1, 3, 2]), "round by the long one first, then down the short one");
    assert!(way(&e, &steps(&[99], &[])).is_none(), "no such duct");
    assert!(way(&e, &steps(&[], &[1, 2, 3, 4, 5])).is_none(), "no duct left, and without the steps there is a way");
}

#[test]
fn a_way_is_led_along_a_path_that_admits_it() {
    let mut e = frame();
    let points = [p(450.0, 120.0), p(450.0, 520.0)].map(|q| e.plate_point(q, 50.0)).to_vec();
    e.paths.push(RoutingPath { id: 9, points, width: 40.0, ..Default::default() });
    let r = way(&e, &steps(&[9], &[])).unwrap();
    assert!(r.points.contains(&p(450.0, 120.0)) && r.points.contains(&p(450.0, 520.0)), "{:?}", r.points);
    assert_eq!(ducts(&way(&e, &steps(&[], &[3])).unwrap()), [1, 2], "round the left duct by the path");
    assert_eq!(ducts(&way(&e, &steps(&[], &[3, 9])).unwrap()), [1, 4, 2]);
    // Hard limits: no rule overrules them.
    for change in [|x: &mut RoutingPath| x.closed = true, |x: &mut RoutingPath| x.kind = PathKind::Cables, |x: &mut RoutingPath| x.classes = vec![Class::Power]] {
        let mut e = e.clone();
        change(&mut e.paths[0]);
        assert!(way(&e, &steps(&[9], &[])).is_none());
    }
}

#[test]
fn a_duct_that_is_full_is_taken_by_rule_and_costs_choose_the_rest() {
    let e = frame();
    let net = Network::new(&e);
    let full = |d: u64, _: f32, _: f32| if d == 3 { 100.0 } else { 1.0 };
    let (from, to) = (WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)));
    assert_eq!(ducts(&net.route(from, to, Some(WIRE), &full)), [1, 4, 2]);
    assert_eq!(ducts(&net.led(from, to, Some(WIRE), &full, &steps(&[3], &[])).unwrap()), [1, 3, 2]);
}

#[test]
fn the_higher_rule_wins_and_the_others_hold() {
    let (key, through, avoid) = ("-K1:2|-X1:1", Take::Through, Take::Avoid);
    let e = frame();
    let led = |rules: &[RouteRule]| {
        let steps = WireRules::new(rules).steps("-K1:2", "-X1:1");
        let (r, ruled) = follow(&steps, true, |s| way(&e, s));
        (r.map(|r| ducts(&r)), ruled.skipped.iter().map(|(s, by)| (s.rule, s.index, *by)).collect::<Vec<_>>())
    };
    let (a, b) = (rule(11, key, &[(through, 3)]), rule(12, key, &[(avoid, 3), (avoid, 5)]));
    assert_eq!(led(&[a.clone(), b.clone()]), (Some(vec![1, 3, 2]), vec![(12, 0, Some(11))]));
    assert_eq!(led(&[b, a]), (Some(vec![1, 4, 2]), vec![(11, 0, Some(12))]));
    // Steps there is no way for are skipped, the others still hold.
    assert_eq!(led(&[rule(11, key, &[(through, 5), (through, 4)])]), (Some(vec![1, 4, 2]), vec![(11, 0, None)]));
    assert_eq!(led(&[rule(11, key, &[(through, 99)])]), (None, vec![(11, 0, None)]));
    assert_eq!(led(&[rule(11, "-K1:4|-X1:1", &[(through, 4)])]), (None, vec![]), "another wire");
}

#[test]
fn a_rule_holds_for_the_wire_either_way_round() {
    let rules = [rule(11, "-X1:1|-K1:2", &[(Take::Through, 1), (Take::Through, 2)])];
    let rules = WireRules::new(&rules);
    let order = |a: &str, b: &str| rules.steps(a, b).iter().map(|s| (s.object, s.index)).collect::<Vec<_>>();
    assert_eq!(order("-X1:1", "-K1:2"), [(1, 0), (2, 1)]);
    assert_eq!(order("-K1:2", "-X1:1"), [(2, 1), (1, 0)]);
    assert!(rules.applies("-K1:2", "-X1:1") && !rules.applies("-K1:2", "-X1:2"));
}
