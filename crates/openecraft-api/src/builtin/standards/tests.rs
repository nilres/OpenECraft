use super::*;
use crate::builtin::testing::*;
use openecraft_core::analysis::Analysis;

fn part_numbers(s: &Session) -> Vec<String> {
    s.project().unwrap().parts.iter().map(|p| p.number.clone()).take(2).collect()
}

fn standards_issues(s: &Session) -> Vec<openecraft_core::issue::Issue> {
    let prj = s.project().unwrap();
    s.plugins.check(prj, &Analysis::build(prj)).into_iter().filter(|i| i.check == "standards").collect()
}

#[test]
fn the_list_pins_and_items_of_standards_are_commands() {
    let mut s = demo_session();
    let numbers = part_numbers(&s);
    let (a, b) = (numbers[0].as_str(), numbers[1].as_str());
    assert_eq!(run(&mut s, "list_standards", json!({})).unwrap()["order"], json!(["general"]));
    assert_eq!(run(&mut s, "resolve_library_item", json!({ "kind": "part", "key": a })).unwrap()["standard"], "general");

    // An item copied into a standard that is not in the list changes nothing.
    run(&mut s, "copy_library_item", json!({ "kind": "part", "key": a, "standard": "IEC" })).unwrap();
    assert_eq!(run(&mut s, "resolve_library_item", json!({ "kind": "part", "key": a })).unwrap()["in"], json!(["general"]));
    let shown = run(&mut s, "set_standards", json!({ "order": "IEC, general, iec" })).unwrap();
    assert_eq!(shown["order"], json!(["iec", "general"]));
    assert_eq!(shown["items"], json!({ "iec": { "part": 1 } }));
    let resolved = run(&mut s, "resolve_library_item", json!({ "kind": "part", "key": a })).unwrap();
    assert_eq!((resolved["standard"].clone(), resolved["in"].clone()), (json!("iec"), json!(["iec", "general"])));
    assert!(std::ptr::eq(s.project().unwrap().library_part(a).unwrap(), &s.project().unwrap().standards.libraries["iec"].part[0]));

    // Pinned to General, it stays there; unpinned, it follows the list again.
    run(&mut s, "pin_library_item", json!({ "kind": "part", "key": a, "standard": "general" })).unwrap();
    let resolved = run(&mut s, "resolve_library_item", json!({ "kind": "part", "key": a })).unwrap();
    assert_eq!((resolved["standard"].clone(), resolved["pinned"].clone()), (json!("general"), json!(true)));
    let shown = run(&mut s, "pin_library_item", json!({ "kind": "part", "key": a, "standard": "" })).unwrap();
    assert_eq!(shown["pins"], json!({}));
    assert!(run(&mut s, "pin_library_item", json!({ "kind": "part", "key": b, "standard": "iec" })).is_err());

    // A kind with a list of its own, and back.
    let shown = run(&mut s, "set_standards", json!({ "order": "acme", "kind": "plot_frame" })).unwrap();
    assert_eq!(shown["kinds"], json!({ "plot_frame": ["acme", "general"] }));
    let shown = run(&mut s, "set_standards", json!({ "order": "", "kind": "plot_frame" })).unwrap();
    assert_eq!(shown["kinds"], json!({}));

    // Removed from IEC, the part resolves from General again; IEC holds nothing and goes.
    run(&mut s, "remove_library_item", json!({ "kind": "part", "key": a, "standard": "iec" })).unwrap();
    assert_eq!(run(&mut s, "resolve_library_item", json!({ "kind": "part", "key": a })).unwrap()["standard"], "general");
    assert!(s.project().unwrap().standards.libraries.is_empty());

    // Refused: unknown kinds, names that are no folder names, the items of General.
    assert!(run(&mut s, "resolve_library_item", json!({ "kind": "gadget", "key": a })).is_err());
    assert!(run(&mut s, "set_standards", json!({ "order": "a/b" })).is_err());
    assert!(run(&mut s, "copy_library_item", json!({ "kind": "part", "key": a, "standard": "general" })).is_err());
    assert!(run(&mut s, "copy_library_item", json!({ "kind": "part", "key": "no such part", "standard": "iec" })).is_err());
    assert!(run(&mut s, "remove_library_item", json!({ "kind": "part", "key": a, "standard": "iec" })).is_err());
}

#[test]
fn the_check_lists_items_from_standards_further_down() {
    let mut s = demo_session();
    let numbers = part_numbers(&s);
    let (a, b) = (numbers[0].as_str(), numbers[1].as_str());
    assert!(standards_issues(&s).is_empty());
    run(&mut s, "copy_library_item", json!({ "kind": "part", "key": a, "standard": "nfpa" })).unwrap();
    run(&mut s, "copy_library_item", json!({ "kind": "part", "key": b, "standard": "iec" })).unwrap();
    run(&mut s, "set_standards", json!({ "order": "nfpa, iec" })).unwrap();
    // NFPA has parts: the part of IEC is taken from further down the list.
    let found = standards_issues(&s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message().contains(b) && found[0].message().contains("iec") && found[0].message().contains("nfpa"), "{}", found[0].message());
    assert_eq!(found[0].severity, openecraft_core::issue::Severity::Warning);
    // Pinned on purpose, or with IEC first: quiet about it.
    run(&mut s, "pin_library_item", json!({ "kind": "part", "key": b, "standard": "iec" })).unwrap();
    assert!(standards_issues(&s).is_empty());
    run(&mut s, "pin_library_item", json!({ "kind": "part", "key": b, "standard": "" })).unwrap();
    run(&mut s, "set_standards", json!({ "order": "iec, nfpa" })).unwrap();
    let found = standards_issues(&s);
    assert_eq!(found.len(), 1);
    assert!(found[0].message().contains(a));
}
