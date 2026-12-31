use super::*;
use crate::model::revision::DeletedPage;
use crate::revision::{add_checkpoint, create, pending_since, PageRevision, Workflow};
use crate::sample::demo_project;

/// The demo released as A, B, C and D, with another text on its second page each time and a checkpoint after B.
fn released() -> Project {
    let mut prj = demo_project();
    for name in ["A", "B", "C", "D"] {
        prj.pages[1].description = format!("state {name}");
        create(&mut prj, name, "", "", &format!("text {name}"), true);
        if name == "B" {
            add_checkpoint(&mut prj, "Kept", "", "", "").unwrap();
        }
    }
    prj
}

fn names(prj: &Project) -> Vec<&str> {
    prj.revisions.iter().map(|r| r.name.as_str()).collect()
}

#[test]
fn merged_revisions_keep_the_state_of_the_last_and_the_one_before_stays_comparable() {
    let mut prj = released();
    assert_eq!(merge(&mut prj, "B", "C", "", "", "2026-12-27", "Ann").unwrap(), "C");
    assert_eq!(names(&prj), ["A", "Kept", "C", "D"], "the checkpoint stays");
    let c = &prj.revisions[2];
    assert_eq!((c.description.as_str(), c.author.as_str(), c.state), ("text B\ntext C", "Ann", State::Released));
    assert_eq!(c.pages.0[1].description, "state C");
    assert_eq!(c.project.0.pages.len(), released().revisions[3].project.0.pages.len());
    assert_eq!(pending_since(&prj, 0).len(), 1);
    assert_eq!(prj.info.revision, "D");
}

#[test]
fn the_entries_of_the_pages_and_of_the_deleted_pages_go_to_the_merged_revision() {
    let mut prj = released();
    let entry = |index: &str, reason: &str| PageRevision { index: index.into(), reason: reason.into(), content: 7, ..Default::default() };
    prj.pages[1].revision_data = vec![entry("B", "one"), entry("C", ""), entry("D", "two")];
    prj.pages[2].revision_data = vec![entry("B", "three")];
    prj.revision_marking.deleted = vec![DeletedPage { index: "B".into(), ..Default::default() }, DeletedPage { index: "D".into(), ..Default::default() }];
    prj.revision_marking.since = "B".into();
    assert_eq!(merge(&mut prj, "C", "D", "D1", "Both", "", "").unwrap(), "D1");
    assert_eq!(prj.pages[1].revision_data.iter().map(|r| (r.index.as_str(), r.reason.as_str())).collect::<Vec<_>>(), [("B", "one"), ("D1", "two")]);
    assert_eq!((prj.info.revision.as_str(), prj.revisions.last().unwrap().description.as_str(), prj.revision_marking.since.as_str()), ("D1", "Both", "B"));
    merge(&mut prj, "B", "D1", "", "", "", "").unwrap();
    assert_eq!(prj.pages[1].revision_data, [entry("D1", "one\ntwo")]);
    assert_eq!(prj.pages[2].revision_data, [entry("D1", "three")]);
    assert!(prj.revision_marking.deleted.iter().all(|d| d.index == "D1") && prj.revision_marking.since == "D1");
}

#[test]
fn only_released_revisions_in_their_order_are_merged_under_a_free_name() {
    let mut prj = released();
    prj.workflow = Workflow { approvers: vec!["Bob".into()], required: 0 };
    create(&mut prj, "E", "", "", "", false);
    let before = prj.clone();
    for (from, to, name) in [("C", "B", ""), ("B", "B", ""), ("B", "E", ""), ("Kept", "C", ""), ("B", "X", ""), ("B", "C", "A"), ("B", "C", "Kept")] {
        assert!(merge(&mut prj, from, to, name, "", "", "").is_err(), "{from} {to} {name}");
        assert_eq!(prj, before);
    }
}
