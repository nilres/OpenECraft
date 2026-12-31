use super::*;
use crate::sample::demo_project;

fn demo() -> Project {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    prj
}

fn new_rows(prj: &Project, an: &Analysis) -> Result<Vec<Vec<String>>, String> {
    rows(prj, an, Wires { source: Source::All, open: true })
}

fn reasons(prj: &Project, an: &Analysis) -> Vec<(String, Removal)> {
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
    let old = reasons(&prj, &an);
    assert!(old.len() == changed.len() && old.iter().all(|(id, why)| changed.contains(id) && *why == Removal::Changed));
    // Exported again: the old state stays on the removal list until it is taken out.
    assert_eq!(mark(&mut prj, &an, Source::All, "2026-12-28").unwrap(), changed.len());
    assert!(new_rows(&prj, &an).is_err());
    assert_eq!(reasons(&prj, &an).len(), changed.len());
    assert_eq!(forget(&mut prj, &an, false).unwrap(), changed.len());
    assert!(reasons(&prj, &an).is_empty() && new_rows(&prj, &an).is_err());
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
    let old = reasons(&prj, &an);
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
    let old = reasons(&prj, &an);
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
