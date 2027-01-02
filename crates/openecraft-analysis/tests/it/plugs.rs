
use openecraft_core::model::*;
use crate::design_crate::plugs::{assign, pair_circuit, plug_part, sym};

#[test]
fn more_pins_than_the_parts_have_are_reported() {
    let mut prj = Project::default();
    pair_circuit(&mut prj);
    sym(&mut prj, "plug_pair", 140.0, 100.0, "-X10", "2");
    assign(&mut prj, "-X10", plug_part("ACME.PLUG1", 1));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "-X10: 2 pins used, the plug parts have 1"));
    // The generic function template check leaves plug pins to this one.
    assert!(!an.issues.iter().any(|i| i.message().contains("Plug pin")));
}

#[test]
fn plug_diagram_report() {
    let mut prj = Project::default();
    pair_circuit(&mut prj);
    let an = openecraft_analysis::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::PlugDiagram).unwrap();
    assert_eq!(t.rows, vec![["-X10", "1", "=+24V", "-K1:A1", "+24V", "/1.3", "", ""].iter().map(|s| s.to_string()).collect::<Vec<_>>()]);
}

/// Roadmap F08.14: the PLC address behind a terminal and a plug pin, through both of them; the
/// supply of the sensor names none.
#[test]
fn the_diagrams_name_the_plc_address_behind_a_terminal_or_pin() {
    use openecraft_core::forms::{ReportColumn, ReportDef, ReportRoot};
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    // The input, a terminal and a plug pin below each other, and a terminal with the supply.
    let ids: Vec<u64> = [("plc_in", 60.0, "-A1", "I0.3"), ("term", 100.0, "-X1", "3"), ("plug_pair", 140.0, "-X10", "1")].into_iter().map(|(key, y, tag, label)| sym(&mut prj, key, 100.0, y, tag, label)).collect();
    let end = |prj: &Project, id: u64, pin: usize| {
        let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    for [(a, i), (b, j)] in [[(ids[0], 0), (ids[1], 0)], [(ids[1], 1), (ids[2], 0)]] {
        let (id, from, to) = (prj.new_id(), end(&prj, a, i), end(&prj, b, j));
        prj.pages[0].wires.push(Wire { id, a: from, b: to, ..Default::default() });
    }
    sym(&mut prj, "pot_24", 200.0, 76.0, "", "+24V");
    let supply = sym(&mut prj, "term", 200.0, 100.0, "-X1", "4");
    let (id, to) = (prj.new_id(), end(&prj, supply, 0));
    prj.pages[0].wires.push(Wire { id, a: p(200.0, 80.0), b: to, ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let column = |kind: ReportKind| {
        let t = an.report(&prj, kind).unwrap();
        let c = t.headers.iter().position(|h| *h == *"PLC address").unwrap();
        t.rows.iter().map(|r| (r[1].clone(), r[c].clone())).collect::<Vec<_>>()
    };
    let named = |rows: &[(&str, &str)]| rows.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(column(ReportKind::TerminalDiagram), named(&[("3", "I0.3"), ("4", "")]));
    assert_eq!(column(ReportKind::PlugDiagram), named(&[("1", "I0.3")]));
    // A definition over plug pins has it too, also for the side without a connection.
    let def = ReportDef { root: ReportRoot::PlugPin, columns: vec![ReportColumn { header: "X".into(), format: "plc_address".into(), width: 1.0, ..Default::default() }], ..Default::default() };
    let rows = openecraft_analysis::report_def::run(&prj, &an, &def).unwrap().rows;
    assert_eq!(rows, [["I0.3"]]);
}
