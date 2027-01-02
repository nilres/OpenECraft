use super::*;
use crate::pages::{page_of, pin, row, symbol, tables};

fn with_lengths(lengths: &[&str]) -> Tables {
    let mut t = tables();
    for (n, l) in (1i64..).zip(lengths) {
        t.components.insert(n, row(json!({ "Counter": n, "Name": format!("W{n}") })));
        t.component_texts.insert(n, [(LENGTH, (*l).to_owned())].into());
    }
    t
}

#[test]
fn a_length_without_a_unit_needs_evidence() {
    assert!(in_millimetres(&with_lengths(&["10121.95", "10.12m", "6875.00", "6.88m"])));
    // One pair, or metres too rough to prove anything.
    assert!(!in_millimetres(&with_lengths(&["10121.95", "10.12m"])));
    assert!(!in_millimetres(&with_lengths(&["850", "1m", "1200", "1.2m"])));
    let t = with_lengths(&["4500 mm", "5 m", "3,5", "long"]);
    assert_eq!(length_of(&t, 1, false), Some(("4500 mm".into(), Some(4.5))));
    assert_eq!(length_of(&t, 2, false), Some(("5 m".into(), Some(5.0))));
    assert_eq!(length_of(&t, 3, false), Some(("3,5".into(), None)));
    assert_eq!(length_of(&t, 4, true), Some(("long".into(), None)));
}

#[test]
fn a_core_whose_ends_differ_has_no_colour() {
    let mut t = tables();
    t.component_texts.insert(3, [(TYPES.start, "3x1.5".to_owned()), (LENGTH, "5 m".to_owned())].into());
    t.connection_texts = [(20, [(CORE_COLOUR, "BK".to_owned()), (CORE_SIZE, "1.5".to_owned())].into()), (21, [(CORE_COLOUR, "BN".to_owned()), (BLOCK, "Shield (end)".to_owned())].into())].into();
    let mut p = page_of(&t, 1000, vec![symbol(crate::pages::CABLE, 3, vec![pin(1, 20, [60.0, 100.0]), pin(2, 21, [60.0, 90.0])])]);
    cables(&t, &mut p);
    let cable = &p.out.cables["=A1+S1-W1"];
    assert_eq!((cable.kind.as_str(), cable.length, cable.shielded), ("3x1.5", 5.0, None));
    assert_eq!((cable.cores[0].name.as_str(), cable.cores[0].color.as_str(), cable.cores[0].cross_section.as_str()), ("BK", "", "1.5"));
    assert_eq!(p.report.iter().filter(|r| r.0 == LossKind::Ambiguous).count(), 2);
}

#[test]
fn an_installation_cable_knows_what_feeds_it_from_the_panel_of_a_device() {
    let mut t = tables();
    t.components.insert(4, row(json!({ "Counter": 4, "Name": "W9" })));
    t.components.insert(5, row(json!({ "Counter": 5, "Name": "MP" })));
    let point = |of: i64, kind: i64, n: i64| row(json!({ "CompCounter": of, "ObjectType": kind, "ConnectionNumber": n }));
    t.connections = [(30, point(4, CABLE_SYMBOL, 0)), (31, point(4, CABLE_SYMBOL, 1)), (32, point(1, 18_000, 0)), (33, point(5, 18_000, 0))].into();
    t.targets = [(30, 32), (31, 33)].into_iter().map(|(a, b)| row(json!({ "ConnectionCounter": a, "TargetCounter": b, "Internal": 100 }))).collect();
    t.component_texts.insert(1, [(PANEL, "MP".to_owned())].into());
    let mut p = Pages::default();
    let mut all = vec![Connection { cross_section: "1.5".into(), ..Default::default() }, Connection::default()];
    installation_cables(&t, &mut p, &mut all);
    let cable = &p.out.cables["W9"];
    assert_eq!((cable.cross_section.as_str(), &cable.values["cable.source"], &cable.values["cable.target"]), ("1.5", &json!("MP"), &json!("=A1+S1-M1")));
    assert_eq!(all[1].source["see.cable"], json!("W9"));
}
