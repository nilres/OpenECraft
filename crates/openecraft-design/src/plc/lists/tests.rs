use super::*;
use crate::model::plc_hw::Station;
use crate::model::{Page, PlcCard, SymbolInst};

/// Two stations whose cards -A1 and -B1 have the same addresses: I0.0, I0.1, Q0.0 and IW64.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    let mut id = 10;
    for (station, name, card) in [(1, "PLC1", "-A1"), (2, "PLC2", "-B1")] {
        prj.plc.stations.push(Station { id: station, name: name.into(), ..Default::default() });
        prj.plc_cards.insert(card.into(), PlcCard { station, ..Default::default() });
        for (sym, label, text) in [("plc_in", "I0.0", "Start"), ("plc_in", "I0.1", "Stop"), ("plc_out", "Q0.0", "Valve"), ("plc_ai", "IW64", "Level")] {
            id += 1;
            prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: card.into(), label: label.into(), function_text: text.into(), ..Default::default() });
        }
    }
    prj
}

fn planned(prj: &Project, list: &str, by: MatchBy, station: Option<u64>) -> Plan {
    plan(prj, &Netlist::build(prj, true), &read(list).unwrap(), by, station)
}

fn outcome<'a>(p: &'a Plan, key: &str) -> &'a Outcome {
    &p.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("{key}: {p:?}")).outcome
}

/// Takes over all changes, only what differs, as the import does.
fn take(prj: &mut Project, list: &str, by: MatchBy, station: Option<u64>) -> usize {
    let nl = Netlist::build(prj, true);
    let chosen: Vec<_> = planned(prj, list, by, station).entries.into_iter()
        .filter_map(|e| match e.outcome { Outcome::Change { before, after } => {
            let mut old = before.into_iter();
            Some((e.key, after.map(|new| Some(new).filter(|n| old.next().as_ref() != Some(n)))))
        } _ => None }).collect();
    apply(prj, &nl, station, &chosen).unwrap()
}

#[test]
fn lists_are_read_with_any_separator_and_without_a_header_from_step_7() {
    let row = |name: &str, address: &str, comment: &str| Row { name: name.into(), address: address.into(), comment: comment.into() };
    let list = read("\u{feff}Symbol\tType\tAddress\tComment\r\nRun\tBOOL\tI 0.0\t\"a \"\"b\"\"\tc\"\r\n\r\n").unwrap();
    assert_eq!((list.rows, list.unread), (vec![row("Run", "I 0.0", "a \"b\"\tc")], vec!["Type".to_string()]));
    let sdf = "\"Run                     \",\"I      0.0  \",\"BOOL      \",\"Start, left   \"\r\n\"Out\",\"Q      0.0  \",\"BOOL\",\"\"\r\n";
    assert_eq!(read(sdf).unwrap().rows, [row("Run", "I      0.0", "Start, left"), row("Out", "Q      0.0", "")]);
    assert!(read(" \n").is_err() && read("a,b,c,d\n").is_err());
}

#[test]
fn an_address_of_two_stations_needs_the_station_or_the_card() {
    let mut prj = project();
    let list = "Address;Name;Comment\n%IX0.0;Go;\nE 0.1;Halt;-B1 Stop now\nEW64;Fill;Level of tank\n";
    let p = planned(&prj, list, MatchBy::Address, None);
    assert!(matches!(outcome(&p, "%IX0.0"), Outcome::Refused(_)));
    assert!(matches!(outcome(&p, "-B1 I0.1"), Outcome::Change { after, .. } if after[1..] == ["Halt".to_string(), "Stop now".to_string()]));
    let p = planned(&prj, list, MatchBy::Address, Some(1));
    assert!(!p.entries.iter().any(|e| e.key.starts_with("-B1")), "{p:?}");
    assert_eq!(outcome(&p, "-A1 Q0.0"), &Outcome::Missing);
    assert_eq!(take(&mut prj, list, MatchBy::Address, Some(1)), 3);
    let texts: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.function_text.as_str()).collect();
    assert_eq!(texts, ["Start", "-B1 Stop now", "Valve", "Level of tank", "Start", "Stop", "Valve", "Level"]);
}

#[test]
fn a_point_found_by_its_name_moves_to_the_address_of_the_list() {
    let mut prj = project();
    // Start and Stop change places, Valve cannot be an input; Level moves to where nothing is.
    let list = "Name;Address;Comment\nStart;%I0.1;\nstop;%I0.0;\nValve;%I5.0;\nLevel;%IW70;\nOther;%I7.0;\n";
    let p = planned(&prj, list, MatchBy::Name, Some(1));
    assert!(matches!(outcome(&p, "Valve"), Outcome::Refused(_)) && matches!(outcome(&p, "Other"), Outcome::Refused(_)));
    assert!(p.notes.is_empty(), "{:?}", p.notes);
    assert_eq!(take(&mut prj, list, MatchBy::Name, Some(1)), 3);
    let labels: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["I0.1", "I0.0", "Q0.0", "IW70", "I0.0", "I0.1", "Q0.0", "IW64"]);
    // An address another point keeps is said beforehand.
    assert_eq!(planned(&prj, "Name;Address\nStart;I0.0\n", MatchBy::Name, Some(1)).notes.len(), 1);
}

#[test]
fn a_moved_point_is_written_in_the_scheme_of_its_station_and_keeps_its_other_lines() {
    let mut prj = project();
    prj.pages[0].symbols[0].function_text = "Start\nleft".into();
    let scheme = crate::model::address_schemes::AddressScheme { name: "Octal".into(), input: "X{point:o}".into(), output: "Y{point:o}".into(), ..Default::default() };
    plc_hw::schemes::set(&mut prj, scheme).unwrap();
    let held = plc_hw::schemes::Held::new(&mut prj);
    prj.plc.stations[0].address_scheme = "Octal".into();
    held.show(&mut prj);
    assert_eq!(prj.pages[0].symbols[1].label, "X1");
    assert_eq!(take(&mut prj, "Address;Name\nX0;Go\n", MatchBy::Address, Some(1)), 1);
    let nl = Netlist::build(&prj, true);
    let entry = planned(&prj, "Name;Address\nGo;%I2.0\n", MatchBy::Name, Some(1)).entries.remove(0);
    let Outcome::Change { after: [address, ..], .. } = entry.outcome else { panic!() };
    assert_eq!(address, "X20");
    apply(&mut prj, &nl, Some(1), &[(entry.key, [Some(address), None, None])]).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.label.as_str(), s.function_text.as_str()), ("X20", "Start\nleft"));
}

#[test]
fn a_second_row_of_a_point_is_refused() {
    let prj = project();
    let p = planned(&prj, "Address;Name\nI0.0;A\nE0.0;B\n", MatchBy::Address, Some(1));
    assert!(matches!(outcome(&p, "-A1 I0.0"), Outcome::Change { after, .. } if after[1] == "A"));
    assert!(matches!(outcome(&p, "E0.0"), Outcome::Refused(_)));
}
