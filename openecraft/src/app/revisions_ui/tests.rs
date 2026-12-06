use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::revision::{self};

#[test]
fn the_pane_fills_the_new_revision_form_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = RevisionsUi::default();
    let mut marks = false;
    let mut out = RevisionsOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = revisions_pane(&mut session, &mut st, "tester", &mut marks, ui);
    })
    .drop_without_applying_deltas();
    assert!(out.notice.is_none() && out.jump.is_none() && !out.overview);
    assert_eq!(st.name, revision::next_name(&session.prj));
    assert_eq!(session.history.rev, rev);
}
