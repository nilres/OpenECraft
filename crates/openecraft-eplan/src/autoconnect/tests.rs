use super::*;

const UP: i64 = 1;
const RIGHT: i64 = 2;
const DOWN: i64 = 4;
const LEFT: i64 = 8;

fn put(sheet: &mut Sheet, class: u16, id: u32, at: (f64, f64), pins: &[(f64, f64, i64)]) {
    let pins: Vec<Pin> = pins.iter().map(|&(x, y, direction)| Pin { pos: (x, y), direction }).collect();
    sheet.add(&Record { id, class, props: None }, at, &pins, false);
}

/// The functions that are connected, the lower number first.
fn pairs(sheet: &Sheet) -> (Vec<(u32, u32)>, Found) {
    let mut found = Found::default();
    sheet.connect(1, &mut found);
    let mut out: Vec<(u32, u32)> = found.connections.iter().map(|c| (c.ends[0].unwrap().id, c.ends[1].unwrap().id)).map(|(a, b)| (a.min(b), a.max(b))).collect();
    out.sort_unstable();
    (out, found)
}

#[test]
fn the_nearest_point_that_looks_back_is_the_partner() {
    let mut sheet = Sheet::default();
    put(&mut sheet, 17, 1, (0.0, 100.0), &[(0.0, 0.0, DOWN)]);
    put(&mut sheet, 17, 2, (0.0, 50.0), &[(0.0, 5.0, UP), (0.0, -5.0, DOWN)]);
    put(&mut sheet, 17, 3, (0.0, 0.0), &[(0.0, 0.0, UP)]);
    // Beside the line, and one that looks away and ends the line.
    put(&mut sheet, 17, 4, (0.5, 20.0), &[(0.0, 0.0, UP)]);
    assert_eq!(pairs(&sheet).0, [(1, 2), (2, 3)]);
    put(&mut sheet, 17, 5, (0.0, 20.0), &[(0.0, 0.0, RIGHT)]);
    assert_eq!(pairs(&sheet).0, [(1, 2)]);
}

#[test]
fn corners_and_branches_lead_on() {
    let mut sheet = Sheet::default();
    put(&mut sheet, 17, 1, (0.0, 0.0), &[(0.0, 0.0, RIGHT)]);
    // The first point of a branch is the source of the others.
    put(&mut sheet, JOINT, 90, (20.0, 0.0), &[(0.0, 0.0, LEFT), (0.0, 0.0, RIGHT), (0.0, 0.0, DOWN)]);
    put(&mut sheet, 17, 2, (40.0, 0.0), &[(0.0, 0.0, LEFT)]);
    put(&mut sheet, JOINT, 91, (20.0, -20.0), &[(0.0, 0.0, UP), (0.0, 0.0, RIGHT)]);
    put(&mut sheet, 17, 3, (40.0, -20.0), &[(0.0, 0.0, LEFT)]);
    let (found, report) = pairs(&sheet);
    assert_eq!(found, [(1, 2), (1, 3)]);
    // The way goes over the branch and the corner.
    let mut way = report.ways.iter().find(|w| w.contains(&(20.0, -20.0))).unwrap().clone();
    way.dedup();
    if way[0] != (0.0, 0.0) {
        way.reverse();
    }
    assert_eq!((report.ways.len(), way), (2, vec![(0.0, 0.0), (20.0, 0.0), (20.0, -20.0), (40.0, -20.0)]));
}

#[test]
fn nothing_is_connected_across_an_unknown_symbol_or_a_break() {
    let ends = |sheet: &mut Sheet| {
        put(sheet, 17, 1, (0.0, 0.0), &[(0.0, 0.0, RIGHT)]);
        put(sheet, 17, 2, (40.0, 0.0), &[(0.0, 0.0, LEFT)]);
    };
    let mut unknown = Sheet { unknown: vec![(20.0, 0.0)], ..Default::default() };
    ends(&mut unknown);
    let (found, report) = pairs(&unknown);
    assert_eq!((found, report.unknown[&1], report.blocked[&1]), (vec![], 1, 2));
    let mut broken = Sheet::default();
    ends(&mut broken);
    broken.add(&Record { id: 9, class: JOINT, props: None }, (20.0, 0.0), &[Pin { pos: (0.0, 0.0), direction: LEFT | RIGHT }], true);
    assert_eq!(pairs(&broken).0, []);
}

#[test]
fn a_connection_knows_the_definitions_on_its_way() {
    let mut sheet = Sheet::default();
    put(&mut sheet, 17, 1, (0.0, 0.0), &[(0.0, 0.0, RIGHT)]);
    put(&mut sheet, POTENTIAL, 7, (10.0, 0.0), &[(0.0, 0.0, LEFT), (0.0, 0.0, RIGHT)]);
    put(&mut sheet, 17, 2, (40.0, 0.0), &[(0.0, 0.0, LEFT)]);
    sheet.definitions.extend([(30.0, 0.0), (30.0, 5.0)].into_iter().zip(20..).map(|(at, id)| Definition { class: CONDUCTOR, id, at }));
    let (found, report) = pairs(&sheet);
    let c = &report.connections[0];
    assert_eq!((found, c.conductors.clone(), c.points.clone(), c.conductor), (vec![(1, 2)], vec![20], vec![7], Some(20)));
}

#[test]
fn ends_of_a_level_line_point_outward() {
    let pin = |x: f64, y: f64, direction| Pin { pos: (x, y), direction };
    assert_eq!(line(vec![pin(0.0, 0.0, UP), pin(9.0, 0.0, DOWN)]).iter().map(|p| p.direction).collect::<Vec<_>>(), [LEFT, RIGHT]);
    assert_eq!(line(vec![pin(0.0, 0.0, UP), pin(9.0, 4.0, DOWN)]).iter().map(|p| p.direction).collect::<Vec<_>>(), [UP, DOWN]);
}
