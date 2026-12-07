use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::tables::TableKind;
use openecraft_core::model::Project;

fn frame(session: &mut Session, st: &mut TablesUi) -> TablesOut {
    let ctx = egui::Context::default();
    let mut out = TablesOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = tables_pane(session, st, ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn every_table_draws_from_the_session_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = TablesUi::default();
    for kind in TableKind::ALL {
        st.show(kind, "");
        assert_eq!(frame(&mut session, &mut st), TablesOut::default());
    }
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_bad_filter_shows_no_rows_and_asks_for_nothing() {
    let mut session = Session::new(Project::default(), None);
    let mut st = TablesUi::default();
    st.show(TableKind::Devices, "(((");
    assert_eq!(frame(&mut session, &mut st), TablesOut::default());
}
