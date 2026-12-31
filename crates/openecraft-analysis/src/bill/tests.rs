use super::*;
use crate::builtin_analysis;
use openecraft_core::cross_select;
use openecraft_core::sample;

/// Part and quantity over all groups.
fn totals(groups: &[Group]) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    for l in groups.iter().flat_map(|g| &g.lines) {
        *out.entry(l.part.clone()).or_default() += l.quantity;
    }
    out
}

#[test]
fn every_grouping_gives_the_quantities_of_the_report() {
    for prj in std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().take(4).map(|e| (e.build)())) {
        let an = builtin_analysis(&prj);
        let main: BTreeMap<String, f32> = bom_groups(&prj, &an.index, &an.wiring, &an.ends, &an.connections).into_iter().map(|(p, g)| (p, g.qty)).collect();
        assert!(!main.is_empty());
        // The report as it is printed names every one of the parts.
        let printed = cross_select::bom(&prj, &an);
        assert!(main.keys().all(|p| printed.iter().any(|l| l.part == *p)));
        for by in GroupBy::ALL {
            let now = totals(&groups(&prj, &an, by));
            assert_eq!(now.keys().collect::<Vec<_>>(), main.keys().collect::<Vec<_>>(), "{by:?}");
            assert!(main.iter().all(|(p, q)| (now[p] - q).abs() < 1e-2), "{by:?}");
        }
    }
}

#[test]
fn a_line_names_the_part_references_that_can_be_edited() {
    let prj = sample::demo_project();
    let an = builtin_analysis(&prj);
    let all = groups(&prj, &an, GroupBy::None);
    assert_eq!(all.len(), 1);
    let mut found = 0;
    for l in &all[0].lines {
        for u in l.uses.iter().filter(|u| u.index > 0) {
            let held = &prj.devices[&u.tag].parts[u.index - 1];
            assert_eq!((held.number.as_str(), held.count), (l.part.as_str(), u.count));
            found += 1;
        }
    }
    assert!(found > 3);
}

#[test]
fn a_part_is_split_by_the_location_of_its_devices() {
    let mut prj = sample::demo_project();
    let part = prj.devices.iter().find_map(|(_, d)| d.parts.first()).unwrap().clone();
    // They have no symbol: their part counts for the whole device.
    for tag in ["=A1+L1-Z1", "=A1+L1-Z2", "=A2+L2-Z1"] {
        prj.devices.insert(tag.into(), openecraft_core::model::DeviceData { parts: vec![openecraft_core::parts::PartRef { count: 2, total: true, id: 0, ..part.clone() }], ..Default::default() });
    }
    prj.sync_device_ids();
    let an = builtin_analysis(&prj);
    let by = groups(&prj, &an, GroupBy::Location);
    let of = |title: &str| by.iter().find(|g| g.title == title).and_then(|g| g.lines.iter().find(|l| l.part == part.number)).map(|l| (l.quantity, l.uses.len()));
    assert_eq!((of("+L1"), of("+L2")), (Some((4.0, 2)), Some((2.0, 1))));
    let by = groups(&prj, &an, GroupBy::Structure);
    assert!(by.iter().any(|g| g.title == "=A2+L2"));
    assert!(by.iter().position(|g| g.title.is_empty()).is_none_or(|i| i == by.len() - 1), "without a structure last");
}

/// What the report shows as position and part, without the components and cut pieces below a line.
fn printed(prj: &Project) -> Vec<(String, String)> {
    let table = builtin_analysis(prj).report(prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap();
    table.rows.iter().filter(|r| !r[3].is_empty() && !r[0].contains('.') && !r[9].contains(tr("incl."))).map(|r| (r[0].clone(), r[3].clone())).collect()
}

#[test]
fn item_numbers_stay_when_a_part_is_added_and_the_new_one_gets_the_next() {
    let mut prj = sample::demo_project();
    let counted = printed(&prj);
    assert_eq!(counted[0].0, "1", "without stored numbers the report counts");
    prj.bill_numbers = number(&prj, &builtin_analysis(&prj), Numbering { start: 10, step: 10, ..Default::default() });
    let before = printed(&prj);
    assert_eq!(before.iter().map(|r| &r.1).collect::<Vec<_>>(), counted.iter().map(|r| &r.1).collect::<Vec<_>>());
    assert!(before.iter().enumerate().all(|(i, r)| r.0 == (10 * (i + 1)).to_string()), "{before:?}");

    // A part whose number sorts first: the others keep theirs, it has none and is named by the check.
    let tag = prj.devices.iter().find(|(_, d)| !d.parts.is_empty()).unwrap().0.to_string();
    prj.devices.get_mut(&tag).unwrap().parts.push(openecraft_core::parts::PartRef { number: "0000.NEW".into(), count: 1, ..Default::default() });
    let now = printed(&prj);
    assert_eq!(now[..before.len()], before[..]);
    assert_eq!(now[before.len()..], [(String::new(), "0000.NEW".to_string())]);
    let parts: Vec<String> = now.iter().map(|r| r.1.clone()).collect();
    let told = number_problems(&prj, parts.iter());
    assert_eq!(told.len(), 1);
    assert!(told[0].message().contains("0000.NEW"));

    prj.bill_numbers = number(&prj, &builtin_analysis(&prj), Numbering { step: 10, only_missing: true, ..Default::default() });
    let last: u32 = before.last().unwrap().0.parse().unwrap();
    assert_eq!(printed(&prj).last().unwrap(), &((last + 10).to_string(), "0000.NEW".to_string()));
    assert!(number_problems(&prj, parts.iter()).is_empty());
}

#[test]
fn item_numbers_begin_again_per_manufacturer_and_a_number_given_twice_there_is_told() {
    let mut prj = sample::demo_project();
    let an = builtin_analysis(&prj);
    prj.bill_numbers = number(&prj, &an, Numbering { restart: Restart::Manufacturer, sort: SortBy::Description, ..Default::default() });
    let by = groups(&prj, &an, GroupBy::Manufacturer);
    assert!(by.iter().any(|g| g.lines.len() > 1));
    for g in &by {
        assert_eq!(g.lines.iter().map(|l| l.item).collect::<Vec<_>>(), (1..=g.lines.len() as u32).map(Some).collect::<Vec<_>>(), "{}", g.title);
        assert!(g.lines.windows(2).all(|w| w[1].description.is_empty() || natural_cmp(&w[0].description, &w[1].description) != Ordering::Greater), "{}", g.title);
    }
    let parts: Vec<String> = by.iter().flat_map(|g| &g.lines).map(|l| l.part.clone()).collect();
    assert!(number_problems(&prj, parts.iter()).is_empty(), "the same number at another manufacturer is none given twice");
    let two = by.iter().find(|g| g.lines.len() > 1).unwrap();
    prj.bill_numbers.numbers.insert(two.lines[1].part.clone(), 1);
    let told = number_problems(&prj, parts.iter());
    assert_eq!(told.len(), 1);
    assert!(two.lines[..2].iter().all(|l| told[0].message().contains(&l.part)));
}
