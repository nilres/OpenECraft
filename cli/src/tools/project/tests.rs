use super::*;
use crate::testing::*;

#[test]
fn new_project_saves_and_refuses_to_drop_changes() {
    let dir = temp_dir("project-new");
    let file = dir.join("p.oec");
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "name": "Plant", "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(info["name"], "Plant");
    assert_eq!(info["unsaved"], false);
    assert!(file.exists());

    run(&mut s, "set_project_info", json!({ "company": "ACME", "properties": { "Line": "3" } })).unwrap();
    let err = run(&mut s, "open_project", json!({ "path": file.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("unsaved changes"), "{err}");
    let info = run(&mut s, "open_project", json!({ "path": file.to_str().unwrap(), "discard": true })).unwrap();
    assert_eq!(info["company"], "");

    let demo = run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    assert!(demo["pages"].as_u64().unwrap() > 1);
    assert_eq!(demo["errors"], 0);

    // An existing file is only replaced on request.
    let err = run(&mut s, "new_project", json!({ "name": "Other", "path": file.to_str().unwrap(), "discard": true })).unwrap_err();
    assert!(err.contains("exists already"), "{err}");
    let info = run(&mut s, "new_project", json!({ "name": "Other", "path": file.to_str().unwrap(), "overwrite": true, "discard": true })).unwrap();
    assert_eq!(info["name"], "Other");
}

#[test]
fn renumbering_and_undo() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    let before = s.project().unwrap().clone();
    run(&mut s, "add_text", json!({ "page": "2", "x": 0, "y": 0, "text": "x" })).unwrap();
    assert_eq!(run(&mut s, "undo", json!({})).unwrap()["undone"], true);
    assert_eq!(s.project().unwrap(), &before);
    assert_eq!(run(&mut s, "redo", json!({})).unwrap()["redone"], true);
    assert_ne!(s.project().unwrap(), &before);
}

#[test]
fn projects_from_templates() {
    let mut s = session();
    let out = run(&mut s, "new_project", json!({ "template": "Machine", "name": "Line 2" })).unwrap();
    assert_eq!(out["name"], "Line 2");
    assert!(s.project().unwrap().pages.len() > 5);
    assert!(run(&mut s, "new_project", json!({ "template": "no-such-template.oec", "discard": true })).is_err());
}

#[test]
fn examples_are_listed_and_opened() {
    let mut s = session();
    let list = run(&mut s, "list_examples", json!({})).unwrap();
    let names: Vec<&str> = list.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names.first(), Some(&"lamp_circuit"));
    for name in names {
        let info = run(&mut s, "new_project", json!({ "example": name, "discard": true })).unwrap();
        assert_eq!((info["errors"].as_u64(), info["warnings"].as_u64()), (Some(0), Some(0)), "{name}");
    }
    let err = run(&mut s, "new_project", json!({ "example": "nothing", "discard": true })).unwrap_err();
    assert!(err.contains("list_examples"), "{err}");
}

#[test]
fn templates_by_name_in_any_case_and_properties_of_any_scalar() {
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "template": "machine" })).unwrap();
    assert!(info["pages"].as_u64().unwrap() > 1);
    let err = run(&mut s, "new_project", json!({ "template": "nosuch", "discard": true })).unwrap_err();
    assert!(err.contains("give a built-in one (") && err.contains("Machine"), "{err}");
    let info = run(&mut s, "set_project_info", json!({ "properties": { "Customer": 5, "Rated": true, "Line": "3" } })).unwrap();
    assert_eq!(info["properties"], json!({ "Customer": "5", "Line": "3", "Rated": "true" }));
    let info = run(&mut s, "set_project_info", json!({ "properties": { "Customer": null, "Line": "" } })).unwrap();
    assert_eq!(info["properties"], json!({ "Rated": "true" }));
    assert!(run(&mut s, "set_project_info", json!({ "properties": { "List": [1] } })).is_err());
    assert_eq!(s.project().unwrap().info.properties.len(), 1, "nothing is changed by a refused call");
}

/// The smallest project of Elektroplanung: a project chunk with a name and its end.
fn epr(name: &str) -> Vec<u8> {
    let mut payload = vec![0u8; 152];
    payload[..name.len()].copy_from_slice(name.as_bytes());
    let mut file = b"EP16\x99PRJ".to_vec();
    file.extend(152u16.to_le_bytes());
    file.extend((!152u16).to_le_bytes());
    file.extend(&payload);
    file.extend(payload.iter().map(|b| *b as i32).sum::<i32>().to_le_bytes());
    file.extend(b"\x99END");
    file
}

#[test]
fn projects_of_other_programs_are_imported() {
    let dir = temp_dir("project-import");
    let file = dir.join("Garage.EPR");
    std::fs::write(&file, epr("Garage")).unwrap();
    let mut s = session();
    let info = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!((&info["name"], &info["importer"], &info["pages"]), (&json!("Garage"), &json!("epr"), &json!(1)));
    assert!(info["not_imported"].as_array().unwrap().is_empty());
    // The import has no file of its own: saving needs a path, and it counts as unsaved.
    assert_eq!(info["unsaved"], true);
    assert!(run(&mut s, "save_project", json!({})).is_err());
    let err = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("unsaved changes"), "{err}");
    let saved = dir.join("garage.oec");
    run(&mut s, "save_project", json!({ "path": saved.to_str().unwrap() })).unwrap();
    assert_eq!(run(&mut s, "open_project", json!({ "path": saved.to_str().unwrap() })).unwrap()["name"], "Garage");

    // Another file, an unknown importer, a file that is no project of the program.
    let other = dir.join("notes.txt");
    std::fs::write(&other, "EP16").unwrap();
    let err = run(&mut s, "import_project", json!({ "path": other.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("epr (.epr)"), "{err}");
    let err = run(&mut s, "import_project", json!({ "path": other.to_str().unwrap(), "importer": "nope" })).unwrap_err();
    assert!(err.contains("nope") && err.contains("epr (.epr)"), "{err}");
    assert!(run(&mut s, "import_project", json!({ "path": other.to_str().unwrap(), "importer": "epr" })).is_err());
    assert_eq!(s.project().unwrap().info.name, "Garage");

    // The parameters of the importer are options.
    let fit = json!({ "path": file.to_str().unwrap(), "options": "fit=true", "discard": true });
    assert_eq!(run(&mut s, "import_project", fit).unwrap()["name"], "Garage");
    let err = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap(), "options": "shrink=true", "discard": true })).unwrap_err();
    assert!(err.contains("shrink"), "{err}");

    // What to know before the import: nothing is imported, the open project stays.
    run(&mut s, "set_project_info", json!({ "name": "Changed" })).unwrap();
    let seen = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap(), "inspect": true })).unwrap();
    assert_eq!((&seen["importer"], &seen["notes"], &seen["parameters"][0]["name"]), (&json!("epr"), &json!([]), &json!("fit")));
    assert_eq!(s.project().unwrap().info.name, "Changed");
}

#[test]
fn a_new_project_without_a_file_extension_is_a_project_folder() {
    let dir = temp_dir("project-new-folder");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": dir.join("plant").to_str().unwrap() })).unwrap();
    assert!(dir.join("plant.oecproj").is_file() || dir.join("plant").join("plant.oecproj").is_file(), "{:?}", std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()));
}

#[test]
fn new_project_from_the_wizard() {
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "wizard": { "building": "two_family", "units": 2, "general": true, "operator": "de-stromnetz-berlin", "site": { "street": "Unter den Linden 1" } } })).unwrap();
    assert_eq!(info["name"].as_str(), Some("Unter den Linden 1"));
    assert_eq!(s.project().unwrap().grid.operator, "de-stromnetz-berlin");
    assert_eq!(s.project().unwrap().layout.enclosures.len(), 1);
    assert!(run(&mut s, "new_project", json!({ "wizard": { "units": "many" }, "discard": true })).unwrap_err().contains("wizard"));
}
