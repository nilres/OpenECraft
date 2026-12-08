use super::*;
// uses of the module
use super::super::App;
use super::super::test_steps::{one_step, refused};
use crate::session::Session;
use openecraft_core::arrange::Align;
use std::collections::BTreeSet;

/// A project and the page with three symbols that stand at different places, with their ids.
fn session() -> (Session, usize, BTreeSet<u64>) {
    let mut prj = openecraft_core::sample::demo_project();
    let page = (0..prj.pages.len()).find(|&i| prj.pages[i].symbols.len() >= 3).expect("a page with symbols");
    let mut ids = BTreeSet::new();
    for (i, s) in prj.pages[page].symbols.iter_mut().take(3).enumerate() {
        s.pos = openecraft_core::geom::p([0.0, 10.0, 50.0][i], [5.0, 40.0, 90.0][i]);
        ids.insert(s.id);
    }
    (Session::new(prj, None), page, ids)
}

#[test]
fn aligning_is_one_step_of_the_command() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let (mut session, page, ids) = session();
    let moved = one_step(&mut session, "align_items", |s| align_selection(s, &plugins, page, &ids, Align::Left)).unwrap();
    assert!(moved > 0);
}

#[test]
fn distributing_is_one_step_of_the_command() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let (mut session, page, ids) = session();
    let moved = one_step(&mut session, "distribute_items", |s| distribute_selection(s, &plugins, page, &ids, true)).unwrap();
    assert!(moved > 0);
}

#[test]
fn a_refused_arrangement_changes_nothing_and_makes_no_step() {
    let mut plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let (mut session, page, ids) = session();
    // An id the page does not have (stale selection).
    let mut stale = ids.clone();
    stale.insert(u64::MAX - 7);
    refused(&mut session, |s| align_selection(s, &plugins, page, &stale, Align::Left));
    refused(&mut session, |s| distribute_selection(s, &plugins, page, &stale, true));
    // A page the project no longer has.
    refused(&mut session, |s| align_selection(s, &plugins, 99, &ids, Align::Left));
    // The drawing plugin switched off.
    plugins.set_enabled("drawing", false);
    refused(&mut session, |s| align_selection(s, &plugins, page, &ids, Align::Left));
    refused(&mut session, |s| distribute_selection(s, &plugins, page, &ids, false));
}

#[test]
fn an_edit_still_open_becomes_a_step_before_the_arrangement() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let (mut session, page, ids) = session();
    let rev = session.history.rev;
    let mut s = session.prj.wire_settings.clone();
    s.reroute = !s.reroute;
    openecraft_panes::app::wires_ui::open_wire_settings(&mut session, s).unwrap();
    align_selection(&mut session, &plugins, page, &ids, Align::Top).unwrap();
    assert_eq!(session.history.rev, rev + 2);
}

#[test]
fn the_entries_are_off_with_the_drawing_plugin_switched_off() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    assert!(app.entry_runs(&Entry::Align(Align::Left)) && app.entry_runs(&Entry::Distribute(true)));
    app.plugins.set_enabled("drawing", false);
    assert!(!app.entry_runs(&Entry::Align(Align::Left)) && !app.entry_runs(&Entry::Distribute(false)));
    assert!(app.entry_runs(&Entry::NewPage(openecraft_core::model::PageKind::Cover)));
}
