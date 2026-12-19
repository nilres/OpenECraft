use super::*;
use crate::model::Project;

fn row(number: &str) -> PartRef {
    PartRef { number: number.into(), ..Default::default() }
}

fn project() -> Project {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "K".into(), accessories: vec!["AUX".into()], ..Default::default() });
    prj.parts.push(Part { number: "AUX".into(), accessory: true, ..Default::default() });
    prj.parts.push(Part { number: "COVER".into(), accessory: true, fits: vec!["M".into()], ..Default::default() });
    prj.parts.push(Part { number: "M".into(), ..Default::default() });
    prj
}

fn roles(prj: &Project, tag: &str) -> Vec<(String, PartRole, Option<String>)> {
    let rows = &prj.devices[tag].parts;
    let number = |id: u64| rows.iter().find(|r| r.id == id).map(|r| r.number.clone());
    rows.iter().map(|r| (r.number.clone(), r.role, number(r.accessory_of))).collect()
}

#[test]
fn rows_get_ids_and_roles_from_their_part_data() {
    let mut prj = project();
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("K"), row("M"), row("COVER"), row("AUX")];
    prj.devices.entry("-X1".into()).or_default().parts = vec![PartRef { total: true, ..row("END") }];
    assert!(!prj.device_ids_current());
    prj.sync_device_ids();
    assert!(prj.device_ids_current());
    let s = |t: &str| Some(t.to_string());
    assert_eq!(
        roles(&prj, "-K1"),
        [
            ("K".into(), PartRole::Main, None),
            ("M".into(), PartRole::Further, None),
            ("COVER".into(), PartRole::Accessory, s("M")),
            ("AUX".into(), PartRole::Accessory, s("K")),
        ]
    );
    assert_eq!(roles(&prj, "-X1"), [("END".into(), PartRole::Further, None)], "a part counted once for the whole strip is no main part");
    let ids: BTreeSet<u64> = prj.devices.values().flat_map(|d| &d.parts).map(|r| r.id).collect();
    assert_eq!(ids.len(), 5);
    assert!(!ids.contains(&0));
}

#[test]
fn a_rename_keeps_the_ids_and_a_second_sync_changes_nothing() {
    let mut prj = project();
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("K"), row("AUX")];
    prj.sync_device_ids();
    let before = prj.devices["-K1"].parts.clone();
    prj.devices.rename("-K1", "-K5");
    prj.sync_device_ids();
    assert_eq!(prj.devices["-K5"].parts, before);
}

#[test]
fn a_pasted_row_gets_a_new_id_and_its_accessory_follows() {
    let mut prj = project();
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("K"), row("AUX")];
    prj.sync_device_ids();
    let copy = prj.devices["-K1"].clone();
    prj.devices.insert("-K2".into(), copy);
    assert!(!prj.device_ids_current(), "two rows with one id");
    prj.sync_device_ids();
    let (a, b) = (&prj.devices["-K1"].parts, &prj.devices["-K2"].parts);
    assert_ne!(a[0].id, b[0].id);
    assert_eq!(b[1].accessory_of, b[0].id);
    assert_eq!(a[1].accessory_of, a[0].id);
}

#[test]
fn one_main_part_and_an_accessory_without_its_row_is_attached_again() {
    let mut prj = project();
    let rows = vec![PartRef { id: 7, ..row("K") }, PartRef { id: 8, ..row("M") }, PartRef { id: 9, role: PartRole::Accessory, accessory_of: 99, ..row("AUX") }];
    prj.devices.entry("-K1".into()).or_default().parts = rows;
    prj.sync_device_ids();
    assert_eq!(roles(&prj, "-K1"), [("K".into(), PartRole::Main, None), ("M".into(), PartRole::Further, None), ("AUX".into(), PartRole::Accessory, Some("K".into()))]);
}

#[test]
fn removing_a_row_takes_its_accessories() {
    let rows = vec![
        PartRef { id: 1, ..row("K") },
        PartRef { id: 2, role: PartRole::Accessory, accessory_of: 1, ..row("AUX") },
        PartRef { id: 3, role: PartRole::Accessory, accessory_of: 2, ..row("AUX2") },
        PartRef { id: 4, role: PartRole::Further, ..row("M") },
    ];
    assert_eq!(with_accessories(&rows, 1), BTreeSet::from([1, 2, 3]));
    assert_eq!(with_accessories(&rows, 4), BTreeSet::from([4]));
}

#[test]
fn a_project_with_part_references_is_written_in_the_newest_format() {
    let mut prj = project();
    assert_ne!(prj.file_format(), crate::model::NEWEST_FORMAT);
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("K")];
    assert_eq!(prj.file_format(), crate::model::NEWEST_FORMAT);
}
