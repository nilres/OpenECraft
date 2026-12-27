use openecraft_core::potentials::*;
use openecraft_core::issue::Severity;

use openecraft_core::model::*;
use crate::design_crate::potentials::{feed, sym, wire, wire_mut};

fn messages(prj: &Project) -> Vec<(Severity, String)> {
    openecraft_analysis::checked_analysis(prj).issues.into_iter().map(|i| (i.severity, i.message())).collect()
}

#[test]
fn check_reports_differences_and_missing_definitions() {
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_l1", "L1");
    wire_mut(&mut prj, w1).color = "BN".into();
    wire_mut(&mut prj, w1).cross_section = "2,5 mm²".into();
    sym(&mut prj, "pot", 200.0, 96.0, "", "P7");
    prj.potentials.push(PotentialDef { name: "N".into(), ..Default::default() });
    let m = messages(&prj);
    assert!(m.iter().any(|(s, m)| *s == Severity::Warning && m.contains("wire colour BN differs")));
    assert!(!m.iter().any(|(_, m)| m.contains("cross-section 2,5 mm² differs")));
    assert!(m.iter().any(|(s, m)| *s == Severity::Info && m.contains("Potential P7 has no definition")));
    assert!(m.iter().any(|(s, m)| *s == Severity::Error && m.contains("Potential N defined 2 times")));
    // Projects without definitions are not asked for them.
    let mut prj = Project::default();
    sym(&mut prj, "pot", 200.0, 96.0, "", "P7");
    assert!(!messages(&prj).iter().any(|(_, m)| m.contains("no definition")));
}

#[test]
fn check_reports_a_differing_value_on_every_branch_of_a_potential() {
    // Issue #825: the second feed of L1 has a colour of its own; the first one's matches.
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    let w1 = wire(&mut prj, 100.0, 100.0, 100.0, 140.0);
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    let w2 = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    wire_mut(&mut prj, w1).color = "BK".into();
    wire_mut(&mut prj, w2).color = "RD".into();
    let m = messages(&prj);
    assert!(m.iter().any(|(s, m)| *s == Severity::Warning && m.contains("wire colour RD differs")), "{m:?}");
    assert!(!m.iter().any(|(_, m)| m.contains("wire colour BK differs")));
}

#[test]
fn check_takes_values_behind_a_breaker_as_the_branch_s_own() {
    // Issue #822: a branch after its circuit breaker may have a smaller cross-section and
    // another colour than L1 before it.
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    sym(&mut prj, "cb1", 100.0, 120.0, "-F3", "");
    let behind = wire(&mut prj, 100.0, 124.0, 100.0, 140.0);
    wire_mut(&mut prj, behind).cross_section = "1.5 mm²".into();
    wire_mut(&mut prj, behind).color = "BN".into();
    let m = messages(&prj);
    assert!(!m.iter().any(|(_, m)| m.contains("differs from the potential definition")), "{m:?}");
    // Green-yellow is still reserved for protective conductors there.
    wire_mut(&mut prj, behind).color = "GNYE".into();
    assert!(messages(&prj).iter().any(|(_, m)| m.contains("reserved for protective conductors (L1)")));
}

#[test]
fn check_reserves_green_yellow_for_protective_conductors() {
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_pe", "PE");
    wire_mut(&mut prj, w1).color = "BK".into();
    assert!(messages(&prj).iter().any(|(s, m)| *s == Severity::Error && m.contains("Protective conductor PE")));
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_n", "N");
    wire_mut(&mut prj, w1).color = "gn/ye".into();
    assert!(messages(&prj).iter().any(|(s, m)| *s == Severity::Error && m.contains("reserved for protective")));
    // PE without definition (old project) is recognised by its name.
    let mut prj = Project::default();
    let (w1, _) = feed(&mut prj, "pot_pe", "PE");
    wire_mut(&mut prj, w1).color = "BK".into();
    assert!(messages(&prj).iter().any(|(_, m)| m.contains("Protective conductor PE")));
}

#[test]
fn check_takes_each_run_with_its_own_connection_class() {
    // Two branches of N, the second one of a class coloured green-yellow: the check sees
    // that branch apart, though the first branch's class comes first in the net.
    let mut prj = Project::new_default();
    for (name, color) in [("Neutral", "BU"), ("Earthy", "GNYE")] {
        prj.connection_classes.push(ConnectionClass { name: name.into(), color: color.into(), ..Default::default() });
    }
    sym(&mut prj, "pot_n", 100.0, 96.0, "", "N");
    let w1 = wire(&mut prj, 100.0, 100.0, 100.0, 140.0);
    sym(&mut prj, "pot_n", 200.0, 96.0, "", "N");
    let w2 = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    wire_mut(&mut prj, w1).class = "Neutral".into();
    wire_mut(&mut prj, w2).class = "Earthy".into();
    let m = messages(&prj);
    assert!(m.iter().any(|(s, m)| *s == Severity::Error && m.contains("reserved for protective conductors (N)")), "{m:?}");
}

#[test]
fn check_names_wires_of_an_unknown_connection_class() {
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_n", "N");
    assert!(!messages(&prj).iter().any(|(_, m)| m.contains("unknown connection class")));
    wire_mut(&mut prj, w1).class = "Gone".into();
    assert!(messages(&prj).iter().any(|(s, m)| *s == Severity::Warning && m == "Wire refers to unknown connection class Gone"));
}

#[test]
fn a_protective_definition_without_pairs_that_fit_is_reported() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    let mut own = openecraft_core::symlib::from_def(&prj.symbol("cb1").unwrap(), &prj.symbols);
    (own.pins[0].label, own.pins[1].label) = ("A".into(), "B".into());
    let key = own.key.clone();
    prj.symbols.push(own);
    sym(&mut prj, &key, 100.0, 120.0, "-F3", "");
    sym(&mut prj, &key, 200.0, 120.0, "-F4", "");
    sym(&mut prj, "cb3", 300.0, 120.0, "-Q1", "");
    let behind = wire(&mut prj, 100.0, 124.0, 100.0, 140.0);
    let assign = |prj: &mut Project, def: &str| prj.pages[0].symbols.iter_mut().filter(|s| s.sym == key).for_each(|s| s.function_def = def.into());
    let reported = |prj: &Project| messages(prj).into_iter().filter(|(_, m)| m.contains("declares no pairs")).collect::<Vec<_>>();
    assign(&mut prj, "fn.cb1");
    // Once for the definition on the symbol, at its first device.
    let text = "-F3: function definition Circuit breaker 1-pole declares no pairs that fit the connection points, the potential stops there";
    assert_eq!(reported(&prj), [(Severity::Warning, text.to_string())]);
    // A definition of the project with the pair, and one that keeps its potential.
    let base = openecraft_core::functions::derive(&prj, openecraft_core::functions::builtin_def("fn.cb1").unwrap());
    let paired = openecraft_core::functions::FunctionDef { symbol: key.clone(), through: Some("A:B".into()), ..base.clone() };
    openecraft_core::functions::define(&mut prj, paired).unwrap();
    assign(&mut prj, &base.key);
    assert!(reported(&prj).is_empty());
    let (nl, open) = (openecraft_core::netlist::Netlist::build(&prj, true), openecraft_core::netlist::Netlist::build(&prj, false));
    assert_eq!(props_of_wire(&prj, &nl, &open, behind).potential, "L1");
    openecraft_core::functions::define(&mut prj, openecraft_core::functions::FunctionDef { pass_potential: Some(false), ..base }).unwrap();
    assert!(reported(&prj).is_empty());
}

#[test]
fn the_connection_list_shows_the_potential_passed_on() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    sym(&mut prj, "cb1", 100.0, 120.0, "-F3", "");
    let behind = wire(&mut prj, 100.0, 124.0, 100.0, 140.0);
    sym(&mut prj, "coil", 100.0, 144.0, "-K1", "");
    let an = openecraft_analysis::checked_analysis(&prj);
    let c = an.connections.iter().find(|c| c.wires.iter().any(|w| w.1 == behind)).unwrap();
    assert_eq!(c.potential, "L1");
    assert_ne!(c.net, "L1", "still a net of its own");
    let table = an.report(&prj, ReportKind::ConnectionList).unwrap();
    assert!(table.rows.iter().any(|r| r[1] == "L1" && r[5] == "BK" && (r[2] == "-F3:2" || r[3] == "-F3:2")), "{:?}", table.rows);
}

/// Issue #1825: the wire from a potential symbol to the only device on it.
#[test]
fn the_connection_list_shows_the_supply_of_a_device_alone_on_its_potential() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l2", 100.0, 96.0, "", "L2");
    let feed = wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    wire_mut(&mut prj, feed).cross_section = "2.5".into();
    sym(&mut prj, "cb1", 100.0, 120.0, "-F3", "");
    // L1 joins two devices: their connection is listed, no supply beside it.
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    wire(&mut prj, 200.0, 100.0, 200.0, 116.0);
    sym(&mut prj, "cb1", 200.0, 120.0, "-F4", "");
    wire(&mut prj, 200.0, 108.0, 240.0, 108.0);
    wire(&mut prj, 240.0, 108.0, 240.0, 116.0);
    sym(&mut prj, "cb1", 240.0, 120.0, "-F5", "");
    let an = openecraft_analysis::checked_analysis(&prj);
    let table = an.report(&prj, ReportKind::ConnectionList).unwrap();
    let ends: Vec<[&str; 3]> = table.rows.iter().map(|r| [r[1].as_str(), r[2].as_str(), r[3].as_str()]).collect();
    assert_eq!(ends, [["L1", "-F4:1", "-F5:1"], ["L2", "L2", "-F3:1"]]);
    assert_eq!(table.rows[1][6], "2.5");
    let breaker = prj.pages[0].symbols.iter().find(|s| s.tag == "-F3").unwrap().id;
    assert_eq!(table.targets[1], Some((0, breaker)), "the row leads to the device");
    assert_eq!(an.connections.len(), 1, "a potential is no end of a wire of the panel");
}

/// Issue #1141: the columns of the potential show the one passed on through the poles of a
/// breaker labelled L1 / T1, not the generated name of the net behind it.
#[test]
fn the_potential_columns_show_the_potential_passed_on() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    sym(&mut prj, "cb1", 100.0, 120.0, "-F3", "");
    prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F3").unwrap().pins = vec!["L1".into(), "T1".into()];
    let behind = wire(&mut prj, 100.0, 124.0, 100.0, 136.0);
    sym(&mut prj, "term", 100.0, 140.0, "-X1", "1");
    wire(&mut prj, 100.0, 144.0, 100.0, 156.0);
    sym(&mut prj, "coil", 100.0, 160.0, "-K1", "");
    let an = openecraft_analysis::checked_analysis(&prj);
    let c = an.connections.iter().find(|c| c.wires.iter().any(|w| w.1 == behind)).unwrap();
    assert_eq!(c.potential, "L1");
    assert_ne!(c.net, "L1", "still a net of its own");
    // The wire properties, the status line and the connections of a symbol in the editor.
    assert_eq!(name_at(&prj, &an.netlist, an.netlist.wire_net[&behind]), "L1");
    let strip = openecraft_core::strips::rows(&prj, "-X1", &an.netlist, &an.open);
    assert_eq!(strip.iter().map(|r| r.potential.as_str()).collect::<Vec<_>>(), ["L1"]);
    let diagram = an.report(&prj, ReportKind::TerminalDiagram).unwrap();
    assert!(diagram.rows.iter().any(|r| r[1] == "1" && r[6] == "L1"), "{:?}", diagram.rows);
    let wire_list = openecraft_core::exporters::wire_list::production_wire_list(&prj, &an);
    assert!(wire_list.rows.iter().any(|r| r.last().is_some_and(|p| p == "L1")), "{:?}", wire_list.rows);
    let rows = openecraft_core::tables::rows(&prj, &an.netlist, &an.open, openecraft_core::tables::TableKind::Connections);
    assert!(rows.iter().any(|r| r.cells[2] == "L1"), "{:?}", rows.iter().map(|r| &r.cells).collect::<Vec<_>>());
    let items = openecraft_core::rules::items(&prj, &an.connections, openecraft_core::rules::Scope::Connection);
    assert!(items.iter().any(|i| i.get("potential") == "L1" && i.get("kind") == "L"), "{:?}", items.iter().map(|i| &i.fields).collect::<Vec<_>>());
    assert!(!items.iter().any(|i| i.get("potential").starts_with('N')));
}
