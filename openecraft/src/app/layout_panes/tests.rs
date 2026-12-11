use super::*;
// uses of the module
use super::super::test_steps::project;

fn app() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    (ctx, app)
}

fn draw(ctx: &egui::Context, app: &mut App, f: impl FnMut(&mut App, &mut egui::Ui)) {
    let mut f = f;
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| f(app, ui))
        .drop_without_applying_deltas();
}

#[test]
fn drawing_the_layout_views_writes_nothing() {
    let (ctx, mut app) = app();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    let before = project(&app.session);
    for _ in 0..2 {
        draw(&ctx, &mut app, |app, ui| {
            app.layout_spaces_pane(ui);
            app.layout_properties_pane(ui);
            app.layout_view_pane(ui);
            let ctx = ui.ctx().clone();
            app.layout_view(|v, prj, _, db| v.dialogs(&ctx, prj, db));
        });
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
    assert_eq!(project(&app.session), before);
}

#[test]
fn a_change_of_a_view_stays_open_and_is_one_step_when_the_gesture_ends() {
    let (_, mut app) = app();
    let before = project(&app.session);
    let rev = app.session.history.rev;
    let rooms = before.layout.enclosures.len();
    app.layout_view(|v, prj, _, _| v.new_room(prj));
    assert!(app.session.has_open_ops(), "an open edit");
    assert_eq!(app.session.history.rev, rev, "still open");
    assert_eq!(app.session.prj.layout.enclosures.len(), rooms + 1);
    app.session.commit(true);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    let after = project(&app.session);
    app.session.undo();
    assert_eq!(project(&app.session), before);
    app.session.redo();
    assert_eq!(project(&app.session), after);
}

#[test]
fn a_refused_change_on_the_copy_changes_nothing() {
    let (_, mut app) = app();
    let (before, rev, writes) = (project(&app.session), app.session.history.rev, app.session.prj.writes());
    let error = super::super::open_copy(&mut app.session, |prj| {
        prj.layout.enclosures.clear();
        Err("no".to_string())
    });
    assert_eq!(error, Err("no".to_string()));
    assert_eq!((project(&app.session), app.session.history.rev, app.session.prj.writes()), (before, rev, writes));
    assert!(!app.session.has_open_ops());
}
