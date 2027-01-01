use super::*;
use crate::builtin_analysis;
use openecraft_core::cross_select;
use openecraft_core::model::{Cable, DeviceData, ReportKind};
use openecraft_core::parts::{Part, PartRef};
use openecraft_core::sample;

/// Part and quantity over all groups.
fn totals(groups: &[Group]) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    for l in groups.iter().flat_map(|g| &g.lines) {
        *out.entry(l.part.clone()).or_default() += l.quantity;
    }
    out
}

fn line<'a>(groups: &'a [Group], title: &str, part: &str) -> Option<&'a Line> {
    groups.iter().find(|g| g.title == title)?.lines.iter().find(|l| l.part == part)
}

/// A device without a symbol: its part counts for the whole device.
fn device(prj: &mut Project, tag: &str, part: &str, count: u32) {
    prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: part.into(), count, total: true, ..Default::default() }], ..Default::default() });
    prj.sync_device_ids();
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
            assert_eq!((held.number.as_str(), held.count, held.id), (l.part.as_str(), u.count, u.id));
            found += 1;
        }
    }
    assert!(found > 3);
}

#[test]
fn a_part_is_split_by_the_location_of_its_devices() {
    let mut prj = sample::demo_project();
    prj.parts.push(Part { number: "ZZ-1".into(), ..Default::default() });
    for tag in ["=A1+L1-Z1", "=A1+L1-Z2", "=A2+L2-Z1"] {
        device(&mut prj, tag, "ZZ-1", 2);
    }
    let an = builtin_analysis(&prj);
    let by = groups(&prj, &an, GroupBy::Location);
    let of = |title: &str| line(&by, title, "ZZ-1").map(|l| (l.quantity, l.uses.len()));
    assert_eq!((of("+L1"), of("+L2")), (Some((4.0, 2)), Some((2.0, 1))));
    let by = groups(&prj, &an, GroupBy::Structure);
    assert!(line(&by, "=A2+L2", "ZZ-1").is_some());
    assert!(by.iter().position(|g| g.title.is_empty()).is_none_or(|i| i == by.len() - 1), "without a structure last");
}

/// The structure box around a device gives its location, as on the sheet.
#[test]
fn the_location_of_a_device_comes_from_the_box_around_it() {
    use openecraft_core::geom::p;
    use openecraft_core::model::structure::StructureBox;
    let mut prj = Project::default();
    prj.parts.push(Part { number: "ZZ-1".into(), ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: p(50.0, 50.0), ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].structure_boxes.push(StructureBox { id, a: p(20.0, 20.0), b: p(90.0, 90.0), structure: Dt::parse("+FIELD"), ..Default::default() });
    device(&mut prj, "-K1", "ZZ-1", 1);
    let by = groups(&prj, &builtin_analysis(&prj), GroupBy::Location);
    assert!(line(&by, "+FIELD", "ZZ-1").is_some(), "{by:?}");
}

/// The report writes `?` for it; 0 would be read as nothing to order.
#[test]
fn a_metered_cable_without_a_length_is_not_zero() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "ZZ-W".into(), quantity_unit: "m".into(), ..Default::default() });
    let cable = |tag: &str, length: f32| Cable { tag: tag.into(), part: "ZZ-W".into(), length, ..Default::default() };
    prj.cables.push(cable("-W1", 0.0));
    let text = |prj: &Project| {
        let all = groups(prj, &builtin_analysis(prj), GroupBy::None);
        let l = line(&all, "", "ZZ-W").unwrap();
        (l.quantity_text(), l.others.clone())
    };
    assert_eq!(text(&prj), ("?".to_string(), vec!["-W1".to_string()]));
    prj.cables.push(cable("-W2", 12.0));
    assert_eq!(text(&prj).0, "12 + ?");
    let printed = builtin_analysis(&prj).report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert!(printed.rows.iter().any(|r| r.iter().any(|c| c == "12 + ?")), "as the report");
}

/// A cable with the tag of a device that needs the same part is not lost behind it.
#[test]
fn a_cable_named_like_a_device_stays_in_the_list() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "ZZ-1".into(), ..Default::default() });
    device(&mut prj, "-W1", "ZZ-1", 1);
    prj.cables.push(Cable { tag: "-W1".into(), part: "ZZ-1".into(), ..Default::default() });
    let all = groups(&prj, &builtin_analysis(&prj), GroupBy::None);
    let l = line(&all, "", "ZZ-1").unwrap();
    assert_eq!((l.quantity, l.uses.len(), l.others.as_slice()), (2.0, 1, ["-W1".to_string()].as_slice()));
}

#[test]
fn part_numbers_that_differ_in_case_or_spaces_name_each_other() {
    let mut prj = Project::default();
    for (tag, part) in [("-K1", "ZZ 10-a"), ("-K2", "zz 10-A"), ("-K3", "ZZ10-A"), ("-K4", "ZZ 11")] {
        device(&mut prj, tag, part, 1);
    }
    let all = groups(&prj, &builtin_analysis(&prj), GroupBy::None);
    assert_eq!(line(&all, "", "ZZ 10-a").unwrap().alike.len(), 2);
    assert!(line(&all, "", "ZZ 11").unwrap().alike.is_empty());
    assert!(!line(&all, "", "ZZ 11").unwrap().known);
}

#[test]
fn a_part_something_names_is_none_without_a_device() {
    use openecraft_core::model::harness::{End, ExtraPart, Harness};
    use openecraft_core::model::preplanning::{PlannedDevice, Segment};
    use openecraft_core::parts::{accessory, Component};
    let mut prj = Project::default();
    let part = |number: &str| Part { number: number.into(), ..Default::default() };
    let variant = |number: &str, of: &str| Part { variant_of: of.into(), ..part(number) };
    let set = Part { components: vec![Component { number: "IN SET".into(), quantity: 1.0 }], ..part("SET") };
    prj.parts.extend([set, accessory::new_list("LIST".into(), "Contacts"), variant("RED", "LAMP"), variant("LAMP", "BASE")]);
    prj.parts.extend(["IN SET", "BASE", "LEFT OUT", "CABLE", "SEAL", "CLIP", "PLANNED", "SPARE 10", "SPARE 9"].map(part));
    device(&mut prj, "-K1", "SET", 1);
    device(&mut prj, "-K2", "RED", 1);
    // None of it is needed, but it is at a device.
    device(&mut prj, "-K3", "LEFT OUT", 0);
    prj.cables.push(Cable { tag: "-W1".into(), part: "CABLE".into(), ..Default::default() });
    let ends = vec![End { seal: "SEAL".into(), ..Default::default() }];
    let parts = vec![ExtraPart { part: "CLIP".into(), ..Default::default() }];
    prj.harnesses.push(Harness { tag: "-WH1".into(), ends, parts, ..Default::default() });
    let devices = vec![PlannedDevice { part: "PLANNED".into(), ..Default::default() }];
    prj.preplanning.segments.push(Segment { devices, ..Default::default() });
    let spare = |prj: &Project| without_device(prj, &groups(prj, &builtin_analysis(prj), GroupBy::None)).into_iter().map(|l| l.part).collect::<Vec<_>>();
    assert_eq!(spare(&prj), ["SPARE 9", "SPARE 10"]);
}
