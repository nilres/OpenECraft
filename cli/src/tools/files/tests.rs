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

/// `path` relative to the folder the tests run in.
fn relative(path: &Path) -> PathBuf {
    let cwd = std::env::current_dir().unwrap();
    let common = cwd.components().zip(path.components()).take_while(|(a, b)| a == b).count();
    let mut rel: PathBuf = cwd.components().skip(common).map(|_| "..").collect();
    rel.extend(path.components().skip(common));
    rel
}

/// The file on one line with `locked` written at its default: not canonical. Returns the file
/// as it was.
fn edit(file: &Path) -> Vec<u8> {
    let original = std::fs::read(file).unwrap();
    let mut value: Value = serde_json::from_slice(&original).unwrap();
    value["locked"] = json!(false);
    std::fs::write(file, serde_json::to_vec(&value).unwrap()).unwrap();
    original
}

#[test]
fn fmt_names_and_types_files_given_by_a_relative_path() {
    let dir = demo_folder("files-relative");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let original = edit(&page);
    let rel = relative(&dir).join("pages").join("..").join("pages").join("3.json");
    assert!(rel.is_relative(), "{}", rel.display());
    let out = run(&mut s, "fmt", json!({ "files": rel.to_str().unwrap() })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), original);
    let out = run(&mut s, "fmt", json!({ "path": relative(&dir).to_str().unwrap(), "check": true })).unwrap();
    assert!(out["files"].as_u64().unwrap() > 10, "{out}");
}

#[test]
fn fmt_refuses_a_project_of_a_newer_or_an_older_version() {
    let mut s = session();
    for (name, file) in [("files-version-folder", "demo.oecproj"), ("files-version-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let on = OnDisk::named(&dir).unwrap();
        let index = dir.join(&on.index);
        let original = std::fs::read(&index).unwrap();
        let page = dir.join("pages").join("3.json");
        let page_original = edit(&page);
        let edited = std::fs::read(&page).unwrap();
        let layout = |value: u32| {
            let mut v: Value = serde_json::from_slice(&original).unwrap();
            v["layout"] = value.into();
            std::fs::write(&index, serde_json::to_vec(&v).unwrap()).unwrap();
        };
        layout(storage::LAYOUT + 1);
        for args in [json!({ "path": dir.to_str().unwrap() }), json!({ "files": page.to_str().unwrap() }), json!({ "path": dir.to_str().unwrap(), "check": true })] {
            let err = run(&mut s, "fmt", args).unwrap_err();
            assert!(err.contains("newer version"), "{err}");
        }
        layout(storage::LAYOUT - 1);
        let err = run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("older version") && err.contains("save it once"), "{err}");
        assert_eq!(std::fs::read(&page).unwrap(), edited, "nothing written");
        std::fs::write(&index, &original).unwrap();
        run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap();
        assert_eq!(std::fs::read(&page).unwrap(), page_original);
    }
}

#[test]
fn fmt_and_show_file_take_only_files_of_a_project() {
    let dir = demo_folder("files-outside");
    let mut s = session();
    let loose = temp_dir("files-outside-loose").join("a.json");
    let content = "{\"b\":1,\"a\":2}";
    std::fs::write(&loose, content).unwrap();
    // Beside the project files, and the same file reached from above the project folder.
    let beside = dir.join("notes.json");
    std::fs::write(&beside, content).unwrap();
    let escaped = dir.join("pages").join("..").join("..").join(dir.file_name().unwrap()).join("notes.json");
    for file in [&loose, &beside, &escaped] {
        let err = run(&mut s, "fmt", json!({ "files": file.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("is no file of a project"), "{err}");
        let err = run(&mut s, "show_file", json!({ "path": file.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("is no file of a project"), "{err}");
    }
    assert_eq!(std::fs::read_to_string(&loose).unwrap(), content);
    assert_eq!(std::fs::read_to_string(&beside).unwrap(), content);
}

#[test]
fn fmt_covers_the_library_files_of_a_project_folder() {
    let dir = demo_folder("files-library");
    let mut s = session();
    let on = OnDisk::named(&dir).unwrap();
    let library = on.files().into_iter().find(|f| on.name_of(f).starts_with("library/") && !on.name_of(f).ends_with(".order.json")).expect("a library file");
    let original = std::fs::read(&library).unwrap();
    // On one line, the keys in their order.
    let line: String = String::from_utf8(original.clone()).unwrap().lines().map(str::trim).collect();
    std::fs::write(&library, line).unwrap();
    let err = run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap(), "check": true })).unwrap_err();
    assert!(err.contains(&on.name_of(&library)), "{err}");
    run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap();
    assert_eq!(std::fs::read(&library).unwrap(), original);
}

#[test]
fn fmt_reports_a_file_that_does_not_read_as_its_type() {
    let dir = demo_folder("files-untyped");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    value["locked"] = json!("no");
    let edited = serde_json::to_vec(&value).unwrap();
    std::fs::write(&page, &edited).unwrap();
    let path = dir.to_str().unwrap();
    let err = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap_err();
    assert!(err.contains("do not read as their type") && err.contains("pages/3.json"), "{err}");
    let out = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(out["not_typed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), edited, "left as it is");
}

#[test]
fn reading_tools_leave_the_saves_of_an_open_project_folder() {
    let dir = demo_folder("files-seen");
    let mut s = session();
    let manifest = resolve(&dir.join("demo.oecproj"));
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    // Changed by hand (or by a pull) while the project is open.
    let page = dir.join("pages").join("3.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    value["description"] = json!("By hand");
    std::fs::write(&page, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut other = session();
    run(&mut other, "show_file", json!({ "path": page.to_str().unwrap() })).unwrap();
    run(&mut other, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    // A change of the session to the same page does not write over the hand edit.
    let _ = run(&mut s, "set_page", json!({ "page": "2", "scale": 50 }));
    assert!(std::fs::read_to_string(&page).unwrap().contains("By hand"));
}

#[test]
fn show_file_opens_no_project_above_the_mcp_root() {
    let dir = demo_as("files-root", "demo.oecp");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    assert!(run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).is_ok());
    s.mcp_root = Some(dir.join("pages"));
    let err = run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("is no file of a project"), "{err}");
    s.mcp_root = Some(dir.clone());
    assert!(run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).is_ok());
}

#[test]
fn ids_are_whole_numbers_after_keys_of_ids() {
    assert_eq!(ids_of("    \"id\": 12,"), [12]);
    assert_eq!(ids_of("{\"device\":12.0,\"pages\":[3, 4]}"), [12, 3, 4]);
    assert_eq!(ids_of("\"device\" : 12"), [12]);
    // Lengths and indexes of a copper bar are no ids.
    assert!(ids_of("      \"segments\": [120, 80],").is_empty());
    assert!(ids_of("      \"segment\": 1,").is_empty());
    assert!(ids_of("\"id\": 1.5").is_empty());
}

#[test]
fn find_device_refuses_a_blank_tag() {
    let dir = demo_folder("files-blank");
    let mut s = session();
    for tag in ["", "  "] {
        let err = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": tag })).unwrap_err();
        assert!(err.contains("Give a device tag"), "{err}");
    }
}

#[test]
fn find_device_finds_records_written_without_spaces() {
    let dir = demo_folder("files-spelling");
    let mut s = session();
    let device = device_file(&dir, "=PLANT+CAB1-K1");
    // Written by a script: one line, no spaces.
    let value: Value = serde_json::from_slice(&std::fs::read(&device).unwrap()).unwrap();
    std::fs::write(&device, serde_json::to_vec(&value).unwrap()).unwrap();
    let found = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    let places = found["devices"][0]["places"].as_array().unwrap();
    assert!(places.iter().any(|p| p["file"].as_str().unwrap().starts_with("data/devices/")), "{found}");
}

#[test]
fn find_device_finds_a_tag_kept_with_spaces() {
    let dir = temp_dir("files-spaces");
    let mut s = session();
    let mut prj = openecraft_core::sample::demo_project();
    let symbol = prj.pages.iter_mut().flat_map(|pg| pg.symbols.iter_mut()).find(|sym| sym.tag == "-K1").unwrap();
    symbol.tag = "-K1 ".into();
    s.replace(prj, None);
    run(&mut s, "save_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    let found = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert!(found["devices"].as_array().unwrap().iter().any(|d| d["tag"].as_str().unwrap().ends_with("-K1 ")), "{found}");
}

#[test]
fn find_device_finds_a_tag_kept_verbatim_by_its_name() {
    let dir = temp_dir("files-verbatim");
    let mut s = session();
    let mut prj = openecraft_core::sample::demo_project();
    let symbol = prj.pages.iter_mut().flat_map(|pg| pg.symbols.iter_mut()).find(|sym| sym.tag == "-K1").unwrap();
    // An aspect twice: no row builds it, the row keeps the whole tag and no name.
    symbol.tag = "=A1=B2-K1".into();
    s.replace(prj, None);
    run(&mut s, "save_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    let path = dir.to_str().unwrap();
    let found = run(&mut s, "find_device", json!({ "path": path, "tag": "-K1" })).unwrap();
    assert!(found["devices"].as_array().unwrap().iter().any(|d| d["tag"] == "=A1=B2-K1"), "{found}");
    let full = run(&mut s, "find_device", json!({ "path": path, "tag": "=A1=B2-K1" })).unwrap();
    assert_eq!(full["devices"].as_array().unwrap().len(), 1, "{full}");
}

#[test]
fn fmt_takes_a_file_given_twice_once() {
    let dir = demo_folder("files-twice");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let original = edit(&page);
    let (path, files) = (dir.to_str().unwrap(), format!("{0}; {0}", page.to_str().unwrap()));
    let err = run(&mut s, "fmt", json!({ "path": path, "files": files, "check": true })).unwrap_err();
    assert!(err.contains("(1): pages/3.json") && !err.contains("pages/3.json, pages/3.json"), "{err}");
    let out = run(&mut s, "fmt", json!({ "path": path, "files": files })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), original);
}

#[test]
fn check_files_names_each_problem_with_its_file_and_line() {
    let mut s = session();
    for (name, file) in [("files-check-folder", "demo.oecproj"), ("files-check-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let path = dir.to_str().unwrap();
        let out = run(&mut s, "check_files", json!({ "path": path })).unwrap();
        assert_eq!(out["findings"], json!([]), "{out}");
        assert!(out["files"].as_u64().unwrap() > 10, "{out}");

        // A page the index names without its file, and a page file that does not parse.
        let on = OnDisk::named(&dir).unwrap();
        let index = dir.join(&on.index);
        let original = std::fs::read(&index).unwrap();
        let mut v: Value = serde_json::from_slice(&original).unwrap();
        v["pages"].as_array_mut().unwrap().push(json!("9301"));
        std::fs::write(&index, storage::canonical(&v).unwrap()).unwrap();
        let line = String::from_utf8(std::fs::read(&index).unwrap()).unwrap().lines().position(|l| l.contains("9301")).unwrap() + 1;
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(err.contains(&format!("{}:{line}: ", on.index)) && err.contains("pages/9301.json") && err.contains("(missing_object)"), "{err}");

        let page = dir.join("pages").join("3.json");
        let page_original = std::fs::read(&page).unwrap();
        std::fs::write(&page, b"{\n  \"id\": 3,\n  \"name\"\n}\n").unwrap();
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(err.contains("(2)") && err.contains("pages/3.json:3: ") && err.contains("(parse)"), "{err}");

        // Repaired, the files pass again.
        std::fs::write(&page, page_original).unwrap();
        std::fs::write(&index, &original).unwrap();
        run(&mut s, "check_files", json!({ "path": path })).unwrap();
    }
}

#[test]
fn check_files_refuses_a_project_of_an_older_version() {
    let dir = demo_as("files-check-older", "demo.oecp");
    let index = dir.join("demo.oecp");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    v["layout"] = (storage::LAYOUT - 1).into();
    std::fs::write(&index, serde_json::to_vec(&v).unwrap()).unwrap();
    let err = run(&mut session(), "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("older version") && err.contains("check its files"), "{err}");
}
