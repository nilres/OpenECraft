use super::*;
use crate::testing::{run, session, temp_dir};

/// A session on a demo project folder in `dir`, with the name of its first page.
fn folder(dir: &str) -> (Session, String) {
    let mut s = session();
    let manifest = temp_dir(dir).join("plant").join("plant.oecproj");
    run(&mut s, "new_project", json!({ "demo": true, "path": manifest.to_str().unwrap() })).unwrap();
    let page = s.project().unwrap().pages[0].name.clone();
    (s, page)
}

fn description(s: &Session) -> String {
    s.project().unwrap().pages[0].description.clone()
}

#[test]
fn a_branch_keeps_its_changes_apart_until_it_is_merged() {
    let (mut s, page) = folder("branch-merge");
    let main = description(&s);
    run(&mut s, "branch_create", json!({ "name": "agent" })).unwrap();
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!(["agent"]));
    run(&mut s, "branch_switch", json!({ "name": "agent" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "On the branch" })).unwrap();
    assert!(run(&mut s, "save_project", json!({})).is_err(), "a branch is not saved over the project");
    assert!(run(&mut s, "branch_merge", json!({ "name": "agent" })).is_err(), "merging needs the project");
    let review = run(&mut s, "branch_changes", json!({})).unwrap();
    assert!(!review["changes"].as_array().unwrap().is_empty(), "{review}");
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(description(&s), main, "the project did not change");
    // The changes were written: they are read back from the folder.
    let stored = read(&s, "agent").unwrap();
    assert_eq!(stored.project().unwrap().pages[0].description, "On the branch");
    let preview = run(&mut s, "branch_merge", json!({ "name": "agent", "dry_run": true })).unwrap();
    assert_eq!(preview["conflicts"], json!([]));
    assert_eq!(description(&s), main, "a dry run changes nothing");
    crate::testing::one_step(&mut s, "branch_merge", json!({ "name": "agent" }), "branch_merge");
    assert_eq!(description(&s), "On the branch");
    run(&mut s, "branch_discard", json!({ "name": "agent" })).unwrap();
    assert_eq!(run(&mut s, "branch_list", json!({})).unwrap()["branches"], json!([]));
}

#[test]
fn a_conflict_refuses_the_merge_until_a_side_is_taken() {
    let (mut s, page) = folder("branch-conflict");
    run(&mut s, "branch_create", json!({ "name": "b" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "b" })).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Branch" })).unwrap();
    run(&mut s, "branch_switch", json!({})).unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Main" })).unwrap();
    let preview = run(&mut s, "branch_merge", json!({ "name": "b", "dry_run": true })).unwrap();
    let file = preview["conflicts"][0]["file"].as_str().unwrap().to_string();
    let e = run(&mut s, "branch_merge", json!({ "name": "b" })).unwrap_err();
    assert!(e.contains(&file), "{e}");
    assert_eq!(description(&s), "Main");
    run(&mut s, "branch_merge", json!({ "name": "b", "take": format!("{file}=theirs") })).unwrap();
    assert_eq!(description(&s), "Branch");
}

#[test]
fn names_and_branches_are_checked() {
    let (mut s, _) = folder("branch-names");
    assert!(run(&mut s, "branch_create", json!({ "name": "../x" })).is_err());
    run(&mut s, "branch_create", json!({ "name": "a" })).unwrap();
    assert!(run(&mut s, "branch_create", json!({ "name": "a" })).is_err(), "exists already");
    assert!(run(&mut s, "branch_switch", json!({ "name": "nothing" })).is_err());
    assert!(sides("f=both").is_err());
    assert_eq!(sides("pages/1.json=ours, x=theirs").unwrap().len(), 2);
    let mut file = session();
    run(&mut file, "new_project", json!({ "demo": true })).unwrap();
    assert!(run(&mut file, "branch_create", json!({ "name": "a" })).is_err(), "a project without a folder has no branches");
}

#[test]
fn an_agent_kept_on_a_branch_edits_only_it_and_cannot_merge() {
    let (mut s, page) = folder("branch-agent");
    let main = description(&s);
    s.mcp_branch = Some("agent".into());
    crate::mcp::keep_on_branch(&mut s, "set_page").unwrap();
    run(&mut s, "set_page", json!({ "page": page, "description": "Agent" })).unwrap();
    assert!(crate::mcp::keep_on_branch(&mut s, "branch_merge").is_err());
    assert!(crate::mcp::keep_on_branch(&mut s, "branch_switch").is_err());
    s.mcp_branch = None;
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(description(&s), main);
    assert_eq!(read(&s, "agent").unwrap().project().unwrap().pages[0].description, "Agent");
}
