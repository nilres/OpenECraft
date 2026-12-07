use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::review;

fn frame(session: &mut Session, st: &mut RequestsUi) -> RequestsOut {
    let mut out = RequestsOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = requests_pane(session, st, "tester", ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_pane_shows_a_request_without_writing_or_asking_the_app() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = session.edit(Origin::Editor, "add_request", |prj| review::add_request(prj, "Move the pump", "tester", "2026-01-01"));
    let rev = session.history.rev;
    let mut st = RequestsUi { selected: Some(id), ..Default::default() };
    let out = frame(&mut session, &mut st);
    assert!(!out.import && out.export.is_none() && out.jump.is_none() && out.review.is_none());
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.review.request(id).unwrap().title, "Move the pump");
}
