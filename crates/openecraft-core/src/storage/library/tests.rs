use super::*;
use crate::sample::demo_project;
use crate::model::Project;
use crate::storage;

#[test]
fn only_files_of_known_kinds_and_the_standard_are_library_files() {
    for yes in ["library/general/part/a~1.json", "library/general/title_block.order.json", "library/general/symbol/x.json"] {
        assert!(is_file(yes), "{yes}");
    }
    for no in ["library/macro.json", "library/other/part/a.json", "library/general/other/a.json","library/general/part/a.json.tmp", "library/general/part/a/b.json", "library/general/part", "library/general/part/.json", "data/parts/a.json"] {
        assert!(!is_file(no), "{no}");
    }
}

#[test]
fn extracting_and_restoring_gives_the_files_of_the_project_again() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(crate::model::forms::Form { name: "TB".into(), ..Default::default() });
    prj.sync_device_ids();
    let files = storage::split(&prj).unwrap();
    let mut moved = files.clone();
    let from = extract(&mut moved).unwrap();
    assert!(from.iter().any(|p| p.starts_with("data/parts/")) && moved.keys().any(|p| is_file(p)));
    assert!(!moved.keys().any(|p| p.starts_with("data/parts/")));
    // The same bytes under every extraction.
    let mut again = files.clone();
    extract(&mut again).unwrap();
    assert_eq!(again, moved);
    let library: Files = moved.iter().filter(|(p, _)| is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    let mut back: Files = moved.into_iter().filter(|(p, _)| !is_file(p)).collect();
    restore(&mut back, &library).unwrap();
    assert!(storage::join(&back).unwrap().0 == prj);
}

#[test]
fn an_item_without_a_unique_name_stays_in_the_forms() {
    let mut prj = demo_project();
    for _ in 0..2 {
        prj.forms.title_blocks.push(crate::model::forms::Form { name: "Same".into(), ..Default::default() });
    }
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    assert!(!files.keys().any(|p| p.contains("title_block")));
    assert!(std::str::from_utf8(&files["data/forms.json"]).unwrap().contains("Same"));
}

#[test]
fn a_newer_or_damaged_item_file_is_refused_with_its_path() {
    let mut library = Files::new();
    library.insert("library/general/part/a.json".into(), br#"{"format": 99, "id": "", "kind": "part", "standard": "general", "key": "a", "name": "a", "item": {}}"#.to_vec());
    let err = restore(&mut Files::new(), &library).unwrap_err();
    assert!(err.contains("library/general/part/a.json"), "{err}");
    library.insert("library/general/part/a.json".into(), b"{ half".to_vec());
    assert!(restore(&mut Files::new(), &library).unwrap_err().contains("library/general/part/a.json"));
}

#[test]
fn a_property_arrangement_is_a_library_file_of_its_own() {
    let mut prj = demo_project();
    prj.property_db.schemes.push(crate::model::props::Scheme { name: "Contactor".into(), pin_labels: Some(Default::default()), ..Default::default() });
    prj.property_db.symbol_schemes.insert("coil".into(), "Contactor".into());
    prj.sync_device_ids();
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    let library: Files = files.iter().filter(|(p, _)| is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    assert!(library.keys().any(|p| p.starts_with("library/general/property_scheme/")), "{:?}", library.keys().collect::<Vec<_>>());
    let mut back: Files = files.into_iter().filter(|(p, _)| !is_file(p)).collect();
    restore(&mut back, &library).unwrap();
    assert!(storage::join(&back).unwrap().0 == prj);
}

/// The demo with an item of every kind, its library ids given.
fn with_every_kind() -> Project {
    use crate::model::{forms, properties, props};
    let mut prj = demo_project();
    prj.symbols.push(crate::model::symlib::UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    prj.forms.title_blocks.push(forms::Form { name: "TB".into(), ..Default::default() });
    prj.forms.frames.push(serde_json::from_str(r#"{"name": "F1"}"#).unwrap());
    prj.layout.macros.push(serde_json::from_str(r#"{"name": "M1"}"#).unwrap());
    prj.forms.schemes.push(serde_json::from_str(r#"{"name": "RS"}"#).unwrap());
    prj.property_db.schemes.push(props::Scheme { name: "Contactor".into(), ..Default::default() });
    prj.property_db.functions.push(crate::model::functions::FunctionDef { key: "user.fn".into(), name: "Fn".into(), ..Default::default() });
    prj.property_db.properties.push(properties::PropDef { key: "user.p".into(), name: "P".into(), ..Default::default() });
    prj.property_db.replacements.push(properties::ReplacementTable { name: "colours".into(), ..Default::default() });
    prj.page_templates.push(serde_json::from_str(r#"{"name": "PT"}"#).unwrap());
    prj.layers.push(serde_json::from_str(r#"{"name": "LY1"}"#).unwrap());
    prj.normalize();
    prj.sync_library_ids();
    prj
}

fn library_of(files: &Files) -> Files {
    files.iter().filter(|(p, _)| is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect()
}

fn envelope_of(files: &Files, kind: &str) -> Envelope {
    let (_, content) = files.iter().find(|(p, _)| p.starts_with(&format!("library/general/{kind}/"))).unwrap_or_else(|| panic!("no file of {kind}"));
    serde_json::from_slice(content).unwrap()
}

#[test]
fn the_kinds_are_those_the_project_keeps_ids_of() {
    let names: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
    let keys: Vec<&str> = Project::default().library_keys().iter().map(|(kind, _)| *kind).collect();
    assert_eq!(names, keys);
}

#[test]
fn every_kind_is_a_file_with_its_id_and_the_same_bytes_under_every_save() {
    let prj = with_every_kind();
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    for (kind, keys) in prj.library_keys() {
        assert!(!keys.is_empty(), "{kind}");
        for key in keys {
            let id = &prj.library_ids[kind][key];
            assert!(crate::uuid::is_v7(id), "{kind} {key}: {id}");
        }
        let envelope = envelope_of(&files, kind);
        assert_eq!(envelope.id, prj.library_ids[kind][&envelope.key], "{kind}");
    }
    // The ids are in the library files, not in the index; the items are out of their records.
    let index = std::str::from_utf8(&files[storage::INDEX]).unwrap();
    assert!(!index.contains("library_ids") && !index.contains("\"LY1\""), "{index}");
    assert!(!files.contains_key("data/page_templates.json"));
    let db = std::str::from_utf8(&files["data/property_db.json"]).unwrap();
    assert!(!db.contains("user.fn") && !db.contains("user.p") && !db.contains("colours"), "{db}");
    // Read back: the same project, and a second save gives the same bytes.
    let mut back: Files = files.iter().filter(|(p, _)| !is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    restore(&mut back, &library_of(&files)).unwrap();
    let read = storage::join(&back).unwrap().0;
    assert!(read == prj);
    let mut again = storage::split(&read).unwrap();
    extract(&mut again).unwrap();
    assert_eq!(again, files);
}

#[test]
fn a_renamed_item_keeps_its_id_in_its_new_file() {
    let mut prj = with_every_kind();
    let before = prj.library_ids.clone();
    prj.forms.title_blocks.iter_mut().find(|f| f.name == "TB").unwrap().name = "TB new".into();
    prj.layers[0].name = "LY2".into();
    let number = prj.parts[0].number.clone();
    prj.parts[0].number.push_str("-B");
    prj.sync_library_ids();
    assert_eq!(prj.library_ids["title_block"]["TB new"], before["title_block"]["TB"]);
    assert_eq!(prj.library_ids["layer"]["LY2"], before["layer"]["LY1"]);
    assert_eq!(prj.library_ids["part"][&format!("{number}-B")], before["part"][&number]);
    assert!(!prj.library_ids["title_block"].contains_key("TB"));
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    let file = format!("library/general/title_block/{}.json", storage::file_stem("TB new"));
    let envelope: Envelope = serde_json::from_slice(&files[&file]).unwrap();
    assert_eq!((envelope.key.as_str(), envelope.id.as_str()), ("TB new", before["title_block"]["TB"].as_str()));
    assert!(!files.contains_key(&format!("library/general/title_block/{}.json", storage::file_stem("TB"))));
}

#[test]
fn a_new_item_gets_a_new_id_and_a_shared_id_stays_with_one_item() {
    let mut prj = with_every_kind();
    prj.layers.push(serde_json::from_str(r#"{"name": "LY9"}"#).unwrap());
    prj.forms.title_blocks.push(crate::model::forms::Form { name: "TB2".into(), ..Default::default() });
    prj.sync_library_ids();
    let (l9, tb2) = (prj.library_ids["layer"]["LY9"].clone(), prj.library_ids["title_block"]["TB2"].clone());
    assert!(crate::uuid::is_v7(&l9) && l9 != tb2);
    // A copied item file names the id of its original: the copy gets an id of its own.
    let tb = prj.library_ids["title_block"]["TB"].clone();
    prj.library_ids.get_mut("title_block").unwrap().insert("TB2".into(), tb.clone());
    prj.sync_library_ids();
    let ids = &prj.library_ids["title_block"];
    assert_eq!(ids["TB"], tb);
    assert!(ids["TB2"] != tb && crate::uuid::is_v7(&ids["TB2"]));
}

/// The file of an item as version 1 wrote it: the id derived from standard, kind and key.
#[test]
fn an_item_file_of_version_1_reads_and_its_id_turns_into_a_uuid_with_the_first_edit() {
    let prj = with_every_kind();
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    let path = format!("library/general/title_block/{}.json", storage::file_stem("TB"));
    let derived = derived_id(&KINDS[2], "TB");
    assert_eq!(derived.len(), 32);
    let old = String::from_utf8(files[&path].clone()).unwrap().replace(&prj.library_ids["title_block"]["TB"], &derived);
    files.insert(path.clone(), old.clone().into_bytes());
    let mut back: Files = files.iter().filter(|(p, _)| !is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    restore(&mut back, &library_of(&files)).unwrap();
    let mut read = storage::join(&back).unwrap().0;
    // Read: the project keeps no id for it, and the file stays as it is under a save.
    assert!(read.library_ids.get("title_block").is_none_or(|ids| !ids.contains_key("TB")));
    let mut again = storage::split(&read).unwrap();
    extract(&mut again).unwrap();
    assert_eq!(std::str::from_utf8(&again[&path]).unwrap(), old);
    // The first edit gives it a UUIDv7, which then stays.
    read.sync_library_ids();
    let id = read.library_ids["title_block"]["TB"].clone();
    assert!(crate::uuid::is_v7(&id) && id != derived);
    let mut edited = storage::split(&read).unwrap();
    extract(&mut edited).unwrap();
    assert!(std::str::from_utf8(&edited[&path]).unwrap().contains(&id));
    let mut twice = storage::split(&read).unwrap();
    extract(&mut twice).unwrap();
    assert_eq!(twice, edited);
}

#[test]
fn a_project_never_edited_is_written_with_derived_ids_and_the_same_bytes() {
    let mut prj = with_every_kind();
    prj.library_ids.clear();
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    assert_eq!(envelope_of(&files, "layer").id, derived_id(&KINDS[11], "LY1"));
    let mut back: Files = files.iter().filter(|(p, _)| !is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    restore(&mut back, &library_of(&files)).unwrap();
    let read = storage::join(&back).unwrap().0;
    assert!(read == prj && read.library_ids.is_empty());
    let mut again = storage::split(&read).unwrap();
    extract(&mut again).unwrap();
    assert_eq!(again, files);
}

#[test]
fn an_item_is_named_by_its_name_or_else_by_its_key() {
    let mut files = Files::new();
    files.insert("data/parts/a/P1.json".into(), br#"{"number":"P1","name":"Relay","data":{"a":[1,2]}}"#.to_vec());
    files.insert("data/parts/a/P2.json".into(), br#"{"number":"P2","name":7}"#.to_vec());
    files.insert("data/parts/a/P3.json".into(), br#"{"number":4}"#.to_vec());
    extract(&mut files).unwrap();
    let name = |stem: &str| serde_json::from_slice::<serde_json::Value>(&files[&format!("library/general/part/{stem}.json")]).unwrap()["name"].clone();
    assert_eq!((name("P1"), name("P2")), ("Relay".into(), "P2".into()));
    // Without a key that is a text the item stays where it was.
    assert!(files.contains_key("data/parts/a/P3.json"));
}
