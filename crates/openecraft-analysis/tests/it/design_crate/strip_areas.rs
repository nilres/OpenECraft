//! The areas of a terminal strip (roadmap F08.5).

use openecraft_core::member_order::assign_main;
use openecraft_core::model::Project;
use openecraft_core::strips::areas::*;
use openecraft_core::strips::*;

/// The demo with its strip -X1 (1, 2, 3, PE) and the ids of its terminals.
fn demo() -> (Project, Vec<u64>) {
    let prj = openecraft_core::sample::demo_project();
    let ids = all_terminals(&prj, "-X1").iter().map(|t| t.id).collect();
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
    let parts: Vec<String> = strip_layout(&prj, "-X1").into_iter().filter(|e| !e.kind.is_accessory()).map(|e| e.part).collect();
    let old: Vec<String> = before.0.iter().filter(|e| !e.kind.is_accessory()).map(|e| e.part.clone()).collect();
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
    openecraft_core::terminal_join::join(&mut prj, "-X1", &ids[..3], None, false).unwrap();
    let before = prj.clone();
    assert!(set_main(&mut prj, "-X1", &[ids[0], ids[1]], true).is_err());
    assert!(set_part(&mut prj, "-X1", ids[2], "GEN.TB-3L-1.5").is_err() && set_part(&mut prj, "-X1", ids[0], "GEN.CB-1NO").is_err());
    assert!(prj == before);
    set_part(&mut prj, "-X1", ids[0], "GEN.TB-3L-1.5").unwrap();
    set_main(&mut prj, "-X1", &[ids[3]], true).unwrap();
    assert!(level_findings(&prj, "-X1").is_empty(), "{:?}", level_findings(&prj, "-X1"));
    assert_eq!(counted(&prj, "GEN.TB-3L-1.5"), 1.0);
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
    let labels = |prj: &Project| all_terminals(prj, "-X1").into_iter().map(|t| t.label).collect::<Vec<_>>();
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

/// A pin numbered with PLC data keeps its designation where the rule says so, and no other pin takes that one.
#[test]
fn the_designations_of_the_parts_leave_what_plc_data_numbered() {
    use openecraft_core::member_numbers::{number_pins, Numbering};
    use openecraft_core::model::{DeviceData, PartRef, SymbolInst};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let numbered = |label: &str| {
        let mut prj = Project { next_id: 100, ..Default::default() };
        for (id, label) in [(1, label), (2, "2"), (3, "3")] {
            prj.pages[0].symbols.push(SymbolInst { id, sym: "plug_pair".into(), tag: "-X10".into(), label: label.into(), ..Default::default() });
        }
        prj.pages[0].symbols[0].values.insert("function.plc_numbered".into(), "true".into());
        prj.parts.push(Part { number: "ACME.PLUG".into(), functions: ["A", "B", "C"].map(|d| FunctionTemplate::new(FnKind::PlugPin, d)).into(), ..Default::default() });
        prj.devices.insert("-X10".into(), DeviceData { parts: vec![PartRef { number: "ACME.PLUG".into(), count: 1, ..Default::default() }], ..Default::default() });
        let rule = Numbering { by_part: true, keep_plc: true, ..Default::default() };
        number_pins(&mut prj, &Default::default(), &[], "-X10", &[], &rule).map(|_| prj.pages[0].symbols.iter().map(|s| s.label.clone()).collect::<Vec<_>>())
    };
    assert_eq!(numbered("1").unwrap(), ["1", "B", "C"]);
    assert!(numbered("B").unwrap_err().contains('B'), "the pin that stays has it");
}

/// With the project setting every new terminal is a device of its own; joined into a block they are one.
#[test]
fn new_terminals_are_main_terminals_where_the_project_says_so() {
    use openecraft_core::{ops, settings, terminal_gen};
    let mains = |prj: &Project, strip: &str| all_terminals(prj, strip).iter().map(|t| symbol_of(prj, t).area_start).collect::<Vec<_>>();
    let place = |prj: &mut Project| {
        let def = prj.symbol("term").unwrap();
        let ctx = ops::PlaceCtx { last_strip: Some("-X1".into()), ..Default::default() };
        let s = ops::new_symbol(prj, 0, &ctx, &def, openecraft_core::geom::p(20.0, 20.0), 0, false);
        s.area_start
    };
    let (mut prj, _) = demo();
    assert!(!place(&mut prj));
    settings::set(&mut prj, settings::NEW_MAIN_TERMINALS, "true").unwrap();
    assert!(place(&mut prj));
    // Those there before stay as they are.
    assert_eq!(mains(&prj, "-X1"), [false; 4]);
    // Of a block the lowest terminal alone.
    terminal_gen::generate(&mut prj, "-X90", &terminal_gen::Pattern::read("1,1+", 2, false).unwrap()).unwrap();
    assert_eq!(mains(&prj, "-X90"), [true, false, true, false]);
    terminal_gen::generate(&mut prj, "-X91", &terminal_gen::Pattern::read("1", 3, false).unwrap()).unwrap();
    assert_eq!(mains(&prj, "-X91"), [true; 3]);
    let ids: Vec<u64> = all_terminals(&prj, "-X91").iter().map(|t| t.id).collect();
    openecraft_core::terminal_join::join(&mut prj, "-X91", &ids, None, false).unwrap();
    assert_eq!(mains(&prj, "-X91"), [true, false, false]);
    assert!(findings(&prj, "-X91").is_empty());
}

/// A terminal part for the tests: one function template for each entry of `points`.
fn terminal_part(number: &str, points: &[&str]) -> openecraft_core::parts::Part {
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    Part { number: number.into(), group: "Terminals".into(), functions: points.iter().map(|p| FunctionTemplate::new(FnKind::Terminal, p)).collect(), ..Default::default() }
}

/// The connection point designations of the terminals of -X1.
fn pins(prj: &Project) -> Vec<Vec<String>> {
    all_terminals(prj, "-X1").iter().map(|t| symbol_of(prj, t).pins.clone()).collect()
}

#[test]
fn a_part_fits_an_area_whose_terminals_all_find_a_template() {
    use openecraft_core::strips::area_parts::{area_from, wanted};
    let (mut prj, ids) = demo();
    set_main(&mut prj, "-X1", &[ids[0], ids[2], ids[3]], true).unwrap();
    let fits = |prj: &Project, id: u64, part: &openecraft_core::parts::Part| wanted(prj, &area_from(prj, "-X1", id).unwrap()).fits(part);
    // The area of terminals 1 and 2 ends at the next main terminal.
    assert_eq!(keys(&area_from(&prj, "-X1", ids[0]).unwrap().terminals), ["1", "2"]);
    assert!(fits(&prj, ids[0], &terminal_part("ONE", &["1 2"])).is_err());
    assert_eq!(fits(&prj, ids[0], &terminal_part("TWO", &["1 2", "3 4"])), Ok(0));
    assert_eq!(fits(&prj, ids[0], &terminal_part("THREE", &["1 2", "3 4", "5 6"])), Ok(1));
    // Fewer points than drawn; a template that names none says nothing about them.
    assert!(fits(&prj, ids[0], &terminal_part("SHORT", &["1 2", "3"])).unwrap_err().contains('2'));
    assert_eq!(fits(&prj, ids[0], &terminal_part("SILENT", &["", ""])), Ok(0));
    // PE for PE alone.
    let real = |n: &str| openecraft_core::parts::find_part(&prj, None, n).unwrap().into_owned();
    let pe = openecraft_core::parts::catalog().iter().find(|p| is_terminal_part(p) && is_pe_part(p) && part_levels(p) == 1).unwrap();
    assert_eq!((fits(&prj, ids[3], pe).is_ok(), fits(&prj, ids[2], pe).is_ok()), (true, false));
    assert_eq!((fits(&prj, ids[3], &real("GEN.TB-2.5")).is_ok(), fits(&prj, ids[2], &real("GEN.TB-2.5")).is_ok()), (false, true));
    // A terminal inside an area begins one at itself; a strip without main terminals has none.
    assert_eq!(keys(&area_from(&prj, "-X1", ids[1]).unwrap().terminals), ["2"]);
    prj.strips.entry("-X1".into()).or_default().no_main_terminals = true;
    assert!(area_from(&prj, "-X1", ids[0]).is_err());
}

#[test]
fn the_terminals_of_an_area_take_the_points_of_their_templates_and_no_other_does() {
    use openecraft_core::strips::area_parts::take_points;
    let (mut prj, ids) = demo();
    prj.parts.push(terminal_part("PAIR", &["11 12", "21 22"]));
    prj.parts.push(terminal_part("LONG", &["a b c"]));
    set_part(&mut prj, "-X1", ids[1], "PAIR").unwrap();
    let before = pins(&prj);
    let had = take_points(&mut prj, "-X1", ids[1]).unwrap();
    assert_eq!(had, [(ids[1], before[1].clone()), (ids[2], before[2].clone())]);
    let after = pins(&prj);
    assert_eq!((&after[1], &after[2]), (&vec!["11".to_string(), "12".into()], &vec!["21".to_string(), "22".into()]));
    // Before the area, and beyond the last template.
    assert_eq!((&after[0], &after[3]), (&before[0], &before[3]));
    assert!(take_points(&mut prj, "-X1", ids[1]).unwrap().is_empty());
    // Another number of points than drawn: the terminal keeps its own.
    set_part(&mut prj, "-X1", ids[0], "LONG").unwrap();
    assert!(take_points(&mut prj, "-X1", ids[0]).unwrap().is_empty());
}

/// Roadmap F08.9: the points of the template go to the terminal and its pieces in turn.
#[test]
fn a_terminal_in_pieces_takes_the_points_piece_by_piece() {
    use openecraft_core::strips::area_parts::{area_from, take_points, wanted};
    let (mut prj, ids) = demo();
    prj.parts.push(terminal_part("FOUR", &["1 2 3 4"]));
    let t = all_terminals(&prj, "-X1")[2].clone();
    let mut piece = symbol_of(&prj, &t).clone();
    (piece.id, piece.function, piece.piece) = (9_000_001, t.id, true);
    prj.pages[t.page].symbols.push(piece);
    set_main(&mut prj, "-X1", &[ids[3]], true).unwrap();
    set_part(&mut prj, "-X1", ids[2], "FOUR").unwrap();
    assert!(wanted(&prj, &area_from(&prj, "-X1", ids[2]).unwrap()).fits(&terminal_part("SHORT", &["1 2"])).is_err());
    assert_eq!(take_points(&mut prj, "-X1", ids[2]).unwrap().len(), 2);
    let of = |id: u64| prj.pages[t.page].symbols.iter().find(|s| s.id == id).unwrap().pins.clone();
    assert_eq!((of(t.id), of(9_000_001)), (vec!["1".to_string(), "2".into()], vec!["3".to_string(), "4".into()]));
}

#[test]
fn another_terminal_takes_the_place_of_the_main_terminal_of_its_area() {
    let (mut prj, ids) = demo();
    prj.parts.push(terminal_part("PAIR", &["11 12", "21 22"]));
    set_part(&mut prj, "-X1", ids[1], "PAIR").unwrap();
    set_main(&mut prj, "-X1", &[ids[3]], true).unwrap();
    let nets = openecraft_core::netlist::Netlist::build(&prj, true).pin_net.len();
    assign_main(&mut prj, "-X1", ids[2]).unwrap();
    // The same terminals, the same part, the borders where they were.
    let list = areas(&prj, "-X1");
    let shown: Vec<_> = list.iter().map(|a| (a.main, a.part.as_str(), keys(&a.terminals))).collect();
    assert_eq!(shown, [(None, "", vec!["1"]), (Some(ids[2]), "PAIR", vec!["3", "2"]), (Some(ids[3]), "", vec!["PE"])]);
    assert_eq!(openecraft_core::netlist::Netlist::build(&prj, true).pin_net.len(), nets);
    // The main terminal itself: nothing to do.
    let same = prj.clone();
    assign_main(&mut prj, "-X1", ids[2]).unwrap();
    assert!(prj == same);
    // No area has the first terminal; a strip without main terminals has no areas.
    assert!(assign_main(&mut prj, "-X1", ids[0]).is_err() && assign_main(&mut prj, "-X1", 999_999).is_err());
    assert!(prj == same);
    prj.strips.entry("-X1".into()).or_default().no_main_terminals = true;
    assert!(assign_main(&mut prj, "-X1", ids[1]).is_err());
}

/// The main terminal does not go from one level of a block to another.
#[test]
fn an_upper_level_does_not_become_the_main_terminal() {
    let (mut prj, ids) = demo();
    openecraft_core::terminal_join::join(&mut prj, "-X1", &[ids[0], ids[1]], None, false).unwrap();
    let first = all_terminals(&prj, "-X1")[0].id;
    set_main(&mut prj, "-X1", &[first], true).unwrap();
    let before = prj.clone();
    let upper = if first == ids[0] { ids[1] } else { ids[0] };
    assert!(assign_main(&mut prj, "-X1", upper).is_err());
    assert!(prj == before);
}
