use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::potentials::Preset;
use openecraft_core::model::Project;

fn frame(session: &mut Session) -> bool {
    let ctx = egui::Context::default();
    let mut overview = false;
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        overview = potentials_pane(session, ui);
    })
    .drop_without_applying_deltas();
    overview
}

#[test]
fn drawing_the_potentials_of_a_session_is_no_edit() {
    let mut prj = Project::default();
    prj.apply_preset(Preset::ALL[0]);
    assert!(!prj.potentials.is_empty());
    let mut session = Session::new(prj, None);
    let (rev, defs) = (session.history.rev, session.prj.potentials.clone());
    assert!(!frame(&mut session));
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.potentials, defs);
}
