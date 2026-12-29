use super::*;
use crate::geom::p;
use crate::netlist::connections;

/// The symbols `(id, symbol, tag, label)` under each other, each wired to the next with its last connection point.
fn column(prj: &mut Project, x: f32, symbols: &[(u64, &str, &str, &str)]) {
    let mut last: Option<PinRef> = None;
    for (i, (id, sym, tag, label)) in symbols.iter().enumerate() {
        let def = prj.symbol(sym).unwrap();
        let pins = def.pins.iter().map(|p| p.label.to_string()).collect();
        let (first, end) = (0, def.pins.len() - 1);
        prj.pages[0].symbols.push(SymbolInst { id: *id, sym: (*sym).into(), tag: (*tag).into(), label: (*label).into(), pins, pos: p(x, 20.0 + 40.0 * i as f32), ..Default::default() });
        let at = |pin| PinRef { page: 0, sym: prj.pages[0].symbols.len() - 1, pin };
        if let Some(from) = last {
            let (a, b) = (from.world(prj).unwrap(), at(first).world(prj).unwrap());
            prj.pages[0].wires.push(Wire { id: 1000 + id, a, b, ..Default::default() });
        }
        last = Some(PinRef { page: 0, sym: prj.pages[0].symbols.len() - 1, pin: end });
    }
}

/// An input with two terminals and a button, an output with a terminal, a contact and a coil.
fn project() -> Project {
    let mut prj = Project::default();
    column(&mut prj, 40.0, &[(1, "plc_in", "-A1", "I10.4"), (2, "term", "-X1", "1"), (3, "term", "-X2", "1"), (4, "pb_no", "-S1", "")]);
    column(&mut prj, 120.0, &[(11, "plc_out", "-A2", "Q2.7"), (12, "term", "-X1", "2"), (13, "no", "-K9", ""), (14, "coil", "-K1", "")]);
    prj
}

fn scheme(of: Numbered, extent: Extent, format: &str) -> PointNumbering {
    PointNumbering { name: "S".into(), groups: vec![Group { of, extent, format: format.into() }], beyond: Vec::new() }
}

fn run(prj: &Project, s: &PointNumbering, overwrite: Overwrite) -> Vec<Row> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    plan(prj, &nl, &connections(prj, &nl, &open), s, &[], &[], overwrite).unwrap()
}

fn shown(rows: &[Row]) -> Vec<(String, String, String)> {
    rows.iter().filter(|r| r.refused.is_empty()).map(|r| (r.tag.clone(), r.old.clone(), r.new.clone())).collect()
}

fn row(tag: &str, old: &str, new: &str) -> (String, String, String) {
    (tag.into(), old.into(), new.into())
}

#[test]
fn the_extent_says_how_far_terminals_are_numbered() {
    let prj = project();
    let all = |extent| shown(&run(&prj, &scheme(Numbered::Terminals, extent, "{address}"), Overwrite::All));
    assert_eq!(all(Extent::FirstTarget), [row("-X1", "1", "I10.4"), row("-X1", "2", "Q2.7")]);
    assert_eq!(all(Extent::Net), all(Extent::FirstTarget), "a net ends at its terminals");
    assert_eq!(all(Extent::FirstSensor), [row("-X1", "1", "I10.4"), row("-X2", "1", "I10.4"), row("-X1", "2", "Q2.7")]);
    assert_eq!(all(Extent::EachSensor), all(Extent::FirstSensor));
    let mut net = scheme(Numbered::Terminals, Extent::Net, "{byte}{bit}");
    net.beyond.push(Beyond::Terminals);
    assert_eq!(shown(&run(&prj, &net, Overwrite::All)), [row("-X1", "1", "104"), row("-X2", "1", "104"), row("-X1", "2", "27")]);
}

#[test]
fn an_input_names_its_sensor_and_an_output_its_actuator() {
    let mut prj = project();
    let rows = run(&prj, &scheme(Numbered::Devices, Extent::FirstSensor, "{letter}{byte}.{bit}"), Overwrite::All);
    // The contact of -K9 is only passed.
    assert_eq!(shown(&rows), [row("-S1", "-S1", "-S10.4"), row("-K1", "-K1", "-K2.7")]);
    apply(&mut prj, &rows, true);
    let tags: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect();
    assert!(tags.contains(&"-S10.4") && tags.contains(&"-K2.7") && tags.contains(&"-A1") && tags.contains(&"-X1"), "{tags:?}");
    assert!(on(&prj, &prj.pages[0].symbols[3], NUMBERED));
    assert!(run(&prj, &scheme(Numbered::Devices, Extent::FirstSensor, "{letter}{byte}.{bit}"), Overwrite::All).is_empty(), "nothing left to change");
}

#[test]
fn a_device_whose_main_function_is_not_reached_keeps_its_tag() {
    let mut prj = project();
    column(&mut prj, 200.0, &[(21, "coil", "-K9", "")]);
    let rows = run(&prj, &scheme(Numbered::Devices, Extent::EachSensor, "{letter}{byte}.{bit}"), Overwrite::All);
    assert_eq!(shown(&rows), [row("-S1", "-S1", "-S10.4"), row("-K1", "-K1", "-K2.7")]);
}

#[test]
fn a_point_can_number_nothing_and_a_function_lets_the_numbering_go_on() {
    let mut prj = project();
    prj.put_function_value(11, NONE, "true");
    prj.put_function_value(2, BEYOND, "true");
    prj.put_function_value(3, BEYOND, "true");
    let rows = run(&prj, &scheme(Numbered::Devices, Extent::FirstTarget, "{letter}{address}"), Overwrite::All);
    assert_eq!(shown(&rows), [row("-S1", "-S1", "-SI10.4")], "the first behind the terminals");
}

#[test]
fn only_open_or_marked_designations_are_replaced_when_asked() {
    let mut prj = project();
    let s = scheme(Numbered::Terminals, Extent::FirstTarget, "{address}");
    prj.pages[0].symbols[1].label = "1?".into();
    assert_eq!(shown(&run(&prj, &s, Overwrite::Open)), [row("-X1", "1?", "I10.4")]);
    assert!(run(&prj, &s, Overwrite::Numbered).is_empty());
    let rows = run(&prj, &s, Overwrite::Open);
    apply(&mut prj, &rows, true);
    prj.pages[0].symbols[0].label = "I11.0".into();
    assert_eq!(shown(&run(&prj, &s, Overwrite::Numbered)), [row("-X1", "I10.4", "I11.0")]);
}

/// Devices pasted to be numbered later (`-S1?`) are the open ones: the data of their own points name them, the others stay.
#[test]
fn devices_pasted_to_number_later_are_named_by_their_points() {
    use crate::ops;
    let mut prj = project();
    prj.next_id = 5_000;
    let column: std::collections::BTreeSet<u64> = [1, 2, 3, 4, 1002, 1003, 1004].into();
    let clip = ops::copy_with_data(&prj, 0, &column);
    let pasted = ops::paste_as(&mut prj, 0, &clip, p(300.0, 200.0), ops::PasteTags::Later).items;
    let tag = |prj: &Project, sym: &str, new: bool| prj.pages[0].symbols.iter().find(|s| s.sym == sym && pasted.contains(&s.id) == new).map(|s| (s.tag.clone(), s.label.clone())).unwrap();
    let (address, open) = (tag(&prj, "plc_in", true).1, tag(&prj, "pb_no", true).0);
    assert!(open.contains('?') && address != "I10.4", "{open} {address}");
    let s = scheme(Numbered::Devices, Extent::FirstSensor, "{letter}{byte}.{bit}");
    let rows = run(&prj, &s, Overwrite::Open);
    let named = format!("-S{}", address.trim_start_matches('I'));
    assert_eq!(shown(&rows), [row(&open, &open, &named)]);
    apply(&mut prj, &rows, true);
    assert_eq!((tag(&prj, "pb_no", true).0, tag(&prj, "pb_no", false).0), (named, "-S1".to_string()));
    assert!(run(&prj, &s, Overwrite::Open).is_empty());
}

#[test]
fn a_designation_that_is_taken_and_a_released_page_are_refused() {
    let mut prj = project();
    column(&mut prj, 200.0, &[(21, "term", "-X1", "I10.4"), (22, "coil", "-K2.7", "")]);
    let rows = run(&prj, &scheme(Numbered::Terminals, Extent::FirstTarget, "{address}"), Overwrite::All);
    assert_eq!((rows.len(), shown(&rows)), (2, vec![row("-X1", "2", "Q2.7")]));
    let rows = run(&prj, &scheme(Numbered::Devices, Extent::EachSensor, "{letter}{byte}.{bit}"), Overwrite::All);
    let k1 = rows.iter().find(|r| r.old == "-K1").unwrap();
    assert!(k1.refused.contains("-K2.7"), "two devices would become one: {rows:?}");
    prj.pages[0].locked = true;
    assert!(run(&prj, &scheme(Numbered::Devices, Extent::EachSensor, "{letter}{byte}"), Overwrite::All).iter().all(|r| !r.refused.is_empty()));
}

#[test]
fn swapped_tags_stay_two_devices() {
    let mut prj = Project::default();
    column(&mut prj, 40.0, &[(1, "plc_in", "-A1", "I0.1"), (2, "pb_no", "-S2", "")]);
    column(&mut prj, 120.0, &[(3, "plc_in", "-A1", "I0.2"), (4, "pb_no", "-S1", "")]);
    let rows = run(&prj, &scheme(Numbered::Devices, Extent::FirstTarget, "{letter}{bit}"), Overwrite::All);
    apply(&mut prj, &rows, false);
    assert_eq!((prj.pages[0].symbols[1].tag.as_str(), prj.pages[0].symbols[3].tag.as_str()), ("-S1", "-S2"));
}

/// The numbers of the connections by the page order of their wires.
fn wire_numbers(prj: &mut Project) -> Vec<String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    crate::wirenum::renumber(prj, &open, &nl, true);
    let open = Netlist::build(prj, false);
    let numbers = crate::wirenum::wire_numbers(prj, &open, None);
    prj.pages[0].wires.iter().map(|w| numbers.get(&w.id).cloned().unwrap_or_default()).collect()
}

#[test]
fn wires_at_plc_points_have_a_format_of_their_own() {
    let mut prj = project();
    assert_eq!(wire_numbers(&mut prj), ["1", "2", "3", "4", "5", "6"]);
    prj.wire_numbering.plc_format = "{address}".into();
    assert_eq!(wire_numbers(&mut prj), ["I10.4", "1", "2", "Q2.7", "3", "4"], "only the connection at the point");
    prj.wire_numbering.plc_net = true;
    assert_eq!(wire_numbers(&mut prj), ["I10.4", "I10.4", "I10.4", "Q2.7", "Q2.7", "1"], "through the terminals up to the contact");
    prj.wire_numbering.plc_format = "{byte}{bit}-{n}".into();
    assert_eq!(wire_numbers(&mut prj), ["104-1", "104-2", "104-3", "27-1", "27-2", "1"], "counted for each point");
    prj.put_function_value(1, NONE, "true");
    assert_eq!(wire_numbers(&mut prj), ["1", "2", "3", "27-1", "27-2", "4"]);
    prj.wire_numbering.plc_format = "{letter}".into();
    assert!(wire_format("{letter}").is_err() && wire_format("{n}").is_err());
    assert_eq!(wire_numbers(&mut prj), ["1", "2", "3", "4", "5", "6"], "a format that cannot be read numbers nothing");
}
