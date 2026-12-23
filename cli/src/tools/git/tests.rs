use super::*;
use crate::testing::{run, session, temp_dir};
use openecraft_core::store::{layout, ProjectFolder};
use openecraft_git::git;
use std::path::Path;

/// `git_status` of a project folder: pages and objects by name, other files by path.
#[test]
fn the_changes_not_committed_are_pages_and_objects() {
    let root = temp_dir("git-status");
    let dir = root.join("plant");
    if let Err(e) = git(&root, &["init", "-q"], None) {
        // CI always has git: there the test must run.
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let sh = |args: &[&str]| git(&root, args, None).unwrap();
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        sh(&["config", key, value]);
    }
    sh(&["checkout", "-q", "-b", "start"]);
    let demo = openecraft_core::sample::demo_project();
    ProjectFolder::create(&dir, &demo).unwrap();
    let ask = || run(&mut session(), "git_status", json!({ "path": dir.to_str().unwrap() })).unwrap();

    let out = ask();
    assert_eq!((&out["branch"], &out["commit"], &out["ahead"]), (&json!("start"), &Value::Null, &Value::Null), "{out}");
    assert!(out["note"].as_str().unwrap().contains("no commit") && out["changes"]["added"].as_u64().unwrap() > demo.pages.len() as u64, "{out}");
    sh(&["add", "-A"]);
    sh(&["commit", "-q", "-m", "first"]);
    let out = ask();
    assert_eq!((&out["changed_files"], &out["changes"]["changes"], &out["files"], &out["under_way"]), (&json!(0), &json!([]), &json!([]), &Value::Null), "{out}");
    assert!(out.get("note").is_none() && out["commit"].is_string(), "{out}");

    let manifest = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    let mut prj = folder.load().unwrap().project;
    let last = prj.pages.pop().unwrap();
    prj.pages[1].symbols[0].pos.x += 10.0;
    let (page, symbol) = (prj.pages[1].name.clone(), prj.pages[1].symbols[0].id);
    folder.save(&prj).unwrap();
    std::fs::write(dir.join("readme.md"), "x").unwrap();
    let out = ask();
    let list = out["changes"]["changes"].as_array().unwrap();
    assert!(list.iter().any(|c| c["kind"] == "removed" && c["object"] == "Page" && c["id"] == json!(last.id)), "{out}");
    assert!(list.iter().any(|c| c["kind"] == "changed" && c["object"] == "Symbol" && c["id"] == json!(symbol) && c["page"] == json!(page)), "{out}");
    assert_eq!(out["files"], json!([{ "file": "readme.md", "change": "added" }]), "{out}");
    assert!(out["changed_files"].as_u64().unwrap() > 1);

    // A file that does not parse: the changes stay listed, as files.
    let broken = std::fs::read_dir(dir.join("pages")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
    std::fs::write(&broken, "<<<<<<<").unwrap();
    let out = ask();
    let name = format!("pages/{}", broken.file_name().unwrap().to_str().unwrap());
    assert!(out["changes"].is_null() && out["note"].is_string(), "{out}");
    assert!(out["files"].as_array().unwrap().contains(&json!({ "file": name, "change": "changed" })), "{out}");

    // Not from an agent without a project, and not outside a repository.
    let mut agent = session();
    agent.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut agent, "git_status", json!({})).is_err());
    let alone = temp_dir("git-status-alone");
    ProjectFolder::create(&alone.join("P"), &demo).unwrap();
    let elsewhere = |dir: &Path| run(&mut session(), "git_status", json!({ "path": dir.to_str().unwrap() }));
    assert!(elsewhere(&alone.join("P")).unwrap_err().contains("git"));
    assert!(elsewhere(&alone).is_err(), "no project");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&alone);
}
