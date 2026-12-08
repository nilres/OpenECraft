use super::*;
use crate::testing::*;

fn motor_session() -> (Session, u64) {
    let mut s = new_session();
    let m = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "motor3", "x": 100, "y": 100 })).unwrap();
    (s, m["id"].as_u64().unwrap())
}

#[test]
fn libraries_are_exported_and_imported() {
    let (mut s, _) = motor_session();
    run(&mut s, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device" })).unwrap();
    run(&mut s, "define_function", json!({ "key": "user.coil", "from": "fn.coil" })).unwrap();
    let path = temp_dir("property_library").join("lib.json");
    let path = path.to_string_lossy().to_string();
    run(&mut s, "export_property_library", json!({ "path": path })).unwrap();
    let inline = run(&mut s, "export_property_library", json!({})).unwrap();
    assert_eq!(inline["properties"][0]["key"], "user.zone");

    let mut other = new_session();
    let r = run(&mut other, "import_property_library", json!({ "path": path })).unwrap();
    assert_eq!(r["imported"], 2);
    assert_eq!(run(&mut other, "list_function_definitions", json!({ "filter": "user.coil" })).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn a_property_library_import_is_one_named_step() {
    let (mut s, _) = motor_session();
    run(&mut s, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device" })).unwrap();
    let path = temp_dir("property-library-step").join("lib.json");
    run(&mut s, "export_property_library", json!({ "path": path.to_str().unwrap() })).unwrap();
    let mut other = new_session();
    let r = one_step(&mut other, "import_property_library", json!({ "path": path.to_str().unwrap() }), "import_property_library");
    assert_eq!(r["imported"], 1);
    std::fs::write(&path, "{ not json").unwrap();
    refused(&mut other, "import_property_library", json!({ "path": path.to_str().unwrap() }));
}

#[test]
fn the_property_library_tool_writes_no_legacy_write() {
    let source = include_str!("../properties.rs");
    for site in ["legacy_mut(", "plugins_and_project(", "edit_in_next_revision(", ".edit(", ".track(", ".track_as(", ".amend("] {
        assert!(!source.contains(site), "properties.rs writes the project past an operation: {site}");
    }
}
