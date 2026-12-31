use super::*;
use crate::revision::pages::{complete, Completion};
use crate::revision::{create, last_released};
use crate::sample::demo_project;

/// The demo released as A, then without its last two pages.
fn shortened() -> (Project, [u64; 2]) {
    let mut prj = demo_project();
    create(&mut prj, "A", "", "", "", false);
    let n = prj.pages.len();
    let ids = [prj.pages[n - 2].id, prj.pages[n - 1].id];
    prj.pages.truncate(n - 2);
    (prj, ids)
}

#[test]
fn deleted_pages_are_listed_get_a_reason_and_stay_in_the_list_after_the_release() {
    let (mut prj, ids) = shortened();
    assert_eq!(pending(&prj).iter().map(|d| (d.page, d.index.as_str(), d.reason.as_str())).collect::<Vec<_>>(), [(ids[0], "B", ""), (ids[1], "B", "")]);
    explain(&mut prj, &ids[..1], " Not needed ", "2026-12-27", "Ann").unwrap();
    assert_eq!((pending(&prj)[0].reason.as_str(), pending(&prj)[0].user.as_str(), pending(&prj)[1].reason.as_str()), ("Not needed", "Ann", ""));
    explain(&mut prj, &ids[..1], "Replaced", "", "Ann").unwrap();
    assert_eq!(prj.revision_marking.deleted.len(), 1, "one entry per page and revision");
    create(&mut prj, "B", "2026-12-28", "Bob", "", false);
    assert!(pending(&prj).is_empty());
    let list = all(&prj);
    assert_eq!(list.iter().map(|d| (d.page, d.index.as_str(), d.reason.as_str(), d.user.as_str())).collect::<Vec<_>>(), [(ids[0], "B", "Replaced", "Ann"), (ids[1], "B", "", "Bob")]);
}

#[test]
fn a_page_that_is_back_is_not_deleted_and_a_reason_needs_a_deleted_page() {
    let (mut prj, ids) = shortened();
    let before = prj.clone();
    assert!(explain(&mut prj, &ids, " ", "", "").is_err());
    assert!(explain(&mut prj, &[], "x", "", "").is_err());
    let kept = prj.pages[0].id;
    assert!(explain(&mut prj, &[ids[0], kept], "x", "", "").is_err());
    assert_eq!(prj.revision_marking.deleted, before.revision_marking.deleted, "all or none");
    explain(&mut prj, &ids, "x", "", "").unwrap();
    let back = last_released(&prj).unwrap().pages.0.iter().find(|p| p.id == ids[0]).unwrap().clone();
    prj.pages.push(back);
    assert_eq!(pending(&prj).iter().map(|d| d.page).collect::<Vec<_>>(), [ids[1]]);
    create(&mut prj, "B", "", "", "", false);
    assert_eq!(all(&prj).iter().map(|d| d.page).collect::<Vec<_>>(), [ids[1]]);
}

#[test]
fn a_release_under_another_name_takes_what_was_given_for_the_suggested_one() {
    let (mut prj, ids) = shortened();
    prj.pages[1].description.push('!');
    let changed = prj.pages[1].id;
    explain(&mut prj, &ids, "x", "", "").unwrap();
    complete(&mut prj, &[changed], &Completion { reason: "y".into(), ..Default::default() }).unwrap();
    create(&mut prj, "2027", "", "", "", false);
    assert!(all(&prj).iter().all(|d| d.index == "2027" && d.reason == "x"));
    assert_eq!(prj.pages[1].revision_data[0].index, "2027");
}
