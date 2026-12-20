use super::*;
use crate::sample::demo_project;

/// The demo project with a branch `b` whose head `edit` changed.
fn branched(edit: impl FnOnce(&mut Project)) -> (Project, Branch) {
    let main = demo_project();
    let mut b = Branch::fork("b", &main);
    let mut head = b.project().unwrap();
    edit(&mut head);
    b.record(&head);
    (main, b)
}

#[test]
fn a_branch_changes_its_copy_and_not_the_project() {
    let (main, b) = branched(|p| p.pages[1].symbols[0].pos.x += 10.0);
    assert!(!b.ops.is_empty());
    assert_eq!(b.base, main);
    assert_eq!(b.project().unwrap().pages[1].symbols[0].pos.x, main.pages[1].symbols[0].pos.x + 10.0);
    assert!(!b.changes().unwrap().is_empty(), "the review lists the moved symbol");
}

#[test]
fn a_branch_of_an_unchanged_project_merges_as_its_own_project() {
    let (main, b) = branched(|p| p.pages[0].description = "Branch".into());
    let merged = b.merge(&main, &BTreeMap::new()).unwrap();
    assert_eq!(merged.pages[0].description, "Branch");
}

#[test]
fn different_objects_of_one_page_changed_on_both_sides_merge_without_conflict() {
    let (mut main, b) = branched(|p| p.pages[1].symbols[0].pos.x += 10.0);
    let x1 = main.pages[1].symbols[1].pos.x;
    main.pages[1].symbols[1].pos.x += 20.0;
    let merged = b.merge(&main, &BTreeMap::new()).unwrap();
    assert_eq!(merged.pages[1].symbols[0].pos.x, demo_project().pages[1].symbols[0].pos.x + 10.0);
    assert_eq!(merged.pages[1].symbols[1].pos.x, x1 + 20.0);
}

#[test]
fn a_value_changed_differently_on_both_sides_is_a_conflict_until_a_side_is_taken() {
    let (mut main, b) = branched(|p| p.pages[0].description = "Branch".into());
    main.pages[0].description = "Main".into();
    let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    let file = conflicts[0].file.clone();
    assert!(file.starts_with("pages/"), "{file}");
    let ours = b.merge(&main, &BTreeMap::from([(file.clone(), Side::Ours)])).unwrap();
    assert_eq!(ours.pages[0].description, "Main");
    let theirs = b.merge(&main, &BTreeMap::from([(file, Side::Theirs)])).unwrap();
    assert_eq!(theirs.pages[0].description, "Branch");
}

#[test]
fn a_page_deleted_on_one_side_and_changed_on_the_other_is_a_conflict() {
    let (mut main, b) = branched(|p| p.pages[1].description = "Branch".into());
    let gone = main.pages.remove(1).id;
    let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
    assert!(conflicts.iter().any(|c| c.place == "modify/delete"), "{conflicts:?}");
    let kept = b.merge(&main, &conflicts.iter().map(|c| (c.file.clone(), Side::Ours)).collect()).unwrap();
    assert!(kept.pages.iter().any(|p| p.id == gone), "a modify/delete conflict keeps the changed page");
}

#[test]
fn a_stored_branch_reads_back_the_same() {
    let (_, b) = branched(|p| p.pages[0].description = "Branch".into());
    let back = Branch::from_files("b", &b.to_files()).unwrap();
    assert_eq!(back, b);
    assert!(Branch::from_files("b", &Files::new()).is_err());
}
