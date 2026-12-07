use super::*;
// uses of the module
use crate::session::Session;

fn frame(session: &mut Session, st: &mut CompareUi) -> CompareOut {
    let ctx = egui::Context::default();
    let mut out = CompareOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = compare_pane(session, st, "tester", ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_pane_diffs_the_session_with_its_source_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    other.pages.pop();
    let rev = session.history.rev;
    let mut st = CompareUi::default();
    assert_eq!(frame(&mut session, &mut st), CompareOut::default());
    assert!(st.diffs.is_empty());
    st.set_source("other".into(), other);
    assert_eq!(frame(&mut session, &mut st), CompareOut::default());
    assert!(!st.diffs.is_empty());
    assert_eq!(st.diff_rev, rev);
    assert_eq!(session.history.rev, rev);
}
