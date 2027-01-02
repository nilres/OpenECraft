use super::data::add_from_panel;
use super::routes::{cross_section, Drawn, Sheet};
use super::*;
use crate::project::PanelTerminal;

fn drawn(a: Point, b: Point, net: usize, data: usize) -> Drawn {
    Drawn { line: (a, b), net, data, connection: 7, run: 0 }
}

#[test]
fn a_shared_line_is_drawn_once_for_each_data() {
    let sheet = Sheet { drawn: vec![drawn((10.0, 0.0), (20.0, 0.0), 1, 1)], ..Default::default() };
    let line = ((30.0, 0.0), (0.0, 0.0));
    assert_eq!(sheet.uncovered(line, 1, 1), (vec![((30.0, 0.0), (20.0, 0.0)), ((10.0, 0.0), (0.0, 0.0))], Some(7)));
    assert_eq!(sheet.uncovered(line, 1, 2), (vec![line], None));
}

#[test]
fn a_way_touches_no_other_net() {
    let mut sheet = Sheet { drawn: vec![drawn((5.0, -5.0), (5.0, 5.0), 2, 1)], ..Default::default() };
    assert!(sheet.free(&[(0.0, 0.0), (10.0, 0.0)], 1), "lines may cross");
    sheet.drawn[0].line = ((5.0, 0.0), (5.0, 5.0));
    assert!(!sheet.free(&[(0.0, 0.0), (10.0, 0.0)], 1));
    assert!(sheet.free(&[(0.0, 0.0), (10.0, 0.0)], 2));
}

#[test]
fn a_cross_section_gets_its_unit() {
    assert_eq!((cross_section("1,5"), cross_section("2"), cross_section("3x1,5"), cross_section("")), ("1.5 mm²".into(), "2 mm²".into(), "3x1,5".into(), String::new()));
}

#[test]
fn terminals_of_the_panel_come_where_they_stand() {
    let t = |number: &str, x: f64, in_diagram| PanelTerminal { tag: "-X1".into(), number: number.into(), page: 1, at: (x, 0.0), in_diagram, symbol: 0, level: 0, center: 0 };
    let mut order: Vec<String> = ["1", "3"].map(Into::into).into();
    let added = add_from_panel(&mut order, &[t("0", 0.0, false), t("1", 5.0, true), t("2", 10.0, false), t("3", 15.0, true), t("3", 20.0, false)]);
    assert_eq!((order, added), (["0", "1", "2", "3"].map(String::from).into(), ["0", "2"].map(String::from).into()));
}

/// The source of these connections of the points 0 of the functions 1, 2 and 3, of which 1 and 2 are placed.
fn connected(connections: Vec<crate::project::Connection>) -> Writer {
    let mut p = Project { connections, pages: vec![Page::default()], ..Default::default() };
    for id in 1..=3 {
        p.functions.put(Function { id, ..Default::default() });
    }
    let mut w = Writer::new(p);
    w.out.pages.push(model::Page::default());
    w.points = BTreeMap::from([((1, 0), (0, (10.0, 10.0))), ((2, 0), (0, (50.0, 10.0)))]);
    w.wires();
    w.connections();
    w
}

#[test]
fn data_of_a_parallel_connection_is_reported() {
    let c = |id, color: &str| crate::project::Connection { id, a: (1, 0), b: (2, 0), color: color.into(), ..Default::default() };
    let w = connected(vec![c(7, "RD"), c(8, "BK")]);
    assert_eq!(w.p.findings["data of a connection between points others join already"], ["8"]);
    assert_eq!(w.out.connections.len(), 2);
}

#[test]
fn a_connection_to_a_point_without_a_place_is_not_drawn() {
    let w = connected(vec![crate::project::Connection { id: 7, a: (1, 0), b: (3, 0), color: "RD".into(), ..Default::default() }]);
    assert!(!w.out.connections[0].drawn);
}

#[test]
fn a_cpu_is_a_station_of_the_project() {
    let mut p = Project::default();
    p.functions.put(Function { id: 1, tag: "-A1".into(), duty: Duty::PlcCard, plc_cpu: true, ..Default::default() });
    let mut w = Writer::new(p);
    w.plc();
    let (prj, _) = openecraft_import::output::project(&w.out).unwrap();
    let s = &prj.plc.stations[0];
    assert_eq!((s.name.as_str(), s.tag.as_str(), s.device.as_str()), ("-A1", "-A1", ""));
}
