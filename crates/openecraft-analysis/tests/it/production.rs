use openecraft_core::exporters::wire_list::production_wire_list;
use openecraft_core::production::*;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Project;

#[test]
fn ferrules_in_wire_list_and_bom() {
    let mut prj = demo_project();
    for w in prj.pages.iter_mut().flat_map(|pg| pg.wires.iter_mut()).filter(|w| w.cable.is_empty()) {
        w.cross_section = "0.75 mm²".into();
    }
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.wiring.is_empty());
    let list = production_wire_list(&prj, &an);
    let col = list.headers.iter().position(|h| *h == "Terminal parts").unwrap();
    assert!(list.rows.iter().any(|r| r[col] == "GEN.FER-0.75"));
    // Routed (panel) wires come first.
    let len = list.headers.iter().position(|h| *h == "Length (mm)").unwrap();
    let first_unrouted = list.rows.iter().position(|r| r[len].is_empty()).unwrap_or(list.rows.len());
    assert!(list.rows[first_unrouted..].iter().all(|r| r[len].is_empty()));
    let bom = &an.report(&prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap();
    let row = bom.rows.iter().find(|r| r[3] == "GEN.FER-0.75").expect("ferrules in the BOM");
    // And those of the harness wires that leave the panel.
    let outside = openecraft_core::harness::wires(&prj, &an, "-WH1").iter().filter(|w| !w.routed && w.cross_section == "0.75 mm²").count();
    assert_eq!(row[1], (2 * (outside + an.wiring.iter().filter(|w| w.cross_section == "0.75 mm²").count())).to_string());
    assert!(!row[6].contains("not in project"), "described from the catalog");
    prj.layout.ferrules = false;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.report(&prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap().rows.iter().any(|r| r[3] == "GEN.FER-0.75"));
}

#[test]
fn terminals_in_the_bill_of_materials() {
    let mut prj = demo_project();
    for w in prj.pages.iter_mut().flat_map(|pg| pg.wires.iter_mut()).filter(|w| w.cable.is_empty()) {
        w.cross_section = "1.5 mm²".into();
    }
    let an = openecraft_analysis::checked_analysis(&prj);
    let ends = 2 * an.wiring.iter().filter(|w| w.cross_section == "1.5 mm²").count();
    // Every wire end at one device gets a ring terminal, one wire end a twin ferrule.
    let w = an.wiring.iter().find(|w| w.cross_section == "1.5 mm²").unwrap().clone();
    let device = w.from.rsplit_once(':').unwrap().0.to_string();
    set_termination(&mut prj, &device, "", Some(Termination::Ring));
    set_termination(&mut prj, &w.to, &w.from, Some(Termination::TwinFerrule));
    let rings: usize = an.wiring.iter().filter(|x| x.cross_section == "1.5 mm²").map(|x| [&x.from, &x.to].iter().filter(|e| e.starts_with(&format!("{device}:"))).count()).sum();
    let material = terminal_material(&prj, &an.ends, &an.wiring);
    let count = |p: &str| material.iter().find(|m| m.0 == p).map(|m| m.1).unwrap_or(0);
    assert_eq!(count("GEN.RING-B"), rings);
    assert_eq!(count("GEN.FER2-1.5"), 1, "a twin ferrule for a single end too");
    assert_eq!(count("GEN.FER-1.5") + rings + 1, ends);
    let an = openecraft_analysis::checked_analysis(&prj);
    let bom = an.report(&prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap();
    assert!(bom.rows.iter().any(|r| r[3] == "GEN.RING-B"));
    // The wire list shows both ends.
    let list = production_wire_list(&prj, &an);
    let col = |name: &str| list.headers.iter().position(|h| *h == name).unwrap();
    let row = list.rows.iter().find(|r| r[1] == w.from && r[2] == w.to || r[1] == w.to && r[2] == w.from).expect("the wire");
    let (from_end, to_end) = (row[col("Termination (from)")].clone(), row[col("Termination (to)")].clone());
    assert!(from_end.contains(Termination::Ring.title()) || to_end.contains(Termination::Ring.title()), "{row:?}");
    assert!(row[col("Terminal parts")].contains(" / "), "{row:?}");
}

#[test]
fn twin_ferrules_counted_once_and_checked() {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    // A connection point with two routed wires.
    let routed = |at: &str, to: &str| an.wiring.iter().any(|w| (w.from == at && w.to == to) || (w.from == to && w.to == at));
    let (at, to) = an
        .wiring
        .iter()
        .flat_map(|w| [(w.from.clone(), w.to.clone()), (w.to.clone(), w.from.clone())])
        .find(|(at, _)| an.ends.wires_at(at).len() == 2 && an.ends.wires_at(at).iter().all(|(o, _)| routed(at, o)))
        .expect("a point with two wires");
    let before = terminal_material(&prj, &an.ends, &an.wiring);
    choose_termination(&mut prj, &an.ends, &at, &to, Some(Termination::TwinFerrule));
    let material = terminal_material(&prj, &an.ends, &an.wiring);
    let count = |m: &[(String, usize)], p: &str| m.iter().filter(|x| x.0.starts_with(p)).map(|x| x.1).sum::<usize>();
    assert_eq!(count(&material, "GEN.FER2-"), 1, "{material:?}");
    assert_eq!(count(&material, "GEN.FER-"), count(&before, "GEN.FER-") - 2);
    let twin_issues = |prj: &Project| openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.message().starts_with("Twin ferrule at")).count();
    assert_eq!(twin_issues(&prj), 0);
    // Alone at a point it is checked.
    let single = an.wiring.iter().flat_map(|w| [(w.from.clone(), w.to.clone()), (w.to.clone(), w.from.clone())]).find(|(p, _)| an.ends.wires_at(p).len() == 1).unwrap();
    choose_termination(&mut prj, &an.ends, &single.0, &single.1, Some(Termination::TwinFerrule));
    assert_eq!(twin_issues(&prj), 1);
    // The wiring assistant puts the two wires one after the other.
    let steps = openecraft_core::wiring::steps(&prj, &an.ends, &an.wiring, None, openecraft_core::wiring::Order::CrossSection);
    let pos = |a: &str, b: &str| steps.iter().position(|s| { let w = &an.wiring[s.wire]; (w.from == a && w.to == b) || (w.from == b && w.to == a) }).unwrap();
    let other = an.ends.twin(&prj, &at, &to).unwrap().with;
    assert_eq!(pos(&at, &to).abs_diff(pos(&at, &other)), 1);
    // The wire list names the other wire.
    let list = production_wire_list(&prj, &an);
    assert!(list.rows.iter().any(|r| r.iter().any(|c| c.contains(&other) && c.contains(Termination::TwinFerrule.title()))), "the twin in the wire list");
}
