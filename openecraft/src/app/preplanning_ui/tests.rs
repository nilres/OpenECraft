use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::macros::MacroLibrary;
use openecraft_core::preplanning::{self as pp};

fn frame(session: &mut Session, st: &mut PreplanningUi, macros: &MacroLibrary) -> PreplanningOut {
    let mut out = PreplanningOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = preplanning_pane(session, st, macros, ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_pane_shows_a_segment_without_asking_the_app_or_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = pp::add_segment(session.prj.legacy_mut(), 0, "Pump house");
    let rev = session.history.rev;
    let mut st = PreplanningUi { selected: Some(id), ..Default::default() };
    let out = frame(&mut session, &mut st, &MacroLibrary::default());
    assert!(!out.import && out.export.is_none());
    assert_eq!(st.selected, Some(id));
    assert_eq!(session.history.rev, rev);
    assert_eq!(pp::segment(&session.prj, id).unwrap().name, "Pump house");
}
