use super::*;
use crate::testing::*;
use openecraft_core::macros::from_page;
use openecraft_core::engine::Origin;
use openecraft_core::sample::demo_project;

#[test]
fn options_rules_and_generation() {
    let dir = temp_dir("config");
    let file = dir.join("macros.json");
    let mut lib = MacroLibrary::default();
    let demo = demo_project();
    let mut m = from_page(&demo.pages[1], "Motor");
    m.page_description = "Motor {LINE}".into();
    lib.upsert_variant(m, "");
    std::fs::write(&file, serde_json::to_string(&lib).unwrap()).unwrap();

    let mut s = new_session();
    run(&mut s, "set_option", json!({ "name": "LINE", "choices": "L1, L2", "value": "L2" })).unwrap();
    assert!(run(&mut s, "set_option", json!({ "name": "LINE", "value": "L9" })).unwrap_err().contains("not one of its choices"));
    let cfg = run(&mut s, "add_rule", json!({ "macro": "Motor", "condition": "LINE=L2" })).unwrap();
    assert_eq!(cfg["rules"][0]["number"], 1);
    let g = run(&mut s, "generate_pages", json!({ "macros": file.to_str().unwrap() })).unwrap();
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);
    assert_eq!(s.project().unwrap().pages[1].description, "Motor L2");
    run(&mut s, "set_option", json!({ "name": "LINE", "value": "L1" })).unwrap();
    let g = run(&mut s, "generate_pages", json!({ "macros": file.to_str().unwrap() })).unwrap();
    assert_eq!((g["removed"].as_u64(), g["pages"].as_array().unwrap().len()), (Some(1), 0));
    run(&mut s, "delete_rule", json!({ "number": 1 })).unwrap();
    assert!(run(&mut s, "delete_rule", json!({ "number": 1 })).is_err());
    run(&mut s, "delete_option", json!({ "name": "LINE" })).unwrap();
    assert_eq!(run(&mut s, "get_configuration", json!({})).unwrap(), json!({ "options": [], "rules": [] }));
}

#[test]
fn preplanning_is_imported_from_csv_and_pages_generated() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let dir = temp_dir("preplanning");
    let csv = dir.join("plan.csv");
    std::fs::write(&csv, "Segment;Tag;Kind;Description;Power (kW);Voltage;Part;Macro\nPlant/Pumps;-M60;Motor;Pump 1;7,5;400 V;;Page one\nPlant/Pumps;-M61;Motor;Pump 2;5;400 V;;\n").unwrap();
    let r = run(&mut s, "import_preplanning", json!({ "path": csv.to_str().unwrap() })).unwrap();
    assert_eq!((r["segments_created"].as_u64(), r["devices_added"].as_u64()), (Some(2), Some(2)));
    let prj = s.project().unwrap();
    let mut m = openecraft_core::macros::from_page(&prj.pages[1], "Page one");
    m.kind = openecraft_core::macros::MacroKind::Page;
    let lib = dir.join("macros.json");
    std::fs::write(&lib, serde_json::to_string(&openecraft_core::macros::MacroLibrary { macros: vec![m] }).unwrap()).unwrap();
    let g = run(&mut s, "generate_preplanning_pages", json!({ "macros": lib.to_str().unwrap(), "segment": "Plant/Pumps" })).unwrap();
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);
    assert!(run(&mut s, "generate_preplanning_pages", json!({ "macros": lib.to_str().unwrap(), "segment": "Nope" })).is_err());
}

#[test]
fn macro_boxes_are_updated_from_a_library_file() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let dir = temp_dir("macro-boxes");
    let prj = s.legacy_mut().unwrap();
    let sel: std::collections::BTreeSet<u64> = [prj.pages[1].symbols[0].id].into();
    let m = openecraft_core::macros::from_selection(&prj.pages[1], &sel, "One");
    openecraft_core::macro_boxes::place(prj, 1, &m, &Default::default(), openecraft_core::geom::p(200.0, 150.0));
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "NEW".into(), size: 3.0, ..Default::default() });
    let lib = dir.join("macros.json");
    std::fs::write(&lib, serde_json::to_string(&MacroLibrary { macros: vec![changed] }).unwrap()).unwrap();
    let r = run(&mut s, "update_macro_boxes", json!({ "macros": lib.to_str().unwrap() })).unwrap();
    assert_eq!(r["updated"], 1);
    assert!(s.project().unwrap().pages[1].texts.iter().any(|t| t.text == "NEW"));
}

#[test]
fn check_schemes_are_written_and_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    s.legacy_mut().unwrap().check_settings.disabled.push("cables".into());
    let file = temp_dir("check-scheme").join("scheme.json");
    run(&mut s, "export_check_scheme", json!({ "path": file.to_str().unwrap() })).unwrap();
    s.legacy_mut().unwrap().check_settings.disabled.clear();
    let r = run(&mut s, "import_check_scheme", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["disabled"], json!(["cables"]));
}

#[test]
fn settings_schemes_are_written_and_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("settings-scheme").join("settings.json");
    run(&mut s, "export_settings", json!({ "path": file.to_str().unwrap() })).unwrap();
    run(&mut s, "new_project", json!({ "discard": true })).unwrap();
    let r = run(&mut s, "import_settings", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["taken"].as_array().unwrap().len(), 11);
}

#[test]
fn plot_style_tables_are_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("plot-styles").join("table.stb");
    let body = "lineweight_table{\n 0=0.0\n}\nplot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n  screen=100\n  lineweight=0\n }\n}\n";
    std::fs::write(&file, format!("PIAFILEVERSION_2.0,STBVER1\n{body}")).unwrap();
    let r = run(&mut s, "import_plot_styles", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["styles"], 1);
    assert!(s.project().unwrap().plot_table.is_some());
    std::fs::write(&file, b"nothing").unwrap();
    assert!(run(&mut s, "import_plot_styles", json!({ "path": file.to_str().unwrap() })).is_err());
}

#[test]
fn macros_are_saved_listed_inserted_and_deleted_in_a_library_file() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("save-macro").join("macros.json");
    let path = file.to_str().unwrap();
    let page = s.project().unwrap().pages[1].clone();
    let motor = page.symbols.iter().find(|x| x.tag == "-M1").unwrap().id;
    let saved = run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "ids": [motor], "name": "Motor", "category": "Motors" })).unwrap();
    assert_eq!((saved["kind"].as_str(), saved["variant"].as_str(), saved["new_macro"].as_bool()), (Some("window"), Some("A"), Some(true)));
    let b = run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "ids": [motor, page.symbols[0].id], "name": "Motor", "variant": "B" })).unwrap();
    assert_eq!((b["new_macro"].as_bool(), b["replaced"].as_bool()), (Some(false), Some(false)));
    run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "name": "Feeder" })).unwrap();
    assert!(run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "name": "Motor" })).unwrap_err().contains("Motor"));
    assert!(run(&mut s, "save_macro", json!({ "macros": path, "page": "nope", "name": "X" })).is_err());

    let list = run(&mut s, "list_macros", json!({ "macros": path })).unwrap();
    let names: Vec<(&str, &str)> = list["macros"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap(), m["kind"].as_str().unwrap())).collect();
    assert_eq!(names, [("Feeder", "page"), ("Motor", "window")]);
    assert_eq!(list["macros"][1]["variants"], json!(["A", "B"]));

    let placed = run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name, "name": "Motor", "variant": "B", "x": 300, "y": 200 })).unwrap();
    assert_eq!(placed["ids"].as_array().unwrap().len(), 2);
    let i = s.project().unwrap().pages.iter().position(|p| p.id == page.id).unwrap();
    assert_eq!(s.project().unwrap().pages[i].macro_boxes.len(), 1);
    let pages = s.project().unwrap().pages.len();
    let inserted = run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name, "name": "Feeder" })).unwrap();
    assert_eq!((s.project().unwrap().pages.len(), inserted["variant"].as_str()), (pages + 1, Some("A")));
    assert!(run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name })).is_err());

    assert!(run(&mut s, "delete_macro", json!({ "macros": path, "name": "Motor", "variant": "A" })).is_err());
    run(&mut s, "delete_macro", json!({ "macros": path, "name": "Motor", "variant": "B" })).unwrap();
    let r = run(&mut s, "delete_macro", json!({ "macros": path, "name": "Feeder" })).unwrap();
    assert_eq!(r["macros"], 1);
    let lib = MacroLibrary::from_json(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(lib.macros[0].variant_names(), ["A"]);
    assert!(run(&mut s, "delete_macro", json!({ "macros": path, "name": "Feeder" })).is_err());
}

/// Runs `tool` and checks that it was one undo step named after it that undo takes back exactly
/// (and redo brings back).
fn one_step(s: &mut Session, tool: &str, args: Value) -> Value {
    let (before, steps) = (s.project().unwrap().clone(), s.steps().len());
    let r = run(s, tool, args).unwrap();
    let after_steps = s.steps();
    assert_eq!(after_steps.len(), steps + 1, "{tool}: one step");
    assert_eq!(after_steps.last(), Some(&(Origin::Cli, tool.to_string())), "{tool}: named after the tool, from the command line");
    let after = s.project().unwrap().clone();
    assert_ne!(after, before, "{tool} changed nothing");
    run(s, "undo", json!({})).unwrap();
    assert!(*s.project().unwrap() == before, "{tool}: undo takes the step back exactly");
    run(s, "redo", json!({})).unwrap();
    assert!(*s.project().unwrap() == after, "{tool}: redo brings it back");
    r
}

/// Runs `tool`, which fails: the project and the history stay as they were.
fn refused(s: &mut Session, tool: &str, args: Value) {
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    assert!(run(s, tool, args).is_err(), "{tool} should fail");
    assert!(*s.project().unwrap() == before, "{tool}: a failure changes nothing");
    assert_eq!(s.steps(), steps, "{tool}: a failure records no step");
}

#[test]
fn every_changing_configuration_tool_is_one_named_step() {
    let dir = temp_dir("config-steps");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();

    // Settings and check schemes taken from another project.
    let mut other = demo_project();
    other.wire_colors = !s.project().unwrap().wire_colors;
    std::fs::write(path("settings.json"), openecraft_core::settings_scheme::export(&other)).unwrap();
    // The settings carry the check scheme too: the one imported after them differs.
    other.check_settings.disabled.push("cables".into());
    std::fs::write(path("checks.json"), openecraft_core::checks::scheme_json(&other)).unwrap();
    one_step(&mut s, "import_settings", json!({ "path": path("settings.json") }));
    one_step(&mut s, "import_check_scheme", json!({ "path": path("checks.json") }));
    let body = "lineweight_table{\n 0=0.0\n}\nplot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n  screen=100\n  lineweight=0\n }\n}\n";
    std::fs::write(path("table.stb"), format!("PIAFILEVERSION_2.0,STBVER1\n{body}")).unwrap();
    one_step(&mut s, "import_plot_styles", json!({ "path": path("table.stb") }));

    // A window macro placed from a library file, then updated from a changed one.
    let page = s.project().unwrap().pages[1].clone();
    let motor = page.symbols.iter().find(|x| x.tag == "-M1").unwrap().id;
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page.name, "ids": [motor], "name": "Motor" })).unwrap();
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page.name, "name": "Feeder" })).unwrap();
    one_step(&mut s, "insert_library_macro", json!({ "macros": path("macros.json"), "page": page.name, "name": "Motor", "x": 300, "y": 200 }));
    let mut lib = MacroLibrary::from_json(&std::fs::read_to_string(path("macros.json")).unwrap()).unwrap();
    let m = lib.macros.iter_mut().find(|m| m.name == "Motor").unwrap();
    m.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "NEW".into(), size: 3.0, ..Default::default() });
    std::fs::write(path("changed.json"), serde_json::to_string(&lib).unwrap()).unwrap();
    assert_eq!(one_step(&mut s, "update_macro_boxes", json!({ "macros": path("changed.json") }))["updated"], 1);

    // Pre-planning imported, then its pages generated.
    std::fs::write(path("plan.csv"), "Segment;Tag;Kind;Description;Power (kW);Voltage;Part;Macro\nPlant/Pumps;-M60;Motor;Pump 1;7,5;400 V;;Feeder\n").unwrap();
    one_step(&mut s, "import_preplanning", json!({ "path": path("plan.csv") }));
    let g = one_step(&mut s, "generate_preplanning_pages", json!({ "macros": path("macros.json") }));
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);

    // Pages generated by the rules of the configurator.
    run(&mut s, "set_option", json!({ "name": "LINE", "choices": "L1, L2", "value": "L2" })).unwrap();
    run(&mut s, "add_rule", json!({ "macro": "Feeder", "condition": "LINE=L2" })).unwrap();
    assert_eq!(one_step(&mut s, "generate_pages", json!({ "macros": path("macros.json") }))["pages"].as_array().unwrap().len(), 1);
}

#[test]
fn a_failing_edit_takes_back_what_it_changed_and_records_no_step() {
    let mut s = new_session();
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    let r: Result<(), String> = edit_copy(&mut s, "import_plot_styles", |prj| {
        prj.wire_colors = !prj.wire_colors;
        prj.check_settings.disabled.push("cables".into());
        Err("refused".into())
    });
    assert_eq!(r, Err("refused".to_string()));
    assert!(*s.project().unwrap() == before, "the copy is dropped");
    assert_eq!(s.steps(), steps);
    // An edit that changes nothing makes no step.
    edit_copy(&mut s, "import_plot_styles", |_| Ok(())).unwrap();
    assert_eq!(s.steps(), steps);
}

#[test]
fn a_failing_configuration_tool_changes_nothing() {
    let dir = temp_dir("config-refused");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    std::fs::write(path("bad.json"), "{ not json").unwrap();
    refused(&mut s, "import_settings", json!({ "path": path("bad.json") }));
    refused(&mut s, "import_check_scheme", json!({ "path": path("bad.json") }));
    refused(&mut s, "import_plot_styles", json!({ "path": path("bad.json") }));
    refused(&mut s, "update_macro_boxes", json!({ "macros": path("bad.json") }));
    let page = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page, "name": "Feeder" })).unwrap();
    refused(&mut s, "insert_library_macro", json!({ "macros": path("macros.json"), "page": "nope" }));
    refused(&mut s, "generate_preplanning_pages", json!({ "macros": path("macros.json"), "segment": "Nope" }));
    refused(&mut s, "import_preplanning", json!({ "path": path("missing.csv") }));
    refused(&mut s, "generate_pages", json!({ "macros": path("bad.json") }));
}

#[test]
fn the_reading_tools_record_no_step() {
    let dir = temp_dir("config-reads");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    run(&mut s, "export_settings", json!({ "path": path("settings.json") })).unwrap();
    run(&mut s, "export_check_scheme", json!({ "path": path("checks.json") })).unwrap();
    let page = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page, "name": "Feeder" })).unwrap();
    run(&mut s, "list_macros", json!({ "macros": path("macros.json") })).unwrap();
    // Changes nothing: no step either.
    run(&mut s, "generate_pages", json!({ "macros": path("macros.json") })).unwrap();
    assert!(*s.project().unwrap() == before);
    assert_eq!(s.steps(), steps);
}

#[test]
fn the_configuration_tools_write_no_legacy_write() {
    let source = include_str!("../config.rs");
    for site in ["legacy_mut(", "plugins_and_project(", "edit_in_next_revision(", ".edit(", ".track(", ".track_as(", ".amend("] {
        assert!(!source.contains(site), "config.rs writes the project past an operation: {site}");
    }
}
