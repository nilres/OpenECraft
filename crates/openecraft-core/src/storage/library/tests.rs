use super::*;
use crate::sample::demo_project;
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
    let mut files = storage::split(&prj).unwrap();
    extract(&mut files).unwrap();
    let library: Files = files.iter().filter(|(p, _)| is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    assert!(library.keys().any(|p| p.starts_with("library/general/property_scheme/")), "{:?}", library.keys().collect::<Vec<_>>());
    let mut back: Files = files.into_iter().filter(|(p, _)| !is_file(p)).collect();
    restore(&mut back, &library).unwrap();
    assert!(storage::join(&back).unwrap().0 == prj);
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
