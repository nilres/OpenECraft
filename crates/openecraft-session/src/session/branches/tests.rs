use super::*;
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;

/// A session on a demo project folder made for the test `tag`.
fn folder(tag: &str) -> Session {
    let dir = std::env::temp_dir().join(format!("openecraft-branches-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

fn describe(s: &mut Session, text: &str) {
    s.prj.test_edit().pages[0].description = text.into();
    s.commit(true);
}

#[test]
fn a_branch_shows_its_own_project_and_writes_its_steps() {
    let mut s = folder("show");
    let (main, file) = (s.prj.pages[0].description.clone(), s.file_name.clone());
    s.create_branch("agent").unwrap();
    assert_eq!(s.branch_names(), ["agent"]);
    assert!(s.create_branch("agent").is_err(), "exists already");
    s.enter_branch("agent").unwrap();
    assert_eq!(s.branch_name(), Some("agent"));
    assert!(s.create_branch("other").is_err(), "a branch of a branch is not made");
    describe(&mut s, "On the branch");
    assert!(!s.branch_changes("agent").unwrap().is_empty());
    assert_eq!(s.leave_branch().as_deref(), Some("agent"));
    assert_eq!(s.prj.pages[0].description, main, "the project waited unchanged");
    assert_eq!(s.file_name, file, "and is attached to its folder again");
    // The steps were written: read back from the folder.
    assert_eq!(s.read_branch("agent").unwrap().project().unwrap().pages[0].description, "On the branch");
}

#[test]
fn merging_a_branch_is_one_undo_step_and_a_conflict_needs_a_side() {
    let mut s = folder("merge");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    assert!(s.merge_branch("b", &BTreeMap::new()).is_err(), "merging needs the project");
    s.leave_branch();
    let before = s.prj.project.clone();
    s.merge_branch("b", &BTreeMap::new()).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
    s.undo();
    assert!(s.prj.project == before, "one undo step");
    describe(&mut s, "Main");
    let conflicts = s.merge_branch("b", &BTreeMap::new()).unwrap_err();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(s.prj.pages[0].description, "Main");
    s.merge_branch("b", &BTreeMap::from([(conflicts[0].file.clone(), Side::Theirs)])).unwrap();
    assert_eq!(s.prj.pages[0].description, "Branch");
}

#[test]
fn branches_need_a_folder_and_valid_names() {
    let mut s = folder("names");
    assert!(s.create_branch("../x").is_err());
    assert!(s.enter_branch("nothing").is_err());
    s.create_branch("a").unwrap();
    s.enter_branch("a").unwrap();
    assert!(s.discard_branch("a").is_err(), "not the one shown");
    s.leave_branch();
    s.discard_branch("a").unwrap();
    assert!(s.branch_names().is_empty());
    let mut file = Session::new(demo_project(), None);
    assert!(file.create_branch("a").is_err(), "a project without a folder has no branches");
    assert!(valid_name("a-1_b") && !valid_name("") && !valid_name("a b"));
}

#[test]
fn a_branch_shown_has_nothing_to_save_and_another_project_leaves_it() {
    let mut s = folder("dirty");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    describe(&mut s, "Branch");
    assert!(!s.dirty(), "the step is written to the branch");
    s.replace(demo_project(), None, None);
    assert_eq!(s.branch_name(), None);
}
