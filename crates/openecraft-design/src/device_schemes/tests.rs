use super::*;
use crate::geom::p;
use crate::model::{Page, PageKind, SymbolInst};
use crate::ops;

/// Two pages at `=A1+CAB1` and `=A1+CAB2`, each with a contactor and a terminal of its strip.
fn project() -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, location) in ["CAB1", "CAB2"].into_iter().enumerate() {
        let mut page = Page::new(i as u64 + 1, &(i + 1).to_string(), "", PageKind::Schematic);
        (page.function, page.location) = ("A1".into(), location.into());
        prj.pages.push(page);
    }
    prj.next_id = 100;
    for (page, sym, tag, y) in [(0, "coil", "=A1+CAB1-K1", 40.0), (0, "term", "=A1+CAB1-X1", 80.0), (1, "coil", "=A1+CAB2-K2", 40.0), (1, "term", "=A1+CAB2-X2", 80.0)] {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(40.0, y), ..Default::default() });
    }
    prj.sync_device_ids();
    prj
}

fn tags(prj: &Project) -> Vec<String> {
    prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.to_string()).collect()
}

fn describing(aspects: &[Aspect]) -> DeviceScheme {
    DeviceScheme { describing: aspects.to_vec(), ..Default::default() }
}

#[test]
fn a_scheme_renames_only_its_kind_and_identifying_again_brings_the_place_back() {
    let mut prj = project();
    let before = tags(&prj);
    let done = set(&mut prj, DeviceKind::TerminalStrip, describing(&[Aspect::Location])).unwrap();
    assert_eq!(tags(&prj), ["=A1+CAB1-K1", "=A1-X1", "=A1+CAB2-K2", "=A1-X2"]);
    assert_eq!((done.renames.len(), done.lost.len()), (2, 0));
    // The strip still lies in its cabinet.
    assert_eq!(prj.device_structure("=A1-X1").location, "CAB1");
    assert!(problems(&prj).is_empty());
    set(&mut prj, DeviceKind::TerminalStrip, DeviceScheme::default()).unwrap();
    assert_eq!(tags(&prj), before);
    assert!(prj.structures.device_schemes.is_empty());
}

#[test]
fn an_aspect_that_is_not_available_is_not_shown_for_the_device() {
    let mut prj = project();
    set(&mut prj, DeviceKind::General, DeviceScheme { unavailable: vec![Aspect::Location], ..Default::default() }).unwrap();
    assert_eq!(tags(&prj)[0], "=A1-K1");
    assert_eq!(prj.device_structure("=A1-K1").location, "");
}

#[test]
fn two_devices_of_one_tag_are_refused_and_nothing_changes() {
    let mut prj = project();
    ops::rename_device(&mut prj, "=A1+CAB2-X2", "=A1+CAB2-X1");
    let before = prj.clone();
    let e = set(&mut prj, DeviceKind::TerminalStrip, describing(&[Aspect::Location])).unwrap_err();
    assert!(e.contains("=A1+CAB1-X1") && e.contains("=A1+CAB2-X1"), "{e}");
    assert!(prj == before);
    // A device of another kind has the tag already.
    let mut prj = project();
    ops::rename_device(&mut prj, "=A1+CAB1-K1", "=A1-X1");
    assert!(set(&mut prj, DeviceKind::TerminalStrip, describing(&[Aspect::Location])).is_err());
    // A released page stays as it is.
    let mut prj = project();
    prj.pages[1].locked = true;
    assert!(set(&mut prj, DeviceKind::TerminalStrip, describing(&[Aspect::Location])).is_err());
}

#[test]
fn a_value_of_its_own_that_is_lost_is_reported() {
    let mut prj = project();
    ops::rename_device(&mut prj, "=A1+CAB1-K1", "=A1+DOOR-K1");
    let done = set(&mut prj, DeviceKind::General, describing(&[Aspect::Location])).unwrap();
    assert_eq!(done.lost, ["=A1+DOOR-K1"]);
}

#[test]
fn new_devices_and_typed_tags_follow_the_scheme() {
    let mut prj = project();
    set(&mut prj, DeviceKind::TerminalStrip, describing(&[Aspect::Location])).unwrap();
    let place = |prj: &mut Project, sym: &str| {
        let def = prj.symbol(sym).unwrap();
        ops::new_symbol(prj, 0, &Default::default(), &def, p(120.0, 40.0), 0, false).tag.to_string()
    };
    assert!(place(&mut prj, "term").starts_with("=A1-X"));
    assert!(place(&mut prj, "coil").starts_with("=A1+CAB1-K"));
    let here = structure::scope(&prj.pages[1], p(0.0, 0.0));
    // A terminal joins the strip whatever page it is typed on; a contact typed for a strip finds it too.
    assert_eq!(prj.entered_tag(&here, DeviceKind::TerminalStrip, "-X1"), "=A1-X1");
    assert_eq!(prj.entered_tag(&here, DeviceKind::General, "-X1"), "=A1-X1");
    assert_eq!(prj.entered_tag(&here, DeviceKind::General, "-K9"), "=A1+CAB2-K9");
    let e = ops::rename_problem(&prj, "=A1-X1", "=A1+CAB1-X7").unwrap();
    assert!(e.contains("=A1+CAB1-X7"), "{e}");
    assert!(ops::rename_problem(&prj, "=A1-X1", "=A1-X7").is_none());
}

#[test]
fn a_cable_is_named_by_its_scheme() {
    let mut prj = project();
    let tag = ops::add_cable(&mut prj, "=A1+CAB1");
    set(&mut prj, DeviceKind::Cable, describing(&[Aspect::Function, Aspect::Location])).unwrap();
    assert_eq!(prj.cables[0].tag, tag.trim_start_matches("=A1+CAB1"));
    assert!(ops::add_cable(&mut prj, "=A1+CAB1").starts_with("-W"));
    assert!(ops::new_cable_problem(&prj, "+CAB1-W9").is_some());
}

#[test]
fn copies_and_a_new_page_structure_keep_to_the_scheme() {
    let mut prj = project();
    set(&mut prj, DeviceKind::General, describing(&[Aspect::Location])).unwrap();
    let all = prj.pages[0].symbols.iter().map(|s| s.id).collect();
    let clip = ops::copy(&prj.pages[0], &all);
    let mut copy = prj.clone();
    ops::paste(&mut copy, 1, &clip, p(200.0, 40.0));
    let pasted: Vec<String> = copy.pages[1].symbols[2..].iter().map(|s| s.tag.to_string()).collect();
    assert!(pasted.iter().all(|t| if t.contains("-K") { t.starts_with("=A1-K") && t != "=A1-K1" } else { t == "=A1+CAB2-X1" }), "{pasted:?}");
    assert!(problems(&copy).is_empty());
    let moved = structure::Dt { function: "A1".into(), location: "CAB9".into(), ..Default::default() };
    ops::set_page_structure(&mut prj, 0, &moved, true);
    assert_eq!(tags(&prj)[..2], ["=A1-K1", "=A1+CAB9-X1"]);
    assert_eq!(prj.device_structure("=A1-K1").location, "CAB9");
}

#[test]
fn a_structure_box_gives_only_what_identifies() {
    let mut prj = project();
    set(&mut prj, DeviceKind::General, describing(&[Aspect::Location])).unwrap();
    let before = prj.clone();
    let id = prj.new_id();
    let given = structure::Dt { location: "DOOR".into(), ..Default::default() };
    prj.pages[0].structure_boxes.push(structure::StructureBox { id, a: p(0.0, 0.0), b: p(200.0, 200.0), structure: given, ..Default::default() });
    assert!(crate::structure_boxes::follow(&mut prj, &before).is_empty());
    assert_eq!(tags(&prj)[0], "=A1-K1");
    assert_eq!(prj.device_structure("=A1-K1").location, "DOOR");
    // The strip, which the location identifies, keeps it; only that is a problem.
    let found: Vec<String> = crate::structure_boxes::problems(&prj).iter().map(|i| i.message()).collect();
    assert!(found.len() == 1 && found[0].contains("=A1+CAB1-X1"), "{found:?}");
}

#[test]
fn the_check_names_a_tag_with_an_aspect_that_does_not_identify() {
    let mut prj = project();
    prj.structures.device_schemes.insert(DeviceKind::TerminalStrip, describing(&[Aspect::Location]));
    let found: Vec<String> = problems(&prj).iter().map(|i| i.message()).collect();
    assert_eq!(found.len(), 2);
    assert!(found[0].contains("=A1+CAB1-X1") && found[0].contains("=A1-X1"), "{found:?}");
}

#[test]
fn a_connection_point_typed_with_its_device_finds_it_by_the_scheme() {
    let mut prj = project();
    set(&mut prj, DeviceKind::General, describing(&[Aspect::Location])).unwrap();
    let at = p(120.0, 40.0);
    assert_eq!(crate::device_boxes::entered_point(&prj, 1, at, "-K1:A2"), Some(("=A1-K1".into(), "A2".into())));
    assert_eq!(crate::device_boxes::entered_point(&prj, 1, at, "-A9:L"), Some(("=A1+CAB2-A9".into(), "L".into())));
}
