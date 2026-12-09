use super::*;
use openecraft_core::store::ProjectStore;
use crate::testing::*;
use openecraft_core::model::Project;

fn demo_session() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    s
}

fn save_project(dir: &Path, file: &str, name: &str, company: &str) -> String {
    let mut prj = Project::new_default();
    prj.info.name = name.into();
    prj.info.company = company.into();
    let path = dir.join(file);
    std::fs::write(&path, prj.to_json()).unwrap();
    path.display().to_string()
}

#[test]
fn projects_are_indexed_searched_and_changed_in_batch() {
    let dir = temp_dir("mgmt-index");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let a = save_project(&dir, "a.oec", "Line A", "ACME");
    save_project(&dir.join("sub"), "b.oec", "Line B", "Other");
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let mut s = session();
    let db = dir.join("db.json");
    let out = run(&mut s, "index_projects", json!({ "folder": dir.display().to_string(), "database": db.display().to_string(), "verify": true })).unwrap();
    assert_eq!(out["total"], 2);
    assert_eq!(out["projects"][0]["verified"], json!([0, 0]));

    let found = run(&mut s, "search_projects", json!({ "database": db.display().to_string(), "query": "company=acme" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["path"], a);
    let found = run(&mut s, "search_projects", json!({ "folder": dir.display().to_string(), "query": "line" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 2);
    // Without database or folder the current folder is searched.
    assert!(run(&mut s, "search_projects", json!({ "query": "nothing-matches-this" })).unwrap().as_array().unwrap().is_empty());

    let dry = run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string(), "set": { "creator": "NS", "plant": "North" }, "dry_run": true })).unwrap();
    assert_eq!(dry.as_array().unwrap().len(), 2);
    assert_eq!(dry[0]["written"], false);
    let out = run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string(), "query": "company=ACME", "set": { "creator": "NS" }, "replace": "name", "find": "Line", "with": "Conveyor" })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 1);
    assert_eq!(out[0]["written"], true);
    assert_eq!(out[0]["changes"].as_array().unwrap().len(), 2);
    let changed = Project::from_json(&std::fs::read_to_string(&a).unwrap()).unwrap();
    assert_eq!((changed.info.name.as_str(), changed.info.creator.as_str()), ("Conveyor A", "NS"));
    assert!(run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string() })).is_err());
    assert!(run(&mut s, "batch_project_properties", json!({ "set": { "a": "b" } })).is_err());
}

#[test]
fn projects_are_archived_converted_and_verified() {
    let dir = temp_dir("mgmt-archive");
    let mut s = demo_session();
    let v = run(&mut s, "check_project_data", json!({})).unwrap();
    assert_eq!(v["passed"], true);
    s.legacy_mut().unwrap().devices.insert("-Q99".into(), Default::default());
    let v = run(&mut s, "check_project_data", json!({ "repair": true })).unwrap();
    assert_eq!(v["repaired"].as_array().unwrap().len(), 1);

    let path = dir.join("demo.oecz").display().to_string();
    let out = run(&mut s, "archive_project", json!({ "path": path, "comment": "Handover", "compact": true })).unwrap();
    assert_eq!(out["files"][0], "project.oecp");
    let info = run(&mut s, "archive_info", json!({ "path": path })).unwrap();
    assert_eq!((info["name"].as_str(), info["comment"].as_str()), (Some("Demo conveyor"), Some("Handover")));
    let opened = run(&mut s, "open_project", json!({ "path": path, "discard": true })).unwrap();
    assert_eq!(opened["file"], Value::Null);
    assert!(opened.get("conversion").is_none());

    let old = dir.join("old.oec");
    std::fs::write(&old, r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#).unwrap();
    let c = run(&mut s, "convert_project", json!({ "path": old.display().to_string() })).unwrap();
    assert_eq!((c["from"].as_u64(), c["to"].as_u64()), (Some(0), Some(u64::from(openecraft_core::model::FORMAT))));
    assert!(std::fs::read_to_string(&old).unwrap().contains(&format!("\"format\": {}", openecraft_core::model::FORMAT)));
    // The original is kept beside it.
    assert!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap().contains("\"name\": \"Old\""));
    let c = run(&mut s, "convert_project", json!({ "path": path })).unwrap();
    assert!(c["output"].as_str().unwrap().ends_with("demo.oec"));
}

#[test]
fn projects_are_converted_between_file_folder_split_and_archive() {
    let dir = temp_dir("mgmt-split");
    let mut s = session();
    let demo = openecraft_core::sample::demo_project();
    let file = dir.join("demo.oec");
    std::fs::write(&file, demo.to_json()).unwrap();

    // A split project gets a folder of its own next to the file.
    let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "oecp" })).unwrap();
    let index = dir.join("demo").join("demo.oecp");
    assert_eq!(c["output"], index.display().to_string());
    assert!(dir.join("demo/pages").is_dir());
    let opened = run(&mut s, "open_project", json!({ "path": index.display().to_string() })).unwrap();
    assert_eq!(opened["file"], index.display().to_string());
    assert!(s.project().unwrap() == &demo);

    // Back to a project file and into an archive: by format or by the extension.
    let c = run(&mut s, "convert_project", json!({ "path": index.display().to_string(), "format": "oec" })).unwrap();
    let back = dir.join("demo").join("demo.oec");
    assert_eq!(c["output"], back.display().to_string());
    assert!(Project::from_json(&std::fs::read_to_string(&back).unwrap()).unwrap() == demo);
    let archive = dir.join("demo.oecz").display().to_string();
    run(&mut s, "convert_project", json!({ "path": index.display().to_string(), "output": archive })).unwrap();
    assert_eq!(run(&mut s, "archive_info", json!({ "path": archive })).unwrap()["name"], demo.info.name.as_str());
    let other = dir.join("other").join("p.oecp").display().to_string();
    run(&mut s, "convert_project", json!({ "path": archive, "output": other })).unwrap();
    assert!(openecraft_core::store::FolderStore::open(Path::new(&other)).unwrap().load().unwrap().project == demo);
    // A project folder: a folder of its own next to the file, opened through its manifest.
    let manifest = dir.join("folder").join("demo.oecproj");
    let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "output": manifest.display().to_string() })).unwrap();
    assert_eq!(c["output"], manifest.display().to_string());
    run(&mut s, "open_project", json!({ "path": manifest.display().to_string() })).unwrap();
    assert!(s.project().unwrap() == &demo);
    assert!(run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "zip" })).unwrap_err().contains("zip"));

    // Split projects are found and changed like project files.
    std::fs::remove_file(&back).unwrap();
    let found = run(&mut s, "search_projects", json!({ "folder": dir.join("demo").display().to_string(), "query": "" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!((found[0]["path"].as_str(), found[0]["pages"].as_u64()), (index.to_str(), Some(demo.pages.len() as u64)));
    let out = run(&mut s, "batch_project_properties", json!({ "files": index.display().to_string(), "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out[0]["written"], true);
    assert_eq!(openecraft_core::store::FolderStore::open(&index).unwrap().load().unwrap().project.info.creator, "NS");
    let out = run(&mut s, "batch_project_properties", json!({ "files": index.display().to_string(), "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out[0]["written"], false);

    // A template may be a split project.
    run(&mut s, "new_project", json!({ "template": index.display().to_string(), "discard": true })).unwrap();
    assert_eq!(s.project().unwrap().pages.len(), demo.pages.len());
}

#[test]
fn files_of_a_split_project_are_merged_for_git() {
    let dir = temp_dir("mgmt-merge");
    let file = |name: &str, content: &str| {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path.display().to_string()
    };
    let mut s = session();
    let base = file("base", r#"{"id":1,"name":"1","symbols":[{"id":2,"tag":"-K1"}]}"#);
    let ours = file("ours", r#"{"id":1,"name":"2","symbols":[{"id":2,"tag":"-K1"}]}"#);
    let theirs = file("theirs", r#"{"id":1,"name":"1","symbols":[{"id":2,"tag":"-Q1"}]}"#);
    let out = run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "pages/1.json" })).unwrap();
    assert_eq!(out["conflicts"], json!([]));
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), "{\n  \"id\": 1,\n  \"name\": \"2\",\n  \"symbols\": [\n    {\n      \"id\": 2,\n      \"tag\": \"-Q1\"\n    }\n  ]\n}\n");

    // A conflict fails the command (git then marks the file); the file keeps our value.
    let theirs = file("theirs", r#"{"id":1,"name":"3","symbols":[{"id":2,"tag":"-Q1"}]}"#);
    let err = run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "pages/1.json" })).unwrap_err();
    assert!(err.contains("pages/1.json") && err.contains("name"), "{err}");
    assert!(std::fs::read_to_string(&ours).unwrap().contains("\"name\": \"2\""));

    // The name of the file says what it is: the id counter takes the larger value.
    let (base, ours, theirs) = (file("base", "10\n"), file("ours", "15\n"), file("theirs", "12\n"));
    run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "data/next_id.json" })).unwrap();
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), "15\n");
}

#[test]
fn subprojects_are_extracted_and_inserted() {
    let dir = temp_dir("mgmt-sub");
    let mut s = demo_session();
    let path = dir.join("power.oec").display().to_string();
    let out = run(&mut s, "extract_subproject", json!({ "name": "Power", "path": path, "pages": "2" })).unwrap();
    assert_eq!(out["pages"], json!(["2"]));
    let list = run(&mut s, "list_subprojects", json!({})).unwrap();
    assert_eq!(list["subprojects"][0]["out"], true);
    assert!(s.project().unwrap().pages[1].locked);

    let mut sub = session();
    run(&mut sub, "open_project", json!({ "path": path })).unwrap();
    assert_eq!(run(&mut sub, "list_subprojects", json!({})).unwrap()["parent"]["name"], "Power");
    run(&mut sub, "set_project_info", json!({ "description": "edited" })).unwrap();
    run(&mut sub, "save_project", json!({})).unwrap();

    let r = run(&mut s, "insert_subproject", json!({ "path": path })).unwrap();
    assert_eq!((r["pages_removed"].as_u64(), r["pages_inserted"].as_u64()), (Some(1), Some(1)));
    assert!(!s.project().unwrap().pages[1].locked);
    run(&mut s, "extract_subproject", json!({ "name": "Ctrl", "path": dir.join("c.oec").display().to_string(), "pages": "3" })).unwrap();
    let list = run(&mut s, "discard_subproject", json!({ "name": "Ctrl" })).unwrap();
    assert_eq!(list["subprojects"].as_array().unwrap().len(), 1);
    assert!(run(&mut s, "extract_subproject", json!({ "name": "X", "path": dir.join("x.oec").display().to_string() })).is_err());
}

#[test]
fn model_options_hide_and_show_content() {
    let mut s = demo_session();
    run(&mut s, "define_model_option", json!({ "name": "PLC", "description": "With PLC" })).unwrap();
    let pages = s.project().unwrap().pages.len();
    let out = run(&mut s, "assign_model_option", json!({ "name": "PLC", "pages": "4" })).unwrap();
    assert_eq!(out["options"][0]["pages"], 1);
    let out = run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    assert_eq!(out["moved"], 1);
    assert_eq!(s.project().unwrap().pages.len(), pages - 1);
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.project().unwrap().pages.len(), pages);
    run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    let out = run(&mut s, "unassign_model_option", json!({ "pages": "4" })).unwrap();
    assert_eq!(out["unassigned"], 1);
    assert_eq!(s.project().unwrap().pages.len(), pages);

    run(&mut s, "define_model_option", json!({ "name": "PLC", "condition": "" })).unwrap();
    assert_eq!(run(&mut s, "list_model_options", json!({})).unwrap()[0]["description"], "With PLC");
    assert!(run(&mut s, "define_model_option", json!({ "name": "PLC", "condition": "NOPE=1" })).is_err());
    assert_eq!(run(&mut s, "apply_model_options", json!({})).unwrap()["switched"], json!([]));
    assert!(run(&mut s, "assign_model_option", json!({ "name": "PLC" })).is_err());
    run(&mut s, "remove_model_option", json!({ "name": "PLC" })).unwrap();
    assert_eq!(run(&mut s, "list_model_options", json!({})).unwrap(), json!([]));
}

#[test]
fn parked_pages_of_a_model_option_are_found_by_their_full_name() {
    let mut s = demo_session();
    run(&mut s, "set_page", json!({ "page": "4", "function": "A2" })).unwrap();
    run(&mut s, "define_model_option", json!({ "name": "PLC" })).unwrap();
    run(&mut s, "assign_model_option", json!({ "name": "PLC", "pages": "=A2/4" })).unwrap();
    run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    let out = run(&mut s, "unassign_model_option", json!({ "pages": "=A2/4" })).unwrap();
    assert_eq!(out["unassigned"], 1);
}

#[test]
fn accept_properties_setting_is_set_and_read() {
    let mut s = demo_session();
    let out = run(&mut s, "set_accept_properties_from_macros", json!({})).unwrap();
    assert_eq!(out["accept_properties_from_macros"], "ask");
    let out = run(&mut s, "set_accept_properties_from_macros", json!({ "value": "never" })).unwrap();
    assert_eq!(out["accept_properties_from_macros"], "never");
    assert!(run(&mut s, "set_accept_properties_from_macros", json!({ "value": "maybe" })).is_err());
    assert_eq!(s.project().unwrap().accept_properties_from_macros, openecraft_core::properties::AcceptProperties::Never);
}

#[test]
fn convert_project_upgrades_every_old_fixture_and_keeps_unknown_fields() {
    let dir = temp_dir("mgmt-fixtures");
    let mut s = session();
    let fixtures = [
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format0.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format1.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format2.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format3.oec"),
    ];
    for (from, text) in fixtures.iter().enumerate() {
        let mut old: Value = serde_json::from_str(text).unwrap();
        old["x_future"] = json!({ "kept": [1, 2] });
        let file = dir.join(format!("old{from}.oec"));
        std::fs::write(&file, old.to_string()).unwrap();
        let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string() })).unwrap();
        assert_eq!((c["from"].as_u64(), c["to"].as_u64()), (Some(from as u64), Some(u64::from(openecraft_core::model::FORMAT))));
        assert!(!c["steps"].as_array().unwrap().is_empty(), "format {from}");
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written["format"], openecraft_core::model::FORMAT);
        assert_eq!(written["x_future"], old["x_future"], "format {from}");
        assert!(dir.join(format!("old{from}.oec.format{from}.bak")).is_file(), "format {from}");
    }
}

#[test]
fn a_batch_writes_no_project_of_an_older_format() {
    let dir = temp_dir("mgmt-batch-older");
    let mut s = session();
    let file = dir.join("old.oec");
    std::fs::write(&file, OLD).unwrap();
    let folder = dir.display().to_string();
    // A dry run writes nothing: it lists the changes.
    let dry = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" }, "dry_run": true })).unwrap();
    assert!(dry[0].get("error").is_none() && dry[0]["changes"].as_array().unwrap().len() == 1, "{dry}");
    let out = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 1);
    assert!(out[0]["error"].as_str().unwrap().contains("older file format 0"), "{out}");
    // The answer names what upgrades it on the command line.
    assert!(out[0]["upgrade"].as_str().unwrap().contains("convert_project"), "{out}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!dir.join("old.oec.format0.bak").exists());
    // Following it, the batch writes.
    run(&mut s, "convert_project", json!({ "path": file.display().to_string() })).unwrap();
    let out = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" } })).unwrap();
    assert!(out.as_array().unwrap().iter().any(|o| o["written"] == true), "{out}");
}

#[test]
fn converting_a_split_project_keeps_its_whole_folder() {
    let dir = temp_dir("mgmt-convert-split");
    let mut s = session();
    let index = dir.join("plant").join("plant.oecp");
    run(&mut s, "new_project", json!({ "demo": true, "path": index.display().to_string() })).unwrap();
    make_older(&index);
    let before = relative_bytes(&dir.join("plant"));
    run(&mut s, "convert_project", json!({ "path": index.display().to_string() })).unwrap();
    let backup = dir.join(format!("plant.format{}.bak", openecraft_core::model::FORMAT - 1));
    assert_eq!(relative_bytes(&backup), before);
    assert!(before.iter().any(|(p, _)| p.starts_with("pages")));
}

#[test]
fn an_older_project_folder_is_converted_in_place_and_then_written() {
    let dir = temp_dir("mgmt-convert-folder");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.display().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": path })).unwrap();
    let id = openecraft_core::store::layout::project_key(&manifest);
    drop(s);
    make_older(&dir.join("plant").join("project.json"));
    // `--project` with a change: refused, the folder stays as it is.
    let edit = |expect_ok: bool| {
        let mut s = session();
        s.open(&path).unwrap();
        run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
        assert_eq!(s.write_back().is_ok(), expect_ok);
    };
    let before = relative_bytes(&dir.join("plant"));
    edit(false);
    assert_eq!(relative_bytes(&dir.join("plant")), before);
    // convert_project upgrades the folder in place, keeping its project ID.
    let mut s = session();
    let c = run(&mut s, "convert_project", json!({ "path": path })).unwrap();
    assert_eq!(c["from"].as_u64(), Some(u64::from(openecraft_core::model::FORMAT - 1)));
    assert!(dir.join(format!("plant.format{}.bak", openecraft_core::model::FORMAT - 1)).join("project.json").is_file());
    edit(true);
    let mut s = session();
    s.open(&path).unwrap();
    assert_eq!(s.project().unwrap().info.company, "ACME");
    assert_eq!(openecraft_core::store::layout::project_key(&manifest), id);
}

#[test]
fn an_older_archive_converted_in_place_is_kept_first() {
    let dir = temp_dir("mgmt-convert-archive");
    let mut zip = openecraft_core::zip::ZipWriter::new("2024-01-01");
    zip.add("project.oec", OLD.as_bytes());
    let old = zip.finish();
    let file = dir.join("old.oecz");
    std::fs::write(&file, &old).unwrap();
    let mut s = session();
    let out = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "oecz" })).unwrap();
    assert_eq!(out["from"].as_u64(), Some(0));
    assert_eq!(std::fs::read(dir.join("old.oecz.format0.bak")).unwrap(), old);
    assert_ne!(std::fs::read(&file).unwrap(), old);
    // Converted into a project file beside it, the archive stays as it is and needs no backup.
    let other = dir.join("other.oecz");
    std::fs::write(&other, &old).unwrap();
    run(&mut s, "convert_project", json!({ "path": other.display().to_string() })).unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), old);
    assert!(dir.join("other.oec").is_file());
    assert!(!dir.join("other.oecz.format0.bak").exists());
}

#[test]
fn projects_are_copied_by_scope_into_a_folder() {
    let dir = temp_dir("mgmt-copy");
    let a = save_project(&dir, "a.oec", "Line A", "ACME");
    let b = save_project(&dir, "b.oec", "Line B", "ACME");
    let to = dir.join("copies");
    let mut s = demo_session();

    // Several projects at once, each stored as its original.
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": format!("{a};{b}"), "scope": "header" })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 2);
    assert!(to.join("a.oec").is_file() && to.join("b.oec").is_file());
    assert_eq!(out[1]["scope"], "header");
    // Nothing is written over.
    let again = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": a })).unwrap();
    assert!(again[0]["error"].as_str().unwrap().contains("a.oec"));
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": format!("{a};{b}"), "name": "X" })).is_err());

    // The open project, unsaved changes included, under a new name.
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "scope": "interactive", "name": "Line C" })).unwrap();
    let file = out[0]["file"].as_str().unwrap();
    assert!(file.ends_with("Line C.oecproj"), "{file}");
    let (copy, _, _) = openecraft_core::projects::read_path(Path::new(file)).unwrap();
    assert_eq!(copy.info.name, "Line C");
    assert!(copy.pages.iter().all(|p| openecraft_core::project_copy::is_interactive(p.kind)));

    // Names and scopes are checked.
    let bad = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "A|B?" })).unwrap_err();
    assert!(bad.contains("| ?"), "{bad}");
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "scope": "most" })).unwrap_err().contains("most"));
    // An empty folder is refused; an empty name or scope is none.
    assert!(run(&mut s, "copy_project", json!({ "folder": " " })).is_err());
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": b, "name": "", "scope": "" }));
    assert!(out.unwrap()[0]["error"].as_str().unwrap_or_default().contains("b.oec"), "b.oec was copied before: refused by its own name");

    // A project folder is copied by the folder it is in.
    let folder = dir.join("Plant");
    openecraft_core::store::ProjectFolderStore::create(&folder.join("Plant.oecproj"), s.project().unwrap()).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": folder.display().to_string() })).unwrap();
    assert!(out[0]["file"].as_str().unwrap_or_default().ends_with("Plant.oecproj"), "{out}");

    // Creator and date chosen at creation; a display name may hold any character, only a
    // file named after it is not.
    run(&mut s, "new_project", json!({ "name": "Line 1/2", "creator": "NS", "date": "2026-12-08", "discard": true })).unwrap();
    let info = &s.project().unwrap().info;
    assert_eq!((info.name.as_str(), info.creator.as_str(), info.date.as_str()), ("Line 1/2", "NS", "2026-12-08"));
    run(&mut s, "set_project_info", json!({ "name": "Plant: Hall <A>" })).unwrap();
    assert_eq!(s.project().unwrap().info.name, "Plant: Hall <A>");
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string() })).unwrap();
    assert!(out[0]["file"].as_str().unwrap().ends_with("Plant_ Hall _A_.oecproj"), "{out}");
    // The folder of a project folder holding files already is not written into.
    std::fs::create_dir_all(to.join("Line E")).unwrap();
    std::fs::write(to.join("Line E").join("notes.txt"), "x").unwrap();
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "Line E" })).unwrap_err().contains("Line E"));
}

#[test]
fn the_copy_of_the_open_archive_is_an_archive_saying_whose_copy_it_is() {
    let dir = temp_dir("mgmt-copy-archive");
    let file = dir.join("plant.oecz");
    let opts = ArchiveOptions { comment: "As built".into(), date: "2026-03-01".into(), ..Default::default() };
    std::fs::write(&file, archive::archive_with(&Project::new_default(), &opts, Vec::new())).unwrap();
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": file.display().to_string(), "discard": true })).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": dir.join("copies").display().to_string() })).unwrap();
    let copy = std::fs::read(out[0]["file"].as_str().unwrap()).unwrap();
    let manifest = archive::manifest(&copy).unwrap();
    assert_eq!((manifest.comment.as_str(), manifest.archived.clone()), ("Copy (Entire project) of the archive of 2026-03-01: As built", today()));
}

#[test]
fn a_name_with_dots_or_a_separator_names_a_file_the_files_list_can_give() {
    let dir = temp_dir("mgmt-copy-names");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Line A; B", "creator": "", "date": "", "path": dir.join("Line 4.2").display().to_string(), "discard": true })).unwrap();
    // A path with a dot in its name is still a project folder.
    let manifest = dir.join("Line 4.2.oecproj");
    assert!(openecraft_core::store::layout::is_manifest(&manifest) && manifest.exists(), "{:?}", std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>());
    let to = dir.join("copies");
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "Line C.oec" })).unwrap();
    let file = out[0]["file"].as_str().unwrap().to_string();
    assert!(file.ends_with("Line C.oecproj") && !file.contains(".oec."), "{file}");
    // A copy named after the project has no ';' that would split the list of files.
    run(&mut s, "new_project", json!({ "name": "Line A; B", "discard": true })).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string() })).unwrap();
    let file = out[0]["file"].as_str().unwrap().to_string();
    assert!(file.ends_with("Line A_ B.oecproj"), "{file}");
    let again = run(&mut s, "copy_project", json!({ "folder": dir.join("again").display().to_string(), "files": file })).unwrap();
    assert!(again[0]["error"].is_null(), "{again}");
}

#[test]
fn empty_creator_and_date_keep_those_of_the_template() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "template": "Machine", "discard": true })).unwrap();
    let creator = s.project().unwrap().info.creator.clone();
    run(&mut s, "new_project", json!({ "template": "Machine", "creator": " ", "date": "", "discard": true })).unwrap();
    assert_eq!(s.project().unwrap().info.creator, creator);
    run(&mut s, "set_project_info", json!({ "date": "2026-01-02" })).unwrap();
    run(&mut s, "new_project", json!({ "creator": "NS", "date": "2026-12-08", "discard": true })).unwrap();
    assert_eq!((s.project().unwrap().info.creator.as_str(), s.project().unwrap().info.date.as_str()), ("NS", "2026-12-08"));
}
