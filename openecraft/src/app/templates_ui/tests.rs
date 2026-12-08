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

#[test]
fn a_name_and_creator_left_as_they_are_come_from_the_template() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session.prj.legacy_mut().info.creator = "J. Doe".into();
    // The name the template computes from its parameters.
    app.ask_start(templates::builtin("Motor starter direct on line").unwrap());
    let mut s = app.templates_ui.start.take().unwrap();
    s.values.insert("MOTOR".into(), "M7".into());
    app.start_from_template(&ctx, &s);
    assert_eq!(app.session.prj.info.name, "M7");
    // The template's own creator, though another project is open.
    let mut t = templates::builtin("Machine").unwrap();
    t.info.creator = "ACME Engineering".into();
    app.ask_start(t.clone());
    let s = app.templates_ui.start.take().unwrap();
    assert_eq!(s.creator, "ACME Engineering");
    app.start_from_template(&ctx, &s);
    assert_eq!((app.session.prj.info.name.as_str(), app.session.prj.info.creator.as_str()), (tr("New project"), "ACME Engineering"));
    // A display name may hold any character.
    app.ask_start(t);
    let mut s = app.templates_ui.start.take().unwrap();
    s.name = "Line 1/2".into();
    app.start_from_template(&ctx, &s);
    assert_eq!(app.session.prj.info.name, "Line 1/2");
}

#[test]
fn a_template_counts_as_used_only_once_its_project_is_started() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session.prj.legacy_mut().info.company = "Changed".into();
    app.session.commit(true);
    app.ask_start(templates::builtin("Machine").unwrap());
    let s = app.templates_ui.start.take().unwrap();
    app.start_from_template(&ctx, &s);
    assert!(app.discard.pending().is_some(), "the unsaved changes are asked about first");
    app.discard.cancel();
    assert!(app.templates_ui.recent.is_empty());
    assert_eq!(app.session.prj.info.company, "Changed");
    // A deleted template (or one that is gone) leaves those used lately.
    let gone = format!("Gone {}", std::process::id());
    app.templates_ui.recent = vec![gone.clone(), "Machine".into()];
    app.delete_template(&ctx, &gone);
    assert_eq!(app.templates_ui.recent, vec!["Machine".to_string()]);
}
