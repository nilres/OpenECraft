use super::source;
use openecraft_core::model::{Project, SymbolInst};
use openecraft_import::model::{Function, Source};

const FONT: &str = "(effects (font (size 1.27 1.27)))";

/// Resistors with the pins 1 and 2 at 0 and 10 mm, two gates with the supply pins of all units, a ground and an amplifier
/// whose supply pin is hidden.
const LIBRARY: &str = r#"(lib_symbols
  (symbol "D:R" (symbol "R_0_1" (rectangle (start 2 -1) (end 8 1) (fill (type none))))
    (symbol "R_1_1" (pin passive line (at 0 0 0) (length 2) (name "~") (number "1")) (pin passive line (at 10 0 180) (length 2) (name "~") (number "2"))))
  (symbol "D:G" (symbol "G_0_0" (pin power_in line (at 0 5 270) (length 2) (name "V+") (number "8")))
    (symbol "G_1_1" (pin input line (at 0 0 0) (length 2) (name "A") (number "1"))) (symbol "G_2_1" (pin input line (at 0 0 0) (length 2) (name "B") (number "2"))))
  (symbol "D:H" (symbol "H_1_1" (pin input line (at 0 0 0) (length 2) (name "IN") (number "1")) (pin power_in line (at 5 0 0) (length 0) hide (name "GND") (number "4"))))
  (symbol "P:GND" (power) (symbol "GND_1_1" (pin power_in line (at 0 0 270) (length 0) (name "GND") (number "1")))))"#;

fn sheet(content: &str) -> String {
    format!("(kicad_sch (version 20231120) (uuid \"root\") (paper \"A4\") {LIBRARY} {content})")
}

/// A symbol whose reference holds for every sheet.
fn part(lib: &str, reference: &str, unit: u32, x: f64, y: f64) -> String {
    format!("(symbol (lib_id \"{lib}\") (at {x} {y} 0) (unit {unit}) (uuid \"{reference}-{unit}\") (property \"Reference\" \"{reference}\" (at {x} {y} 0) {FONT}) (property \"Value\" \"{}\" (at {x} {y} 0) {FONT}))", if lib == "P:GND" { "GND" } else { "10k" })
}

fn wire(a: (f64, f64), b: (f64, f64)) -> String {
    format!("(wire (pts (xy {} {}) (xy {} {})))", a.0, a.1, b.0, b.1)
}

fn label(kind: &str, name: &str, x: f64, y: f64) -> String {
    format!("({kind} \"{name}\" (at {x} {y} 0) (effects (font (size 1.27 1.27)) (justify left bottom)))")
}

fn below(name: &str, file: &str, pins: &str) -> String {
    format!("(sheet (at 100 100) (size 20 20) (uuid \"{name}\") (property \"Sheetname\" \"{name}\") (property \"Sheetfile\" \"{file}\") {pins})")
}

fn read(files: &[(&str, String)]) -> Source {
    source(&files.iter().map(|(n, t)| (n.to_string(), t.clone())).collect::<Vec<_>>(), None, "test").unwrap()
}

fn one(content: &str) -> Source {
    read(&[("a.kicad_sch", sheet(content))])
}

fn project(s: &Source) -> Project {
    openecraft_import::output::project(s).unwrap().0
}

/// The nets of the project with more than one pin of a device.
fn nets(s: &Source) -> Vec<Vec<String>> {
    let project = project(s);
    let list = openecraft_core::netlist::Netlist::build(&project, true);
    let mut out: Vec<Vec<String>> = list.nets.iter().map(|n| {
        let mut pins: Vec<String> = n.pins.iter().map(|p| (&project.pages[p.page].symbols[p.sym], p.pin)).filter(|(s, _)| !s.tag.is_empty()).map(|(s, i)| format!("{}:{}", s.tag, s.pins[i])).collect();
        pins.sort();
        pins.dedup();
        pins
    }).filter(|n| n.len() > 1).collect();
    out.sort();
    out
}

fn interruptions(p: &Project) -> Vec<&SymbolInst> {
    p.pages.iter().flat_map(|q| &q.symbols).filter(|s| s.values.get("function.xref_display").is_some()).collect()
}

fn found(s: &Source, text: &str) -> bool {
    s.losses.iter().any(|l| l.text.contains(text))
}

#[test]
fn wires_join_at_ends_and_junctions_only() {
    let parts = [part("D:R", "R1", 1, 20.0, 20.0), part("D:R", "R2", 1, 50.0, 20.0), part("D:R", "R3", 1, 40.0, 40.0)].concat();
    let cross = [wire((30.0, 20.0), (50.0, 20.0)), wire((40.0, 10.0), (40.0, 40.0))].concat();
    assert_eq!(nets(&one(&(parts.clone() + &cross))), [["-R1:2", "-R2:1"]]);
    assert_eq!(nets(&one(&(parts + &cross + "(junction (at 40 20))"))), [["-R1:2", "-R2:1", "-R3:1"]]);
}

#[test]
fn a_wire_joins_the_pins_it_passes_and_the_wires_that_end_on_it() {
    let s = one(&[part("D:R", "R1", 1, 20.0, 20.0), part("D:R", "R2", 1, 40.0, 20.0), part("D:R", "R3", 1, 35.0, 40.0), wire((30.0, 20.0), (60.0, 20.0)), wire((35.0, 20.0), (35.0, 40.0))].concat());
    assert_eq!(nets(&s), [["-R1:2", "-R2:1", "-R2:2", "-R3:1"]]);
}

#[test]
fn a_local_label_holds_on_its_sheet_and_is_shown_as_written() {
    let inner = |r: &str| sheet(&[part("D:R", r, 1, 20.0, 20.0), part("D:R", &format!("{r}0"), 1, 20.0, 40.0), label("label", "RUN", 20.0, 20.0), label("label", "RUN", 20.0, 40.0)].concat());
    let s = read(&[("a.kicad_sch", sheet(&(below("one", "b.kicad_sch", "") + &below("two", "c.kicad_sch", "")))), ("b.kicad_sch", inner("R1")), ("c.kicad_sch", inner("R2"))]);
    assert_eq!(nets(&s), [["-R10:1", "-R1:1"], ["-R20:1", "-R2:1"]]);
    let p = project(&s);
    let shown = interruptions(&p);
    assert_eq!(shown.len(), 4);
    assert!(shown.iter().all(|i| i.label == "RUN"));
    assert_eq!(shown[0].values.connection_scope(), "/one/RUN");
    // It stands above its wire.
    assert!(shown[0].label_place.unwrap().offset.y < 0.0);
}

#[test]
fn the_pin_of_a_sheet_leads_to_its_hierarchical_label() {
    let pin = format!("(pin \"IN\" input (at 100 105 180) {FONT})");
    let s = read(&[
        ("a.kicad_sch", sheet(&[part("D:R", "R1", 1, 80.0, 105.0), wire((90.0, 105.0), (100.0, 105.0)), below("one", "b.kicad_sch", &pin)].concat())),
        ("b.kicad_sch", sheet(&(part("D:R", "R2", 1, 20.0, 20.0) + &label("hierarchical_label", "IN", 20.0, 20.0)))),
    ]);
    assert_eq!(nets(&s), [["-R1:2", "-R2:1"]]);
}

#[test]
fn power_symbols_and_hidden_supply_pins_join_by_their_name() {
    let s = one(&[part("D:R", "R1", 1, 20.0, 20.0), part("P:GND", "#PWR1", 1, 20.0, 20.0), part("D:R", "R2", 1, 20.0, 40.0), label("global_label", "GND", 20.0, 40.0), part("D:H", "U1", 1, 60.0, 60.0)].concat());
    assert_eq!(nets(&s), [["-R1:1", "-R2:1", "-U1:4"]]);
    assert!(found(&s, "hidden supply pin at the net of its name"));
}

#[test]
fn a_bus_joins_its_members_but_no_pin_at_its_name() {
    let bus = "(bus (pts (xy 60 60) (xy 90 60)))";
    let parts = [part("D:R", "R1", 1, 20.0, 20.0), part("D:R", "R2", 1, 20.0, 40.0), part("D:R", "R3", 1, 60.0, 60.0)].concat();
    let s = one(&[&parts, bus, &label("label", "A[0..1]", 60.0, 60.0), &label("label", "B[0..1]", 90.0, 60.0), &label("label", "A1", 20.0, 20.0), &label("label", "B1", 20.0, 40.0)].concat());
    assert_eq!(nets(&s), [["-R1:1", "-R2:1"]]);
    // `A1` and `B1` are one net although no name joins them: both show the name of the net.
    assert!(found(&s, "labels of one net shown with its name"));
    assert_eq!(interruptions(&project(&s)).iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["/A1", "/A1"]);
}

#[test]
fn a_supply_pin_of_all_units_is_one_connection_point() {
    // The pin is drawn 5 mm above each unit; only that of the second one is wired.
    let s = one(&[part("D:G", "U1", 1, 20.0, 20.0), part("D:G", "U1", 2, 60.0, 20.0), part("D:R", "R1", 1, 60.0, 15.0)].concat());
    assert_eq!(nets(&s), [["-R1:1", "-U1:8"]]);
    let units: Vec<_> = s.pages[0].placements.iter().filter(|p| p.tag == "-U1").collect();
    assert_eq!(units.iter().map(|u| (u.main, u.pin_names.len())).collect::<Vec<_>>(), [(Some(true), 1), (Some(false), 2)]);
    assert_eq!(s.definitions[&units[1].definition].function, Function::Auxiliary);
}

#[test]
fn what_is_missing_is_reported() {
    let s = one(&(part("D:X", "R1", 1, 20.0, 20.0) + &part("D:R", "R?", 1, 20.0, 40.0) + &below("one", "gone.kicad_sch", "")));
    for text in ["drawing is not in the file", "was not annotated", "file was not given"] {
        assert!(found(&s, text), "{text}");
    }
    let own = read(&[("a.kicad_sch", sheet(&below("again", "b.kicad_sch", ""))), ("b.kicad_sch", sheet(&below("self", "b.kicad_sch", "")))]);
    assert!(found(&own, "contains itself"));
    assert!(source(&[("a.kicad_sch".into(), "(kicad_sch (symbol".into())], None, "test").is_err());
}

#[test]
fn a_label_is_at_a_global_net_of_its_name_on_its_own_sheet_only() {
    let sub = sheet(&(part("D:R", "R2", 1, 50.0, 50.0) + &label("label", "5V", 50.0, 50.0)));
    let top = sheet(&(part("D:R", "R1", 1, 50.0, 50.0) + &label("global_label", "5V", 50.0, 50.0) + &part("D:R", "R3", 1, 50.0, 70.0) + &label("label", "5V", 50.0, 70.0) + &below("S", "s.kicad_sch", "")));
    assert_eq!(nets(&read(&[("a.kicad_sch", top), ("s.kicad_sch", sub)])), [["-R1:1", "-R3:1"]]);
}

#[test]
fn the_same_bus_may_count_down() {
    let bus = "(bus (pts (xy 20 20) (xy 20 80)))";
    let pin = |name: &str, y: f64| format!("(pin \"{name}\" input (at 20 {y} 0) (uuid \"{name}\"))");
    let top = sheet(&(bus.to_owned() + &below("A", "s.kicad_sch", &pin("B[0..3]", 20.0)) + &below("C", "t.kicad_sch", &pin("D[2..0]", 80.0))));
    let sub = |r: &str, bus_name: &str, line: &str| sheet(&(part("D:R", r, 1, 50.0, 50.0) + &label("label", line, 50.0, 50.0) + "(bus (pts (xy 5 5) (xy 5 9)))" + &label("hierarchical_label", bus_name, 5.0, 5.0)));
    assert_eq!(nets(&read(&[("a.kicad_sch", top), ("s.kicad_sch", sub("R1", "B[0..3]", "B1")), ("t.kicad_sch", sub("R2", "D[2..0]", "D1"))])), [["-R1:1", "-R2:1"]]);
}

#[test]
fn pins_that_are_one_inside_the_symbol_are_one_net() {
    let library = r#"(symbol "D:J" (jumper_pin_groups ("1" "3")) (symbol "J_1_1" (pin input line (at 0 0 0) (length 2) (name "") (number "1")) (pin input line (at 0 10 0) (length 2) (name "") (number "2")) (pin input line (at 0 20 0) (length 2) (name "") (number "3"))))"#;
    let plan = sheet(&(part("D:J", "U1", 1, 100.0, 100.0) + &part("D:R", "R1", 1, 100.0, 100.0) + &part("D:R", "R2", 1, 100.0, 80.0))).replacen("(lib_symbols", &format!("(lib_symbols {library}"), 1);
    assert_eq!(nets(&read(&[("a.kicad_sch", plan)])), [["-R1:1", "-R2:1", "-U1:1", "-U1:3"]]);
}

#[test]
fn a_line_that_passes_a_pin_without_a_connection_inside_does_not_join_it() {
    let library = r#"(symbol "D:N" (symbol "N_1_1" (pin no_connect line (at 0 0 0) (length 2) (name "NC") (number "1")) (pin input line (at 0 10 0) (length 2) (name "") (number "2"))))"#;
    let plan = sheet(&(part("D:N", "U1", 1, 100.0, 100.0) + &part("D:R", "R1", 1, 100.0, 110.0) + &part("D:R", "R2", 1, 100.0, 90.0) + &wire((100.0, 110.0), (100.0, 90.0)))).replacen("(lib_symbols", &format!("(lib_symbols {library}"), 1);
    let read = read(&[("a.kicad_sch", plan)]);
    assert_eq!(nets(&read), [["-R1:1", "-R2:1", "-U1:2"]]);
    assert!(read.losses.iter().any(|l| l.text.starts_with("pin without a connection inside") && l.place == "-U1:1"));
}

#[test]
fn a_power_symbol_of_version_6_is_at_the_net_of_its_hidden_pin() {
    let symbol = |at: f64, value: &str| format!("(symbol (lib_id \"P:OLD\") (at 50 {at} 0) (unit 1) (uuid \"o{at}\") (property \"Reference\" \"#PWR{at}\" (at 0 0 0) {FONT}) (property \"Value\" \"{value}\" (at 50 {at} 0) {FONT}))");
    let library = r#"(symbol "P:OLD" (power) (symbol "OLD_1_1" (pin power_in line (at 0 0 90) (length 0) hide (name "VCC") (number "1"))))"#;
    let plan = sheet(&(part("D:R", "R1", 1, 50.0, 50.0) + &part("D:R", "R2", 1, 50.0, 70.0) + &part("D:R", "R3", 1, 50.0, 90.0) + &symbol(50.0, "+3V3") + &symbol(70.0, "VCC") + &symbol(90.0, "+3V3"))).replacen("(lib_symbols", &format!("(lib_symbols {library}"), 1);
    assert_eq!(nets(&read(&[("a.kicad_sch", plan.clone())])), [["-R1:1", "-R3:1"]]);
    let all = [["-R1:1", "-R2:1", "-R3:1"]];
    assert_eq!(nets(&read(&[("a.kicad_sch", plan.replace("20231120", "20211123"))])), all);
    // Between the versions the value is with the uses of the symbols, or nowhere.
    assert_eq!(nets(&read(&[("a.kicad_sch", plan.replace("\"+3V3\"", "\"\"").replace("\"VCC\" (at", "\"\" (at"))])), all);
}

#[test]
fn buses_from_two_sheets_with_the_same_names_stay_apart() {
    let pin = |y: f64| format!("(pin \"B[0..1]\" input (at 20 {y} 0) (uuid \"p{y}\"))");
    let top = sheet(&("(bus (pts (xy 20 20) (xy 30 20))) (bus (pts (xy 20 80) (xy 30 80)))".to_owned() + &below("A", "s.kicad_sch", &pin(20.0)) + &below("C", "t.kicad_sch", &pin(80.0))));
    let sub = |r: &str| sheet(&(part("D:R", r, 1, 50.0, 50.0) + &label("label", "B1", 50.0, 50.0) + "(bus (pts (xy 5 5) (xy 5 9)))" + &label("hierarchical_label", "B[0..1]", 5.0, 5.0)));
    assert!(nets(&read(&[("a.kicad_sch", top), ("s.kicad_sch", sub("R1")), ("t.kicad_sch", sub("R2"))])).is_empty());
}

#[test]
fn the_pin_of_a_sheet_without_its_label_is_not_at_a_local_label() {
    let top = sheet(&(part("D:R", "R1", 1, 50.0, 50.0) + &below("A", "s.kicad_sch", "(pin \"X\" input (at 50 50 0) (uuid \"p\"))")));
    let sub = sheet(&(part("D:R", "R2", 1, 50.0, 50.0) + &label("label", "X", 50.0, 50.0)));
    assert!(nets(&read(&[("a.kicad_sch", top), ("s.kicad_sch", sub)])).is_empty());
}

#[test]
fn sheets_that_multiply_are_read_up_to_a_limit() {
    // Each file has ten sheets of the next one: a million in the sixth.
    let name = |i: usize| format!("s{i}.kicad_sch");
    let files: Vec<(String, String)> = (0..7).map(|i| (name(i), sheet(&(0..10).map(|k| below(&format!("S{k}"), &name(i + 1), "")).collect::<String>()))).chain([(name(7), sheet(""))]).collect();
    let files: Vec<(&str, String)> = files.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
    let s = read(&files);
    assert!(s.pages.len() <= 5_000 && found(&s, "sheets beyond the most a schematic is read with"));
}
