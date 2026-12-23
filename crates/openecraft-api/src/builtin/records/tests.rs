use crate::builtin::testing::{new_session, run, Session};
use crate::external::External;
use crate::{Info, Origin};
use crate::params::Text;
use serde_json::{json, Value};
use std::sync::Arc;

/// An external plugin `probe` with the record kind `point`.
fn probe(version: u32) -> External {
    let info = Info { id: "probe".into(), name: Text::Owned("Probe".into()), version: "1".into(), description: Text::Owned(String::new()) };
    let fields = json!({ "name": { "title": "Name" }, "limit": { "type": "number", "merge": "max" }, "tags": { "type": "list", "merge": "union" }, "page": { "type": "object" } });
    External::new(info, Arc::new(move |_: &Value| Ok(json!({ "record_kinds": [{ "name": "point", "title": "Measuring point", "version": version, "fields": fields }] }))))
}

fn with_probe() -> Session {
    let mut s = new_session();
    s.plugins.add(&probe(1), Origin::External("probe".into())).unwrap();
    s
}

#[test]
fn records_of_an_external_plugin_are_created_changed_and_deleted() {
    let mut s = with_probe();
    let page = s.project().unwrap().pages[0].id;
    let made = run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": { "name": "P1", "limit": 5, "page": page } })).unwrap();
    let id = made["id"].clone();
    // The definition and the merge rules travel with the project.
    let prj = s.project().unwrap();
    assert_eq!(prj.record_kinds["probe.point"].title, "Measuring point");
    assert_eq!(serde_json::to_value(&prj.records[&id.as_u64().unwrap()].merge).unwrap(), json!({ "limit": "max", "tags": "union" }));
    run(&mut s, "set_record", json!({ "id": id, "fields": { "limit": 7, "name": null } })).unwrap();
    let listed = run(&mut s, "list_records", json!({ "kind": "probe.point" })).unwrap();
    assert_eq!(listed, json!({ "records": [{ "id": id, "kind": "probe.point", "fields": { "limit": 7, "page": page } }] }));
    assert_eq!(run(&mut s, "list_records", json!({ "kind": "probe.other" })).unwrap(), json!({ "records": [] }));
    let kinds = run(&mut s, "list_record_kinds", json!({})).unwrap();
    assert_eq!((&kinds["kinds"][0]["records"], &kinds["kinds"][0]["plugin"]), (&json!(1), &json!(true)));
    run(&mut s, "delete_record", json!({ "id": id })).unwrap();
    assert!(s.project().unwrap().records.is_empty());
}

#[test]
fn a_value_that_does_not_fit_its_field_is_refused() {
    let mut s = with_probe();
    for fields in [json!({ "limit": "five" }), json!({ "other": 1 }), json!({ "tags": [1] }), json!({ "page": 123_456 })] {
        assert!(run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": fields })).is_err(), "{fields}");
    }
    assert!(run(&mut s, "set_record", json!({ "kind": "probe.none", "fields": {} })).unwrap_err().contains("probe.none"));
    assert!(run(&mut s, "set_record", json!({ "fields": {} })).is_err());
    assert!(run(&mut s, "set_record", json!({ "id": 999_999, "fields": {} })).is_err());
    assert!(run(&mut s, "set_record", json!({ "id": -1, "kind": "probe.point", "fields": {} })).is_err(), "no new record for a wrong ID");
    let prj = s.project().unwrap();
    assert!(prj.records.is_empty() && prj.record_kinds.is_empty());
}

#[test]
fn records_of_a_plugin_that_is_off_stay_but_are_not_edited() {
    let mut s = with_probe();
    let id = run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": { "name": "P1" } })).unwrap()["id"].clone();
    s.plugins.set_enabled("probe", false);
    assert!(run(&mut s, "set_record", json!({ "id": id, "fields": { "name": "P2" } })).is_err());
    assert!(run(&mut s, "delete_record", json!({ "id": id })).is_err());
    assert_eq!(run(&mut s, "list_records", json!({})).unwrap()["records"][0]["fields"]["name"], "P1");
    assert_eq!(run(&mut s, "list_record_kinds", json!({})).unwrap()["kinds"][0]["plugin"], false);
}

#[test]
fn the_definition_of_a_newer_version_of_the_plugin_stays() {
    let mut s = with_probe();
    s.project_mut().unwrap().record_kinds.insert("probe.point".into(), serde_json::from_value(json!({ "title": "Newer", "version": 2, "fields": { "unit": {} } })).unwrap());
    run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": { "unit": "V" } })).unwrap();
    assert!(run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": { "limit": 1 } })).is_err());
    assert_eq!(s.project().unwrap().record_kinds["probe.point"].title, "Newer");
}

#[test]
fn a_kind_with_an_invalid_field_name_refuses_the_plugin() {
    let mut s = new_session();
    let info = Info { id: "bad".into(), name: Text::Owned("Bad".into()), version: "1".into(), description: Text::Owned(String::new()) };
    let plugin = External::new(info, Arc::new(|_: &Value| Ok(json!({ "record_kinds": [{ "name": "point", "fields": { "Not snake": {} } }] }))));
    assert!(s.plugins.add(&plugin, Origin::External("bad".into())).unwrap_err().contains("Not snake"));
}

#[test]
fn the_ids_of_records_are_in_the_objects_of_a_step() {
    use openecraft_core::changes::{ObjectChange, Objects, OBJECT_KINDS};
    let mut s = with_probe();
    let before = s.project().unwrap().clone();
    let id = run(&mut s, "set_record", json!({ "kind": "probe.point", "fields": {} })).unwrap()["id"].as_u64().unwrap();
    let after = s.project().unwrap();
    let ops: Vec<_> = openecraft_core::engine::diff(&before, after).into_iter().map(openecraft_core::engine::Op::Typed).collect();
    let objects = Objects::of_ops_in(&ops, after);
    assert_eq!(objects.ids[&(ObjectChange::Created, "record")], [id].into());
    assert!(OBJECT_KINDS.contains(&"record"));
}
