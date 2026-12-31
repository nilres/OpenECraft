use super::*;
use crate::model::plc_hw::{Rack, Station, StationKind};
use crate::model::SymbolInst;

/// PLC1 with rack 0: -A1 (four inputs, slot 2), -A2 (nine inputs, slot 1), -A3 (two outputs), -A4 (two analog inputs);
/// ET1 with -A5 (one input) is its remote station.
fn project() -> Project {
    let mut prj = Project::default();
    prj.plc.stations.push(Station { id: 1, name: "PLC1".into(), racks: vec![Rack { id: 2, number: "0".into(), ..Default::default() }], ..Default::default() });
    prj.plc.stations.push(Station { id: 3, name: "ET1".into(), kind: StationKind::IoDevice, controller: 1, device_number: 1, ..Default::default() });
    let mut id = 10;
    for (row, (tag, sym, n, slot, start)) in [("-A1", "plc_in", 4, 2, 0), ("-A2", "plc_in", 9, 1, 10), ("-A3", "plc_out", 2, 3, 0), ("-A4", "plc_ai", 2, 4, 64), ("-A5", "plc_in", 1, 1, 50)].into_iter().enumerate() {
        let (station, rack) = if tag == "-A5" { (3, 0) } else { (1, 2) };
        prj.plc_cards.insert(tag.into(), PlcCard { station, rack, slot: slot.to_string(), start_byte: start, ..Default::default() });
        for i in 0..n {
            id += 1;
            let label = match sym {
                "plc_ai" => format!("IW{}", start + 2 * i),
                "plc_out" => format!("Q{start}.{i}"),
                _ => format!("I{}.{}", start + i / 8, i % 8),
            };
            prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label, pos: crate::geom::p(10.0 * i as f32, 20.0 * row as f32), ..Default::default() });
        }
    }
    prj.next_id = 100;
    prj
}

fn labels(prj: &Project, card: &str) -> Vec<String> {
    prj.pages[0].symbols.iter().filter(|s| s.tag == card).map(|s| s.label.clone()).collect()
}

fn first(prj: &Project, card: &str) -> String {
    labels(prj, card)[0].clone()
}

#[test]
fn the_cards_follow_each_other_in_the_order_of_the_rack() {
    let mut prj = project();
    let run = address_station(&mut prj, 1, false, &Starts { digital: [Some(4), Some(8)], ..Default::default() }).unwrap();
    assert_eq!(run.conflicts, Vec::<String>::new());
    // -A2 is in slot 1 and takes two bytes; the words of -A4 run on at an even byte.
    assert_eq!(["-A2", "-A1", "-A3", "-A4"].map(|c| first(&prj, c)), ["I4.0", "I6.0", "Q8.0", "IW8"]);
    assert_eq!(labels(&prj, "-A2")[8], "I5.0");
    assert_eq!(labels(&prj, "-A4"), ["IW8", "IW10"]);
    assert_eq!(first(&prj, "-A5"), "I50.0", "the remote station stays");
    let cards: Vec<(&str, [Option<u32>; 2])> = run.cards.iter().map(|c| (c.card.as_str(), c.after)).collect();
    assert_eq!(cards, [("-A2", [Some(4), None]), ("-A1", [Some(6), None]), ("-A3", [None, Some(8)]), ("-A4", [Some(8), None])]);
    assert_eq!((run.points.len(), run.points[0].before.as_str(), run.points[0].after.as_str()), (17, "I0.0", "I6.0"));
    // The same again changes nothing.
    let again = address_station(&mut prj, 1, false, &Starts::default()).unwrap();
    assert!(again.points.is_empty() && again.conflicts.is_empty(), "{again:?}");
}

#[test]
fn analog_cards_take_a_start_byte_of_their_own_and_the_remote_stations_follow() {
    let mut prj = project();
    let run = address_station(&mut prj, 1, true, &Starts { digital: [Some(0), None], analog: [Some(256), None] }).unwrap();
    assert_eq!(run.conflicts, Vec::<String>::new());
    assert_eq!(["-A2", "-A1", "-A5", "-A4"].map(|c| first(&prj, c)), ["I0.0", "I2.0", "I3.0", "IW256"]);
    let odd = address_station(&mut project(), 1, false, &Starts { analog: [Some(257), None], ..Default::default() }).unwrap();
    assert!(odd.conflicts.iter().any(|c| c.contains("257")), "{:?}", odd.conflicts);
}

#[test]
fn a_point_left_out_keeps_its_address_and_nobody_else_gets_it() {
    let mut prj = project();
    let second = prj.pages[0].symbols.iter().position(|s| s.tag == "-A2").unwrap() + 1;
    let id = prj.pages[0].symbols[second].id;
    prj.put_function_value(id, "plc.not_addressed", "true");
    prj.pages[0].symbols[second].label = "I0.2".into();
    let run = address_station(&mut prj, 1, false, &Starts { digital: [Some(0), None], ..Default::default() }).unwrap();
    assert_eq!((run.kept, run.conflicts), (1, Vec::<String>::new()));
    assert_eq!(labels(&prj, "-A2")[..4], ["I0.0", "I0.2", "I0.1", "I0.3"]);
}

#[test]
fn what_clashes_is_named() {
    // On the byte of the remote card, which is in the same address space.
    let run = address_station(&mut project(), 1, false, &Starts { digital: [Some(49), None], ..Default::default() }).unwrap();
    assert!(run.conflicts.iter().any(|c| c.contains("-A2") && c.contains("-A5")), "{:?}", run.conflicts);
    assert!(run.conflicts.iter().any(|c| c.contains("I50.0")), "{:?}", run.conflicts);
}

#[test]
fn words_beside_digital_points_move_with_their_card() {
    let mut prj = project();
    let mut word = prj.pages[0].symbols.iter().find(|s| s.tag == "-A4").unwrap().clone();
    (word.id, word.tag, word.label) = (90, "-A3".into(), "QW2".into());
    word.sym = "plc_ao".into();
    prj.pages[0].symbols.push(word);
    prj.plc_cards.get_mut("-A3").unwrap().areas = vec![AddressArea::new(false, 0, 32)];
    let run = address_station(&mut prj, 1, false, &Starts { digital: [None, Some(20)], ..Default::default() }).unwrap();
    assert_eq!(run.conflicts, Vec::<String>::new());
    assert_eq!(labels(&prj, "-A3"), ["Q20.0", "Q20.1", "QW22"]);
    assert_eq!(prj.plc_cards["-A3"].areas, [AddressArea::new(false, 20, 32)]);
}

#[test]
fn a_station_that_counts_by_slot_or_has_no_cards_is_refused() {
    let mut prj = project();
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    assert!(address_station(&mut prj, 1, false, &Starts::default()).unwrap_err().contains("PLC1"));
    let mut prj = project();
    prj.plc.stations.push(Station { id: 7, name: "Empty".into(), ..Default::default() });
    assert!(address_station(&mut prj, 7, false, &Starts::default()).unwrap_err().contains("Empty"));
    assert!(address_station(&mut prj, 99, false, &Starts::default()).is_err());
}
