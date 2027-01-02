use super::*;
use crate::sample::demo_project;

fn demo() -> Project {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    prj
}

fn new_rows(prj: &Project, an: &Analysis) -> Result<Vec<Vec<String>>, String> {
    rows(prj, an, Wires { source: Source::All, open: true, named: None })
}

fn whys(prj: &Project, an: &Analysis) -> Vec<(String, Removal)> {
    removals(prj, an).unwrap().into_iter().map(|(w, why)| (w.id.clone(), why)).collect()
}

/// The demo with every wire exported.
fn exported() -> (Project, usize) {
    let mut prj = demo();
    let an = Analysis::build(&prj);
    let all = rows_of(&prj, &an, Source::All).unwrap().len();
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-27").unwrap(), all);
    (prj, all)
}

#[test]
fn exported_wires_are_not_exported_again() {
    let (mut prj, all) = exported();
    let an = Analysis::build(&prj);
    assert!(new_rows(&prj, &an).unwrap_err().contains("exported already"));
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-28").unwrap(), 0);
    let s = status(&prj, &an).unwrap();
    assert_eq!((s.new, s.changed, s.exported, s.removals.len()), (0, 0, all, 0));
    // The whole list is still there without the scope.
    assert_eq!(rows_of(&prj, &an, Source::All).unwrap().len(), all);
}

#[test]
fn a_changed_wire_comes_again_and_its_old_state_is_scrap() {
    let (mut prj, _) = exported();
    // The cut length of every wire is rounded up to a longer step.
    let an = Analysis::build(&prj);
    let before = rows_of(&prj, &an, Source::All).unwrap();
    prj.layout.routing.cut_wire = 1000.0;
    let after = rows_of(&prj, &an, Source::All).unwrap();
    let changed: HashSet<&String> = after.iter().filter(|r| before.iter().any(|b| b[17] == r[17] && b[7] != r[7])).map(|r| &r[17]).collect();
    assert!(!changed.is_empty());
    let rows = new_rows(&prj, &an).unwrap();
    assert_eq!(rows.iter().map(|r| &r[17]).collect::<HashSet<_>>(), changed);
    assert_eq!(status(&prj, &an).unwrap().changed, changed.len());
    let old = whys(&prj, &an);
    assert!(old.len() == changed.len() && old.iter().all(|(id, why)| changed.contains(id) && *why == Removal::Changed));
    // Exported again: the old state stays on the removal list until it is taken out.
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-28").unwrap(), changed.len());
    assert!(new_rows(&prj, &an).is_err());
    assert_eq!(whys(&prj, &an).len(), changed.len());
    assert_eq!(forget(&mut prj, &an, false).unwrap(), changed.len());
    assert!(whys(&prj, &an).is_empty() && new_rows(&prj, &an).is_err());
}

#[test]
fn a_deleted_wire_is_on_the_removal_list() {
    let (mut prj, all) = exported();
    let an = Analysis::build(&prj);
    let gone = rows_of(&prj, &an, Source::All).unwrap().remove(0);
    let key = an.connections.iter().find(|c| wire_id(&prj, &HarnessWire { key: c.key, cable: c.cable.clone(), core: c.core.clone(), ..Default::default() }) == gone[17]).unwrap().clone();
    for (page, wire) in key.wires.iter() {
        prj.pages[*page].wires.retain(|w| w.id != *wire);
    }
    let an = Analysis::build(&prj);
    let old = whys(&prj, &an);
    assert!(old.contains(&(gone[17].clone(), Removal::Deleted)), "{old:?}");
    let list = removal_list(&prj, &an).unwrap();
    assert!(list.starts_with(&REMOVAL_COLUMNS.join(";")));
    let line = list.lines().find(|l| l.ends_with(&gone[17])).unwrap();
    assert!(line.starts_with("deleted;") && line.contains("2026-12-27"), "{line}");
    let n = prj.layout.manufacturing.wire_exports.len();
    assert_eq!(n, all);
    let taken = forget(&mut prj, &an, false).unwrap();
    assert!(taken >= 1 && prj.layout.manufacturing.wire_exports.len() == n - taken);
    assert!(removals(&prj, &an).unwrap().iter().all(|r| r.1 == Removal::NotRouted));
}

#[test]
fn a_wire_the_layout_does_not_route_is_named_as_such() {
    let (mut prj, _) = exported();
    prj.layout.enclosures[0].items.retain(|i| i.tag != "-K1");
    let an = Analysis::build(&prj);
    let old = whys(&prj, &an);
    assert!(old.iter().any(|r| r.1 == Removal::NotRouted) && old.iter().all(|r| r.1 != Removal::Deleted), "{old:?}");
    // It is not scrap: only what is deleted or changed leaves the record.
    let changed = old.iter().filter(|r| r.1 == Removal::Changed).count();
    assert_eq!(forget(&mut prj, &an, false).unwrap(), changed);
}

#[test]
fn a_project_without_an_id_has_no_record() {
    let mut prj = demo_project();
    prj.info.id.clear();
    let an = Analysis::build(&prj);
    assert!(mark(&mut prj, &an, Source::All, "").is_err() && new_rows(&prj, &an).is_err());
    assert_eq!(removal_list(&prj, &an).unwrap().lines().count(), 1);
}

/// The record does not depend on the list a wire was in: a twin ferrule is named at one of its two wires only.
#[test]
fn a_twin_ferrule_does_not_make_a_wire_count_as_changed() {
    let mut prj = demo();
    prj.layout.twin_ferrules = true;
    let an = Analysis::build(&prj);
    let all = rows_of(&prj, &an, Source::All).unwrap().len();
    let mut marked = mark(&mut prj, &an, Source::Harness(None), "2026-12-27").unwrap();
    for e in 0..prj.layout.enclosures.len() {
        // An enclosure without a wire of its own has no list.
        marked += mark(&mut prj, &an, Source::Panel(Some(e)), "2026-12-27").unwrap_or_default();
    }
    assert_eq!(marked, all);
    assert!(new_rows(&prj, &an).is_err() && removals(&prj, &an).unwrap().is_empty());
}

#[test]
fn a_wire_that_becomes_a_cable_core_is_changed_not_deleted() {
    let (mut prj, all) = exported();
    crate::testkit::with_cable(&mut prj);
    let an = Analysis::build(&prj);
    let core = an.connections.iter().find(|c| c.cable == "-W77").unwrap();
    let old = wire_id(&prj, &HarnessWire { key: core.key, ..Default::default() });
    let gone = whys(&prj, &an);
    assert!(gone.contains(&(old.clone(), Removal::Changed)), "{gone:?}");
    let s = status(&prj, &an).unwrap();
    assert!(s.changed >= 1, "{s:?}");
    // Exported again: the single wire stays on the removal list, its cable core is recorded.
    mark(&mut prj, &an, Source::All, "2026-12-28").unwrap();
    assert!(new_rows(&prj, &an).is_err() && prj.layout.manufacturing.wire_exports.len() > all);
    assert!(prj.layout.manufacturing.wire_exports.iter().any(|w| w.was_cable == "-W77" && w.was_core == "1" && w.connection == old));
    assert!(whys(&prj, &an).contains(&(old, Removal::Changed)));
}

#[test]
fn a_wire_without_a_length_waits_for_it() {
    let mut prj = demo();
    prj.harnesses[0].length = 0.0;
    prj.layout.enclosures.iter_mut().for_each(|e| e.items.clear());
    let an = Analysis::build(&prj);
    let waiting = rows_of(&prj, &an, Source::All).unwrap().len();
    assert!(new_rows(&prj, &an).unwrap_err().contains("no length"));
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-27").unwrap(), 0);
    let s = status(&prj, &an).unwrap();
    assert_eq!((s.new, s.exported, s.without_length), (0, 0, waiting));
    prj.harnesses[0].length = 1.5;
    let an = Analysis::build(&prj);
    assert_eq!(new_rows(&prj, &an).unwrap().len(), waiting);
    // Made, and without a length again: nothing says that it is scrap.
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-28").unwrap(), waiting);
    prj.harnesses[0].length = 0.0;
    let an = Analysis::build(&prj);
    assert!(removals(&prj, &an).unwrap().iter().all(|r| r.1 == Removal::NotRouted));
    assert_eq!(forget(&mut prj, &an, false).unwrap(), 0);
}

#[test]
fn the_removal_list_holds_every_wire_when_all_are_gone() {
    let (mut prj, all) = exported();
    for p in &mut prj.pages {
        p.wires.clear();
        p.symbols.clear();
    }
    let an = Analysis::build(&prj);
    assert!(rows_of(&prj, &an, Source::All).is_err());
    assert_eq!(removal_list(&prj, &an).unwrap().lines().count(), all + 1);
    assert_eq!(forget(&mut prj, &an, false).unwrap(), all);
}

#[test]
fn a_copy_of_the_project_starts_without_the_record() {
    let (mut prj, all) = exported();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-00000000000c".into();
    let an = Analysis::build(&prj);
    assert!(removals(&prj, &an).unwrap().is_empty());
    assert_eq!(status(&prj, &an).unwrap().new, all);
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-28").unwrap(), all);
    assert_eq!(prj.layout.manufacturing.wire_exports.len(), all);
}

/// A row of a list as [`rows_of`] gives it: number, ends, colour and ID.
fn row(number: &str, from: &str, to: &str, color: &str, id: &str) -> Vec<String> {
    ["", number, "", "", color, "0.75", "98.2", "100", from, "8", "", "", to, "8", "", "", number, id, "", "", "", ""].map(String::from).to_vec()
}

#[test]
fn wires_are_named_by_ends_number_or_id_and_parallel_ones_kept_apart() {
    let rows = vec![row("1", "-S1:13", "-K1:A1", "BU", "a"), row("2", "-S1:13", "-K1:A1", "BU", "a"), row("3", "-K1:A1", "-S1:13", "BK", "a"), row("3", "-K2:1", "-K3:1", "BK", "b")];
    let found = |names: &str| named(rows.clone(), names).map(|r| r.iter().map(|r| rows.iter().position(|x| x == r).unwrap()).collect::<Vec<_>>());
    assert_eq!(found("-K1:A1|-S1:13"), Ok(vec![0, 1, 2]), "every parallel wire, in either order of the ends");
    assert_eq!(found("-K1:A1|-S1:13|2"), Ok(vec![1]));
    assert_eq!(found("-S1:13|-K1:A1|3|||BK|0.75"), Ok(vec![2]), "number, cable, core, colour and cross-section");
    assert_eq!(found("-S1:13|-K1:A1#2"), Ok(vec![1]));
    assert_eq!(found("-S1:13|-K1:A1#3; b"), Ok(vec![2, 3]));
    assert_eq!(found("3"), Ok(vec![2, 3]), "a number may stand for several wires");
    assert_eq!(found("a#1"), Ok(vec![0]));
    for none in ["-S1:13|-K1:A1#4", "-S1:13|-K1:A1#0", "-S1:13|-K1:A2", "-S1:13|-K1:A1|BU", "-S1:13|-K1:A1|3|-W1", "9"] {
        assert_eq!(found(&format!("b;{none}")), Err(format!("No wire {none} in the list")));
    }
}

#[test]
fn each_connection_is_found_by_its_name() {
    let prj = demo();
    let an = Analysis::build(&prj);
    let all = rows_of(&prj, &an, Source::All).unwrap();
    let id = |i: usize| wire_id(&prj, &HarnessWire { key: an.connections[i].key, cable: an.connections[i].cable.clone(), core: an.connections[i].core.clone(), ..Default::default() });
    let mut seen = 0;
    for i in (0..an.connections.len()).filter(|&i| all.iter().any(|r| r[17] == id(i))) {
        let names = names(&prj, &an, &[i]);
        let found = rows(&prj, &an, Wires { source: Source::All, open: false, named: Some(&names) }).unwrap();
        assert_eq!(found.iter().map(|r| r[17].clone()).collect::<Vec<_>>(), [id(i)], "{names}");
        seen += 1;
    }
    assert!(seen > 0);
}

#[test]
fn of_two_parallel_wires_one_can_be_listed() {
    // Two connections between the same points, alike in all a name holds.
    let prj = demo();
    let mut an = Analysis::build(&prj);
    let i = an.connections.iter().position(|c| c.cable.is_empty() && c.harness.is_empty() && c.joint.is_empty()).unwrap();
    let twin = an.connections[i].clone();
    std::sync::Arc::make_mut(&mut an.connections).push(twin);
    let last = an.connections.len() - 1;
    let (one, both) = (names(&prj, &an, &[i]), names(&prj, &an, &[i, last]));
    assert!(one.ends_with("#1") && both == format!("{one};{}#2", one.trim_end_matches("#1")), "{both}");
}
