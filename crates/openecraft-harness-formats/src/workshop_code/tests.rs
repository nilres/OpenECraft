use super::*;
use crate::harness_export::processing_rows_with_ids;
use crate::sample::demo_project;
use openecraft_core::panel::RoutedWire;

/// The demo, its wiring replaced by wires with these numbers and ends.
fn wired(wires: &[(&str, &str, &str)]) -> (Project, Analysis) {
    let prj = demo_project();
    let mut an = Analysis::build(&prj);
    let wire = an.wiring[0].clone();
    an.wiring = wires.iter().map(|(number, from, to)| RoutedWire { number: (*number).into(), from: (*from).into(), to: (*to).into(), ..wire.clone() }).collect();
    (prj, an)
}

#[test]
fn what_a_scanner_adds_is_left_out() {
    for code in ["W 12", " W 12\r\n", "\tW 12\t", "\u{2}W 12\u{3}", "]C1W 12", "]Q3W 12\r"] {
        assert_eq!(cleaned(code), "W 12", "{code:?}");
    }
    for code in ["]", "]C1", "]é12", "-K1:A1"] {
        assert_eq!(cleaned(code), code);
    }
    assert_eq!(cleaned(" \r\n"), "");
}

#[test]
fn a_tag_is_named_as_a_whole_or_without_its_structure() {
    assert!(names("-K1", "-K1") && names("+CAB1-K1:A1", "-K1:A1") && names("+CAB1-K1", "+CAB1-K1"));
    assert!(!names("-K11", "-K1") && !names("-K1", "K1") && !names("-M1-K1", "-K1") && !names("X1:-A1", "-A1") && !names("", "-K1"));
}

#[test]
fn a_code_finds_all_wires_of_a_point_a_terminal_and_a_device() {
    let (prj, an) = wired(&[("1", "-X1:3:a", "-K1"), ("2", "-X1:3:b", "-K1:A1"), ("3", "+CAB1-X1:31", "-K11:A1"), ("4", "-X1", "-M1-K1:A1")]);
    let found = |code: &str| wires(&prj, &an, code);
    assert_eq!(found("-X1:3:a"), [0]);
    assert_eq!(found("-X1:3"), [0, 1], "a terminal with connection points of its own");
    assert_eq!(found("-X1"), [0, 1, 2, 3], "also the end without a connection point");
    assert_eq!(found("-K1"), [0, 1]);
    assert_eq!(found("+CAB1-X1"), [2]);
}

#[test]
fn the_number_comes_before_the_device_and_the_case_as_written_before_any_case() {
    let (prj, an) = wired(&[("-K1", "-X1:1", "-X2:1"), ("", "-X1:2", "-K1:A1"), ("L1a", "-X1:3", "-K2:a1"), ("L1A", "-X1:4", "-K2:A1")]);
    let found = |code: &str| wires(&prj, &an, code);
    assert_eq!(found("-K1"), [0], "the wire number");
    assert_eq!((found("L1a"), found("L1A"), found("l1a")), (vec![2], vec![3], vec![2, 3]));
    assert_eq!((found("-K2:a1"), found("-k2:A1")), (vec![2], vec![2, 3]));
    assert!(found("").is_empty() && found(" \n").is_empty() && found("A1").is_empty());
}

#[test]
fn a_wire_is_found_by_its_id_in_the_lists_for_wire_machines() {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let an = Analysis::build(&prj);
    let mut found = 0;
    for c in an.connections.iter() {
        let (a, b) = (pin_designation(&prj, c.a), pin_designation(&prj, c.b));
        let ends = |w: &RoutedWire| (w.from == a && w.to == b) || (w.from == b && w.to == a);
        let id = wire_id(&prj, &HarnessWire { key: c.key, cable: c.cable.clone(), core: c.core.clone(), ..Default::default() });
        for code in [format!(" {id}\r\n"), id.to_uppercase(), id.replace('-', "")] {
            let hits = wires(&prj, &an, &code);
            assert_eq!(hits.len(), usize::from(an.wiring.iter().any(|w| ends(w) && w.cable == c.cable)), "{code}");
            assert!(hits.iter().all(|&i| ends(&an.wiring[i])));
            found += hits.len();
        }
    }
    assert!(found > 0, "the demo has routed wires");
    for row in processing_rows_with_ids(&prj, &an, None).unwrap() {
        for i in wires(&prj, &an, row.last().unwrap()) {
            let w = &an.wiring[i];
            assert!((w.from == row[8] && w.to == row[12]) || (w.from == row[12] && w.to == row[8]));
        }
    }
    assert!(wires(&prj, &an, "00000000-0000-0000-0000-000000000000").is_empty());
    // A project without an ID gives its wires none.
    prj.info.id.clear();
    assert!(wires(&prj, &an, "00000000-0000-0000-0000-000000000000").is_empty());
}

#[test]
fn an_item_is_found_by_its_tag_and_its_part() {
    let prj = demo_project();
    let device = prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-S1").unwrap();
    assert_eq!(items(&prj, "-s1\n"), [(0, device.id)]);
    let by_part = items(&prj, &device.part);
    assert!(by_part.contains(&(0, device.id)));
    assert!(by_part.iter().all(|(e, id)| prj.layout.enclosures[*e].item(*id).unwrap().part == device.part));
    assert!(items(&prj, "").is_empty() && items(&prj, "-S").is_empty());
}
