//! What opening a project finds out of order reaches the user of a one-shot command: on stderr, so that the answer stays
//! as scripts read it. The built program.

use openecraft_core::model::Project;
use openecraft_core::store::{FolderStore, ProjectStore};
use std::path::{Path, PathBuf};
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-opening-notes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The answer of a command on the project `file` and what it wrote to stderr.
fn run(dir: &Path, file: &str, command: &str) -> (serde_json::Value, String) {
    run_with(dir, file, &[command])
}

fn run_with(dir: &Path, file: &str, command: &[&str]) -> (serde_json::Value, String) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_openecraft-cli"));
    for name in ["OPENECRAFT_PLUGINS", "OPENECRAFT_MCP_ROOT", "OPENECRAFT_PROJECT_SERVER"] {
        program.env_remove(name);
    }
    program.current_dir(dir).env("OPENECRAFT_INSTALLED_PLUGINS", dir.join("plugins"));
    let out = program.args(["--lang", "en", "--project", file]).args(command).output().unwrap();
    let told = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{told}");
    (serde_json::from_slice(&out.stdout).expect("the answer is JSON"), told)
}

#[test]
fn a_command_tells_the_copy_of_unsaved_content_beside_the_file() {
    let dir = folder("copy");
    std::fs::write(dir.join("plant.oec"), Project::new_default().to_json()).unwrap();
    assert_eq!(run(&dir, "plant.oec", "project_info").1, "");
    let script = r#"{ "name": "hello", "help": "Lists the pages", "steps": [{ "command": "list_pages" }] }"#;
    run_with(&dir, "plant.oec", &["define_script", "--definition", script]);
    std::fs::write(dir.join("plant.oec.unsaved-copy-1"), "{}").unwrap();
    // A stored script is a command of the project, which is opened to find it.
    for command in ["project_info", "list_pages", "check", "script_hello"] {
        let (_, told) = run(&dir, "plant.oec", command);
        assert_eq!(told.matches("plant.oec.unsaved-copy-1").count(), 1, "{command}: {told}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_command_tells_the_recorded_save_that_was_lost() {
    let dir = folder("lost");
    let mut store = FolderStore::create(&dir.join("plant.oecp"), &Project::new_default()).unwrap();
    store.save(&Project::new_default()).unwrap();
    // The record of a save whose new file is gone.
    let journal = serde_json::json!({ "index": "plant.oecp", "write": ["pages/999.json"], "remove": [], "blake3": ["0".repeat(64)], "before": [""], "removed": [] });
    std::fs::write(dir.join(".oecp-save"), journal.to_string()).unwrap();
    let (_, told) = run(&dir, "plant.oecp", "list_pages");
    assert!(told.contains("A recorded save of this project was lost") && told.contains("pages/999.json"), "{told}");
    assert_eq!(run(&dir, "plant.oecp", "list_pages").1, "", "told once: the record is gone");
    let _ = std::fs::remove_dir_all(dir);
}
