use super::*;
use crate::bill::{groups, GroupBy};
use crate::builtin_analysis;
use openecraft_core::model::ReportKind;
use openecraft_core::parts::{Part, PartRef};
use openecraft_core::sample;

fn lines(prj: &Project) -> Vec<Line> {
    groups(prj, &builtin_analysis(prj), GroupBy::None).into_iter().flat_map(|g| g.lines).collect()
}

fn numbered(prj: &Project, how: Numbering) -> BillNumbers {
    number(prj, lines(prj), how).unwrap()
}

/// Position and part of the lines of the report, without what stands below a line.
fn printed(prj: &Project) -> Vec<(String, String)> {
    let table = builtin_analysis(prj).report(prj, ReportKind::BillOfMaterials).unwrap();
    table.rows.iter().filter(|r| !r[3].is_empty() && r[9] != tr("incl.")).map(|r| (r[0].clone(), r[3].clone())).collect()
}

fn add(prj: &mut Project, part: &str) {
    let tag = prj.devices.iter().find(|(_, d)| !d.parts.is_empty()).unwrap().0.to_string();
    prj.devices.get_mut(&tag).unwrap().parts.push(PartRef { number: part.into(), count: 1, ..Default::default() });
}

fn told(prj: &Project) -> Vec<String> {
    let parts: Vec<String> = lines(prj).into_iter().map(|l| l.part).collect();
    problems(prj, parts.iter()).iter().map(Issue::message).collect()
}

#[test]
fn the_numbers_stay_when_a_part_is_added_and_the_new_one_gets_the_next() {
    let mut prj = sample::demo_project();
    assert_eq!(printed(&prj)[0].0, "1", "without stored numbers the report counts");
    prj.bill_numbers = numbered(&prj, Numbering { start: 10, step: 10, ..Default::default() });
    let before = printed(&prj);
    assert!(before.len() > 2 && before.iter().enumerate().all(|(i, r)| r.0 == (10 * (i + 1)).to_string()), "{before:?}");
    assert!(told(&prj).is_empty());

    // Its number sorts first: the others keep theirs, it has none and the check names it.
    add(&mut prj, "0000.NEW");
    let now = printed(&prj);
    assert_eq!(now[..before.len()], before[..]);
    assert_eq!(now[before.len()..], [(String::new(), "0000.NEW".to_string())]);
    assert!(matches!(&told(&prj)[..], [one] if one.contains("0000.NEW")));
    assert_eq!(lines(&prj).last().unwrap().part, "0000.NEW", "the lines are in the order of the report");

    prj.bill_numbers = numbered(&prj, Numbering { step: 10, only_missing: true, ..Default::default() });
    assert_eq!(printed(&prj)[..before.len()], before[..]);
    assert_eq!(printed(&prj).last().unwrap(), &((10 * (before.len() + 1)).to_string(), "0000.NEW".to_string()));
    assert!(told(&prj).is_empty());
}

#[test]
fn the_number_of_a_part_no_longer_used_is_not_given_again() {
    let mut prj = sample::demo_project();
    add(&mut prj, "ZZZZ.LAST");
    prj.bill_numbers = numbered(&prj, Numbering::default());
    let last = prj.bill_numbers.numbers["ZZZZ.LAST"];
    for (_, d) in prj.devices.iter_mut() {
        d.parts.retain(|r| r.number != "ZZZZ.LAST");
    }
    add(&mut prj, "0000.NEW");
    let next = numbered(&prj, Numbering { only_missing: true, ..Default::default() });
    assert!(next.numbers["0000.NEW"] > last);
}

#[test]
fn what_is_below_a_part_without_a_number_has_none_either() {
    let mut prj = sample::demo_project();
    let component = openecraft_core::parts::Component { number: "ZZ.IN".into(), quantity: 1.0 };
    prj.parts.push(Part { number: "ZZ.SET".into(), components: vec![component], ..Default::default() });
    prj.bill_numbers = numbered(&prj, Numbering::default());
    add(&mut prj, "ZZ.SET");
    let position = |prj: &Project| {
        let table = builtin_analysis(prj).report(prj, ReportKind::BillOfMaterials).unwrap();
        table.rows.iter().find(|r| r[3] == "ZZ.IN").unwrap()[0].clone()
    };
    assert_eq!(position(&prj), "");
    prj.bill_numbers.numbers.insert("ZZ.SET".into(), 700);
    assert_eq!(position(&prj), "700.1");
}

#[test]
fn the_numbers_begin_again_per_manufacturer_and_one_given_twice_there_is_told() {
    let mut prj = sample::demo_project();
    prj.bill_numbers = numbered(&prj, Numbering { restart: Restart::Manufacturer, sort: SortBy::Description, ..Default::default() });
    let by = groups(&prj, &builtin_analysis(&prj), GroupBy::Manufacturer);
    for g in &by {
        assert_eq!(g.lines.iter().map(|l| l.position).collect::<Vec<_>>(), (1..=g.lines.len() as u32).map(Some).collect::<Vec<_>>(), "{}", g.title());
        assert!(g.lines.windows(2).all(|w| by_text(&w[0].description, &w[1].description) != Ordering::Greater), "{}", g.title());
    }
    assert!(told(&prj).is_empty(), "the same number at another manufacturer is none given twice");
    let two = by.iter().find(|g| g.lines.len() > 1).expect("a manufacturer with two parts");
    let (a, b) = (two.lines[0].part.clone(), two.lines[1].part.clone());
    prj.bill_numbers.numbers.insert(b.clone(), 1);
    assert!(matches!(&told(&prj)[..], [one] if one.contains(&a) && one.contains(&b)), "{:?}", told(&prj));
    assert_eq!(same_number(&prj, &a), [b.as_str()]);
    let line = lines(&prj).into_iter().find(|l| l.part == b).unwrap();
    assert_eq!(line.same_position, [a]);
}

#[test]
fn numbers_beyond_the_largest_are_refused_instead_of_given_twice() {
    let mut prj = sample::demo_project();
    let how = Numbering { start: MAX_NUMBER, ..Default::default() };
    assert!(number(&prj, lines(&prj), how).unwrap_err().contains(&MAX_NUMBER.to_string()));
    let first = lines(&prj)[0].part.clone();
    prj.bill_numbers.numbers.insert(first, MAX_NUMBER);
    assert!(number(&prj, lines(&prj), Numbering { only_missing: true, ..Default::default() }).is_err());
}
