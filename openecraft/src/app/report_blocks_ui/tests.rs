use super::*;
// uses of the module
use super::super::App;
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::report_blocks::{self, ReportBlock};

#[test]
fn the_pane_lists_blocks_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.edit(Origin::Editor, "edit_report_blocks", |prj| prj.report_blocks.push(ReportBlock { name: "Strips".into(), ..Default::default() }));
    let rev = session.history.rev;
    let mut st = ReportBlocksUi { selected: Some(0), ..Default::default() };
    let mut out = ReportBlocksOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = report_blocks_pane(&mut session, &mut st, &[], ui);
    })
    .drop_without_applying_deltas();
    assert!(out.notice.is_none() && !out.generate_all && !out.output_target);
    assert_eq!(session.history.rev, rev);
    assert_eq!(st.name, "Strips");
}

#[test]
fn generating_a_block_right_after_an_edit_uses_the_analysis_of_the_edited_project() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.analysis = openecraft_analysis::checked_analysis(&app.session.prj);
    app.session.index = openecraft_core::index::Index::build(&app.session.prj);
    app.session.set_runner(Some(crate::jobs::runner(&ctx)));
    app.session.edit(Origin::Editor, "edit_report_blocks", |prj| {
        prj.report_blocks.push(ReportBlock { name: "Devices".into(), kind: openecraft_core::model::ReportKind::DeviceList.into(), per_group: true, ..Default::default() });
    });
    // A deleted device: the analysis shown is the empty one until the build beside the window lands.
    let page = app.session.prj.pages.iter().position(|p| p.symbols.len() > 1).unwrap();
    app.session.edit(Origin::Editor, "delete", |prj| drop(prj.pages[page].symbols.remove(0)));
    app.session.refresh(&app.plugins, false);
    assert!(!app.session.analysis_current());
    let n = app.generate_report_block(0).expect("generated");
    assert!(n.contains("Devices"));
    let reference = openecraft_analysis::checked_analysis(&app.session.prj);
    let blocks = app.session.prj.report_blocks.clone();
    assert_eq!(report_blocks::report_pages(&app.session.prj, Some("Devices")).len(), report_blocks::block_pages(&app.session.prj, &reference, &blocks[0]).len());
    assert!(!report_blocks::report_pages(&app.session.prj, Some("Devices")).is_empty(), "not the pages of an empty analysis");
}

fn snapshot(session: &Session) -> openecraft_core::model::Project {
    openecraft_core::model::Project::clone(&session.prj)
}

/// The demo with a device list block and a strip block.
fn with_two_blocks() -> Session {
    let mut prj = openecraft_core::sample::demo_project();
    prj.report_blocks = vec![
        ReportBlock { name: "Devices".into(), kind: openecraft_core::model::ReportKind::DeviceList.into(), ..Default::default() },
        ReportBlock { name: "Strips".into(), kind: openecraft_core::model::ReportKind::TerminalDiagram.into(), per_group: true, ..Default::default() },
    ];
    Session::new(prj, None)
}

/// Checks that `f` made one undo step named `command` whose undo and redo are exact.
fn blocks_named_step<R>(session: &mut Session, command: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (snapshot(session), session.history.rev);
    let r = f(session);
    let after = snapshot(session);
    assert_ne!(after, before);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.history.log().entries().last().unwrap().txn.command, command);
    session.undo();
    assert_eq!(snapshot(session), before);
    session.redo();
    assert_eq!(snapshot(session), after);
    r
}

#[test]
fn generating_a_block_is_one_named_step_with_exact_undo_and_redo() {
    let mut session = with_two_blocks();
    let analysis = openecraft_analysis::checked_analysis(&session.prj);
    let n = blocks_named_step(&mut session, "generate_report_block", |s| generate_block(s, &analysis, 0, "Devices").unwrap());
    assert!(n > 0);
    assert_eq!(report_blocks::report_pages(&session.prj, Some("Devices")).len(), n);
}

#[test]
fn generating_all_blocks_is_one_named_step_with_exact_undo_and_redo() {
    let mut session = with_two_blocks();
    let n = blocks_named_step(&mut session, "generate_report_blocks", |s| generate_all(s).unwrap());
    let (devices, strips) = (report_blocks::report_pages(&session.prj, Some("Devices")).len(), report_blocks::report_pages(&session.prj, Some("Strips")).len());
    assert!(devices > 0 && strips > 0);
    assert_eq!(n, devices + strips);
}

#[test]
fn a_block_gone_from_its_row_or_a_locked_page_changes_nothing_and_makes_no_step() {
    let mut session = with_two_blocks();
    let analysis = openecraft_analysis::checked_analysis(&session.prj);
    generate_all(&mut session).unwrap();
    let (before, rev, writes) = (snapshot(&session), session.history.rev, session.prj.writes());
    // The row holds another block, or none.
    assert!(generate_block(&mut session, &analysis, 0, "Strips").is_err());
    assert!(generate_block(&mut session, &analysis, 2, "Devices").is_err());
    assert_eq!((snapshot(&session), session.history.rev, session.prj.writes()), (before, rev, writes));
    // A page of the second block locked: generating all fails there, and the first block is not generated either.
    let page = session.prj.pages.iter().position(|p| p.report.as_ref().is_some_and(|r| r.block == "Strips")).unwrap();
    session.edit(Origin::Editor, "lock", |prj| prj.pages[page].locked = true);
    session.edit(Origin::Editor, "delete", |prj| prj.pages.retain(|p| !p.report.as_ref().is_some_and(|r| r.block == "Devices")));
    let (before, rev, writes) = (snapshot(&session), session.history.rev, session.prj.writes());
    assert!(generate_all(&mut session).is_err());
    assert_eq!((snapshot(&session), session.history.rev, session.prj.writes()), (before, rev, writes));
}
