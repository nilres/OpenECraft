use super::*;
use crate::testing::*;
use std::path::PathBuf;

/// A project folder in `<dir>/plant` whose first page links to `links`, and a file inside and one outside of it.
fn plant(name: &str, links: &[&str]) -> (Session, PathBuf) {
    let dir = temp_dir(name);
    let mut s = new_session();
    let folder = dir.join("plant");
    std::fs::create_dir_all(&folder).unwrap();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": folder.join("plant.oecproj").display().to_string(), "discard": true })).unwrap();
    assert_eq!(s.path.as_deref().and_then(Path::parent), Some(&*folder), "what the test writes beside the project stays in its own folder");
    std::fs::create_dir_all(folder.join("docs")).unwrap();
    std::fs::write(folder.join("docs/manual.pdf"), "inside").unwrap();
    std::fs::write(dir.join("secret.txt"), "outside").unwrap();
    for (i, link) in links.iter().enumerate() {
        run(&mut s, "add_text", json!({ "page": "1", "x": 40.0, "y": 40.0 + 10.0 * i as f32, "text": "Link", "link": link })).unwrap();
    }
    (s, folder)
}

fn collected(s: &Session) -> Vec<String> {
    s.project().unwrap().collected_files.iter().map(|d| d.name.clone()).collect()
}

#[test]
fn a_file_outside_the_folder_is_named_first_and_taken_when_named() {
    let (mut s, folder) = plant("collect-outside", &["docs/manual.pdf", "../secret.txt", "docs/gone.pdf", "https://example.com/a.pdf"]);
    let listed = run(&mut s, "collect_referenced_files", json!({})).unwrap();
    assert_eq!((listed["files"][0]["link"].clone(), listed["files"][0]["bytes"].clone(), listed["files"].as_array().unwrap().len()), (json!("docs/manual.pdf"), json!(6), 1));
    let left = listed["left_out"].as_array().unwrap();
    assert_eq!(left.iter().map(|f| f["state"].as_str().unwrap()).collect::<Vec<_>>(), ["outside", "missing"], "{left:?}");
    assert!(collected(&s).is_empty(), "the dry run changes nothing");
    let done = one_step(&mut s, "collect_referenced_files", json!({ "dry_run": false }), "embed_referenced_files");
    assert_eq!((done["collected"][0]["new_link"].clone(), done["left_out"].as_array().unwrap().len()), (json!("document:manual.pdf"), 2));
    assert_eq!(collected(&s), ["manual.pdf"]);
    // Named by the path the list gives.
    let path = listed["left_out"][0]["path"].as_str().unwrap().to_string();
    run(&mut s, "collect_referenced_files", json!({ "dry_run": false, "files": path })).unwrap();
    assert_eq!(collected(&s), ["manual.pdf", "secret.txt"]);
    assert!(run(&mut s, "collect_referenced_files", json!({ "files": "C:/nothing.pdf" })).is_err());
    // The originals stay, and the collected ones can be written out, never over a file.
    assert!(folder.join("docs/manual.pdf").is_file());
    let out = folder.parent().unwrap().join("out.pdf").display().to_string();
    run(&mut s, "export_collected_file", json!({ "name": "document:manual.pdf", "path": out })).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), b"inside");
    assert!(run(&mut s, "export_collected_file", json!({ "name": "secret.txt", "path": out })).is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"inside");
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn an_agent_gets_no_file_outside_its_folder() {
    let (mut s, folder) = plant("collect-root", &["docs/manual.pdf", "../secret.txt", "../nowhere.txt", "//server/share/a.pdf"]);
    s.mcp_root = Some(folder.clone());
    let listed = run(&mut s, "collect_referenced_files", json!({})).unwrap();
    let left = listed["left_out"].as_array().unwrap();
    // The answer is the same whether the file is there or not.
    assert!(left.len() == 3 && left.iter().all(|f| f["state"] == "refused" && f["bytes"].is_null()), "{left:?}");
    assert!(run(&mut s, "collect_referenced_files", json!({ "dry_run": false, "files": "../secret.txt" })).is_err());
    assert!(collected(&s).is_empty());
    run(&mut s, "collect_referenced_files", json!({ "dry_run": false })).unwrap();
    assert_eq!(collected(&s), ["manual.pdf"]);
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}
