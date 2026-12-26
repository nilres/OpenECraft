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
fn an_accessory_of_an_accessory_stays_and_a_cycle_is_attached_again() {
    // Roadmap 2.22 PR 4: the bill of parts lists accessories of accessories; a sync keeps them.
    let mut prj = project();
    let acc = |number: &str, id: u64, of: u64| PartRef { id, role: PartRole::Accessory, accessory_of: of, ..row(number) };
    let rows = vec![PartRef { id: 101, ..row("K") }, acc("AUX", 102, 101), acc("COVER", 103, 102)];
    prj.devices.entry("-K1".into()).or_default().parts = rows.clone();
    assert!(settled(prj.devices.values()));
    prj.sync_device_ids();
    assert_eq!(prj.devices["-K1"].parts, rows);
    // Two accessories that accompany each other reach no part: both go to the part again.
    prj.devices.get_mut("-K1").unwrap().parts = vec![PartRef { id: 201, ..row("K") }, acc("AUX", 202, 203), acc("COVER", 203, 202)];
    assert!(!settled(prj.devices.values()));
    prj.sync_device_ids();
    assert_eq!(prj.devices["-K1"].parts.iter().map(|r| r.accessory_of).collect::<Vec<_>>(), [0, 201, 201]);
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
fn a_legacy_part_gets_its_id_in_one_normalize_and_a_second_takes_no_id() {
    let mut prj = project();
    prj.devices.entry("-K1".into()).or_default().part = "K".into();
    prj.normalize();
    let rows = prj.devices["-K1"].parts.clone();
    assert_eq!((rows.len(), rows[0].role), (1, PartRole::Main));
    assert!(rows[0].id != 0 && prj.device_ids_current());
    let next = prj.next_id;
    prj.normalize();
    assert_eq!((prj.next_id, &prj.devices["-K1"].parts), (next, &rows), "normalizing again changes nothing");
}

#[test]
fn a_copy_gets_new_ids_and_the_original_keeps_its_own() {
    let mut prj = project();
    prj.devices.entry("-K5".into()).or_default().parts = vec![row("K"), row("AUX")];
    prj.sync_device_ids();
    let original = prj.devices["-K5"].parts.clone();
    // The copy sorts before the original: it must not take the original's ids.
    let mut copy = original.clone();
    renew(&mut copy, &mut || prj.new_id());
    prj.devices.entry("-K0".into()).or_default().parts = copy;
    prj.sync_device_ids();
    assert_eq!(prj.devices["-K5"].parts, original);
    let copy = &prj.devices["-K0"].parts;
    assert!(copy[0].id != original[0].id && copy[1].accessory_of == copy[0].id);
}

#[test]
fn a_new_part_leaves_the_rows_of_the_other_devices_shared() {
    let mut prj = project();
    for n in 0..50 {
        prj.devices.insert(format!("-S{n}"), DeviceData { parts: vec![row("A")], ..Default::default() });
    }
    prj.settle_part_refs();
    let before = prj.clone();
    prj.devices.get_mut("-S7").unwrap().parts.push(row("B"));
    prj.settle_part_refs();
    let shared = |tag: &str| std::sync::Arc::ptr_eq(before.devices.shared(tag).unwrap(), prj.devices.shared(tag).unwrap());
    let changed: Vec<&String> = before.devices.keys().filter(|tag| !shared(tag)).collect();
    assert_eq!(changed, ["-S7"]);
    assert!(settled(prj.devices.values()));
    assert_eq!(prj.devices["-S7"].parts[0], before.devices["-S7"].parts[0]);
}
