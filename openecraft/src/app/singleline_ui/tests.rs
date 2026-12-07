use super::*;
// uses of the module
use crate::session::Session;

#[test]
fn the_pane_draws_the_demo_project_without_the_app_and_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = SingleLineUi::default();
    let ctx = egui::Context::default();
    let mut jump = Some((0, 0));
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        jump = singleline_pane(&mut session, &mut st, ui);
    })
    .drop_without_applying_deltas();
    assert_eq!(jump, None);
    assert!(st.message.is_empty());
    assert_eq!(session.history.rev, rev);
}
