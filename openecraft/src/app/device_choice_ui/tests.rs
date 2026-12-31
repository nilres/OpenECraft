use super::*;
use openecraft_core::model::{Project, SymbolInst};

fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
    let time = Some(ctx.input(|i| i.time) + 0.2);
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), events, time, ..Default::default() }, |ui| {
        app.dialogs.begin(ui.input(|i| i.key_pressed(egui::Key::Escape)), &[]);
        app.device_choice_window(ui.ctx());
    })
    .drop_without_applying_deltas();
}

#[test]
fn the_dialog_closes_with_esc_and_when_the_function_got_another_tag() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = Project::new_default();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: openecraft_core::geom::p(40.0, 40.0), ..Default::default() });
    app.replace_project(prj, None);
    app.device_choice = DeviceChoice::new(&app.session.prj, id);
    frame(&mut app, &ctx, Vec::new());
    assert!(app.device_choice.is_some());
    let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    frame(&mut app, &ctx, vec![esc]);
    assert!(app.device_choice.is_none());
    let choice = DeviceChoice::new(&app.session.prj, id).unwrap();
    choice.apply(&mut app.session, &app.plugins, &app.parts_db, "-K2").unwrap();
    app.device_choice = Some(choice);
    frame(&mut app, &ctx, Vec::new());
    assert!(app.device_choice.is_none(), "it was opened for another tag");
}
