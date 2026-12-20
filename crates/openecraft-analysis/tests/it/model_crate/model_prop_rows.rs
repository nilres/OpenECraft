#![allow(unused_imports)]
use openecraft_core::model::prop_rows::*;
// uses of the module
use openecraft_core::model::prop_value::{self, PropValue};
use openecraft_core::model::properties::PropId;
use openecraft_core::units::UnitGroup;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use openecraft_core::history::History;
use openecraft_core::model::{DeviceData, Project, SymbolInst};
use openecraft_core::properties::{self, DataType, Object, ObjectClass, PropDef};

fn project() -> Project {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 11, sym: "term".into(), tag: "-X1".into(), label: "1".into(), ..Default::default() });
    prj.cables.push(openecraft_core::model::Cable { id: 20, tag: "-W1".into(), ..Default::default() });
    prj.normalize();
    prj
}

fn define(prj: &mut Project, key: &str, ty: DataType, group: &str, class: ObjectClass) -> PropId {
    let d = PropDef { key: key.into(), name: key.into(), class, ty, unit_group: group.into(), unit: if group.is_empty() { "" } else { "kW" }.into(), ..Default::default() };
    properties::define(prj, d).unwrap();
    properties::all_defs(prj).find(|d| d.key == key).unwrap().id
}

#[test]
fn values_encode_and_decode_every_type() {
    for v in [
        PropValue::Text("a b".into()),
        PropValue::Int(-4),
        PropValue::Real(2.5),
        PropValue::Bool(true),
        PropValue::Date("2026-12-01".into()),
        PropValue::DateTime("2026-12-01T10:30".into()),
        PropValue::Quantity { si: 5500.0, group: UnitGroup::Power },
    ] {
        assert_eq!(decode(&encode(&v)), Some(v.clone()), "{v:?}");
    }
    assert_eq!(decode(&json!({ "text": 1 })), None);
    assert_eq!(decode(&json!({ "hologram": 1 })), None);
    assert_eq!(decode(&json!({ "quantity": 1.0, "group": "luminosity" })), None);
}

#[test]
fn rows_are_written_as_the_records_of_encode() {
    let values = [
        PropValue::Text("a \"b\"".into()),
        PropValue::Int(-4),
        PropValue::Real(2.5),
        PropValue::Real(f64::NAN),
        PropValue::Bool(true),
        PropValue::Date("2026-12-01".into()),
        PropValue::DateTime("2026-12-01T10:30".into()),
        PropValue::Quantity { si: 5500.0, group: UnitGroup::Power },
    ];
    let mut rows = PropRows::default();
    let mut expected = Vec::new();
    for (i, v) in values.iter().enumerate() {
        let index = (i % 3) as u16;
        rows.set(7 + i as u64, PropId(65536 + i as u64), index, Some(v.clone()));
        let mut record = json!({ "object": 7 + i as u64, "prop": format!("0.{}", 65536 + i), "value": encode(v) });
        if index > 0 {
            record["index"] = json!(index);
        }
        expected.push(record);
    }
    // Written straight to the file, as the JSON objects of the records were before (keys sorted).
    assert_eq!(serde_json::to_string(&rows).unwrap(), serde_json::to_string(&expected).unwrap());
    let back: PropRows = serde_json::from_str(&serde_json::to_string(&rows).unwrap()).unwrap();
    assert_eq!(back.len(), values.len());
}

#[test]
fn a_row_is_text_for_the_text_api() {
    assert_eq!(text_of(&PropValue::Quantity { si: 5500.0, group: UnitGroup::Power }), "5500");
    assert_eq!(text_of(&PropValue::Bool(false)), "false");
}

#[test]
fn custom_unit_and_built_in_values_are_rows() {
    let mut prj = project();
    let power = define(&mut prj, "user.power", DataType::Quantity, "power", ObjectClass::Device);
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.power", "5,5 kW").unwrap();
    properties::set(&mut prj, &device, "user.note", "hello").unwrap();
    properties::set(&mut prj, &device, "device.technical", "built in").unwrap();
    let id = prj.device_id("-M1").unwrap();
    assert_eq!(prj.property_rows.get(id, power, 0), Some(&PropValue::Quantity { si: 5500.0, group: UnitGroup::Power }));
    assert_eq!(prj.property_rows.get(id, note, 0), Some(&PropValue::Text("hello".into())));
    let technical = properties::def(&prj, "device.technical").unwrap().id;
    assert_eq!(prj.property_rows.get(id, technical, 0), Some(&PropValue::Text("built in".into())));
    assert!(prj.devices.get("-M1").is_none_or(|d| d.values.is_empty()));
    assert_eq!(properties::get(&prj, &device, "user.power"), "5500");
    assert_eq!(properties::display(&prj, &device, "user.power"), "5.5 kW");
    assert_eq!(properties::origin(&prj, &device, "user.note"), properties::Origin::Stored);

    // Every kind of object has its own id; the project is 0.
    let (project_note, page_note, cable_note) = (
        define(&mut prj, "user.project_note", DataType::Text, "", ObjectClass::Project),
        define(&mut prj, "user.page_note", DataType::Text, "", ObjectClass::Page),
        define(&mut prj, "user.cable_note", DataType::Text, "", ObjectClass::Cable),
    );
    properties::set(&mut prj, &Object::Project, "user.project_note", "p").unwrap();
    let page = prj.pages[0].id;
    properties::set(&mut prj, &Object::Page(page), "user.page_note", "pg").unwrap();
    properties::set(&mut prj, &Object::Cable("-W1".into()), "user.cable_note", "c").unwrap();
    assert_eq!(prj.property_rows.get(0, project_note, 0), Some(&PropValue::Text("p".into())));
    assert_eq!(prj.property_rows.get(page, page_note, 0), Some(&PropValue::Text("pg".into())));
    assert_eq!(prj.property_rows.get(20, cable_note, 0), Some(&PropValue::Text("c".into())));
    assert!(properties::set(&mut prj, &Object::Cable("-W9".into()), "user.cable_note", "x").is_err());
    assert!(properties::set(&mut prj, &Object::Page(9999), "user.page_note", "x").is_err());

    // Cleared again: the row is gone.
    properties::set(&mut prj, &device, "user.note", "").unwrap();
    assert_eq!(prj.property_rows.get(id, note, 0), None);
    assert_eq!(properties::get(&prj, &device, "user.note"), "");
}

#[test]
fn rows_win_over_text_in_the_maps_and_a_write_removes_the_text() {
    let mut prj = project();
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    let device = Object::Device("-M1".into());
    prj.devices.entry("-M1".into()).or_default().values.insert("user.note".into(), "old text".into());
    assert_eq!(properties::get(&prj, &device, "user.note"), "old text", "a value of an older writer is still read");
    properties::set(&mut prj, &device, "user.note", "new").unwrap();
    assert_eq!(properties::get(&prj, &device, "user.note"), "new");
    assert!(!prj.devices["-M1"].values.contains_key("user.note"));
    properties::set(&mut prj, &device, "user.note", "").unwrap();
    assert_eq!(properties::get(&prj, &device, "user.note"), "", "no stale text comes back");
    assert!(!prj.property_rows.has_prop(note));
}

#[test]
fn indexed_properties_have_a_row_per_index() {
    let mut prj = project();
    let d = PropDef { key: "user.tap".into(), name: "Tap".into(), class: ObjectClass::Device, ty: DataType::Integer, indices: 3, ..Default::default() };
    properties::define(&mut prj, d).unwrap();
    let id = properties::all_defs(&prj).find(|d| d.key == "user.tap").unwrap().id;
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.tap[1]", "7").unwrap();
    properties::set(&mut prj, &device, "user.tap[3]", "9").unwrap();
    let object = prj.device_id("-M1").unwrap();
    assert_eq!(prj.property_rows.get(object, id, 3), Some(&PropValue::Int(9)));
    assert_eq!(properties::get(&prj, &device, "user.tap[1]"), "7");
    assert_eq!(properties::get(&prj, &device, "user.tap[2]"), "");
    assert!(properties::set(&mut prj, &device, "user.tap[4]", "1").is_err());
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(properties::get(&back, &device, "user.tap[3]"), "9");
}

#[test]
fn rows_are_saved_and_reloaded_equal() {
    let mut prj = project();
    define(&mut prj, "user.power", DataType::Quantity, "power", ObjectClass::Device);
    define(&mut prj, "user.on", DataType::Bool, "", ObjectClass::Device);
    properties::set(&mut prj, &Object::Device("-M1".into()), "user.power", "2 kW").unwrap();
    define(&mut prj, "user.page_on", DataType::Bool, "", ObjectClass::Page);
    let page = prj.pages[0].id;
    properties::set(&mut prj, &Object::Page(page), "user.page_on", "yes").unwrap();
    let json = prj.to_json();
    assert!(json.contains("property_rows") && !json.contains("\"user.power\": \"2000\""));
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back.property_rows, prj.property_rows);
    assert_eq!(back.format, openecraft_core::model::NEWEST_FORMAT, "property ids need the newest format");
    assert_eq!(Project { format: prj.format, ..back }, prj);
    assert!(!Project::default().to_json().contains("property_rows"), "an empty table is not written");
    // As split files, in the index.
    let (joined, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&prj).unwrap()).unwrap();
    assert_eq!(joined.property_rows, prj.property_rows);
}

#[test]
fn a_device_that_has_only_a_custom_value_keeps_it() {
    let mut prj = project();
    define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    let device = Object::Device("-K9".into());
    properties::set(&mut prj, &device, "user.note", "alone").unwrap();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(properties::get(&back, &device, "user.note"), "alone");
    properties::set(&mut prj, &device, "user.note", "").unwrap();
    assert!(!prj.devices.contains_key("-K9"), "the empty device entry is dropped as before");
}

#[test]
fn undo_and_redo_restore_rows() {
    let mut prj = project();
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    let mut history = History::new(&prj);
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.note", "one").unwrap();
    super::commit(&mut history, &prj);
    properties::set(&mut prj, &device, "user.note", "two").unwrap();
    super::commit(&mut history, &prj);
    assert_eq!(history.undo_steps(), 2);
    history.undo(&mut prj);
    assert_eq!(properties::get(&prj, &device, "user.note"), "one");
    history.undo(&mut prj);
    assert_eq!(properties::get(&prj, &device, "user.note"), "");
    assert!(!prj.property_rows.has_prop(note));
    history.redo(&mut prj);
    history.redo(&mut prj);
    assert_eq!(properties::get(&prj, &device, "user.note"), "two");
}

#[test]
fn deleting_an_object_drops_its_rows_when_the_project_is_written() {
    let mut prj = project();
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Function);
    properties::set(&mut prj, &Object::Function(10), "user.note", "gone soon").unwrap();
    properties::set(&mut prj, &Object::Function(11), "user.note", "stays").unwrap();
    let cable_note = define(&mut prj, "user.cable_note", DataType::Text, "", ObjectClass::Cable);
    properties::set(&mut prj, &Object::Cable("-W1".into()), "user.cable_note", "cable").unwrap();
    // Still there while the object is, also after an undo of its deletion.
    prj.pages[0].symbols.retain(|s| s.id != 10);
    prj.cables.clear();
    assert!(prj.property_rows.get(10, note, 0).is_some(), "the live project keeps them, so an undo is exact");
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.property_rows.get(10, note, 0), None);
    assert_eq!(back.property_rows.get(20, cable_note, 0), None);
    assert!(back.property_rows.get(11, note, 0).is_some());
    let files = openecraft_core::archive::archive_with(&prj, &openecraft_core::archive::ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(openecraft_core::archive::restore(&files).unwrap().0.property_rows.len(), 1);
}

#[test]
fn deleting_a_definition_keeps_the_rows_hidden_and_a_new_property_does_not_inherit_them() {
    let mut prj = project();
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.note", "kept").unwrap();
    properties::undefine(&mut prj, "user.note").unwrap();
    assert!(properties::get(&prj, &device, "user.note").is_empty());
    assert_eq!(properties::unknown_rows(&prj), 1);
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.property_rows, prj.property_rows, "hidden rows are written back");
    // Another property takes the place of the first one: not its id.
    let other = define(&mut prj, "user.other", DataType::Text, "", ObjectClass::Device);
    assert_ne!(other, note);
    assert_eq!(properties::get(&prj, &device, "user.other"), "");
}

#[test]
fn unknown_rows_and_unknown_shapes_load_untouched_and_are_written_back() {
    let mut prj = project();
    define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Project);
    properties::set(&mut prj, &Object::Project, "user.note", "known").unwrap();
    let json = prj.to_json();
    // Rows of a removed property or a plugin: a property this version lacks, a value shape it
    // does not know, a record with a field it does not know, a record without an object.
    let mut file: Value = serde_json::from_str(&json).unwrap();
    let rows = file["property_rows"].as_array_mut().unwrap();
    let extra = [
        json!({ "object": 10, "prop": "61.4000000", "value": { "text": "from the future" } }),
        json!({ "object": 10, "prop": "0.65536", "index": 2, "value": { "tensor": [1, 2] } }),
        json!({ "object": 11, "prop": "0.65536", "value": { "text": "x" }, "unit_display": "mm" }),
        json!({ "note": "no key at all" }),
    ];
    rows.extend(extra.iter().cloned());
    let text = serde_json::to_string(&file).unwrap();
    let (loaded, _) = openecraft_core::archive::convert(&text).unwrap();
    assert_eq!(loaded.property_rows.len(), 5);
    assert_eq!(properties::unknown_rows(&loaded), 4, "none of the four is explained or readable");
    let written: Value = serde_json::from_str(&loaded.to_json()).unwrap();
    let written_rows = written["property_rows"].as_array().unwrap();
    for record in &extra {
        assert!(written_rows.contains(record), "{record} was lost");
    }
    assert_eq!(written_rows.len(), 5);
    // A second round changes nothing.
    let again = Project::from_json(&loaded.to_json()).unwrap();
    assert_eq!(again.property_rows, loaded.property_rows);
}

#[test]
fn rows_of_unknown_properties_survive_when_their_object_is_gone() {
    let mut prj = project();
    let text = serde_json::json!([{ "object": 777, "prop": 4000000, "value": { "text": "orphan" } }]);
    prj.property_rows = serde_json::from_value(text).unwrap();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.property_rows.len(), 1);
}

#[test]
fn copying_values_copies_rows() {
    let mut prj = project();
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Function);
    properties::set(&mut prj, &Object::Function(10), "user.note", "copy me").unwrap();
    assert_eq!(properties::copy_values(&mut prj, &Object::Function(10), &[Object::Function(11)]), 1);
    assert_eq!(prj.property_rows.get(11, note, 0), Some(&PropValue::Text("copy me".into())));
}

#[test]
fn pasted_objects_bring_their_custom_values() {
    let mut prj = project();
    define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Function);
    define(&mut prj, "user.dev_note", DataType::Text, "", ObjectClass::Device);
    properties::set(&mut prj, &Object::Function(10), "user.note", "copied").unwrap();
    properties::set(&mut prj, &Object::Device("-M1".into()), "user.dev_note", "device").unwrap();
    let mut clip = openecraft_core::ops::copy(&prj.pages[0], &std::collections::BTreeSet::from([10]));
    clip.include_project_data(&prj);
    let at = openecraft_core::geom::p(300.0, 300.0);
    let new_ids = openecraft_core::ops::paste(&mut prj, 0, &clip, at);
    let pasted = prj.pages[0].symbols.iter().find(|s| new_ids.contains(&s.id) && s.sym == "motor3").unwrap();
    assert_ne!(pasted.id, 10);
    let pasted = (Object::Function(pasted.id), Object::Device(pasted.tag.clone()));
    assert_eq!(properties::get(&prj, &pasted.0, "user.note"), "copied");
    assert_eq!(properties::get(&prj, &pasted.1, "user.dev_note"), "device");
    assert_eq!(properties::get(&prj, &Object::Function(10), "user.note"), "copied");
}

#[test]
fn a_device_without_data_gets_an_id_for_its_row() {
    let mut prj = project();
    define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    prj.devices.insert("-Q1".into(), DeviceData::default());
    prj.devices.remove("-Q1");
    properties::set(&mut prj, &Object::Device("-Q1".into()), "user.note", "x").unwrap();
    assert!(prj.device_id("-Q1").is_some());
    assert_eq!(properties::get(&prj, &Object::Device("-Q1".into()), "user.note"), "x");
}

#[test]
fn the_default_of_a_custom_quantity_is_stored_in_si() {
    let mut prj = project();
    let d = PropDef { key: "user.p".into(), name: "P".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), default: "2 kW".into(), ..Default::default() };
    properties::define(&mut prj, d.clone()).unwrap();
    assert_eq!(properties::get(&prj, &Object::Device("-M1".into()), "user.p"), "2000");
    assert_eq!(properties::display(&prj, &Object::Device("-M1".into()), "user.p"), "2 kW");
    assert!(properties::define(&mut prj, PropDef { default: "much".into(), ..d }).is_err());
}

#[test]
fn a_unit_group_cannot_change_while_values_exist() {
    let mut prj = project();
    let mut d = PropDef { key: "user.p".into(), name: "P".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), ..Default::default() };
    properties::define(&mut prj, d.clone()).unwrap();
    // No values yet: the group may change.
    d.unit_group = "length".into();
    d.unit = "m".into();
    properties::define(&mut prj, d.clone()).unwrap();
    d.unit_group = "power".into();
    d.unit = "kW".into();
    properties::define(&mut prj, d.clone()).unwrap();
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.p", "3 kW").unwrap();
    // Another unit of the same group is fine, the SI value stays.
    d.unit = "W".into();
    properties::define(&mut prj, d.clone()).unwrap();
    assert_eq!(properties::get(&prj, &device, "user.p"), "3000");
    d.unit_group = "length".into();
    d.unit = "m".into();
    assert!(properties::define(&mut prj, d.clone()).is_err());
    d.ty = DataType::Text;
    d.unit_group.clear();
    assert!(properties::define(&mut prj, d).is_err(), "nor can a quantity become text");
    assert_eq!(properties::get(&prj, &device, "user.p"), "3000");
    // A value that is still in a map of an older file counts too.
    let mut old = project();
    let q = PropDef { key: "user.p".into(), name: "P".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), ..Default::default() };
    properties::define(&mut old, q.clone()).unwrap();
    old.devices.entry("-M1".into()).or_default().values.insert("user.p".into(), "5".into());
    assert!(properties::define(&mut old, PropDef { unit_group: "length".into(), ..q }).is_err());
}

#[test]
fn the_upgrade_moves_custom_values_into_rows() {
    let mut prj = project();
    let power = define(&mut prj, "user.power", DataType::Quantity, "power", ObjectClass::Device);
    let note = define(&mut prj, "user.note", DataType::Text, "", ObjectClass::Device);
    // A file of format 3: custom values in the maps next to built-in ones.
    prj.devices.entry("-M1".into()).or_default().values.insert("user.power".into(), "5500".into());
    prj.devices.get_mut("-M1").unwrap().values.insert("device.technical".into(), "kept".into());
    prj.info.properties.insert("user.note".into(), "project".into());
    prj.pages[0].symbols[0].values.insert("user.note".into(), "symbol".into());
    prj.cables[0].values.insert("user.note".into(), "cable".into());
    prj.pages[0].values.insert("user.note".into(), "page".into());
    let mut old: Value = serde_json::from_str(&prj.to_json()).unwrap();
    old["format"] = json!(3);
    let (up, conversion) = openecraft_core::archive::convert(&old.to_string()).unwrap();
    assert_eq!(conversion.from, 3);
    assert_eq!(conversion.steps[0], "5 custom property values moved to property rows");
    let id = up.device_id("-M1").unwrap();
    assert_eq!(up.property_rows.get(id, power, 0), Some(&PropValue::Quantity { si: 5500.0, group: UnitGroup::Power }));
    assert_eq!(up.property_rows.get(0, note, 0), Some(&PropValue::Text("project".into())));
    assert_eq!(up.property_rows.get(10, note, 0), Some(&PropValue::Text("symbol".into())));
    assert_eq!(up.property_rows.get(20, note, 0), Some(&PropValue::Text("cable".into())));
    assert_eq!(up.property_rows.get(up.pages[0].id, note, 0), Some(&PropValue::Text("page".into())));
    assert!(up.devices["-M1"].values.keys().all(|k| k == "device.technical"));
    assert!(!up.info.properties.contains_key("user.note") && up.cables[0].values.is_empty() && up.pages[0].symbols[0].values.is_empty());
    // The same values read the same.
    assert_eq!(properties::get(&up, &Object::Device("-M1".into()), "user.power"), "5500");
    assert_eq!(properties::get(&up, &Object::Function(10), "user.note"), "symbol");
    // A file of format 4 is not converted again, and the round trip keeps everything.
    let (again, conversion) = openecraft_core::archive::convert(&up.to_json()).unwrap();
    assert!(!conversion.converted() && conversion.steps.is_empty());
    assert_eq!(again, up);
}

#[test]
fn a_file_without_custom_values_converts_without_a_step() {
    let prj = project();
    let mut old: Value = serde_json::from_str(&prj.to_json()).unwrap();
    old["format"] = json!(3);
    let (up, conversion) = openecraft_core::archive::convert(&old.to_string()).unwrap();
    assert!(conversion.converted() && !conversion.steps.iter().any(|s| s.contains("custom property values")));
    assert!(up.property_rows.is_empty());
}

#[test]
fn saving_a_quantity_definition_again_keeps_its_default() {
    let mut prj = project();
    let d = PropDef { key: "user.p".into(), name: "P".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), default: "5.5 kW".into(), ..Default::default() };
    properties::define(&mut prj, d).unwrap();
    let stored = properties::all_defs(&prj).find(|d| d.key == "user.p").unwrap().clone();
    assert_eq!(stored.default, "5500");
    // The editor saves the stored definition again.
    for _ in 0..3 {
        let again = properties::all_defs(&prj).find(|d| d.key == "user.p").unwrap().clone();
        properties::define(&mut prj, again).unwrap();
    }
    assert_eq!(properties::all_defs(&prj).find(|d| d.key == "user.p").unwrap().default, "5500");
    // With the default as the editor shows it.
    let shown = PropDef { default: stored.format(&stored.default), ..stored.clone() };
    assert_eq!(shown.default, "5.5 kW");
    properties::define(&mut prj, shown).unwrap();
    assert_eq!(properties::all_defs(&prj).find(|d| d.key == "user.p").unwrap().default, "5500");
    // Another unit of the group does not read the SI default again either.
    properties::define(&mut prj, PropDef { unit: "W".into(), ..stored }).unwrap();
    assert_eq!(properties::get(&prj, &Object::Device("-M1".into()), "user.p"), "5500");
}

#[test]
fn a_library_import_neither_reuses_an_id_with_rows_nor_changes_a_unit_group_under_values() {
    let mut prj = project();
    let a = define(&mut prj, "user.a", DataType::Quantity, "power", ObjectClass::Device);
    let device = Object::Device("-M1".into());
    properties::set(&mut prj, &device, "user.a", "3 kW").unwrap();
    let def = |id: PropId, key: &str, group: &str| PropDef {
        id,
        key: key.into(),
        name: key.into(),
        class: ObjectClass::Device,
        ty: if group.is_empty() { DataType::Text } else { DataType::Quantity },
        unit_group: group.into(),
        unit: if group.is_empty() { "" } else { "m" }.into(),
        ..Default::default()
    };
    // Another group under the values: refused, the entry is skipped.
    let lib = properties::Library { properties: vec![def(a, "user.a", "length")], ..Default::default() };
    assert_eq!(properties::merge_library(&mut prj, lib), 0);
    assert_eq!(properties::get(&prj, &device, "user.a"), "3000");
    // The definition is removed and its rows stay hidden: an entry with its id gets a new one.
    properties::undefine(&mut prj, "user.a").unwrap();
    assert!(prj.property_rows.has_prop(a));
    let lib = properties::Library { properties: vec![def(a, "user.b", "")], ..Default::default() };
    assert_eq!(properties::merge_library(&mut prj, lib), 1);
    let b = properties::all_defs(&prj).find(|d| d.key == "user.b").unwrap().id;
    assert_ne!(b, a);
    assert_eq!(properties::get(&prj, &device, "user.b"), "");
    // Normalizing does not hand out the id either.
    prj.property_db.properties.push(def(PropId(0), "user.d", ""));
    prj.normalize();
    let ids: Vec<PropId> = prj.property_db.properties.iter().map(|d| d.id).collect();
    assert!(!ids.contains(&a));
    assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), ids.len());
}

#[test]
fn an_inserted_subproject_brings_the_custom_values_edited_in_it() {
    let mut prj = openecraft_core::sample::demo_project();
    let power = PropDef { key: "user.power".into(), name: "Power".into(), class: ObjectClass::Device, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), ..Default::default() };
    properties::define(&mut prj, power).unwrap();
    properties::define(&mut prj, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    properties::define(&mut prj, PropDef { key: "user.page".into(), name: "Page note".into(), class: ObjectClass::Page, ..Default::default() }).unwrap();
    let ids = openecraft_core::subproject::select_pages(&prj, &["2".into()], "").unwrap();
    let mut sub = openecraft_core::subproject::extract(&mut prj, "Power", "", &ids, "2026-10-24").unwrap();
    let symbol = sub.pages[0].symbols.iter().find(|s| !s.tag.is_empty()).unwrap().clone();
    let (tag, sid, pid) = (symbol.tag.clone(), symbol.id, sub.pages[0].id);
    properties::set(&mut sub, &Object::Device(tag.clone()), "user.power", "7 kW").unwrap();
    properties::set(&mut sub, &Object::Function(sid), "user.note", "from the subcontractor").unwrap();
    properties::set(&mut sub, &Object::Page(pid), "user.page", "page note").unwrap();
    // The main project has an older value that the subproject replaces.
    properties::set(&mut prj, &Object::Device(tag.clone()), "user.power", "1 kW").unwrap();
    openecraft_core::subproject::insert(&mut prj, &sub, "2026-10-25").unwrap();
    assert_eq!(properties::get(&prj, &Object::Device(tag), "user.power"), "7000");
    assert_eq!(properties::get(&prj, &Object::Function(sid), "user.note"), "from the subcontractor");
    assert_eq!(properties::get(&prj, &Object::Page(pid), "user.page"), "page note");
}

#[test]
fn revisions_and_comparisons_see_custom_values_and_old_files_do_not_look_changed() {
    let mut prj = openecraft_core::sample::demo_project();
    properties::define(&mut prj, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    properties::define(&mut prj, PropDef { key: "user.level".into(), name: "Level".into(), class: ObjectClass::Device, ..Default::default() }).unwrap();
    let sid = prj.pages[1].symbols[0].id;
    let dev = Object::Device(prj.devices.keys().next().unwrap().clone());
    properties::set(&mut prj, &Object::Function(sid), "user.note", "a").unwrap();
    properties::set(&mut prj, &dev, "user.level", "1").unwrap();
    openecraft_core::revision::create(&mut prj, "A", "2026-10-20", "NS", "first", false);
    assert!(openecraft_core::revision::pending(&prj).is_empty());
    let released = prj.clone();

    // The state of a file of format 3: the values in the maps, also in the revision.
    let mut old = prj.clone();
    let text = serde_json::to_value(&old).unwrap();
    assert!(text.get("property_rows").is_some());
    old.property_rows.remove_where(|_| true);
    old.pages[1].symbols[0].values.insert("user.note".into(), "a".into());
    let mut snapshot = old.revisions[0].pages.0.as_ref().clone();
    snapshot[1].symbols[0].values.insert("user.note".into(), "a".into());
    old.revisions[0].pages = openecraft_core::revision::Snapshot(std::sync::Arc::new(snapshot));
    old.move_values_to_rows();
    assert!(old.property_rows.has_object(sid));
    assert!(openecraft_core::revision::pending(&old).is_empty(), "{:?}", openecraft_core::revision::pending(&old));

    // A value changed in a row is a change of its page and of its device.
    properties::set(&mut prj, &Object::Function(sid), "user.note", "b").unwrap();
    properties::set(&mut prj, &dev, "user.level", "2").unwrap();
    let pending = openecraft_core::revision::pending(&prj);
    assert!(pending.iter().any(|c| c.changes.iter().any(|c| c.details.iter().any(|d| d.new.contains("user.note = b")))), "{pending:?}");
    let d = openecraft_core::compare::diff(&prj, &released);
    assert!(d.iter().any(|x| matches!(x.item, openecraft_core::compare::Item::Device(_))), "{d:?}");
    assert!(d.iter().any(|x| matches!(x.item, openecraft_core::compare::Item::Page(_))), "{d:?}");
    // Taking the differences over gives the old values back, as rows.
    let items: Vec<_> = d.iter().map(|x| x.item.clone()).collect();
    openecraft_core::compare::take_all(&mut prj, &released, &items);
    assert!(openecraft_core::compare::diff(&prj, &released).is_empty());
    assert_eq!(properties::get(&prj, &Object::Function(sid), "user.note"), "a");
    assert_eq!(properties::get(&prj, &dev, "user.level"), "1");
    assert!(prj.property_rows.has_object(sid));
}

/// #1211: the built-in numbers with a unit are quantities. Values of a file before, in the unit
/// of the property in the maps, become rows in SI when it is read; shown as before, and a
/// project with such rows is written in the newest format, which older builds refuse.
#[test]
fn built_in_quantities_move_into_rows_in_si() {
    let mut prj = project();
    assert!(prj.file_format() < openecraft_core::model::NEWEST_FORMAT);
    let values = &mut prj.devices.entry("-M1".into()).or_default().values;
    values.insert("device.rated_power".into(), "5,5".into());
    values.insert("device.temp_max".into(), "40".into());
    values.insert("device.width".into(), "45".into());
    values.insert("device.technical".into(), "kept".into());
    prj.pages[0].symbols[1].values.insert("terminal.cross_section".into(), "2.5".into());
    prj.property_db.project_defaults.insert("device.leakage_current".into(), "30".into());
    let mut file: Value = serde_json::from_str(&prj.to_json()).unwrap();
    file["format"] = json!(8);
    let (up, _) = openecraft_core::archive::convert(&file.to_string()).unwrap();
    let (m1, x1) = (Object::Device("-M1".into()), Object::Function(11));
    let get = |obj: &Object, key: &str| properties::get(&up, obj, key);
    assert_eq!(get(&m1, "device.rated_power"), "5500");
    assert_eq!(get(&m1, "device.temp_max"), "313.15");
    assert_eq!(get(&m1, "device.width"), "0.045");
    assert_eq!(get(&x1, "terminal.cross_section"), "0.0000025");
    assert_eq!(properties::display(&up, &m1, "device.rated_power"), "5.5 kW");
    assert_eq!(properties::display(&up, &m1, "device.temp_max"), "40 °C");
    assert_eq!(properties::display(&up, &x1, "terminal.cross_section"), "2.5 mm²");
    assert_eq!(properties::number_in_unit(&up, &m1, "device.width"), Some(45.0));
    // Rows hold them now, and the built-in text too (#1211, a2).
    let id = up.device_id("-M1").unwrap();
    let power = properties::def(&up, "device.rated_power").unwrap().id;
    assert_eq!(up.property_rows.get(id, power, 0), Some(&PropValue::Quantity { si: 5500.0, group: UnitGroup::Power }));
    assert!(up.devices.get("-M1").is_none_or(|d| d.values.is_empty()));
    assert_eq!(get(&m1, "device.technical"), "kept");
    // A value for the whole project stays in its map in the unit of the property, read in SI.
    assert_eq!(get(&m1, "device.leakage_current"), "0.03");
    assert_eq!(up.file_format(), openecraft_core::model::NEWEST_FORMAT);
    // Written and read again, nothing changes.
    let again = Project::from_json(&up.to_json()).unwrap();
    assert_eq!(properties::get(&again, &m1, "device.rated_power"), "5500");
    assert_eq!(properties::get(&again, &m1, "device.leakage_current"), "0.03");
}

/// Every built-in number with a unit is a quantity of a unit group, but those whose unit no
/// group has and those whose values are not stored in the project.
#[test]
fn built_in_numbers_with_a_unit_are_quantities() {
    const NO_GROUP: &[&str] = &["%", "px", "dB", "Nm", "N", "1/h", "rpm", "kgm²", "kg/km", "ml", "Ah", "a", "Ohm"];
    let number = |d: &&PropDef| matches!(d.ty, DataType::Real | DataType::Integer | DataType::Quantity);
    for d in properties::builtin().iter().filter(|d| !d.unit.is_empty()).filter(number) {
        let stored = !d.read_only && !d.field && !d.setting && d.class != ObjectClass::Part;
        let quantity = d.ty == DataType::Quantity && d.unit_group().is_some_and(|g| g.unit(&d.unit).is_some());
        assert_eq!(quantity, stored && !NO_GROUP.contains(&d.unit.as_str()), "{} ({})", d.key, d.unit);
    }
}

/// The reports, check messages and drawings of a project.
fn outputs(prj: &Project) -> Vec<String> {
    let an = openecraft_core::analysis::Analysis::build(prj);
    let mut out: Vec<String> = openecraft_core::model::ReportKind::ALL.iter().map(|k| format!("{:?}", openecraft_analysis::reports::table(prj, &an, *k))).collect();
    out.extend(an.issues.iter().map(|i| i.message()));
    out.extend((0..prj.pages.len()).map(|i| openecraft_core::svg::page_svg_with(prj, &an, i)));
    out
}

/// The project as a file of format 10 holds it: built-in values as text in the maps of their objects.
fn rows_back_to_maps(prj: &Project) -> Project {
    let mut old = prj.clone();
    let schema = openecraft_core::schema::Schema::of(prj);
    let tags: BTreeMap<u64, String> = prj.names.iter().map(|(t, id)| (*id, t.clone())).collect();
    for prop in prj.property_rows.props().into_iter().filter(|p| p.0 < 1 << 16) {
        let d = schema.by_id(prop).expect("a built-in definition");
        for (object, index, value) in prj.property_rows.of_prop(prop) {
            let key = if index > 0 { format!("{}[{index}]", d.key) } else { d.key.clone() };
            let text = properties::to_map(d, &text_of(value));
            let map: &mut dyn openecraft_core::properties::ValueMap = if object == 0 {
                &mut old.info.properties
            } else if let Some(tag) = tags.get(&object) {
                &mut old.devices.get_mut(tag).expect("a device").values
            } else if let Some(c) = old.cables.iter_mut().find(|c| c.id == object) {
                &mut c.values
            } else if let Some(i) = old.pages.iter().position(|p| p.id == object) {
                &mut old.pages[i].values
            } else {
                &mut old.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == object).expect("a symbol").values
            };
            map.put_text(key, text);
            old.property_rows.set(object, prop, index, None);
        }
    }
    old
}

#[test]
fn built_in_quantities_in_rows_give_the_outputs_of_the_maps() {
    let projects = std::iter::once(openecraft_core::sample::demo_project()).chain(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()));
    for mut prj in projects {
        let quantities: Vec<PropDef> = openecraft_core::schema::Schema::of(&prj).iter().filter(|d| d.builtin && d.unit_group().is_some()).cloned().collect();
        let mut objects = vec![Object::Project];
        objects.extend(prj.devices.keys().take(3).map(|t| Object::Device(t.clone())));
        objects.extend(prj.cables.iter().take(2).map(|c| Object::Cable(c.tag.clone())));
        objects.extend(prj.pages.iter().flat_map(|p| &p.symbols).take(5).map(|s| Object::Function(s.id)));
        let mut set = 0;
        for obj in &objects {
            for d in &quantities {
                set += usize::from(properties::set(&mut prj, obj, &d.key, &format!("3 {}", d.unit)).is_ok());
            }
        }
        assert!(set > 0, "{}: no quantity set", prj.info.name);
        let old = rows_back_to_maps(&prj);
        assert!(!old.property_rows.props().iter().any(|p| p.0 < 1 << 16));
        assert_eq!(outputs(&prj), outputs(&old), "{}", prj.info.name);
    }
}

/// The upgrade moves every stored built-in value into rows and never changes or drops one: text
/// that does not read as its type stays text; the values the model reads without the project
/// stay in the maps (`properties::MODEL_KEYS`).
#[test]
fn built_in_text_moves_into_rows_unchanged() {
    let mut prj = project();
    let values = &mut prj.devices.entry("-M1".into()).or_default().values;
    values.insert("device.exclude_from_bom".into(), "True".into());
    values.insert("device.poles".into(), "007".into());
    values.insert("device.material_owner".into(), "-M2".into());
    prj.info.properties.insert("project.year".into(), "2026".into());
    prj.pages[0].values.insert("page.explicit_wire_junctions".into(), "true".into());
    prj.pages[0].symbols[0].values.insert("function.cable".into(), "-W1".into());
    let mut file: Value = serde_json::from_str(&prj.to_json()).unwrap();
    file["format"] = json!(8);
    let (up, _) = openecraft_core::archive::convert(&file.to_string()).unwrap();
    let m1 = Object::Device("-M1".into());
    assert_eq!(properties::get(&up, &m1, "device.exclude_from_bom"), "True");
    assert_eq!(properties::get(&up, &m1, "device.poles"), "007");
    assert_eq!(properties::get(&up, &m1, "device.material_owner"), "-M2");
    assert_eq!(properties::get(&up, &Object::Project, "project.year"), "2026");
    let row = |obj: u64, key: &str| up.property_rows.get(obj, properties::def(&up, key).unwrap().id, 0).cloned();
    let id = up.device_id("-M1").unwrap();
    assert_eq!(row(id, "device.poles"), Some(PropValue::Text("007".into())));
    assert_eq!(row(0, "project.year"), Some(PropValue::Int(2026)));
    assert!(up.devices.get("-M1").is_none_or(|d| d.values.is_empty()));
    assert_eq!(up.pages[0].values.get("page.explicit_wire_junctions").map(String::as_str), Some("true"));
    assert_eq!(up.pages[0].symbols[0].values.get("function.cable").map(String::as_str), Some("-W1"));
    assert_eq!(up.device_own("-M1", "device.material_owner").as_deref(), Some("-M2"));
}

/// `own` reads a built-in quantity in SI from a row and from a map (a value a paste or an importer
/// left there, in the unit of the property) alike, as `stored` does (#1211, a2).
#[test]
fn own_reads_a_quantity_in_si_from_a_row_and_from_a_map() {
    let mut prj = project();
    properties::set(&mut prj, &Object::Device("-M1".into()), "device.rated_power", "5.5 kW").unwrap();
    prj.devices.entry("-M1".into()).or_default().values.insert("device.temp_max".into(), "40".into());
    prj.devices.entry("-M2".into()).or_default().values.insert("device.rated_power".into(), "5,5".into());
    assert_eq!(prj.device_own("-M1", "device.rated_power").as_deref(), Some("5500"));
    assert_eq!(prj.device_own("-M1", "device.temp_max").as_deref(), Some("313.15"));
    assert_eq!(prj.device_own("-M2", "device.rated_power").as_deref(), Some("5500"));
    assert_eq!(properties::get(&prj, &Object::Device("-M2".into()), "device.rated_power"), "5500");
    // Text is read as it is.
    prj.devices.entry("-M2".into()).or_default().values.insert("device.material_owner".into(), "-M1".into());
    assert_eq!(prj.device_own("-M2", "device.material_owner").as_deref(), Some("-M1"));
}
