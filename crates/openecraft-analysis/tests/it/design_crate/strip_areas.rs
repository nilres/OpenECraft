//! The areas of a terminal strip (roadmap F08.5).

use openecraft_core::model::Project;
use openecraft_core::strips::areas::*;
use openecraft_core::strips::*;

/// The demo with its strip -X1 (1, 2, 3, PE) and the ids of its terminals.
fn demo() -> (Project, Vec<u64>) {
    let prj = openecraft_core::sample::demo_project();
    let ids = terminals(&prj, "-X1").iter().map(|t| t.id).collect();
    (prj, ids)
}

fn keys(list: &[Terminal]) -> Vec<&str> {
    list.iter().map(|t| t.key.as_str()).collect()
}

/// The parts of the strip as the bill of materials counts them, without its end brackets and end plates.
fn counted(prj: &Project, number: &str) -> f32 {
    device_parts(prj, "-X1", true, &|_| false).iter().filter(|(p, _)| p == number).map(|(_, n)| n).sum()
}

#[test]
fn main_terminals_divide_the_strip_and_a_part_stays_in_its_area() {
    let (mut prj, ids) = demo();
    let before = (strip_layout(&prj, "-X1"), device_parts(&prj, "-X1", true, &|_| false));
    assert_eq!(areas(&prj, "-X1").iter().map(|a| (a.main, a.terminals.len())).collect::<Vec<_>>(), [(None, 4)]);
    set_part(&mut prj, "-X1", ids[1], "GEN.TB-DISC-4").unwrap();
    let list = areas(&prj, "-X1");
    assert_eq!(list.iter().map(|a| (a.main, keys(&a.terminals))).collect::<Vec<_>>(), [(None, vec!["1"]), (Some(ids[1]), vec!["2", "3", "PE"])]);
    // The part is one terminal: the two after it have no template, no part, and are named.
    assert_eq!((keys(list[1].filled()), keys(list[1].beyond()), list[1].open()), (vec!["2"], vec!["3", "PE"], 0));
    assert_eq!(counted(&prj, "GEN.TB-DISC-4"), 1.0);
    let said = findings(&prj, "-X1");
    assert_eq!((said.len(), &said[0].1), (1, &vec![ids[2], ids[3]]), "{said:?}");
    // The next main terminal takes them out of the area; without a part of its own it has those of the strip.
    set_main(&mut prj, "-X1", &[ids[2]], true).unwrap();
    assert!(findings(&prj, "-X1").is_empty());
    let parts: Vec<String> = strip_layout(&prj, "-X1").into_iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_))).map(|e| e.part).collect();
    let old: Vec<String> = before.0.iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_))).map(|e| e.part.clone()).collect();
    assert_eq!(parts, [&old[0], "GEN.TB-DISC-4", &old[2], &old[3]]);
    // A strip that is one device has its own parts alone.
    prj.strips.entry("-X1".into()).or_default().no_main_terminals = true;
    assert_eq!((strip_layout(&prj, "-X1"), device_parts(&prj, "-X1", true, &|_| false)), before);
    assert!(set_part(&mut prj, "-X1", ids[0], "GEN.TB-2.5").is_err());
    prj.strips.get_mut("-X1").unwrap().no_main_terminals = false;
    set_main(&mut prj, "-X1", &ids, false).unwrap();
    assert_eq!((strip_layout(&prj, "-X1"), device_parts(&prj, "-X1", true, &|_| false)), before);
}

#[test]
fn a_part_of_several_terminals_is_one_device_over_them() {
    let (mut prj, ids) = demo();
    let mut part = openecraft_core::parts::find_part(&prj, None, "GEN.TB-2.5").unwrap().into_owned();
    part.number = "TRIPLE".into();
    part.functions = vec![part.functions[0].clone(); 3];
    let width = part.size().unwrap()[0];
    prj.parts.push(part);
    set_part(&mut prj, "-X1", ids[0], "TRIPLE").unwrap();
    set_main(&mut prj, "-X1", &[ids[3]], true).unwrap();
    assert!(findings(&prj, "-X1").is_empty() && areas(&prj, "-X1")[0].open() == 0);
    assert_eq!(counted(&prj, "TRIPLE"), 1.0);
    let blocks: Vec<Element> = strip_layout(&prj, "-X1").into_iter().filter(|e| e.part == "TRIPLE").collect();
    assert_eq!(blocks.iter().map(|e| e.further).collect::<Vec<_>>(), [false, true, true]);
    assert!((blocks.iter().map(|e| e.width).sum::<f32>() - width).abs() < 0.01);
    // With one terminal less in the area a template is open; the part is still one.
    set_main(&mut prj, "-X1", &[ids[2]], true).unwrap();
    assert_eq!((areas(&prj, "-X1")[0].open(), counted(&prj, "TRIPLE")), (1, 1.0));
}

#[test]
fn a_block_stands_in_one_area() {
    let (mut prj, ids) = demo();
    set_key_level(&mut prj, "-X1", "2", 2).unwrap();
    set_key_level(&mut prj, "-X1", "3", 3).unwrap();
    let before = prj.clone();
    assert!(set_main(&mut prj, "-X1", &[ids[0], ids[1]], true).is_err());
    assert!(set_part(&mut prj, "-X1", ids[2], "GEN.TB-3L-1.5").is_err() && set_part(&mut prj, "-X1", ids[0], "GEN.CB-1NO").is_err());
    assert!(prj == before);
    set_part(&mut prj, "-X1", ids[0], "GEN.TB-3L-1.5").unwrap();
    set_main(&mut prj, "-X1", &[ids[3]], true).unwrap();
    assert!(level_problems(&prj, "-X1").is_empty(), "{:?}", level_problems(&prj, "-X1"));
    assert_eq!(counted(&prj, "GEN.TB-3L-1.5"), 1.0);
}

/// What ran through all pages for every terminal: the strips kept for a calculation know the parts of their areas.
#[test]
fn the_parts_of_the_areas_are_looked_up_once_for_kept_strips() {
    let (mut prj, ids) = demo();
    set_part(&mut prj, "-X1", ids[1], "GEN.TB-DISC-4").unwrap();
    let parts = |prj: &Project| -> Vec<Option<String>> { terminals(prj, "-X1").iter().map(|t| part_of_terminal(prj, &prj.pages[t.page].symbols[t.sym]).map(|p| p.number.clone())).collect() };
    let found = parts(&prj);
    assert_eq!((found[1].as_deref(), &found[2], &found[3]), (Some("GEN.TB-DISC-4"), &None, &None));
    let _kept = keep_strips(&prj, &["-X1"].into());
    let before = walks();
    assert_eq!(parts(&prj), found);
    assert_eq!(walks(), before, "no further walk of the pages");
}

/// Terminals in an area with a part have no part of their own (#2413); the rest of the strip can be given one.
#[test]
fn a_terminal_in_an_area_keeps_the_part_of_the_area() {
    let (mut prj, ids) = demo();
    let db = openecraft_core::parts::PartsDb::default();
    set_part(&mut prj, "-X1", ids[1], "GEN.TB-DISC-4").unwrap();
    set_main(&mut prj, "-X1", &[ids[2]], true).unwrap();
    let before = prj.clone();
    assert!(own_parts::set_part(&mut prj, &db, "-X1", Some(&[ids[1]]), Some("GEN.TB-2.5")).is_err());
    assert!(prj == before);
    own_parts::set_part(&mut prj, &db, "-X1", None, Some("GEN.TB-2.5")).unwrap();
    let parts: Vec<(String, bool)> = own_parts::blocks(&prj, "-X1").into_iter().map(|b| (b.part, b.area)).collect();
    assert_eq!(parts[1], ("GEN.TB-DISC-4".to_string(), true));
    assert!(parts.iter().enumerate().all(|(i, p)| i == 1 || *p == ("GEN.TB-2.5".to_string(), false)), "{parts:?}");
}

/// A strip without parts of its own is in the bill of materials with those of its areas.
#[test]
fn a_strip_with_nothing_but_the_part_of_an_area_is_billed() {
    let (mut prj, ids) = demo();
    set_part(&mut prj, "-X1", ids[1], "GEN.TB-DISC-4").unwrap();
    prj.devices.get_mut("-X1").unwrap().parts.clear();
    let bill = |prj: &Project| {
        let idx = openecraft_core::index::Index::build(prj);
        openecraft_core::bill::bill_of_parts(prj, &idx, openecraft_core::bill::Scope::Project).into_iter().filter(|r| r.tag == "-X1" && r.part == "GEN.TB-DISC-4").map(|r| r.quantity).sum::<f32>()
    };
    assert_eq!(bill(&prj), 1.0);
    prj.devices.remove("-X1");
    assert_eq!(bill(&prj), 1.0);
}

/// The part of an area is kept in the project and goes along with a copy of its main terminal.
#[test]
fn the_part_of_an_area_goes_with_a_copy() {
    let (mut prj, ids) = demo();
    prj.parts.retain(|p| p.number != "GEN.TB-DISC-4");
    set_part(&mut prj, "-X1", ids[1], "GEN.TB-DISC-4").unwrap();
    assert!(prj.parts.iter().any(|p| p.number == "GEN.TB-DISC-4"));
    let page = terminals(&prj, "-X1")[1].page;
    let clip = openecraft_core::ops::copy_with_data(&prj, page, &[ids[1]].into());
    assert!(clip.parts.iter().any(|p| p.number == "GEN.TB-DISC-4"));
}

/// Roadmap F08.13: the templates of the parts name the terminals that fill them, each area by its own part.
#[test]
fn terminals_take_the_designations_of_the_templates_they_fill() {
    use openecraft_core::member_numbers::{number_terminals, Numbering};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let (mut prj, ids) = demo();
    let functions = ["U1", "", "W1"].map(|d| FunctionTemplate { designation: d.into(), ..FunctionTemplate::new(FnKind::Terminal, "1 2") });
    prj.parts.push(Part { number: "ACME.MOTOR".into(), functions: functions.to_vec(), ..Default::default() });
    set_part(&mut prj, "-X1", ids[0], "ACME.MOTOR").unwrap();
    let labels = |prj: &Project| terminals(prj, "-X1").into_iter().map(|t| t.label).collect::<Vec<_>>();
    let rule = Numbering { by_part: true, ..Default::default() };
    number_terminals(&mut prj, &Default::default(), &[], "-X1", &[], &rule).unwrap();
    // The one the second template does not name stays, and so does the one without a template.
    assert_eq!(labels(&prj), ["U1", "2", "W1", "PE"]);
    // A second area with the part would give them again: refused, nothing changes.
    set_part(&mut prj, "-X1", ids[3], "ACME.MOTOR").unwrap();
    assert!(number_terminals(&mut prj, &Default::default(), &[], "-X1", &[], &rule).is_err());
    assert_eq!(labels(&prj), ["U1", "2", "W1", "PE"]);
}

/// The pins of a plug take the designations its housing names, whatever stood there.
#[test]
fn pins_take_the_designations_of_the_housing() {
    use openecraft_core::member_numbers::{number_pins, Numbering};
    use openecraft_core::model::{DeviceData, PartRef, SymbolInst};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let mut prj = Project { next_id: 100, ..Default::default() };
    for (id, label) in [(1, "1"), (2, "2"), (3, "3")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plug_pair".into(), tag: "-X10".into(), label: label.into(), ..Default::default() });
    }
    prj.parts.push(Part { number: "ACME.PLUG".into(), functions: vec![FunctionTemplate::new(FnKind::PlugPin, "A"), FunctionTemplate::new(FnKind::PlugPin, "B")], ..Default::default() });
    prj.devices.insert("-X10".into(), DeviceData { parts: vec![PartRef { number: "ACME.PLUG".into(), count: 1, ..Default::default() }], ..Default::default() });
    number_pins(&mut prj, &Default::default(), &[], "-X10", &[], &Numbering { by_part: true, ..Default::default() }).unwrap();
    assert_eq!(openecraft_core::plugs::pins(&prj, "-X10").into_iter().map(|p| p.label).collect::<std::collections::BTreeSet<_>>(), ["A", "B", "3"].map(String::from).into());
}
