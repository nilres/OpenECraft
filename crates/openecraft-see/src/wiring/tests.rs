use super::*;
use crate::pages::{page_of, pin, row, symbol, tables, wire as piece};
use crate::pages::{Drawn, Reference};
use openecraft_import::model::{Page, Pin};

fn target(n: i64, a: i64, b: i64) -> Row {
    row(json!({ "Counter": n, "ConnectionCounter": a, "TargetCounter": b, "WireColor": "BU", "WireSize": "1.5", "WireNumber": "@", "Internal": 0 }))
}

/// The motor with its point U, and the terminal below it.
fn sheet(t: &Tables, wires: Vec<std::rc::Rc<crate::drawing::Object>>) -> Pages {
    let mut objects = vec![symbol(18_000, 1, vec![pin(1, 10, [100.0, 200.0]), pin(2, 11, [110.0, 200.0])]), symbol(16_000, 2, vec![pin(1, 12, [100.0, 100.0])])];
    objects.extend(wires);
    let mut p = page_of(t, 1000, objects);
    wire(t, &mut p);
    p
}

#[test]
fn a_connection_gives_its_data_to_the_wires_between_its_points() {
    let t = Tables { targets: vec![target(1, 10, 12)], ..tables() };
    let p = sheet(&t, vec![piece([[100.0, 200.0], [100.0, 150.0]]), piece([[100.0, 150.0], [100.0, 100.0]]), piece([[100.0, 150.0], [150.0, 150.0]])]);
    let c = &p.out.connections[0];
    assert_eq!((c.a.clone(), c.b.clone(), c.drawn, c.number.as_str()), (("S1_1".into(), 0), ("S1_2".into(), 0), true, ""));
    let wires: Vec<_> = p.out.pages[0].wires.iter().map(|w| (w.color.as_str(), w.connection.as_str())).collect();
    assert_eq!(wires, [("BU", "CT1"), ("BU", "CT1"), ("", "")]);
}

#[test]
fn an_end_shortly_before_a_point_is_joined_only_where_the_table_says_so() {
    let gap = || vec![piece([[100.0, 199.5], [100.0, 100.0]])];
    let t = Tables { targets: vec![target(1, 10, 12)], ..tables() };
    let p = sheet(&t, gap());
    assert_eq!(p.out.pages[0].wires[0].points[0], (100.0, 100.0));
    assert!(p.out.connections[0].drawn);
    let p = sheet(&tables(), gap());
    assert_eq!(p.out.pages[0].wires[0].points[0], (100.0, 100.5));
    assert!(p.report.iter().any(|r| r.1.contains("says nothing of")));
}

#[test]
fn a_wire_that_is_not_in_the_table_is_reported() {
    let p = sheet(&tables(), vec![piece([[100.0, 200.0], [100.0, 100.0]])]);
    let found = p.report.iter().find(|r| r.1.starts_with("wire drawn, but")).expect("reported");
    assert_eq!(found.2, ["=A1+S1&1000/7: =A1+S1-M1:U | =A1+S1-X1:4.1"]);
}

#[test]
fn a_wire_of_two_connections_has_what_both_say() {
    let mut other = target(2, 11, 12);
    other.insert("WireColor".into(), "BN".into());
    let t = Tables { targets: vec![target(1, 10, 12), other], ..tables() };
    let p = sheet(&t, vec![piece([[100.0, 200.0], [100.0, 150.0]]), piece([[110.0, 200.0], [110.0, 150.0]]), piece([[110.0, 150.0], [100.0, 150.0]]), piece([[100.0, 150.0], [100.0, 100.0]])]);
    let wires: Vec<_> = p.out.pages[0].wires.iter().map(|w| (w.color.as_str(), w.cross_section.as_str())).collect();
    assert_eq!(wires, [("BU", "1.5"), ("BN", "1.5"), ("BN", "1.5"), ("", "1.5")]);
}

/// Two pages of two functions, each with an interruption L1.
fn interruptions(reference: &str) -> Pages {
    let mut p = Pages::default();
    p.out.definitions.insert("i".into(), Definition { function: Function::Interruption, pins: vec![Pin::default()], ..Default::default() });
    for (n, of) in ["A1", "A2"].into_iter().enumerate() {
        let id = format!("S{n}");
        let q = Placement { id: id.clone(), definition: "i".into(), label: "L1".into(), ..Default::default() };
        p.out.pages.push(Page { name: (n + 1).to_string(), function: of.into(), placements: vec![q], ..Default::default() });
        p.drawn.push(Drawn { kind: 1000, ..Default::default() });
        p.references.push(Reference { page: n, id, text: if n == 0 { reference.into() } else { String::new() } });
    }
    same_names(&tables(), &mut p);
    p
}

#[test]
fn interruptions_of_two_functions_are_joined_where_the_source_says_so() {
    let p = interruptions("2.4/A");
    assert_eq!(p.out.same_net, [vec![("S0".to_owned(), 0), ("S1".to_owned(), 0)]]);
    assert_eq!(p.out.pages[0].placements[0].label, "L1");
    let p = interruptions("");
    assert!(p.out.same_net.is_empty());
    assert_eq!(p.out.pages[1].placements[0].label, "=A2 L1");
    assert_eq!(p.out.pages[1].placements[0].source["import.see.interruption"], json!("L1"));
}

#[test]
fn a_cross_reference_says_which_way_an_interruption_leads() {
    let mut p = interruptions("2.4/A");
    cross_references(&mut p);
    assert_eq!(p.out.pages[0].placements[0].values["function.interruption_direction"], json!("Outgoing"));
    assert_eq!(p.out.pages[1].placements[0].source["import.reference_direction"], json!("open"));
    assert_eq!(p.out.xref["interruptions"], json!("Chain"));
    assert_eq!(place_of("10.3/B"), Some(("10", "3")));
    assert_eq!(place_of("10/B"), None);
}

#[test]
fn a_point_drawn_twice_without_a_wire_between_is_reported() {
    let mut t = tables();
    let mut again = t.connections[&10].clone();
    again.insert("Counter".into(), json!(13));
    t.connections.insert(13, again);
    let objects = |wires: Vec<_>| [vec![symbol(18_000, 1, vec![pin(1, 10, [100.0, 200.0])]), symbol(18_000, 1, vec![pin(1, 13, [100.0, 100.0])])], wires].concat();
    let told = |wires| {
        let mut p = page_of(&t, 1000, objects(wires));
        wire(&t, &mut p);
        assert_eq!(p.out.same_net.len(), 1);
        p.report.iter().find(|r| r.1.contains("several places")).map(|r| r.2.clone())
    };
    assert_eq!(told(Vec::new()), Some(vec!["=A1+S1-M1:U".to_owned()]));
    assert_eq!(told(vec![piece([[100.0, 200.0], [100.0, 100.0]])]), None);
}
