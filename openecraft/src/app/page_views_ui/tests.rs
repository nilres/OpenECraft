use super::*;
// uses of the module

/// The editor with the demo project open.
fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    (app, ctx)
}

fn page_of(app: &App, n: u32) -> u64 {
    app.views_to_store().into_iter().find(|s| s.0 == n).map(|s| s.1).expect("a page pane with a page")
}

#[test]
fn a_second_page_opens_beside_the_page_and_the_page_stays_the_one_worked_in() {
    let (mut app, ctx) = app();
    assert!(app.session.prj.pages.len() > 2);
    app.goto_page(1, 0);
    app.run(&ctx, Cmd::SecondPageRight);
    assert!(crate::dock::find(&app.dock, Pane::PageView(1)).is_some(), "docked beside the page");
    assert_eq!(app.views.state.focus, 0);
    assert_eq!(page_of(&app, 1), app.session.prj.pages[1].id, "it starts on the page worked in");
    // A press into it: it is the one worked in, with its own page.
    app.goto_page(2, 0);
    app.swap_view(1, true);
    assert_eq!((app.views.state.focus, app.session.page), (1, 1));
    assert_eq!(app.page_pane_id(), Pane::PageView(1));
    app.swap_view(0, true);
    assert_eq!((app.views.state.focus, app.session.page), (0, 2), "the page kept its page");
}

#[test]
fn a_frozen_page_sends_cross_references_to_the_second_page() {
    let (mut app, ctx) = app();
    app.goto_page(0, 0);
    app.run(&ctx, Cmd::FreezePage);
    assert!(app.page_frozen() && app.cmd_checked(Cmd::FreezePage) == Some(true));
    // No second page yet: one opens.
    app.goto(2, 0);
    assert_eq!(app.session.page, 0, "the frozen page stays");
    assert!(crate::dock::find(&app.dock, Pane::PageView(1)).is_some());
    assert_eq!(page_of(&app, 1), app.session.prj.pages[2].id);
    // The next jump goes to the same second page.
    app.goto(1, 0);
    assert_eq!(app.session.page, 0);
    assert_eq!(page_of(&app, 1), app.session.prj.pages[1].id);
    assert!(crate::dock::find(&app.dock, Pane::PageView(2)).is_none());
    // The page tabs and Next page still move the frozen page.
    app.run(&ctx, Cmd::NextPage);
    assert_eq!(app.session.page, 1);
    app.run(&ctx, Cmd::FreezePage);
    app.goto(2, 0);
    assert_eq!(app.session.page, 2, "unfrozen: the jump stays here");
}

#[test]
fn second_pages_keep_their_pages_and_a_new_project_forgets_them() {
    let (mut app, ctx) = app();
    app.goto_page(1, 0);
    app.run(&ctx, Cmd::SecondPageBelow);
    app.goto_page(2, 0);
    let stored = app.views_to_store();
    assert_eq!(stored, vec![(1, app.session.prj.pages[1].id)]);
    // At the next start the second page shows its page again.
    let (mut next, _) = self::app();
    next.views.stored = stored.clone();
    next.goto_page(2, 0);
    next.swap_view(1, true);
    assert_eq!(next.session.page, 1);
    // A second page closed with its pane falls back to the page.
    app.swap_view(1, true);
    crate::dock::close(&mut app.dock, Pane::PageView(1));
    app.views_frame();
    assert_eq!(app.views.state.focus, 0);
    assert_eq!(app.session.page, 2);
    // Another project: the second pages show its pages from the start.
    app.views_reset();
    assert!(app.views.slots.is_empty());
    assert!(!app.page_frozen());
}
