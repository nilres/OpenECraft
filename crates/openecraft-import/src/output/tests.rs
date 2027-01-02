use super::*;
use crate::model::{Enclosure, Mounted, Page as Sheet, Pin, Shape, Wire};
use openecraft_core::model::{JunctionKind, TeeDir};
use serde_json::json;
use std::collections::HashSet;

fn source() -> Source {
    let pin = |name: &str, y| Pin { name: name.into(), at: (0.0, y), port: None };
    let device = Definition { key: "device".into(), pins: vec![pin("1", -5.0), pin("2", 5.0)], ..Default::default() };
    Source { format: "test".into(), definitions: [("device".to_owned(), device)].into(), pages: vec![Sheet::default(), Sheet::default()], ..Default::default() }
}

fn device(id: &str, x: f64, y: f64) -> Placement {
    Placement { id: id.into(), definition: "device".into(), at: (x, y), tag: format!("-{id}"), ..Default::default() }
}

fn connection(id: &str, a: (&str, usize), b: (&str, usize)) -> Connection {
    Connection { id: id.into(), a: (a.0.into(), a.1), b: (b.0.into(), b.1), draw: true, ..Default::default() }
}

fn line(points: &[Point]) -> Wire {
    Wire { points: points.to_vec(), ..Default::default() }
}

#[test]
fn a_half_is_rounded_as_the_decimal_text_of_the_number() {
    assert_eq!([0.125, 0.375, 2.675, 247.015, -0.125].map(hundredths), [12, 38, 267, 24701, -12]);
}

#[test]
fn a_point_of_another_net_is_not_covered() {
    let mut src = source();
    src.pages[0].placements = vec![device("K1", 50.0, 50.0), Placement { movable: true, ..device("K2", 50.0, 60.0) }];
    src.connections = vec![connection("c", ("K1", 0), ("K2", 0))];
    let (prj, counts) = project(&src).unwrap();
    let pages = &prj.pages;
    assert_eq!((pages[0].symbols[1].pos, counts["placement moved"]), (place((5000, 6200)), 1));
    // One net may lie at one place.
    src.connections.push(connection("d", ("K1", 1), ("K2", 0)));
    assert_eq!(project(&src).unwrap().0.pages[0].symbols[1].pos, place((5000, 6000)));
}

#[test]
fn a_way_goes_past_other_nets() {
    let mut src = source();
    src.pages[0].placements = vec![device("K1", 50.0, 50.0), device("K2", 50.0, 90.0), device("K3", 50.0, 70.0)];
    src.connections = vec![Connection { color: "BU".into(), number: "7".into(), ..connection("c", ("K1", 1), ("K2", 0)) }];
    let prj = project(&src).unwrap().0;
    let page = &prj.pages[0];
    let points: Vec<At> = std::iter::once(key(page.wires[0].a)).chain(page.wires.iter().map(|w| key(w.b))).collect();
    assert_eq!((points[0], points[points.len() - 1]), ((5000, 5500), (5000, 8500)));
    assert!(!points.windows(2).any(|w| path::inside((5000, 6500), w[0], w[1])), "{points:?}");
    assert!(page.wires.iter().all(|w| w.color == "BU"));
    assert_eq!(page.conn_defs.iter().map(|d| (d.line, d.number.as_str())).collect::<Vec<_>>(), [(page.wires[0].id, "7")]);
}

#[test]
fn a_connection_between_pages_joins_its_two_ends_only() {
    let mut src = source();
    src.pages[0].placements = vec![device("K1", 50.0, 50.0), device("K2", 90.0, 50.0)];
    src.pages[1].placements = vec![device("K3", 50.0, 50.0), device("K4", 90.0, 50.0)];
    src.connections = vec![connection("c", ("K1", 0), ("K3", 0)), connection("d", ("K2", 0), ("K4", 0))];
    let pages = project(&src).unwrap().0.pages;
    let scopes = |page: usize| pages[page].symbols[2..].iter().map(|s| s.values.get("function.connection_scope").cloned().unwrap()).collect::<Vec<_>>();
    assert_eq!((scopes(0), scopes(1)), (vec!["import:c".to_owned(), "import:d".to_owned()], vec!["import:c".to_owned(), "import:d".to_owned()]));
}

#[test]
fn a_junction_follows_its_wires() {
    let mut src = source();
    src.pages[0].wires = vec![line(&[(10.0, 10.0), (50.0, 10.0)]), line(&[(30.0, 10.0), (30.0, 40.0)])];
    src.pages[0].junctions = vec![(30.0, 10.0), (50.0, 10.0)];
    let prj = project(&src).unwrap().0;
    let page = &prj.pages[0];
    assert_eq!(page.wires.len(), 3);
    assert_eq!(page.junctions.iter().map(|j| (j.kind, j.dir)).collect::<Vec<_>>(), [(JunctionKind::Tee, TeeDir::Down)]);
    assert_eq!(page.wires.iter().map(|w| w.id).collect::<HashSet<_>>().len(), 3);
}

#[test]
fn a_tee_leads_as_the_source_connects() {
    let mut src = source();
    // K1:2 to K2:2 by a line with K3:1 on it.
    src.pages[0].placements = vec![device("K1", 10.0, 5.0), device("K2", 50.0, 5.0), device("K3", 30.0, 45.0)];
    src.pages[0].wires = vec![line(&[(10.0, 10.0), (50.0, 10.0)]), line(&[(30.0, 10.0), (30.0, 40.0)])];
    src.pages[0].junctions = vec![(30.0, 10.0)];
    src.tees_from_connections = true;
    for (from, variant) in [("K1", 1), ("K2", 2)] {
        let other = if from == "K1" { "K2" } else { "K1" };
        src.connections = vec![Connection { drawn: true, ..connection("c", (from, 1), (other, 1)) }, Connection { drawn: true, ..connection("d", (from, 1), ("K3", 0)) }];
        assert_eq!(project(&src).unwrap().0.pages[0].junctions[0].variant, variant);
    }
}

#[test]
fn a_tee_of_a_net_on_two_pages_leads_as_the_source_connects() {
    let mut src = source();
    src.pages[0].placements = vec![device("K1", 10.0, 5.0), device("K2", 50.0, 5.0), device("K3", 30.0, 45.0)];
    src.pages[0].wires = vec![line(&[(10.0, 10.0), (50.0, 10.0)]), line(&[(30.0, 10.0), (30.0, 40.0)])];
    src.pages[0].junctions = vec![(30.0, 10.0)];
    src.pages[1].placements = vec![device("K4", 50.0, 50.0)];
    src.tees_from_connections = true;
    let drawn = |id, a, b| Connection { drawn: true, ..connection(id, a, b) };
    src.connections = vec![drawn("c", ("K2", 1), ("K1", 1)), drawn("d", ("K2", 1), ("K3", 0)), connection("e", ("K1", 1), ("K4", 0))];
    assert_eq!(project(&src).unwrap().0.pages[0].junctions[0].variant, 2);
}

#[test]
fn a_tee_leads_as_most_connections_where_one_cannot_come_out() {
    let mut src = source();
    // K4:2 lies on the wire of K2:2, so the program joins the two, which the source does not.
    src.pages[0].placements = vec![device("K1", 10.0, 5.0), device("K2", 50.0, 5.0), device("K3", 30.0, 45.0), device("K4", 60.0, 5.0)];
    src.pages[0].wires = vec![line(&[(10.0, 10.0), (50.0, 10.0)]), line(&[(50.0, 10.0), (60.0, 10.0)]), line(&[(30.0, 10.0), (30.0, 40.0)])];
    src.pages[0].junctions = vec![(30.0, 10.0)];
    src.tees_from_connections = true;
    let drawn = |id, a, b| Connection { drawn: true, ..connection(id, a, b) };
    src.connections = vec![drawn("c", ("K1", 1), ("K2", 1)), drawn("d", ("K1", 1), ("K3", 0)), drawn("e", ("K1", 1), ("K4", 1))];
    let (prj, counts) = project(&src).unwrap();
    assert_eq!((prj.pages[0].junctions[0].variant, counts["tees that fit no variant"]), (1, 1));
}

#[test]
fn the_depth_of_an_enclosure_is_kept_apart() {
    let part = Mounted { kind: "Device".into(), width: 20.0, height: 80.0, depth: 60.0, tag: "-K1".into(), ..Default::default() };
    let cabinet = Enclosure { name: "+S1".into(), width: 600.0, height: 800.0, depth: 300.0, parts: vec![part], ..Default::default() };
    let (prj, counts) = project(&Source { enclosures: vec![cabinet], ..source() }).unwrap();
    assert_eq!((prj.layout.enclosures[0].depth, counts["depth of an enclosure"]), (0.0, 1));
    assert!(serde_json::to_string(&prj.import_sources).unwrap().contains("300"));
}

#[test]
fn a_station_only_its_cards_name_is_made_once() {
    let cards = [("-K1", "PLC1"), ("-K2", "PLC1"), ("-K3", "PLC2"), ("-K4", "")].map(|(tag, s)| (tag.to_string(), json!({ "station": s })));
    let (prj, _) = project(&Source { plc_cards: cards.into_iter().collect(), stations: vec![json!({ "name": "PLC2" })], ..source() }).unwrap();
    assert_eq!(prj.plc.stations.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["PLC2", "PLC1"]);
}

#[test]
fn a_page_without_a_frame_gets_a_sheet_its_drawing_fits_on() {
    let mut src = source();
    let sheet = |name: &str, corners: [Point; 2]| {
        let ((x0, y0), (x1, y1)) = (corners[0], corners[1]);
        let edges = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
        Sheet { name: name.into(), shapes: vec![Shape { kind: "Polyline".into(), points: edges.to_vec(), ..Default::default() }], ..Default::default() }
    };
    let small = Sheet { shapes: vec![Shape { points: vec![(10.0, 10.0), (30.0, 10.0)], ..Default::default() }], ..sheet("1", [(0.0, 0.0), (1.0, 1.0)]) };
    let beside = Sheet { shapes: vec![Shape { points: vec![(-10.5, 10.0), (30.0, 10.0)], ..Default::default() }], ..small.clone() };
    src.pages = vec![small, beside, sheet("3", [(0.0, 0.0), (574.0, 400.0)])];
    let (prj, counts) = project(&src).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.frame.as_str()).collect::<Vec<_>>(), ["", "", "Sheet 594 x 420"]);
    assert_eq!((prj.pages[1].graphics().shapes()[0].a.x, prj.pages[2].graphics().shapes()[0].pts[0].y), (0.5, 10.0));
    assert_eq!((counts["page moved onto its sheet"], counts["sheet size taken from the drawing"]), (2, 1));
    assert!(prj.forms.frames.iter().any(|f| f.name == "Sheet 594 x 420" && !f.visible));
    assert!(prj.marking.device_material.is_empty());
}

#[test]
fn the_sizes_of_texts_are_heights_of_the_capitals() {
    assert!(openecraft_core::text_sizes::is_iso(&project(&source()).unwrap().0));
}
