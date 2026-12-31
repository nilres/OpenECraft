use super::*;
use crate::model::PartRef;
use crate::parts::{Component, Part, PartRole};

fn row(number: &str, id: u64, role: PartRole, accessory_of: u64) -> PartRef {
    PartRef { number: number.into(), count: 1, total: true, id, role, accessory_of, ..Default::default() }
}

/// An accessory is a row of its own, an accessory of an accessory too, each with its own id; a
/// device left out of the bill of materials is left out of the bill of parts.
#[test]
fn accessories_are_rows_and_excluded_devices_are_left_out() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.K".into(), components: vec![Component { number: "T.COIL".into(), quantity: 1.0, ..Default::default() }], ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("T.K", 11, PartRole::Further, 0), row("T.AUX", 12, PartRole::Accessory, 11), row("T.SEAL", 13, PartRole::Accessory, 12)];
    prj.devices.entry("-K2".into()).or_default().parts = vec![row("T.K", 21, PartRole::Further, 0)];
    prj.devices.entry("-K2".into()).or_default().values.insert("device.exclude_from_bom".into(), "true".into());
    prj.sync_device_ids();
    let rows = bill_of_parts(&prj, &Index::build(&prj), Scope::Project);
    let got: Vec<(&str, u64, &str, usize)> = rows.iter().map(|r| (r.tag.as_str(), r.row, r.part.as_str(), r.within.len())).collect();
    assert_eq!(got, [("-K1", 11, "T.K", 0), ("-K1", 11, "T.COIL", 1), ("-K1", 12, "T.AUX", 0), ("-K1", 13, "T.SEAL", 0)]);
    assert!(bill_of_parts(&prj, &Index::build(&prj), Scope::Devices(&["-K2".to_string()])).is_empty());
}

/// The parts of the devices of a module are its components: they are not counted a second time (roadmap F04.13).
#[test]
fn the_parts_of_a_module_are_billed_with_it() {
    let mut prj = Project::default();
    let components = vec![Component { number: "T.K".into(), tag: "-K1".into(), ..Default::default() }];
    prj.parts = vec![Part { number: "T.M".into(), components, ..Default::default() }, Part { number: "T.K".into(), ..Default::default() }];
    prj.devices.entry("-A1".into()).or_default().parts = vec![row("T.M", 11, PartRole::Further, 0)];
    prj.devices.entry("-A1-K1".into()).or_default().parts = vec![row("T.K", 12, PartRole::Further, 0)];
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("T.K", 13, PartRole::Further, 0)];
    prj.sync_device_ids();
    let bill = |prj: &Project, scope: Scope| -> Vec<(String, String, f32, usize)> { bill_of_parts(prj, &Index::build(prj), scope).into_iter().map(|r| (r.tag, r.part, r.quantity, r.within.len())).collect() };
    let line = |tag: &str, part: &str, quantity: f32, within: usize| (tag.to_string(), part.to_string(), quantity, within);
    assert_eq!(bill(&prj, Scope::Project), [line("-A1", "T.M", 1.0, 0), line("-A1", "T.K", 1.0, 1), line("-K1", "T.K", 1.0, 0)]);
    // More than the module has is ordered beside it, and the device alone has its part.
    prj.devices.get_mut("-A1-K1").unwrap().parts[0].count = 3;
    assert!(bill(&prj, Scope::Project).contains(&line("-A1-K1", "T.K", 2.0, 0)));
    assert_eq!(bill(&prj, Scope::Devices(&["-A1-K1".to_string()])), [line("-A1-K1", "T.K", 3.0, 0)]);
    // So has the one of a module left out of the bill of materials.
    prj.devices.get_mut("-A1").unwrap().values.insert("device.exclude_from_bom".into(), "true".into());
    assert_eq!(bill(&prj, Scope::Project), [line("-A1-K1", "T.K", 3.0, 0), line("-K1", "T.K", 1.0, 0)]);
}
