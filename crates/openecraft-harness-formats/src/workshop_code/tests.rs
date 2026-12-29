use super::*;
use crate::harness_export::{rows_of, Source};
use crate::sample::demo_project;

#[test]
fn a_tag_is_named_as_a_whole_or_without_its_structure() {
    assert!(names("-K1", "-k1") && names("+CAB1-K1:A1", "-k1:a1") && names("+CAB1-K1", "+cab1-k1"));
    assert!(!names("-K11", "-k1") && !names("-K1", "k1") && !names("-M1-K1", "-k1") && !names("", "-k1"));
}

#[test]
fn a_wire_is_found_by_its_id_number_point_and_device() {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let an = Analysis::build(&prj);
    // The IDs of the list the wire machine gets.
    for row in rows_of(&prj, &an, Source::Panel(None)).unwrap() {
        let found = wires(&prj, &an, &format!(" {}\r\n", row.last().unwrap()));
        let [i] = found[..] else { panic!("one wire: {found:?}") };
        assert_eq!((&an.wiring[i].from, &an.wiring[i].to), (&row[8], &row[12]));
    }
    for w in an.wiring.iter() {
        let numbered = wires(&prj, &an, &w.number);
        assert!(w.number.is_empty() || !numbered.is_empty() && numbered.iter().all(|&i| an.wiring[i].number == w.number));
        let at = |code: &str| wires(&prj, &an, code).into_iter().map(|i| &an.wiring[i]).collect::<Vec<_>>();
        assert!(at(&w.from).contains(&w));
        assert!(at(&w.from).iter().all(|x| x.from == w.from || x.to == w.from));
        assert!(at(device(&w.to)).contains(&w));
    }
    for nothing in ["", "  ", "no such code", "00000000-0000-0000-0000-000000000000"] {
        assert_eq!(wires(&prj, &an, nothing), [0usize; 0], "{nothing}");
    }
}

#[test]
fn an_item_is_found_by_its_tag_and_its_part() {
    let prj = demo_project();
    let e = &prj.layout.enclosures[0];
    let device = e.items.iter().find(|i| i.tag == "-S1").unwrap();
    assert_eq!(items(&prj, "-s1\n"), [(0, device.id)]);
    let by_part = items(&prj, &device.part);
    assert!(by_part.contains(&(0, device.id)));
    assert!(by_part.iter().all(|(enc, id)| prj.layout.enclosures[*enc].item(*id).unwrap().part == device.part));
    assert!(items(&prj, "").is_empty() && items(&prj, "-S").is_empty());
}
