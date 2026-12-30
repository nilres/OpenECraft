use super::*;
use crate::builtin_analysis;
use openecraft_core::model::monitored::MonitoredPart;
use openecraft_core::sample::demo_project;

fn found(prj: &Project) -> (Monitor, Vec<(Severity, String)>) {
    let an = builtin_analysis(prj);
    let issues = problems(prj, &an.index, &an.wiring, &an.ends, &an.connections);
    (compare(prj, &an.index, &an.wiring, &an.ends, &an.connections), issues.iter().map(|i| (i.severity, i.message())).collect())
}

#[test]
fn a_project_without_a_list_has_no_findings() {
    assert_eq!(found(&demo_project()).1, []);
}

#[test]
fn the_parts_used_are_compared_with_those_allowed() {
    let mut prj = demo_project();
    let part = prj.devices["-K1"].parts[0].number.clone();
    let other = prj.devices["-Q1"].parts[0].number.clone();
    let entry = |part: &str, allowed: u32| MonitoredPart { part: part.into(), allowed, ..Default::default() };
    // Two entries of a part are one sum.
    prj.monitored_parts = vec![entry(&part, 2), entry(&other, 0), entry(&part, 3), entry("NOT.USED", 1)];
    let (m, issues) = found(&prj);
    let used = m.of(&part).unwrap().used;
    assert!(used >= 1.0);
    assert_eq!((m.of(&part).unwrap().allowed, m.of(&part).unwrap().spare()), (5, 5.0 - used));
    assert!(m.of(&other).unwrap().spare() < 0.0);
    assert_eq!(m.of("NOT.USED").unwrap().spare(), 1.0);
    assert!(!m.unlisted.is_empty() && m.unlisted.iter().all(|(p, _)| *p != part && *p != other));
    let surplus: Vec<_> = issues.iter().filter(|i| i.0 == Severity::Warning).collect();
    assert!(surplus.len() == 1 && surplus[0].1.contains(&other), "{issues:?}");
    let notes: Vec<_> = issues.iter().filter(|i| i.0 == Severity::Info).collect();
    assert!(notes.iter().any(|i| i.1.contains("NOT.USED")));
    assert_eq!(notes.iter().filter(|i| i.1.ends_with(&format!(": {}", m.unlisted.len()))).count(), 1, "one note for all parts not listed: {notes:?}");
}

#[test]
fn a_list_written_to_a_file_is_read_back() {
    let mut prj = demo_project();
    let part = prj.devices["-K1"].parts[0].number.clone();
    let entry = |part: &str, allowed: u32, section: &str| MonitoredPart { part: part.into(), allowed, section: section.into(), description: "Pump; \"left\"".into() };
    prj.monitored_parts = vec![entry(&part, 2, "Conveyor 1"), entry("NOT.USED", 0, ""), entry(&part, 3, "Conveyor 2")];
    let m = found(&prj).0;
    let rows = sheet(&prj, &m);
    assert_eq!((rows[2][4].as_str(), rows[2][5].as_str(), &rows[1][4]), ("0", "0", &amount(m.of(&part).unwrap().used)));
    assert_eq!(read(openecraft_core::tables::csv(&rows).as_bytes()).unwrap(), *prj.monitored_parts);
    assert_eq!(read(&xlsx::write(&[("Monitored parts".into(), rows)])).unwrap(), *prj.monitored_parts);
}

#[test]
fn a_file_is_read_by_its_columns_and_refused_for_a_row_that_cannot_be() {
    let of = |text: &str| read(text.as_bytes());
    let short = of("\u{feff}allowed,Order,PART\n4.0,x,A.1\n,,\n,y,A.2\n").unwrap();
    assert_eq!(short.iter().map(|e| (e.part.as_str(), e.allowed)).collect::<Vec<_>>(), [("A.1", 4), ("A.2", 1)]);
    for (text, says) in [
        ("", "The file is empty"),
        ("Number;Allowed\nA.1;1\n", "Column Part is missing"),
        ("Part;Allowed\n", "The file names no part"),
        ("Part;Allowed\nA.1;1\n;2\n", "Row 3 has no part number"),
        ("Part;Allowed\nA.1;-1\n", "Row 2: -1 is no number of parts"),
        ("Part;Allowed\nA.1;1.5\n", "Row 2: 1.5 is no number of parts"),
        ("Part;Allowed\nA.1;many\n", "Row 2: many is no number of parts"),
    ] {
        assert_eq!(of(text).unwrap_err(), says, "{text:?}");
    }
    assert!(read(&[0xff, 0xfe, 0x00]).is_err());
}
