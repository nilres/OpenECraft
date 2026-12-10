use super::*;
// uses of the module

#[test]
fn start_draws_and_opening_the_chosen_example_replaces_the_project() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.recent = vec![crate::recent::Recent { path: "C:/projects/plant.oecp".into(), date: "2026-12-08".into(), pinned: true }];
    ctx.run_ui(egui::RawInput::default(), |ui| app.start_page(ui)).textures_delta.clear();
    // The example links of File › Start set the chosen example, then run the command.
    let key = sample::EXAMPLES[0].key;
    app.pending_example = Some(key);
    app.run(&ctx, Cmd::OpenExample);
    assert_eq!(app.example, Some(key));
    assert_eq!(app.session.prj.info.name, sample::example(key).expect("example").info.name);
}
