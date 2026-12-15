use super::*;
use crate::model::{ByDevice, DeviceData};
use std::sync::Arc;

fn row(description: &str) -> Option<Box<DeviceData>> {
    Some(Box::new(DeviceData { description: description.into(), ..Default::default() }))
}

fn tags(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|t| t.to_string()).collect()
}

fn devices_field(list: &[&str]) -> Arc<FieldValue> {
    Arc::new(FieldValue::devices(list.iter().map(|t| (t.to_string(), DeviceData::default())).collect::<ByDevice<DeviceData>>()))
}

#[test]
fn device_ops_name_their_rows() {
    let ops = vec![
        Op::Typed(TypedOp::Device { tag: "-K1".into(), before: None, after: row("new") }),
        Op::Typed(TypedOp::Device { tag: "-K2".into(), before: row("a"), after: row("b") }),
        Op::Typed(TypedOp::DeviceId { tag: "-K3".into(), before: None, after: Some(7) }),
        Op::Typed(TypedOp::RenameDevice { id: 9, before: "-Q1".into(), after: "-Q2".into() }),
        // Ops on pages and other fields name no rows.
        Op::Typed(TypedOp::Allocate { group: "g".into(), scope: "s".into(), value: String::new(), before: None, after: Some(1) }),
    ];
    let rows = TouchedRows::of_ops(&ops);
    assert_eq!(rows.keys("devices"), Some(&tags(&["-K1", "-K2", "-K3", "-Q1", "-Q2"])));
    let inverse: Vec<Op> = ops.iter().rev().map(Op::inverse).collect();
    assert_eq!(TouchedRows::of_ops(&inverse), rows, "undo names the same rows");
    // Nothing changed: no rows, but known.
    assert_eq!(TouchedRows::default().keys("devices"), Some(&BTreeSet::new()));
    // Only the device table is keyed.
    assert_eq!(rows.keys("parts"), None);
}

#[test]
fn a_whole_table_or_a_patch_makes_the_rows_unknown() {
    let set = Op::Typed(TypedOp::SetField { before: devices_field(&[]), after: devices_field(&["-K1"]) });
    assert_eq!(TouchedRows::of_ops(std::slice::from_ref(&set)).keys("devices"), None);
    let patch = Patch { changes: vec![Change { before: devices_field(&[]), after: devices_field(&["-K1"]) }] };
    assert_eq!(TouchedRows::of_ops(&[Op::Rebase(Box::new(patch.clone()))]).keys("devices"), None);
    assert_eq!(TouchedRows::of_patch(&patch).keys("devices"), None);
    assert_eq!(TouchedRows::of_ops(&[Op::ReplaceProject]).keys("devices"), None);
    // Another field set whole leaves the rows known.
    let info = |name: &str| Arc::new(FieldValue::info(crate::model::ProjectInfo { name: name.into(), ..Default::default() }));
    assert_eq!(TouchedRows::of_ops(&[Op::Typed(TypedOp::SetField { before: info("a"), after: info("b") })]).keys("devices"), Some(&BTreeSet::new()));
    // Whole stays whole, whichever side is joined.
    let keyed = TouchedRows::of_ops(&[Op::Typed(TypedOp::Device { tag: "-K1".into(), before: None, after: row("") })]);
    let whole = TouchedRows::of_ops(&[set]);
    let mut joined = keyed.clone();
    joined.extend(&whole);
    assert_eq!(joined.keys("devices"), None);
    let mut joined = whole.clone();
    joined.extend(&keyed);
    assert_eq!(joined.keys("devices"), None);
    let mut joined = keyed.clone();
    joined.extend(&TouchedRows::all());
    assert_eq!(joined.keys("devices"), None);
}
