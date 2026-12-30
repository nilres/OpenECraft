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
