use super::*;
use crate::testing::*;

fn demo() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Demo", "demo": true })).unwrap();
    s
}

#[test]
fn enclosure_of_a_system_with_components() {
    let mut s = demo();
    let systems = run(&mut s, "enclosure_systems", json!({})).unwrap();
    assert!(systems.as_array().unwrap().iter().any(|x| x["system"] == "baying" && x["bayable"] == true));
    let e = run(&mut s, "add_enclosure", json!({ "name": "+CAB2", "system": "baying" })).unwrap();
    assert_eq!(e["part"], "GEN.TS-600X1800X500");
    assert_eq!(e["plinth"], 100.0);
    let e = run(&mut s, "set_enclosure", json!({ "enclosure": "+CAB2", "width": 800, "height": 2000, "right_open": true, "gland_plate": true })).unwrap();
    assert_eq!(e["part"], "GEN.TS-800X2000X500");
    let parts: Vec<&str> = e["components"].as_array().unwrap().iter().filter_map(|c| c["part"].as_str()).collect();
    assert!(parts.contains(&"GEN.TS-SP-2000X500") && parts.contains(&"GEN.GP-800X500") && parts.contains(&"GEN.TS-BAY"), "{parts:?}");
    assert!(run(&mut s, "add_enclosure", json!({ "name": "+CAB2" })).unwrap_err().contains("exists"));
    assert!(run(&mut s, "set_enclosure", json!({ "enclosure": "+CAB2", "system": "tent" })).unwrap_err().contains("Unknown enclosure system"));
}

#[test]
fn an_enclosure_set_to_an_existing_device_passes_the_data_check() {
    let mut s = demo();
    run(&mut s, "set_enclosure", json!({ "enclosure": "+CAB1", "device_tag": "-K1", "owner_device": "-Q1" })).unwrap();
    let v = run(&mut s, "check_project_data", json!({})).unwrap();
    let layout = "An enclosure or panel item shows a tag other than the name of its device";
    assert!(v["findings"].as_array().unwrap().iter().all(|f| f["message"] != layout), "{v}");
}

#[test]
fn a_harness_connector_and_a_cable_accessory_set_to_existing_devices_pass_the_data_check() {
    let mut s = demo();
    run(&mut s, "field_add_accessory", json!({ "cable": "-W1", "kind": "gland", "at": "-M1" })).unwrap();
    run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "N9", "connectors": "-S1" })).unwrap();
    let v = run(&mut s, "check_project_data", json!({})).unwrap();
    let harness = "A harness or a cable accessory shows a tag other than the name of its device";
    assert!(v["findings"].as_array().unwrap().iter().all(|f| f["message"] != harness), "{v}");
}

#[test]
fn a_floor_plan_import_is_one_named_step() {
    let mut s = demo();
    run(&mut s, "add_building", json!({ "name": "+B1" })).unwrap();
    let file = temp_dir("floor-plan-step").join("plan.png");
    // A picture of 4 by 2 grey pixels.
    std::fs::write(&file, [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x08, 0x00, 0x00, 0x00, 0x00, 0x5a, 0xc3, 0x22, 0xbf, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54,
        0x78, 0x9c, 0x63, 0x38, 0x61, 0x64, 0x74, 0x82, 0xc1, 0xe8, 0xc4, 0x09, 0x23, 0x00, 0x13, 0x92, 0x03, 0xe9, 0x5d, 0xb4, 0xc4, 0xc6, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ]).unwrap();
    let path = file.to_str().unwrap();
    let r = one_step(&mut s, "import_floor_plan", json!({ "path": path, "building": "+B1", "level": "L0", "scale": 100 }), "import_floor_plan");
    assert_eq!((r["pages"].as_u64(), r["pixels"].clone()), (Some(1), json!([4, 2])));
    refused(&mut s, "import_floor_plan", json!({ "path": path, "building": "+B9", "level": "L0" }));
    refused(&mut s, "import_floor_plan", json!({ "path": path, "building": "+B1", "level": "L9" }));
    refused(&mut s, "import_floor_plan", json!({ "path": path, "building": "+B1", "level": "L0", "page": 2 }));
}

#[test]
fn the_panel_tools_write_no_legacy_write() {
    let source = include_str!("../panel.rs");
    for site in ["legacy_mut(", "plugins_and_project(", "edit_in_next_revision(", ".edit(", ".track(", ".track_as(", ".amend("] {
        assert!(!source.contains(site), "panel.rs writes the project past an operation: {site}");
    }
}
