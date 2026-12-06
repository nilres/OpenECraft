use super::*;
use crate::testing::{run, session, temp_dir};

/// The demo project with its first schematic pages in `=PLANT+CAB1`, written as a project
/// folder; returns the folder.
fn demo_folder(name: &str) -> PathBuf {
    demo_as(name, "demo.oecproj")
}

/// The same project written as `file` (a project folder or a split project) in a folder.
fn demo_as(name: &str, file: &str) -> PathBuf {
    let dir = temp_dir(name);
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    for page in ["2", "3"] {
        run(&mut s, "set_page", json!({ "page": page, "function": "PLANT", "location": "CAB1" })).unwrap();
    }
    run(&mut s, "save_project", json!({ "path": dir.join(file).to_str().unwrap() })).unwrap();
    dir
}

fn device_file(dir: &Path, tag: &str) -> PathBuf {
    let on = OnDisk::named(dir).unwrap();
    on.files().into_iter().find(|f| on.name_of(f).starts_with("data/devices/") && std::fs::read_to_string(f).unwrap().contains(&format!("\"{tag}\""))).unwrap()
}

fn text(v: Value) -> String {
    v.as_str().unwrap().to_string()
}

#[test]
fn fmt_makes_hand_edited_files_canonical_and_is_idempotent() {
    let dir = demo_folder("files-fmt");
    let mut s = session();
    let path = dir.to_str().unwrap();
    let out = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap();
    assert!(out["files"].as_u64().unwrap() > 10, "{out}");

    // Edited by hand: keys in another order, all on one line, a value at its default written.
    let (page, device) = (dir.join("pages").join("3.json"), device_file(&dir, "=PLANT+CAB1-K1"));
    let originals = [std::fs::read(&page).unwrap(), std::fs::read(&device).unwrap()];
    let mut edited: Value = serde_json::from_slice(&originals[0]).unwrap();
    edited["locked"] = json!(false);
    std::fs::write(&page, serde_json::to_vec(&edited).unwrap()).unwrap();
    let edited: Value = serde_json::from_slice(&originals[1]).unwrap();
    std::fs::write(&device, serde_json::to_vec(&edited).unwrap()).unwrap();

    let err = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap_err();
    assert!(err.contains("(2)") && err.contains("pages/3.json") && err.contains("data/devices/"), "{err}");
    assert_ne!(std::fs::read(&page).unwrap(), originals[0], "--check writes nothing");

    let out = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(out["changed"].as_array().unwrap().len(), 2, "{out}");
    assert_eq!([std::fs::read(&page).unwrap(), std::fs::read(&device).unwrap()], originals);
    let again = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(again["changed"], json!([]));

    // One file given by itself.
    std::fs::write(&page, serde_json::to_vec(&serde_json::from_slice::<Value>(&originals[0]).unwrap()).unwrap()).unwrap();
    let out = run(&mut s, "fmt", json!({ "files": page.to_str().unwrap() })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]));
    assert_eq!(std::fs::read(&page).unwrap(), originals[0]);
    run(&mut s, "open_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
}

#[test]
fn show_file_names_every_id_of_a_page_file() {
    let dir = demo_folder("files-show");
    let mut s = session();
    let file = dir.join("pages").join("3.json");
    let shown = text(run(&mut s, "show_file", json!({ "path": file.to_str().unwrap() })).unwrap());
    let original = std::fs::read_to_string(&file).unwrap();
    assert_eq!(shown.lines().count(), original.lines().count());
    let mut named = 0;
    for (line, out) in original.lines().zip(shown.lines()) {
        assert!(out.starts_with(line), "{out}");
        if line.trim_start().starts_with("\"id\":") {
            assert!(out.contains("  // "), "{out}");
            named += 1;
        }
    }
    assert!(named > 10, "{shown}");
    assert!(shown.contains("\"id\": 3,  // page 2"), "{shown}");
    assert!(shown.contains("// =PLANT\n"), "{shown}");
    assert!(shown.contains("// =PLANT+CAB1-Q1 on page 2"), "{shown}");
    assert!(run(&mut s, "show_file", json!({ "path": temp_dir("files-show-none").join("a.json").to_str().unwrap() })).is_err());
}

#[test]
fn find_device_finds_a_full_tag_and_a_plain_tag() {
    let dir = demo_folder("files-find");
    let mut s = session();
    let path = dir.to_str().unwrap();
    let full = run(&mut s, "find_device", json!({ "path": path, "tag": "=PLANT+CAB1-K1" })).unwrap();
    let devices = full["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 1, "{full}");
    assert_eq!(devices[0]["tag"], "=PLANT+CAB1-K1");
    let places = devices[0]["places"].as_array().unwrap();
    let record = places.iter().find(|p| p["file"].as_str().unwrap().starts_with("data/devices/")).unwrap_or_else(|| panic!("{full}"));
    assert!(record["line"].as_u64().unwrap() >= 1);
    assert!(record["record"].as_str().unwrap().contains("GEN.CT-9A-24DC"), "{record}");
    assert!(places.iter().any(|p| p["file"].as_str().unwrap().starts_with("pages/")), "{full}");

    let plain = run(&mut s, "find_device", json!({ "path": dir.join("demo.oecproj").to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert_eq!(plain, full);
    let err = run(&mut s, "find_device", json!({ "path": path, "tag": "-K99" })).unwrap_err();
    assert!(err.contains("-K99"), "{err}");

    // A split project: the same records.
    let split = demo_as("files-find-split", "demo.oecp");
    let found = run(&mut s, "find_device", json!({ "path": split.to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert_eq!(found["devices"][0]["places"].as_array().unwrap().len(), places.len(), "{found}");
}
