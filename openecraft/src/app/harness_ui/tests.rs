use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::harness::Harness;

#[test]
fn the_pane_lists_a_harness_without_asking_the_app() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.prj.legacy_mut().harnesses.push(Harness { id: 9_000, tag: "WH1".into(), ..Default::default() });
    let count = session.prj.harnesses.len();
    let mut st = HarnessUi { sel: Some("WH1".into()), ..Default::default() };
    let mut out = HarnessOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = harness_pane(&mut session, &mut st, ui);
    })
    .drop_without_applying_deltas();
    assert!(!out.report && out.nailboard.is_none() && out.export.is_none());
    assert_eq!(st.sel.as_deref(), Some("WH1"));
    assert_eq!(session.prj.harnesses.len(), count);
}
