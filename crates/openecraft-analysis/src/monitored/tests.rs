use super::*;
use crate::builtin_analysis;
use openecraft_core::model::monitored::MonitoredPart;
use openecraft_core::sample::demo_project;

fn found(prj: &Project) -> (Monitor, Vec<(Severity, String)>) {
    let an = builtin_analysis(prj);
    let issues = problems(prj, &an.index, &an, &an.ends);
    (compare(prj, &an.index, &an, &an.ends), issues.iter().map(|i| (i.severity, i.message())).collect())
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
    prj.monitored_parts = vec![entry(&part, 2, "Paint shop"), entry("NOT.USED", 0, ""), entry(&part, 3, "Packing line")];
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

/// Plan 3.7, slice 3: a list of parts by product group, each entry once.
#[test]
fn parts_are_grouped_by_product_group_in_the_order_of_their_numbers() {
    let part = |number: &str, top_group: TopGroup, group: &str, subgroup: &str| Part { number: number.into(), top_group, group: group.into(), subgroup: subgroup.into(), ..Default::default() };
    let (relays, safety) = ("Relays, contactors", "Safety devices");
    let parts = vec![
        part("F.10", TopGroup::Electrical, safety, "Fuse"),
        part("F.9", TopGroup::Electrical, safety, "Fuse"),
        part("K.1", TopGroup::Electrical, relays, "Relay"),
        part("V.1", TopGroup::Fluid, "Valves of ours", ""),
        part("N.1", TopGroup::Electrical, "", ""),
        part("O.1", TopGroup::Electrical, "Our own group", ""),
        Part { variant_of: "K.1".into(), ..part("K.1-24", TopGroup::Electrical, "", "") },
    ];
    let prj = Project { parts, ..Default::default() };
    // The project comes before the database, which knows one part more.
    let db = PartsDb::new(vec![part("K.1", TopGroup::Fluid, "Other", ""), part("K.2", TopGroup::Electrical, relays, "Relay")]);
    let list = ["?", "F.10", "K.2", "V.1", "N.1", "F.9", "O.1", "K.1", "F.9", "K.1-24"];
    let shown = |db: Option<&PartsDb>| -> Vec<(String, Vec<&str>)> {
        part_groups(&prj, db, &list).into_iter().map(|g| (g.group.map_or("unknown".into(), |(top, name)| format!("{top:?} {name}")), g.places.iter().map(|&i| list[i]).collect())).collect()
    };
    let number = |group: &str| openecraft_parts::productgroups::group_id(group).unwrap();
    let mut known = [(number(relays), relays, vec!["K.1", "K.1-24", "K.2"]), (number(safety), safety, vec!["F.9", "F.9", "F.10"])];
    known.sort_by_key(|k| k.0);
    let mut expected: Vec<(String, Vec<&str>)> = known.into_iter().map(|(_, name, parts)| (format!("Electrical {name}"), parts)).collect();
    expected.extend([("Electrical Our own group", vec!["O.1"]), ("Electrical ", vec!["N.1"]), ("Fluid Valves of ours", vec!["V.1"]), ("unknown", vec!["?"])].map(|(t, l)| (t.to_string(), l)));
    assert_eq!(shown(Some(&db)), expected);
    let without = shown(None);
    assert_eq!(without.last().unwrap().1, ["?", "K.2"]);
    assert!(part_groups(&prj, None, &[]).is_empty());
}
