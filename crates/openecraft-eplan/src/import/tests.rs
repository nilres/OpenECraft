use super::terminals::in_order;
use super::*;
use crate::eod::{Kind, Prop, Record, Table, Value};
use crate::project::{Cable, CableData, Connection, PartRef, Point, SymbolRef, Terminal};

fn terminal(tag: &str, name: &str) -> Function {
    Function {
        class: 17,
        readable: true,
        main: true,
        tag: tag.into(),
        definition: (Some(100), Some(1), Some(1)),
        pins: vec!["1".into(), "2".into()],
        terminal: Terminal { name: name.into(), ..Default::default() },
        page: Some(1),
        pos: Some((10.0, 200.0)),
        ..Default::default()
    }
}

fn device(tag: &str, pins: &[&str]) -> Function {
    Function { class: 17, readable: true, main: true, tag: tag.into(), pins: pins.iter().map(|p| p.to_string()).collect(), page: Some(1), pos: Some((50.0, 100.0)), ..Default::default() }
}

fn end(kind: EndKind, id: u32, pin: i64) -> Option<End> {
    Some(End { kind, id, pin })
}

fn wire(a: (u32, i64), b: (u32, i64)) -> Connection {
    Connection { readable: true, page: Some(1), ends: [end(EndKind::Function, a.0, a.1), end(EndKind::Function, b.0, b.1)], ..Default::default() }
}

fn pages(plants: &[&str]) -> crate::project::Objects<Page> {
    plants.iter().enumerate().map(|(i, p)| (i as u32 + 1, Page { plant: p.to_string(), number: (i + 1).to_string(), scale: 1.0, ..Default::default() })).collect()
}

fn imported(project: &Project) -> Source {
    let files = Files::default();
    let (definitions, libraries) = (Definitions::read(&files, ""), Libraries::read(&files, ""));
    let graphics = Graphics::read(&files, "", Some(&libraries), None, "");
    let mut import = Import::new(project, &definitions, &libraries, &graphics, BTreeMap::new());
    import.run();
    import.finish()
}

#[test]
fn numbers_in_names_are_sorted_by_value() {
    let mut names = ["X10", "x9", "10", "9", "PE", "09a"];
    names.sort_by_cached_key(|n| natural(n));
    assert_eq!(names, ["9", "09a", "10", "PE", "x9", "X10"]);
}

#[test]
fn terminals_with_a_jumper_and_a_cable_to_a_device() {
    let project = Project {
        pages: pages(&[""]),
        functions: [
            (1, terminal("-X1", "1")),
            (2, terminal("-X1", "2")),
            (3, device("-M1", &["U", "", ""])),
            (4, Function { class: 59, readable: true, cable: CableData { color: "BK".into(), conductor_section: "1,5".into(), ..Default::default() }, ..Default::default() }),
        ].into_iter().collect(),
        connections: [
            (7, Connection { definition: (Some(4), Some(1), Some(5)), ..wire((1, 1), (2, 1)) }),
            (8, Connection { conductor: Some(4), potential: "L1".into(), ..wire((1, 0), (3, 0)) }),
        ].into_iter().collect(),
        cables: vec![Cable { tag: "-W1".into(), section: "1,5".into(), unit: "2".into(), conductors: "3".into(), conductor_ids: vec![4], readable: true, ..Default::default() }],
        ..Default::default()
    };
    let out = imported(&project);
    assert_eq!((out.strips["-X1"].terminals.clone(), out.strips["-X1"].jumpers.clone()), (vec!["1".to_string(), "2".into()], vec![vec!["1".to_string(), "2".into()]]));
    let c = &out.connections[1];
    assert_eq!((c.cable.as_str(), c.core.as_str(), c.color.as_str(), c.cross_section.as_str()), ("-W1", "BK", "BK", "1,5"));
    assert_eq!(out.cables["-W1"].cross_section, "1,5 sqmm");
    // A terminal is one potential: the jumper has that of the wire too.
    assert_eq!(out.connections[0].potential, "L1");
    // Points without a name get none that looks like one of the source where it would not be clear.
    let motor = out.pages[0].placements.iter().find(|q| q.tag == "-M1").unwrap();
    assert_eq!((motor.pin_names.clone(), motor.at), (vec!["U".to_string(), "2".into(), "3".into()], (50.0, 197.0)));
    assert!(out.losses.iter().any(|l| l.text.starts_with("conductor a cable has") && l.count == 2));
}

/// The net list joins the terminals of a jumper by their names: L and N must not meet at a number the source has twice.
#[test]
fn a_jumper_at_a_number_of_two_terminals_joins_no_other_net() {
    let at = |name: &str, x: f64| Function { pos: Some((x, 200.0)), ..terminal("-X1", name) };
    let load = |tag: &str, x: f64| Function { pos: Some((x, 100.0)), pins: vec!["1".into()], ..device(tag, &["1"]) };
    let jumper = |a, b| Connection { definition: (Some(4), Some(1), Some(5)), ..wire((a, 1), (b, 1)) };
    let project = Project {
        pages: pages(&[""]),
        functions: [(1, at("3", 20.0)), (2, at("4", 60.0)), (3, at("4", 100.0)), (4, at("5", 140.0)), (5, load("-E1", 60.0)), (6, load("-E2", 100.0))].into_iter().collect(),
        connections: [(7, jumper(1, 2)), (8, jumper(3, 4)), (9, wire((2, 0), (5, 0))), (10, wire((3, 0), (6, 0)))].into_iter().collect(),
        ..Default::default()
    };
    let (out, left_out) = openecraft_import::output::project(&imported(&project)).unwrap();
    assert_eq!(left_out.get("jumper left out"), Some(&2));
    let nets = openecraft_core::netlist::Netlist::build(&out, true);
    let of = |tag: &str| nets.nets.iter().position(|n| n.pins.iter().any(|q| out.pages[q.page].symbols[q.sym].tag == tag)).unwrap();
    assert_ne!(of("-E1"), of("-E2"));
}

#[test]
fn data_of_the_project() {
    let mut project = Project { pages: pages(&[""]), functions: [(1, Function { definition: (Some(301), None, None), text: "Inputs".into(), ..device("-K1", &["1"]) })].into_iter().collect(), ..Default::default() };
    for (id, value) in [("10011", "Press\nLine 2"), ("10015", "Maker"), ("10042", "about 2020"), ("10185", "secret"), ("10022", "somebody"), ("10900", "kept")] {
        project.info.insert(id.into(), value.into());
    }
    for (id, description, rank) in [("S1", "Cabinet", 2.0), ("F1", "Field", 1.0), ("X", "", 0.0)] {
        project.structures.insert((1200, id.into()), crate::project::Structure { rank: Some(rank), description: description.into() });
    }
    let files = Files::default();
    let (definitions, libraries) = (Definitions::read(&files, ""), Libraries::read(&files, ""));
    let graphics = Graphics::read(&files, "", Some(&libraries), None, "");
    let settings = [("Format.SeparatorForPage", "|"), ("Function.ShowFullStructure", "1")].map(|(k, v)| (format!("EsCrossReference.{k}"), v.to_string()));
    let mut import = Import::new(&project, &definitions, &libraries, &graphics, settings.into_iter().collect());
    import.run();
    let source = import.finish();
    let mut keys: Vec<&str> = source.info.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["eplan.10011", "eplan.10015", "eplan.10042", "eplan.10900", "project.company", "project.description"]);
    assert_eq!(source.structures.iter().map(|s| (s.aspect.as_str(), s.identifier.as_str())).collect::<Vec<_>>(), [("Location", "F1"), ("Location", "S1")]);
    let (out, _) = openecraft_import::output::project(&source).unwrap();
    assert_eq!((out.xref.prefix.as_str(), out.xref.separator.as_str(), out.xref.structure), ("|", ".", openecraft_core::model::XrefStructure::Always));
    assert_eq!(out.plc_cards.values().next().unwrap().description, "Inputs");
}

#[test]
fn one_terminal_number_twice_is_joined_by_symbol() {
    let project = Project {
        pages: pages(&[""]),
        functions: [(1, terminal("-X1", "1")), (2, terminal("-X1", "1"))].into_iter().collect(),
        connections: [(7, Connection { definition: (Some(4), Some(1), Some(5)), ..wire((1, 1), (2, 1)) })].into_iter().collect(),
        ..Default::default()
    };
    let strip = &imported(&project).strips["-X1"];
    assert_eq!((strip.jumpers.len(), strip.jumper_symbols.clone()), (0, vec![vec!["F1".to_string(), "F2".into()]]));
}

#[test]
fn interruptions_of_two_plants_are_one_net_only_with_a_connection() {
    let point = |page| Point { readable: true, name: "L1".into(), tag: "L1".into(), page: Some(page), pos: Some((0.0, 0.0)), ..Default::default() };
    let mut project = Project { pages: pages(&["A", "B"]), interruptions: [(1, point(1)), (2, point(2))].into_iter().collect(), ..Default::default() };
    let labels = |s: &Source| s.pages.iter().flat_map(|p| &p.placements).map(|q| q.label.clone()).collect::<Vec<_>>();
    let apart = imported(&project);
    assert_eq!((labels(&apart), apart.same_net.len()), (vec!["=AL1".to_string(), "=BL1".into()], 0));
    project.connections = [(5, Connection { readable: true, ends: [end(EndKind::Interruption, 1, 0), end(EndKind::Interruption, 2, 0)], ..Default::default() })].into_iter().collect();
    let joined = imported(&project);
    assert_eq!((labels(&joined), joined.same_net.len()), (vec!["L1".to_string(), "L1".into()], 1));
}

#[test]
fn bundles_go_on_with_the_same_conductor_only() {
    let piece = |f: u32, conductor| Connection { readable: true, ends: [end(EndKind::Function, f, 0), end(EndKind::Other(130), 90, 0)], conductor, ..Default::default() };
    let project = Project {
        pages: pages(&[""]),
        functions: (1..5).map(|i| (i, device(&format!("-K{i}"), &["1"]))).collect(),
        connections: [(11, piece(1, Some(70))), (12, piece(2, Some(70))), (13, piece(3, Some(71))), (14, piece(4, None))].into_iter().collect(),
        ..Default::default()
    };
    let out = imported(&project);
    let nets: Vec<_> = out.connections.iter().map(|c| (c.a.0.as_str(), c.b.0.as_str(), c.draw)).collect();
    assert_eq!(nets, [("F1", "F2", false)]);
    assert_eq!(out.losses.iter().find(|l| l.text.contains("bundle")).map(|l| l.count), Some(2));
}

#[test]
fn an_order_that_can_be_read_in_two_ways_is_not_taken() {
    let place = |position, order| Function { terminal: Terminal { position, order, ..Default::default() }, ..Default::default() };
    let sorted = |t: &[(&'static str, Function)]| {
        let terminals = t.iter().map(|(n, f)| (*n, vec![f])).collect();
        in_order(&terminals)
    };
    assert_eq!(sorted(&[("1", place(None, None)), ("2", place(None, None)), ("PE", place(None, Some(1)))]), (vec!["1", "PE", "2"], true));
    assert_eq!(sorted(&[("5", place(None, None)), ("7", place(None, Some(3)))]), (vec!["5", "7"], false));
}

fn part_ref(function: u32, number: &str) -> PartRef {
    PartRef { readable: true, function: Some(function), number: number.into(), ..Default::default() }
}

fn with_part(f: Function, number: &str, pieces: u32) -> Function {
    Function { part_numbers: vec![number.into()], parts: vec![(number.into(), pieces, Default::default())], ..f }
}

#[test]
fn a_part_is_counted_for_each_main_function_and_terminal() {
    let auxiliary = Function { main: false, ..device("-K1", &["13", "14"]) };
    let additional = |f: Function| Function { terminal: Terminal { additional: Some(true), ..f.terminal.clone() }, ..f };
    let project = Project {
        pages: pages(&[""]),
        functions: [
            (1, with_part(device("-K1", &["A1", "A2"]), "R", 2)),
            (2, with_part(auxiliary, "R", 1)),
            (3, with_part(terminal("-X1", "1"), "T", 1)),
            (4, with_part(terminal("-X1", "2"), "T", 1)),
            (5, with_part(additional(terminal("-X1", "2")), "T", 1)),
            (6, with_part(device("", &[]), "L", 3)),
        ].into_iter().collect(),
        part_refs: vec![part_ref(1, "R"), part_ref(2, "R"), part_ref(3, "T"), part_ref(4, "T"), part_ref(5, "T"), part_ref(6, "L")],
        ..Default::default()
    };
    let out = imported(&project);
    assert_eq!((out.devices["-K1"].parts.clone(), out.devices["-K1"].totals.len()), (vec![("R".to_string(), json!(2))], 0));
    assert_eq!((out.devices["-X1"].parts.clone(), out.devices["-X1"].totals.clone()), (vec![("T".to_string(), json!(2))], vec!["T".to_string()]));
    assert_eq!(out.loose_parts, [("L".to_string(), json!(3), "Function 6".to_string())]);
}

#[test]
fn a_part_in_the_3d_layout_is_that_of_the_device_in_the_plan() {
    let placed = |tag: &str| with_part(Function { only_3d: true, page: None, pos: None, ..device(tag, &[]) }, "R", 1);
    let project = |plan: &[&str]| Project {
        pages: pages(&[""]),
        functions: plan.iter().map(|t| with_part(device(t, &["1"]), "R", 1)).chain([placed("+S-K1"), placed("+S-U1")]).zip(1..).map(|(f, i)| (i, f)).collect(),
        part_refs: (1..plan.len() as u32 + 3).map(|i| part_ref(i, "R")).collect(),
        ..Default::default()
    };
    let one = imported(&project(&["=A+S-K1"]));
    assert_eq!(one.devices.keys().collect::<Vec<_>>(), ["+S-U1", "=A+S-K1"]);
    assert_eq!(one.devices["=A+S-K1"].parts, [("R".to_string(), json!(1))]);
    let several = imported(&project(&["=A+S-K1", "=B+S-K1"]));
    assert!(!several.devices.contains_key("+S-K1") && several.losses.iter().any(|l| l.text.contains("3D layout that belongs to several")));
}

#[test]
fn an_overview_shows_the_function_unless_it_has_connections() {
    let channel = |page, symbol| Function { page: Some(page), symbol: SymbolRef { symbol: Some(symbol), ..Default::default() }, ..device("-A1", &["1"]) };
    let mut project = Project { pages: pages(&["", ""]), functions: [(1, channel(1, 1)), (2, channel(2, 1)), (3, device("-X", &["1"]))].into_iter().collect(), ..Default::default() };
    project.pages = project.pages.iter().map(|(id, p)| (id, Page { kind: (id == 2).then_some(3), ..p.clone() })).collect();
    let shows = |p: &Project| imported(p).pages[1].placements[0].shows.clone();
    assert_eq!(shows(&project), "F1");
    project.connections = [(9, wire((2, 0), (3, 0)))].into_iter().collect();
    assert_eq!(shows(&project), "");
}

/// A property of an object, of which only the value is read.
fn prop(id: u16, value: Value) -> Prop {
    Prop { id, kind: Kind::U8, value }
}

fn shown(number: i64, property: i64, below: Option<u32>, at: (f64, f64)) -> Prop {
    let mut o = vec![prop(0xEA64, Value::Int(number)), prop(0xED63, Value::Int(property)), prop(0xEC55, Value::Point(at.0, at.1))];
    o.extend(below.map(|n| prop(0xEC56, Value::RefWith(17, 1, n))));
    o.push(prop(0xEC59, Value::Object(54, vec![prop(0xEE21, Value::Float(2.0)), prop(0xEE26, Value::Int(7))])));
    prop(0xEA65, Value::Object(53, o))
}

#[test]
fn texts_stand_below_each_other_by_the_lines_shown() {
    let props = vec![
        prop(TEXTS, Value::List(vec![(20011, 0, "two\nlines".into()), (20024, 0, "de_DE@Pumpe;en_US@Pump;".into())])),
        shown(1, 20012, None, (1.0, 2.0)),
        shown(2, 20011, Some(1), (0.0, 0.0)),
        shown(3, 20024, Some(2), (0.0, 0.0)),
    ];
    let mut table = Table::default();
    table.add(Record { id: 1, class: 17, props: Some(props) });
    let project = Project { language: Some("de_DE".into()), pages: pages(&[""]), functions: [(1, device("-M1", &["1"]))].into_iter().collect(), tables: [("Function", table)].into(), ..Default::default() };
    let out = imported(&project);
    let texts: Vec<_> = out.pages[0].texts.iter().map(|t| (t.text.as_str(), t.at)).collect();
    // The first one is empty and has no line, the second one takes its place with two lines above the point.
    let bottom = 297.0 - 102.0 + 1.5 * 2.0;
    assert_eq!(texts, [("Pumpe", (51.0, r2(bottom - 1.5 * 2.0 * (1.0 - 2049.0 / 2472.0))))]);
}

#[test]
fn a_tag_and_a_cross_reference_have_a_line_only_where_the_sheet_shows_them() {
    let mut table = Table::default();
    let texts = || vec![prop(TEXTS, Value::List(vec![(20024, 0, "Pump".into())])), shown(1, 20010, None, (0.0, 0.0)), shown(2, 20300, Some(1), (0.0, 0.0)), shown(3, 20024, Some(2), (0.0, 0.0))];
    (2..=4).for_each(|id| table.add(Record { id, class: 17, props: Some(texts()) }));
    let main = Function { definition: (Some(1303), None, None), frame: Some([0.0, 0.0, 40.0, 40.0]), ..device("-A1", &[]) };
    let other = |page: u32, x: f64| Function { main: false, page: Some(page), pos: Some((x, 120.0)), ..device("-A1", &["1"]) };
    let functions = [(1, main), (2, other(1, 60.0)), (3, other(1, 200.0)), (4, other(2, 200.0))];
    let project = Project { pages: pages(&["", ""]), functions: functions.into_iter().collect(), tables: [("Function", table)].into(), ..Default::default() };
    let out = imported(&project);
    let at = |page: usize, x: f64| out.pages[page].texts.iter().find(|t| t.text == "Pump" && t.at.0 == x).unwrap().at.1;
    let (in_box, on_sheet, elsewhere) = (at(0, 60.0), at(0, 200.0), at(1, 200.0));
    // One line is 1.5 times as high as the text. In the box the tag is that of the box, on another sheet the reference is added.
    assert!((on_sheet - in_box - 3.0).abs() < 0.02 && (elsewhere - on_sheet - 3.0).abs() < 0.02, "{in_box} {on_sheet} {elsewhere}");
}

#[test]
fn a_page_with_a_scale_shows_texts_smaller_but_a_layout_only_nearer() {
    let text = |scale: f64, kind: Option<i64>| {
        let mut table = Table::default();
        table.add(Record { id: 1, class: 17, props: Some(vec![prop(TEXTS, Value::List(vec![(20024, 0, "Pump".into())])), shown(1, 20024, None, (30.0, 0.0))]) });
        let page = Page { number: "1".into(), scale, kind, ..Default::default() };
        let project = Project { pages: [(1, page)].into_iter().collect(), functions: [(1, device("-M1", &["1"]))].into_iter().collect(), tables: [("Function", table)].into(), ..Default::default() };
        let text = imported(&project).pages[0].texts[0].clone();
        (text.at.0, text.size)
    };
    let full = text(1.0, None);
    assert_eq!(full.0, 80.0);
    let smaller = text(1.5, Some(3));
    assert!(smaller.0 == 70.0 && (smaller.1 * 1.5 - full.1).abs() < 0.02, "{smaller:?}");
    // On the layout of a panel the distance is one of the panel, the height one on paper.
    assert_eq!(text(1.5, Some(LAYOUT)), (70.0, full.1));
}

#[test]
fn boxes_for_missing_symbols_do_not_touch_others() {
    // Without a symbol the terminal is a box with all four points; the next box has to keep off them.
    let project = Project {
        pages: pages(&[""]),
        functions: [(1, Function { pins: vec![String::new(); 4], ..terminal("-X1", "1") }), (2, Function { pos: Some((14.0, 200.0)), ..device("-K1", &["1"]) }), (3, device("-K2", &["1"]))].into_iter().collect(),
        connections: [(7, wire((1, 0), (3, 0)))].into_iter().collect(),
        ..Default::default()
    };
    let source = imported(&project);
    assert!(source.pages[0].placements.iter().all(|q| q.movable));
    let (out, _) = openecraft_import::output::project(&source).unwrap();
    assert_eq!(openecraft_core::netlist::Netlist::build(&out, true).nets.iter().filter(|n| n.pins.iter().any(|p| p.sym == 0) && n.pins.iter().any(|p| p.sym == 1)).count(), 0);
}
