use super::*;
use crate::model::TextItem;
use crate::revision::{create, submit, Workflow};
use crate::sample::demo_project;

/// The demo released as A, then a text more on its second page.
fn changed() -> Project {
    let mut prj = demo_project();
    create(&mut prj, "A", "", "", "", false);
    prj.pages[1].texts.push(TextItem { id: 9999, text: "note".into(), ..Default::default() });
    prj
}

fn with(reason: &str) -> Completion {
    Completion { reason: reason.into(), description: "Text added".into(), date: "2026-12-27".into(), user: "Ann".into() }
}

#[test]
fn a_changed_page_is_a_draft_until_it_is_completed_and_again_after_a_change() {
    let mut prj = demo_project();
    assert!(drafts(&prj).is_empty(), "nothing is released yet");
    let id = prj.pages[1].id;
    assert!(complete(&mut prj, &[id], &with("x")).is_err());
    prj = changed();
    assert_eq!(drafts(&prj), [id]);
    assert_eq!(complete(&mut prj, &[id], &with("Request 7")).unwrap(), "B");
    assert!(drafts(&prj).is_empty());
    let data = &prj.pages[1].revision_data;
    assert_eq!((data.len(), data[0].index.as_str(), data[0].reason.as_str(), data[0].user.as_str()), (1, "B", "Request 7", "Ann"));
    // Locking is no change, a drawing is.
    prj.pages[1].locked = true;
    assert!(drafts(&prj).is_empty());
    prj.pages[1].graphics_mut().shapes_mut().push(crate::model::Shape { id: 9998, ..Default::default() });
    assert_eq!(drafts(&prj), [id]);
    complete(&mut prj, &[id], &with("Request 8")).unwrap();
    assert_eq!((prj.pages[1].revision_data.len(), prj.pages[1].revision_data[0].reason.as_str()), (1, "Request 8"), "one entry per revision");
}

#[test]
fn completed_pages_stay_completed_when_the_project_is_saved_and_read() {
    let mut prj = changed();
    let id = prj.pages[1].id;
    complete(&mut prj, &[id], &with("x")).unwrap();
    let mut back: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    back.normalize();
    assert_eq!(back.pages[1].revision_data, prj.pages[1].revision_data);
    assert!(drafts(&back).is_empty());
}

#[test]
fn the_next_release_starts_anew_and_keeps_the_data() {
    let mut prj = changed();
    let id = prj.pages[1].id;
    complete(&mut prj, &[id], &with("x")).unwrap();
    create(&mut prj, "B", "", "", "", false);
    assert!(drafts(&prj).is_empty());
    prj.pages[1].texts[0].text = "changed".into();
    assert_eq!(drafts(&prj), [id], "completed for B, not for C");
    assert_eq!(complete(&mut prj, &[id], &with("y")).unwrap(), "C");
    assert_eq!(prj.pages[1].revision_data.iter().map(|r| r.index.as_str()).collect::<Vec<_>>(), ["B", "C"]);
}

#[test]
fn only_drafts_are_completed_with_a_reason_and_not_during_a_review() {
    let mut prj = changed();
    let (other, id) = (prj.pages[0].id, prj.pages[1].id);
    let before = prj.clone();
    assert!(complete(&mut prj, &[id, other], &with("x")).is_err(), "all or none");
    assert!(complete(&mut prj, &[], &with("x")).is_err());
    assert!(complete(&mut prj, &[id], &Completion::default()).is_err());
    assert_eq!(prj, before);
    prj.workflow = Workflow { approvers: vec!["Bob".into()], required: 0 };
    create(&mut prj, "B", "", "", "", false);
    let i = open_revision(&prj).unwrap();
    submit(&mut prj, i).unwrap();
    assert!(complete(&mut prj, &[id], &with("x")).is_err());
}

#[test]
fn the_highest_index_follows_the_order_of_the_revisions() {
    let mut prj = changed();
    assert_eq!(highest(&prj), "A", "that of the project");
    let id = prj.pages[1].id;
    complete(&mut prj, &[id], &with("x")).unwrap();
    assert_eq!(highest(&prj), "B");
    let shown = |name: &str| crate::forms::placeholder(&prj, 1, name).unwrap();
    assert_eq!((shown("page.revision"), shown("page.revision.reason"), shown("revision.highest")), ("B".into(), "x".into(), "B".into()));
    assert_eq!(crate::forms::placeholder(&prj, 0, "page.revision").unwrap(), "");
    create(&mut prj, "B", "", "", "", false);
    assert_eq!(highest(&prj), "B");
}

#[test]
fn only_draft_pages_show_the_watermark_and_only_when_it_is_switched_on() {
    let mut prj = changed();
    let mark = |prj: &Project, page: usize| {
        let an = crate::analysis::Analysis::build(prj);
        crate::svg::page_svg_drawn(prj, &an, page, &Default::default(), &|_| {}).contains(tr("DRAFT"))
    };
    assert!(!mark(&prj, 1));
    prj.revision_marking.drafts = true;
    assert!(mark(&prj, 1) && !mark(&prj, 0));
    let id = prj.pages[1].id;
    complete(&mut prj, &[id], &with("x")).unwrap();
    assert!(!mark(&prj, 1));
}
