// uses of the module
use super::super::App;
use openecraft_core::frame::{Paper, PlotFrame};
use egui::{Context, Pos2, RawInput, Rect};

#[test]
fn showing_a_frame_keeps_values_outside_the_ranges_of_its_fields() {
    // An imported frame with values the fields do not offer: shown, it stays as it is.
    let frame = PlotFrame {
        name: "Imported".into(),
        paper: Paper::Custom,
        custom: [6000.0, 30.0],
        margin: 60.0,
        strip: 25.0,
        columns: 80,
        rows: 45,
        title_height: 120.0,
        ..Default::default()
    };
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session.prj.legacy_mut().forms.frames = vec![frame.clone()];
    app.pages_ui.frame = frame.name.clone();
    app.pages_ui.rename = frame.name.clone();
    for n in 0..3 {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 900.0))), time: Some(f64::from(n) * 0.1), ..Default::default() };
        ctx.run_ui(input, |ui| app.frame_tab(ui)).drop_without_applying_deltas();
    }
    assert_eq!(app.session.prj.forms.frames, vec![frame]);
}
