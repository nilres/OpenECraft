use super::*;
use crate::builtin::testing::*;
use openecraft_core::model::symlib::UserSymbol;

#[test]
fn list_library_items_gives_kind_key_id_and_hash_through_the_plugins() {
    let mut s = demo_session();
    s.project_mut().unwrap().symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    let all = run(&mut s, "list_library_items", json!({})).unwrap();
    let items = all["items"].as_array().unwrap();
    let expected = library::items(s.project().unwrap()).unwrap();
    assert_eq!(items.len(), expected.items.len());
    assert_eq!(all["skipped"], json!([]));
    let symbol = items.iter().find(|i| i["kind"] == "symbol" && i["key"] == "user:x").unwrap().clone();
    assert_eq!(symbol["id"], s.project().unwrap().library_id("symbol", "user:x"));
    assert_eq!(symbol["hash"].as_str().unwrap().len(), 64);
    // Only one kind; the hash follows the content.
    let symbols = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    assert!(symbols["items"].as_array().unwrap().iter().all(|i| i["kind"] == "symbol"));
    s.project_mut().unwrap().symbols.iter_mut().find(|u| u.key == "user:x").unwrap().name = "Y".into();
    let edited = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    let after = edited["items"].as_array().unwrap().iter().find(|i| i["key"] == "user:x").unwrap().clone();
    assert_ne!(after["hash"], symbol["hash"]);
    assert_eq!(after["id"], symbol["id"]);
    let unknown = run(&mut s, "list_library_items", json!({ "kind": "nothing" })).unwrap_err();
    assert!(unknown.contains("nothing") && unknown.contains("title_block, plot_frame") && unknown.contains("dictionary"), "{unknown}");
    // A repeated symbol key: both entries are skipped, the others are still listed.
    let twin = s.project().unwrap().symbols.iter().find(|u| u.key == "user:x").unwrap().clone();
    s.project_mut().unwrap().symbols.push(twin);
    let repeated = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    assert_eq!(repeated["skipped"], json!([{ "kind": "symbol", "key": "user:x", "reason": "repeated_key" }, { "kind": "symbol", "key": "user:x", "reason": "repeated_key" }]));
    assert!(repeated["items"].as_array().unwrap().iter().all(|i| i["key"] != "user:x"));
    assert_eq!(repeated["items"].as_array().unwrap().len(), symbols["items"].as_array().unwrap().len() - 1);
}

#[test]
fn a_pin_whose_item_is_gone_is_taken_back_by_its_id() {
    let mut s = demo_session();
    let prj = s.project_mut().unwrap();
    prj.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    // An ID of its own, as a sync from another folder gives it: not the one derived from the key.
    prj.library_ids.entry("symbol".into()).or_default().insert("user:x".into(), "0192f0a0-0000-7000-8000-000000000001".into());
    let pinned = run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": "user:x" })).unwrap();
    let id = pinned["revision_pins"]["symbol"][0].as_str().unwrap().to_string();
    assert_eq!(id, "0192f0a0-0000-7000-8000-000000000001", "{pinned}");
    // The item goes: no key finds the pin any more, its ID does.
    s.project_mut().unwrap().symbols.retain(|u| u.key != "user:x");
    assert!(run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": "user:x", "unpin": true })).is_err());
    run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": id, "unpin": true })).unwrap();
    assert!(s.project().unwrap().standards.revision_pins.is_empty());
}

#[test]
fn list_library_items_only_reads() {
    assert_eq!(crate::builtin::effect("list_library_items"), crate::Effect::Read);
    let mut s = demo_session();
    let before = s.project().unwrap().clone();
    run(&mut s, "list_library_items", json!({})).unwrap();
    assert!(*s.project().unwrap() == before);
}
