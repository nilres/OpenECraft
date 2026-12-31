use super::*;
use openecraft_import::model::{Connection, Definition, Page, Pin, Placement, Wire};

/// Devices of two points above each other at these places, and wires.
fn plan(devices: &[(&str, f64, f64)], wires: &[&[Point]], scale: f64, offset: Point) -> Source {
    let to = |p: Point| (p.0 * scale + offset.0, p.1 * scale + offset.1);
    let pin = |y: f64| Pin { at: (0.0, y * scale), ..Pin::default() };
    let device = Definition { key: "device".into(), pins: vec![pin(0.0), pin(10.0)], ..Definition::default() };
    let placements = devices.iter().enumerate().map(|(i, (tag, x, y))| Placement { id: format!("d{i}"), definition: "device".into(), at: to((*x, *y)), tag: tag.to_string(), pin_names: vec!["1".into(), "2".into()], ..Placement::default() }).collect();
    let wires = wires.iter().map(|w| Wire { points: w.iter().map(|p| to(*p)).collect(), ..Wire::default() }).collect();
    Source { format: "test".into(), definitions: [("device".to_string(), device)].into(), pages: vec![Page { name: "1".into(), placements, wires, ..Page::default() }], ..Source::default() }
}

const DEVICES: [(&str, f64, f64); 4] = [("K1", 20.0, 40.0), ("K2", 60.0, 40.0), ("K3", 110.0, 40.0), ("K4", 20.0, 90.0)];
/// K1 to K3 on one rail, K4 below K1.
const RAIL: [&[Point]; 5] = [&[(20.0, 20.0), (60.0, 20.0)], &[(60.0, 20.0), (110.0, 20.0)], &[(20.0, 20.0), (20.0, 40.0)], &[(60.0, 20.0), (60.0, 40.0)], &[(110.0, 20.0), (110.0, 40.0)]];
const BELOW: &[Point] = &[(20.0, 50.0), (20.0, 90.0)];

fn wires(more: &[&'static [Point]]) -> Vec<&'static [Point]> {
    RAIL.into_iter().chain(more.iter().copied()).collect()
}

#[test]
fn a_print_in_another_scale_is_the_same() {
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &plan(&DEVICES, &wires(&[BELOW]), 0.7, (3.0, -2.0))).unwrap();
    assert!((r.fit.scale - 0.7).abs() < 1e-6 && dist(r.fit.offset, (3.0, -2.0)) < 1e-3, "{:?}", r.fit);
    assert_eq!((r.sheets, r.plan, r.points, r.found, r.unknown), (Count { right: 3, missing: 0, wrong: 0 }, r.sheets, 8, 8, 0));
    assert_eq!((r.tags.right, r.pins.right), (4, 8));
}

#[test]
fn a_wire_that_is_only_drawn_is_a_missing_connection() {
    let mut got = plan(&DEVICES, &wires(&[]), 1.0, (0.0, 0.0));
    got.pages[0].shapes.push(openecraft_import::model::Shape { kind: "Line".into(), points: BELOW.to_vec(), ..Default::default() });
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &got).unwrap();
    assert_eq!(r.sheets, Count { right: 2, missing: 1, wrong: 0 });
    // One device less: its points are connected with nothing.
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &plan(&DEVICES[..3], &wires(&[BELOW]), 1.0, (0.0, 0.0))).unwrap();
    assert_eq!((r.sheets, r.found, r.wire_only, r.tags.missing), (Count { right: 2, missing: 1, wrong: 0 }, 6, 1, 1));
}

#[test]
fn a_wire_between_two_nets_is_wrong() {
    let across: &[Point] = &[(60.0, 50.0), (20.0, 50.0)];
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &plan(&DEVICES, &wires(&[BELOW, across]), 1.0, (0.0, 0.0))).unwrap();
    assert_eq!(r.sheets, Count { right: 3, missing: 0, wrong: 1 });
    assert!(r.list.iter().any(|l| l.starts_with("WRONG   page 1") && l.contains("K2:2")), "{:?}", r.list);
}

#[test]
fn an_invented_device_is_unknown() {
    let more = [&DEVICES[..], &[("K9", 85.0, 20.0)]].concat();
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &plan(&more, &wires(&[BELOW]), 1.0, (0.0, 0.0))).unwrap();
    assert_eq!((r.sheets.wrong, r.unknown), (0, 2));
}

#[test]
fn a_wrong_name_is_told_apart_from_none() {
    let mut got = plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0));
    got.pages[0].placements[0].tag = "-K1".into();
    got.pages[0].placements[1].tag.clear();
    got.pages[0].placements[2].tag = "K7".into();
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &got).unwrap();
    assert_eq!(r.tags, Count { right: 2, missing: 1, wrong: 1 });
}

#[test]
fn another_drawing_is_not_compared() {
    let mut solution = plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0));
    let mut got = solution.clone();
    solution.pages.push(solution.pages[0].clone());
    got.pages.push(Page { name: "2".into(), ..Page::default() });
    let r = compare(&solution, &got).unwrap();
    assert!(r.pages[0].count.is_some() && r.pages[1].count.is_none());
    // A print without a line of the solution.
    assert!(compare(&solution, &plan(&DEVICES, &[], 1.0, (0.0, 0.0))).is_err());
}

#[test]
fn a_print_may_have_another_order_and_leave_pages_out() {
    let more: &[Point] = &[(75.0, 100.0), (150.0, 100.0)];
    let (first, second) = (plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), plan(&DEVICES[..3], &wires(&[more]), 1.0, (0.0, 0.0)));
    let (mut solution, mut got) = (first.clone(), second.clone());
    solution.pages.extend(second.pages.clone());
    got.pages.extend(first.pages.clone());
    let count = |s: &Source, g: &Source| compare(s, g).unwrap().pages.iter().map(|p| p.count).collect::<Vec<_>>();
    assert_eq!(count(&solution, &got), [Some(Count { right: 3, missing: 0, wrong: 0 }), Some(Count { right: 2, missing: 0, wrong: 0 })]);
    assert_eq!(count(&solution, &first), [Some(Count { right: 3, missing: 0, wrong: 0 }), None]);
}

#[test]
fn a_table_of_connections_is_laid_on_the_print_by_its_points() {
    let mut solution = plan(&DEVICES, &[], 1.0, (0.0, 0.0));
    let end = |id: usize, pin: usize| (format!("d{id}"), pin);
    solution.connections = [(end(0, 0), end(1, 0)), (end(1, 0), end(2, 0)), (end(0, 1), end(3, 0))].into_iter().map(|(a, b)| Connection { a, b, ..Connection::default() }).collect();
    let open: [&[Point]; 2] = [&[(60.0, 50.0), (60.0, 80.0)], &[(110.0, 50.0), (110.0, 80.0)]];
    let r = compare(&solution, &plan(&DEVICES, &wires(&[BELOW, open[0], open[1]]), 0.7, (3.0, -2.0))).unwrap();
    assert!((r.fit.scale - 0.7).abs() < 0.002, "{:?}", r.fit);
    assert_eq!((r.sheets, r.found), (Count { right: 3, missing: 0, wrong: 0 }, 8));
}

#[test]
fn a_wrong_wire_is_found_without_a_device_at_it() {
    // The rail and the wire below are joined, and no device of the import shows it.
    let across: &[Point] = &[(60.0, 40.0), (75.0, 40.0), (75.0, 90.0), (20.0, 90.0)];
    let r = compare(&plan(&DEVICES, &wires(&[BELOW]), 1.0, (0.0, 0.0)), &plan(&[], &wires(&[BELOW, across]), 1.0, (0.0, 0.0))).unwrap();
    assert_eq!((r.sheets, r.plan.wrong), (Count { right: 0, missing: 3, wrong: 1 }, 1));
    assert_eq!((r.wires, r.wires_found, r.wires_unknown), (6, 6, 3));
}

#[test]
fn a_crossing_is_no_connection() {
    let level: &[Point] = &[(5.0, 70.0), (50.0, 70.0)];
    let both = plan(&DEVICES, &wires(&[BELOW, level]), 1.0, (0.0, 0.0));
    let r = compare(&both, &both).unwrap();
    assert_eq!((r.sheets, r.wires_unknown), (Count { right: 3, missing: 0, wrong: 0 }, 0));
}
