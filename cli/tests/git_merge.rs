//! Two git branches of a project folder merge through the merge driver `setup_git` registers (roadmap 3.12), and the hook
//! it registers checks the merge (roadmap 3.31): the built command line, run by a real git.

use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs git in `dir`; whether it succeeded, and all it said.
fn git(dir: &Path, args: &[&str]) -> (bool, String) {
    let mut git = Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    // What it and the hook say is not translated.
    git.env("LC_ALL", "C").env("LANG", "C").env_remove("LC_MESSAGES");
    let out = git.arg("-C").arg(dir).args(args).output().expect("git runs");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn done(dir: &Path, args: &[&str]) {
    let (ok, said) = git(dir, args);
    assert!(ok, "git {args:?}: {said}");
}

fn manifest(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn load(dir: &Path) -> Project {
    ProjectFolder::open(&manifest(dir)).unwrap().load().unwrap().project
}

/// Changes the project of the folder on the new git branch `name` of `from`.
fn change(dir: &Path, from: &str, name: &str, edit: impl FnOnce(&mut Project)) {
    done(dir, &["checkout", "-q", "-b", name, from]);
    let folder = ProjectFolder::open(&manifest(dir)).unwrap();
    let mut prj = folder.load().unwrap().project;
    edit(&mut prj);
    folder.save(&prj).unwrap();
    done(dir, &["add", "-A"]);
    done(dir, &["commit", "-q", "-m", name]);
}

#[test]
fn git_branches_merge_through_the_driver_that_setup_git_registers() {
    if let Err(e) = Command::new("git").arg("--version").output() {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let root = std::env::temp_dir().join(format!("openecraft-git-merge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    done(&dir, &["init", "-q"]);
    // Nothing of the user's own settings: name, signature and hooks.
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        done(&dir, &["config", key, value]);
    }
    // Called in the project folder, as the documentation says.
    let set = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).arg("setup_git").current_dir(&dir).output().unwrap();
    assert!(set.status.success(), "{}", String::from_utf8_lossy(&set.stderr));
    done(&dir, &["checkout", "-q", "-b", "start"]);
    done(&dir, &["add", "-A"]);
    done(&dir, &["commit", "-q", "-m", "start"]);
    let start = load(&dir);

    // Two symbols of one page, moved on two branches.
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[1].pos.x += 20.0);

    // The check before the merge, called where the environment names another repository, as in a hook of git.
    let other = root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    done(&other, &["init", "-q"]);
    let check = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["merge_check", "--theirs", "a", "--path"]).arg(&dir).env("GIT_DIR", other.join(".git")).env("GIT_INDEX_FILE", "no-index").output().unwrap();
    let said = String::from_utf8_lossy(&check.stdout);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let found: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!((&found["findings"], &found["numbers_compared"]), (&serde_json::json!([]), &serde_json::json!(true)), "{said}");

    done(&dir, &["merge", "-q", "--no-edit", "a"]);
    let merged = load(&dir);
    let x = |p: &Project, s: usize| p.pages[1].symbols[s].pos.x;
    assert_eq!((x(&merged, 0), x(&merged, 1)), (x(&start, 0) + 10.0, x(&start, 1) + 20.0));

    // One value, changed on two branches.
    change(&dir, "start", "c", |p| p.pages[1].description = "C".into());
    change(&dir, "start", "d", |p| p.pages[1].description = "D".into());
    let (clean, said) = git(&dir, &["merge", "--no-edit", "c"]);
    assert!(!clean && said.contains("CONFLICT"), "{said}");
    assert!(said.contains("description"), "the driver names the place: {said}");
    assert_eq!(load(&dir).pages[1].description, "D", "the file is whole and keeps the value of the current branch");
    let _ = std::fs::remove_dir_all(&root);
}

/// A repository in a folder of its own (the first path) with the project folder `plant` (the second) committed on the
/// branch `start`, set up by `setup_git`, whose hooks are its own whatever the settings of the user say. None on a
/// computer without git.
fn repository(name: &str) -> Option<(PathBuf, PathBuf)> {
    if let Err(e) = Command::new("git").arg("--version").output() {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return None;
    }
    let root = std::env::temp_dir().join(format!("openecraft-git-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let top = root.join("repository");
    let dir = top.join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    done(&top, &["init", "-q"]);
    let hooks = top.join(".git").join("hooks").display().to_string();
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", hooks.as_str()), ("core.autocrlf", "false")] {
        done(&top, &["config", key, value]);
    }
    let set = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).arg("setup_git").current_dir(&dir).output().unwrap();
    assert!(set.status.success(), "{}", String::from_utf8_lossy(&set.stderr));
    done(&top, &["checkout", "-q", "-b", "start"]);
    done(&top, &["add", "-A"]);
    done(&top, &["commit", "-q", "-m", "start"]);
    Some((root, dir))
}

/// Merges as `args` say and gives what git and the hook said.
fn merge(dir: &Path, args: &[&str]) -> String {
    let (ok, said) = git(dir, &[&["merge", "--no-edit"], args].concat());
    assert!(ok, "git merge {args:?}: {said}");
    said
}

/// What `check_merged` lists for `path`, as the editor asks for it.
fn merged(path: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["--lang", "en", "check_merged", "--path"]).arg(path).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

const FOUND: &str = "Both sides of the last merge";

#[test]
fn the_hook_lists_what_both_sides_of_a_finished_merge_touched() {
    let Some((root, dir)) = repository("hook") else { return };
    // Different properties of one symbol: the driver takes both without a word.
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "start", "alone", |p| p.pages[1].symbols[2].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[0].label = "from b".into());
    let said = merge(&dir, &["a"]);
    assert!(said.contains(FOUND) && said.contains("plant/") && said.contains("different properties"), "{said}");
    // The same for the editor, by the manifest and by the folder.
    let found = merged(&manifest(&dir));
    assert!(found.starts_with(FOUND) && found.contains("different properties") && said.contains(found.lines().last().unwrap()), "{found}");
    assert!(merged(&dir).starts_with(FOUND));

    // A fast-forward to the merge brings it here too, as a pull of a merge made elsewhere does.
    done(&dir, &["checkout", "-q", "-b", "pulled", "start"]);
    let said = merge(&dir, &["b"]);
    assert!(said.contains("Fast-forward") && said.contains(FOUND), "{said}");
    done(&dir, &["commit", "-q", "--allow-empty", "-m", "next"]);
    assert_eq!(merged(&dir), "", "the next commit ends it");
    // One to a commit that is no merge has no two sides.
    done(&dir, &["checkout", "-q", "-b", "forward", "start"]);
    let said = merge(&dir, &["a"]);
    assert!(said.contains("Fast-forward") && !said.contains("last merge"), "{said}");

    // Another project of the repository, which only one side has, does not disturb.
    done(&dir, &["checkout", "-q", "-b", "two", "a"]);
    let top = dir.parent().unwrap();
    ProjectFolder::create(&top.join("second"), &demo_project()).unwrap();
    done(top, &["add", "-A"]);
    done(&dir, &["commit", "-q", "-m", "second"]);
    let said = merge(&dir, &["alone"]);
    assert!(!said.contains("last merge") && !said.contains("could not"), "{said}");

    // In a linked worktree, which shares the hook.
    let linked = root.join("linked");
    done(&dir, &["worktree", "add", "-q", "-b", "in-linked", linked.to_str().unwrap(), "a"]);
    change(&dir, "start", "c", |p| p.pages[1].symbols[0].label = "from c".into());
    let said = merge(&linked, &["c"]);
    assert!(said.contains(FOUND), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn squash_and_conflicted_merges_are_checked_against_the_right_sides() {
    let Some((root, dir)) = repository("squash") else { return };
    change(&dir, "start", "a", |p| p.pages[1].symbols[0].pos.x += 10.0);
    change(&dir, "a", "a2", |p| p.pages[1].symbols[1].pos.x += 10.0);
    change(&dir, "start", "b", |p| p.pages[1].symbols[0].label = "from b".into());
    let said = merge(&dir, &["--squash", "a2"]);
    assert!(said.contains(FOUND) && said.contains("different properties"), "{said}");
    done(&dir, &["commit", "-q", "-m", "squashed"]);
    assert_eq!(merged(&dir), "", "a commit with one parent");

    // A merge that stopped: nothing is told while it is under way, also not the merge before it.
    change(&dir, "start", "c", |p| p.pages[1].description = "C".into());
    change(&dir, "b", "d", |p| p.pages[1].description = "D".into());
    merge(&dir, &["a"]);
    assert!(merged(&dir).starts_with(FOUND));
    let (clean, said) = git(&dir, &["merge", "--no-edit", "c"]);
    assert!(!clean && !said.contains(FOUND), "{said}");
    assert_eq!(merged(&dir), "");
    // git runs no hook post-merge for the commit that ends it; the editor asks all the same.
    done(&dir, &["add", "-A"]);
    done(&dir, &["commit", "-q", "--no-edit"]);
    let found = merged(&dir);
    assert!(found.starts_with(FOUND) && found.contains("description"), "{found}");
    let _ = std::fs::remove_dir_all(&root);
}
