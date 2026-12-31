use super::*;
use openecraft_core::forms::{ReportRoot, ViewDef};

/// The demo with a section `some` of the pages the filter gives.
fn session(filter: &str) -> Session {
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.view_defs.push(ViewDef { name: "some".into(), root: ReportRoot::Page, filter: filter.into(), working_section: true, ..Default::default() });
    Session::new(prj, None)
}

/// The filter `name`, its job done.
fn followed(session: &Session, name: &str) -> PageFilter {
    let ctx = egui::Context::default();
    let mut filter = PageFilter::default();
    for _ in 0..500 {
        filter.follow(session, name, &ctx);
        if filter.name.is_empty() || filter.made.result().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    filter
}

#[test]
fn turning_pages_skips_those_the_filter_leaves_out() {
    let mut session = session("page.description = \"kept\"");
    let n = session.prj.pages.len();
    assert!(n > 4);
    session = {
        let mut prj = (*session.prj).clone();
        for i in [1, 3] {
            prj.pages[i].description = "kept".into();
        }
        Session::new(prj, None)
    };
    let filter = followed(&session, "some");
    let prj = &session.prj;
    assert_eq!(filter.kept().unwrap().len(), 2);
    assert_eq!((filter.next(prj, 0, true), filter.next(prj, 1, true), filter.next(prj, 3, true)), (Some(1), Some(3), None));
    assert_eq!((filter.next(prj, n - 1, false), filter.next(prj, 1, false)), (Some(3), None));
}

#[test]
fn without_a_filter_every_page_is_shown() {
    let session = session("");
    let last = session.prj.pages.len() - 1;
    for name in ["", "of_another_project"] {
        let filter = followed(&session, name);
        assert!(filter.kept().is_none() && filter.error().is_none());
        assert_eq!((filter.next(&session.prj, 0, true), filter.next(&session.prj, 0, false), filter.next(&session.prj, last, true)), (Some(1), None, None));
    }
}

#[test]
fn a_filter_that_fails_shows_every_page_and_says_why() {
    let session = session("1 / 0");
    let filter = followed(&session, "some");
    assert!(filter.kept().is_none());
    assert!(filter.error().is_some());
    assert_eq!(filter.next(&session.prj, 0, true), Some(1));
}
