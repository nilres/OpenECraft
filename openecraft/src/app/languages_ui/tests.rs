use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::model::Project;

fn frame(session: &mut Session, st: &mut LanguagesUi) -> LanguagesOut {
    let ctx = egui::Context::default();
    let mut out = LanguagesOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = languages_pane(session, st, ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn drawing_the_languages_of_a_session_asks_for_nothing_and_changes_nothing() {
    let mut prj = Project::default();
    prj.languages.targets.push("de".into());
    prj.languages.dictionary.insert("Motor".into(), [("de".to_string(), "Motor".to_string())].into());
    let mut session = Session::new(prj, None);
    let (rev, langs) = (session.history.rev, session.prj.languages.clone());
    let mut st = LanguagesUi::default();
    assert_eq!(frame(&mut session, &mut st), LanguagesOut::default());
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.languages, langs);
}
