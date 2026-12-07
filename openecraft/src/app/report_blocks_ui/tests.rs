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
