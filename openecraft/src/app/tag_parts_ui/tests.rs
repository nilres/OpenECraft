use super::*;
use openecraft_core::model::{Project, SymbolInst};

fn frame(app: &mut App, ctx: &egui::Context, key: Option<egui::Key>) {
    let events = key.into_iter().map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }).collect();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), events, ..Default::default() }, |ui| {
        app.dialogs.begin(ui.input(|i| i.key_pressed(egui::Key::Escape)), &[]);
        app.tag_parts_window(ui.ctx());
    })
    .drop_without_applying_deltas();
}

#[test]
fn the_dialog_applies_with_enter_and_closes_with_esc_or_another_tag() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = Project::new_default();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: openecraft_core::geom::p(40.0, 40.0), ..Default::default() });
    app.replace_project(prj, None);
    let tag = |app: &App| app.session.prj.pages[0].symbols[0].tag.clone();
    app.tag_parts = Draft::new(&app.session.prj, id);
    frame(&mut app, &ctx, None);
    app.tag_parts.as_mut().unwrap().form.device_mut().counter = "x".into();
    frame(&mut app, &ctx, Some(egui::Key::Enter));
    assert!(app.tag_parts.is_some() && tag(&app) == "-K1", "parts that make no tag are not applied");
    app.tag_parts.as_mut().unwrap().form.device_mut().counter = "7".into();
    frame(&mut app, &ctx, Some(egui::Key::Enter));
    assert!(app.tag_parts.is_none() && tag(&app) == "-K7");
    app.tag_parts = Draft::new(&app.session.prj, id);
    app.session.undo();
    frame(&mut app, &ctx, None);
    assert!(app.tag_parts.is_none(), "the function has another tag than the dialog");
    app.tag_parts = Draft::new(&app.session.prj, id);
    frame(&mut app, &ctx, None);
    frame(&mut app, &ctx, Some(egui::Key::Escape));
    assert!(app.tag_parts.is_none() && tag(&app) == "-K1");
}
