use super::*;
use crate::model::plc_hw::{AddressArea, CardPoint, Station, StationKind};
use crate::model::{Page, PlcCard, SymbolInst};
use crate::properties::{set, Object};

fn card(station: u64, start: u32, areas: Vec<AddressArea>) -> PlcCard {
    PlcCard { station, start_byte: start, areas, ..Default::default() }
}

fn project(cards: &[(&str, PlcCard)], points: &[(&str, &str, &str)]) -> Project {
    let mut prj = Project { pages: vec![Page::default()].into(), ..Default::default() };
    prj.plc.stations.push(Station { id: 1, name: "PLC1".into(), ..Default::default() });
    prj.plc.stations.push(Station { id: 2, name: "ET1".into(), kind: StationKind::IoDevice, controller: 1, ..Default::default() });
    for (tag, data) in cards {
        prj.plc_cards.insert((*tag).into(), data.clone());
    }
    for (i, (tag, sym, label)) in points.iter().enumerate() {
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i as u64, sym: (*sym).into(), tag: (*tag).into(), label: (*label).into(), ..Default::default() });
    }
    prj
}

fn reusing(mut prj: Project) -> Project {
    set(&mut prj, &Object::Project, REUSE, "yes").unwrap();
    prj
}

#[test]
fn the_space_of_a_controller_lists_its_cards_the_gaps_and_the_free_bits() {
    let mut first = card(1, 0, vec![AddressArea::new(true, 0, 12)]);
    first.points = vec![CardPoint { designation: "9".into(), address: "I0.5".into(), ..Default::default() }];
    let prj = project(
        &[("-A1", first), ("-A5", card(2, 4, vec![AddressArea::new(true, 4, 32), AddressArea::new(false, 0, 8)]))],
        &[("-A1", "plc_in", "I0.0"), ("-A5", "plc_ai", "IW4"), ("-A5", "plc_ai", "EW4"), ("-A5", "plc_out", "Q0.7")],
    );
    let rows: Vec<_> = spans(&prj).into_iter().map(|s| (s.space.clone(), s.input, s.card.clone(), s.bytes.clone(), s.taken, s.free())).collect();
    let row = |input, card: &str, bytes, taken, free| ("PLC1".to_string(), input, card.to_string(), bytes, taken, free);
    // A word with two points counts once; the remote station is in the space of its controller.
    assert_eq!(rows, [row(true, "-A1", 0..2, 2, 10), row(true, "", 2..4, 0, 16), row(true, "-A5", 4..8, 16, 16), row(false, "-A5", 0..1, 1, 7)]);
}

#[test]
fn a_rockwell_station_has_no_space_and_cards_without_a_station_come_last() {
    let mut prj = project(&[("-A1", card(1, 0, Vec::new())), ("-A9", card(0, 1, Vec::new()))], &[("-A1", "plc_in", "Local:1:I.Data.0"), ("-A9", "plc_in", "I1.0")]);
    assert_eq!(spans(&prj).last().unwrap().space, "");
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    assert_eq!(spans(&prj).iter().map(|s| (s.space.as_str(), s.card.as_str())).collect::<Vec<_>>(), [("", ""), ("", "-A9")]);
}

#[test]
fn a_new_point_takes_a_freed_address_only_where_the_project_wants_it() {
    let next = |prj: &Project, analog| super::super::next_address(prj, "-A1", true, analog);
    let digital = project(&[("-A1", card(1, 0, Vec::new()))], &[("-A1", "plc_in", "I0.0"), ("-A1", "plc_in", "I0.2")]);
    assert_eq!(next(&digital, false), "I0.3");
    assert_eq!(next(&reusing(digital.clone()), false), "I0.1");
    // An address the card keeps without a symbol is taken.
    let mut kept = digital;
    kept.plc_cards.get_mut("-A1").unwrap().points = vec![CardPoint { designation: "2".into(), address: "I0.1".into(), ..Default::default() }];
    assert_eq!(next(&reusing(kept), false), "I0.3");
    let words = project(&[("-A1", card(1, 64, Vec::new()))], &[("-A1", "plc_ai", "IW66"), ("-A1", "plc_ai", "IW70")]);
    assert_eq!((next(&words, true), next(&reusing(words), true)), ("IW72".into(), "IW64".into()));
    // The analog area of its own does not stand in the way of the digital points, nor they in its.
    let apart = reusing(project(&[("-A1", card(1, 0, Vec::new()))], &[("-A1", "plc_in", "I0.1"), ("-A1", "plc_ai", "AIW0"), ("-A1", "plc_ai", "AIW4")]));
    assert_eq!((next(&apart, false), next(&apart, true)), ("I0.0".into(), "AIW2".into()));
}

#[test]
fn a_gap_is_found_where_the_whole_card_fits() {
    let prj = project(&[("-A1", card(1, 0, vec![AddressArea::new(true, 0, 8)])), ("-A2", card(2, 4, vec![AddressArea::new(true, 4, 16)])), ("-A3", card(1, 10, vec![AddressArea::new(true, 10, 8)]))], &[("-A3", "plc_in", "I10.0")]);
    assert_eq!([1, 3, 4, 5].map(|size| gap(&prj, true, size, false)), [Some(1), Some(1), Some(6), None]);
    assert_eq!([2, 3].map(|size| gap(&prj, true, size, true)), [Some(2), Some(6)]);
    assert_eq!(gap(&prj, false, 1, false), None, "nothing to fit between: the end is byte 0");
}
