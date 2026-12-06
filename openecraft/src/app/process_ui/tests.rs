use super::*;

#[test]
fn the_pane_draws_every_tab_without_asking_the_app() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let ctx = egui::Context::default();
    for tab in [Tab::Hoses, Tab::Groups, Tab::ElectroFluid, Tab::Loops] {
        let mut st = ProcessUi { tab, ..Default::default() };
        let mut out = ProcessOut::default();
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
            out = process_pane(&mut session, &mut st, ui);
        })
        .drop_without_applying_deltas();
        assert!(out.report.is_none() && out.jump.is_none());
    }
    assert_eq!(session.history.rev, rev);
}
