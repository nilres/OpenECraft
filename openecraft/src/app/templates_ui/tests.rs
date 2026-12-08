use super::*;
// uses of the module
use crate::session::Session;

#[test]
fn the_pane_asks_to_save_only_when_the_button_is_used() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut save = true;
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| {
        save = template_pane(&mut session, ui);
    })
    .drop_without_applying_deltas();
    assert!(!save);
}

#[test]
fn a_project_from_a_template_takes_the_creator_and_date_chosen_and_the_template_comes_first() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let machine = templates::builtin("Machine").unwrap();
    app.ask_start(machine);
    let mut s = app.templates_ui.start.take().expect("the name, creator and date are asked for");
    assert_eq!(s.date, openecraft_ui::io::today());
    (s.name, s.creator, s.date) = ("Line 9".into(), "NS".into(), "2026-12-08".into());
    app.start_from_template(&ctx, &s);
    let info = &app.session.prj.info;
    assert_eq!((info.name.as_str(), info.creator.as_str(), info.date.as_str()), ("Line 9", "NS", "2026-12-08"));
    assert_eq!(app.templates_ui.recent, vec!["Machine".to_string()]);
    let lib = crate::recent::recent_first(app.template_library(), |(t, _)| templates::name(t), &app.templates_ui.recent);
    assert_eq!(templates::name(&lib[0].0), "Machine");
}
