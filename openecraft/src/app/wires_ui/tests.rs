use super::*;
// uses of the module
use super::super::App;
use crate::session::Session;
use openecraft_core::model::Project;

fn app() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    (ctx, app)
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let (ctx, mut app) = app();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    let before = project(&app.session);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| {
            app.wires_body(ui);
        })
        .drop_without_applying_deltas();
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
    assert_eq!(project(&app.session), before);
}

#[test]
fn clicking_is_one_step_when_the_gesture_ends() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let before = project(&session);
    let rev = session.history.rev;
    for (jump, tee) in [(JumpStyle::Arc, TeeStyle::Dot), (JumpStyle::Bridge, TeeStyle::LargeDot)] {
        let mut s = session.prj.wire_settings.clone();
        s.jump = jump;
        s.tee = tee;
        s.reroute = true;
        open_wire_settings(&mut session, s).unwrap();
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    let after = project(&session);
    assert_eq!((session.prj.wire_settings.jump, session.prj.wire_settings.tee, session.prj.wire_settings.reroute), (JumpStyle::Bridge, TeeStyle::LargeDot, true));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(project(&session), after);
}

#[test]
fn the_same_settings_again_are_no_edit_and_a_change_back_leaves_no_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let same = session.prj.wire_settings.clone();
    open_wire_settings(&mut session, same.clone()).unwrap();
    assert!(!session.has_open_ops());
    let mut s = same.clone();
    s.reroute = !s.reroute;
    open_wire_settings(&mut session, s).unwrap();
    assert!(session.has_open_ops());
    open_wire_settings(&mut session, same).unwrap();
    session.commit(true);
    assert_eq!(session.history.rev, rev);
}
