use super::*;
use crate::model::plc_hw::{CardPoint, Station};
use crate::model::{Page, PlcCard, SymbolInst};
use crate::netlist::Netlist;

/// PLC1 with -A1: four inputs from byte 2, two outputs from byte 0, and -A2: two analog inputs from byte 64.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    prj.plc.stations.push(Station { id: 1, name: "PLC1".into(), ..Default::default() });
    let kept = CardPoint { designation: "9".into(), address: "I3.0".into(), ..Default::default() };
    prj.plc_cards.insert("-A1".into(), PlcCard { station: 1, start_byte: 2, output_byte: Some(0), points: vec![kept], ..Default::default() });
    prj.plc_cards.insert("-A2".into(), PlcCard { station: 1, start_byte: 64, ..Default::default() });
    let points = [("-A1", "plc_in", "I2.0"), ("-A1", "plc_in", "I2.1"), ("-A1", "plc_out", "Q0.0"), ("-A1", "plc_out", "Q0.1"), ("-A2", "plc_ai", "IW64"), ("-A2", "plc_ai", "IW66")];
    for (i, (tag, sym, label)) in points.into_iter().enumerate() {
        let pos = crate::geom::P { x: 10.0 * i as f32, y: 0.0 };
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i as u64, sym: sym.into(), tag: tag.into(), label: label.into(), pos, ..Default::default() });
    }
    prj
}

fn labels(prj: &Project) -> Vec<&str> {
    prj.pages[0].symbols.iter().map(|s| s.label.as_str()).collect()
}

fn scheme(input: &str, output: &str, analog_input: &str) -> AddressScheme {
    AddressScheme { name: "House".into(), input: input.into(), output: output.into(), analog_input: analog_input.into(), ..Default::default() }
}

/// The station takes the scheme `name`, as the command does.
fn choose(prj: &mut Project, name: &str) -> usize {
    let held = Held::new(prj);
    prj.plc.stations[0].address_scheme = name.into();
    held.show(prj)
}

#[test]
fn the_points_follow_the_scheme_of_their_station_and_a_change_of_it() {
    let mut prj = project();
    assert_eq!(set(&mut prj, scheme("X{point:03o}", "Y{point:03o}", "D{word}")).unwrap(), 0);
    assert_eq!(choose(&mut prj, "House"), 7);
    assert_eq!(labels(&prj), ["X020", "X021", "Y000", "Y001", "D32", "D33"]);
    assert_eq!(prj.plc_cards["-A1"].points[0].address, "X030");
    // The formats change: the points are the same.
    assert_eq!(set(&mut prj, scheme("{word}.{bit16:02}", "Y{point:03o}", "D{word}")).unwrap(), 3);
    assert_eq!(labels(&prj), ["1.00", "1.01", "Y000", "Y001", "D32", "D33"]);
    assert!(remove(&mut prj, "House").is_err(), "PLC1 uses it");
    assert_eq!(choose(&mut prj, ""), 7);
    assert!(prj.plc == project().plc && labels(&prj) == labels(&project()) && prj.plc_cards == project().plc_cards);
    remove(&mut prj, "House").unwrap();
    assert!(prj.address_schemes.is_empty());
}

#[test]
fn addressing_and_the_next_address_count_in_the_scheme() {
    let mut prj = project();
    set(&mut prj, scheme("X{point:o}", "Y{point:o}", "D{word}")).unwrap();
    choose(&mut prj, "House");
    assert_eq!(super::super::next_address(&prj, "-A1", true, false), "X22");
    assert_eq!(super::super::next_address(&prj, "-A2", true, true), "D34");
    let card = PlcCard { start_byte: 8, ..prj.plc_cards["-A1"].clone() };
    assert_eq!(crate::plc::set_card(&mut prj, "-A1", card), 2);
    assert_eq!(labels(&prj)[..4], ["X100", "X101", "Y0", "Y1"]);
    let run = crate::plc::addressing::address_station(&mut prj, 1, false, &Default::default()).unwrap();
    assert!(run.conflicts.is_empty(), "{:?}", run.conflicts);
    assert_eq!(labels(&prj), ["X100", "X101", "Y0", "Y1", "D5", "D6"], "the words run on behind byte 8, on an even byte");
}

#[test]
fn a_card_that_leaves_the_station_leaves_its_scheme() {
    let mut prj = project();
    set(&mut prj, scheme("X{point:o}", "Y{point:o}", "")).unwrap();
    choose(&mut prj, "House");
    let mut moved = prj.clone();
    let card = PlcCard { station: 0, ..moved.plc_cards["-A1"].clone() };
    assert_eq!(crate::plc::set_card(&mut moved, "-A1", card), 5);
    assert_eq!(labels(&moved), labels(&project()));
    super::super::remove_station(&mut prj, "PLC1");
    assert_eq!(labels(&prj), labels(&project()));
}

#[test]
fn exports_and_an_import_take_the_address_the_plc_tool_knows() {
    let mut prj = project();
    set(&mut prj, scheme("X{point:o}", "Y{point:o}", "D{word}")).unwrap();
    choose(&mut prj, "House");
    let nl = Netlist::build(&prj, true);
    let tia: Vec<String> = crate::plc::tia_tags(&prj, &nl).into_iter().skip(1).map(|r| r[3].clone()).collect();
    assert_eq!(tia, ["%I2.0", "%I2.1", "%Q0.0", "%Q0.1", "%IW64", "%IW66"]);
    let table = crate::plc::symbol_table(&prj, &nl);
    assert!(table.contains(";Bool;X20;") && table.contains(";Int;D32;"), "{table}");
    let list = "Name;Logical Address;Comment\na;X20;Start\nb;%I2.1;Stop\n";
    let list = crate::plc::lists::read(list).unwrap();
    let texts: Vec<String> = crate::plc::lists::plan(&prj, &nl, &list, Default::default(), None).entries.into_iter()
        .filter_map(|e| match e.outcome { crate::plc::lists::Outcome::Change { after, .. } => Some(after[2].clone()), _ => None }).collect();
    assert_eq!(texts, ["Start", "Stop"]);
    assert!(crate::plc::duplicate_addresses(&prj, &nl).is_empty());
}

#[test]
fn a_station_whose_scheme_is_gone_is_an_error() {
    let mut prj = project();
    prj.plc.stations[0].address_scheme = "Gone".into();
    let of = |prj: &Project| openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || super::super::problems(prj).iter().map(|i| i.message()).filter(|m| m.contains("address scheme")).count());
    assert_eq!(of(&prj), 1);
    set(&mut prj, AddressScheme { name: "Gone".into(), ..scheme("X{point}", "Y{point}", "") }).unwrap();
    assert_eq!(of(&prj), 0);
}
