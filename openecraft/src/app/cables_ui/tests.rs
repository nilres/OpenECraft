use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::parts::PartsDb;

#[test]
fn the_pane_lists_the_cables_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut out = CablesOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = cables_pane(&mut session, &PartsDb::default(), ui);
    })
    .drop_without_applying_deltas();
    assert!(out.errors.is_empty() && !out.overview);
    assert_eq!(session.history.rev, rev);
}
