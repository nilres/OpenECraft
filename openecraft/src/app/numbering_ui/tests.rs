use super::*;
// uses of the module
use super::super::App;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::numbering::{DeviceNumbering, PageNumbering};

fn app() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    (ctx, app)
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

fn last_step(session: &Session) -> String {
    session.history.log().entries().last().unwrap().txn.command.clone()
}

/// Runs `f`, checks that it wrote one undo step named `name` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_step(session), name);
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

/// Runs `f`, which is refused: nothing changes and no step is recorded.
fn refused<R: std::fmt::Debug>(session: &mut Session, f: impl FnOnce(&mut Session) -> Result<R, String>) -> String {
    let (before, rev, writes) = (project(session), session.history.rev, session.prj.writes());
    let error = f(session).unwrap_err();
    assert_eq!(project(session), before);
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.writes(), writes);
    error
}

fn devices() -> DeviceNumbering {
    DeviceNumbering { start: 5, ..Default::default() }
}

#[test]
fn drawing_the_windows_writes_nothing() {
    let (ctx, mut app) = app();
    app.numbering_ui.show_devices = true;
    app.numbering_ui.show_pages = true;
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            app.numbering_windows(&ui.ctx().clone());
        })
        .drop_without_applying_deltas();
    }
    assert!(app.numbering_ui.show_devices && app.numbering_ui.show_pages);
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
}

#[test]
fn numbering_the_devices_is_one_step_of_the_command() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let n = one_step(&mut session, "renumber_devices", |s| number_devices(s, &plugins, &devices())).unwrap();
    assert!(n > 0);
    // Only the devices of one page.
    let prj = openecraft_core::sample::demo_project();
    let page = (0..prj.pages.len()).find(|&i| !openecraft_core::numbering::plan_devices(&prj, &DeviceNumbering { pages: vec![i], ..devices() }).is_empty()).expect("a page with devices to number");
    let mut session = Session::new(prj, None);
    let some = one_step(&mut session, "renumber_devices", |s| number_devices(s, &plugins, &DeviceNumbering { pages: vec![page], ..devices() })).unwrap();
    assert!(some > 0 && some <= n);
}

#[test]
fn a_value_still_being_typed_becomes_a_step_before_the_numbering() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut s = session.prj.wire_numbering.clone();
    s.prefix = "N".into();
    openecraft_panes::app::cables_ui::open_numbering(&mut session, s).unwrap();
    assert!(session.has_open_ops());
    number_devices(&mut session, &plugins, &devices()).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.wire_numbering.prefix, "N");
}

#[test]
fn numbering_the_pages_is_one_step_of_the_command() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let opts = PageNumbering { start: 10, step: 5, ..Default::default() };
    let n = one_step(&mut session, "renumber_pages", |s| number_pages(s, &plugins, &opts)).unwrap();
    assert!(n > 0);
    assert!(session.prj.pages.iter().any(|p| p.name.contains("10")));
}

#[test]
fn a_refused_numbering_changes_nothing_and_makes_no_step() {
    let mut plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    // A placeholder the command does not know.
    refused(&mut session, |s| number_devices(s, &plugins, &DeviceNumbering { format: "{nope}{n}".into(), ..devices() }));
    // A step of 0.
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering { step: 0, ..Default::default() }));
    // A page the project no longer has.
    refused(&mut session, |s| number_devices(s, &plugins, &DeviceNumbering { pages: vec![99], ..devices() }));
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering { pages: vec![99], ..Default::default() }));
    // The plugins switched off.
    plugins.set_enabled("devices", false);
    plugins.set_enabled("pages", false);
    assert!(plugins.command("renumber_devices").is_none() && plugins.command("renumber_pages").is_none());
    refused(&mut session, |s| number_devices(s, &plugins, &devices()));
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering::default()));
}

#[test]
fn the_window_draws_with_the_plugin_switched_off_and_writes_nothing() {
    let (ctx, mut app) = app();
    app.plugins.set_enabled("devices", false);
    app.numbering_ui.show_devices = true;
    app.numbering_ui.devices = devices();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        app.numbering_windows(&ui.ctx().clone());
    })
    .drop_without_applying_deltas();
    assert!(app.numbering_ui.show_devices);
    assert_eq!(app.numbering_ui.devices.start, 5);
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
}
