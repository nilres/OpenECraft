use crate::builtin::testing::*;
use openecraft_core::model::Project;
use serde_json::{json, Value};

#[test]
fn a_bundle_sets_its_schemes_in_one_step_and_is_kept_as_a_library_item() {
    let mut s = new_session();
    run(&mut s, "define_check_scheme", json!({ "name": "Handover" })).unwrap();
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag" })).unwrap();
    let refused = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "check_scheme": "Gone" } })).unwrap_err();
    assert!(refused.contains("Gone"), "{refused}");
    assert!(run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "symbol": "Gone" } })).is_err());
    let schemes = json!({ "check_scheme": "Handover", "comparison_scheme": "By tag", "import_scheme": null });
    let set = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "description": "To the supplier", "schemes": schemes })).unwrap();
    let b = &set["bundles"][0];
    assert_eq!((&b["name"], &b["standard"], &b["schemes"]["check_scheme"]["name"]), (&json!("Supplier"), &json!("general"), &json!("Handover")));
    assert!(b["schemes"].get("import_scheme").is_none(), "{b}");
    let before = s.project().unwrap().clone();
    let used = run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap();
    assert_eq!((&used["used"]["check_scheme"], &used["used"]["comparison_scheme"], &used["used"]["revision_style"]), (&json!("Handover"), &json!("By tag"), &json!("")));
    // The description alone changes, the schemes stay.
    let set = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "description": "" })).unwrap();
    assert_eq!(set["bundles"][0]["schemes"].as_object().unwrap().len(), 2);
    // A scheme gone: nothing changes, and the bundle says which.
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag", "remove": true })).unwrap();
    let refused = run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap_err();
    assert!(refused.contains("By tag"), "{refused}");
    let listed = run(&mut s, "list_workflow_bundles", json!({})).unwrap();
    assert_eq!(listed["bundles"][0]["schemes"]["comparison_scheme"]["missing"], json!(true));
    run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "remove": true })).unwrap();
    assert!(s.project().unwrap().scheme_bundles.bundles.is_empty() && !before.scheme_bundles.bundles.is_empty());
    assert!(run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).is_err());
}

/// The comparison scheme in use is for other projects: states of the same project pair by their ids, and so does any when asked.
#[test]
fn another_project_is_compared_by_the_scheme_in_use() {
    let mut s = new_session();
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag" })).unwrap();
    run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "comparison_scheme": "By tag" } })).unwrap();
    s.project_mut().unwrap().info.id = "own".into();
    let other = |prj: &Project, id: &str| {
        let mut p = prj.clone();
        p.info.id = id.into();
        serde_json::from_str::<Value>(&p.to_json()).unwrap()
    };
    let (foreign, own) = (other(s.project().unwrap(), "another"), other(s.project().unwrap(), "own"));
    let by_scheme = |s: &mut Session, args: Value| run(s, "compare_projects", args).unwrap().get("paired").is_some();
    assert!(!by_scheme(&mut s, json!({ "other": foreign })));
    run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap();
    assert!(by_scheme(&mut s, json!({ "other": foreign })));
    assert!(!by_scheme(&mut s, json!({ "other": foreign, "scheme": "" })));
    assert!(!by_scheme(&mut s, json!({ "other": own })));
}
