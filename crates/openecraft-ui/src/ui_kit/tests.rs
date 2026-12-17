use super::*;

#[test]
fn primitives_render_in_dark_and_light_themes() {
    for dark in [true, false] {
        let ctx = egui::Context::default();
        style::apply(&ctx);
        ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        let mut active = 0u8;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _frame = floating_frame(ui.style());
            egui::CentralPanel::default().show(ui, |ui| {
                identity_header(ui, Icon::Symbol, "Relay", "10 / 20 mm", Some("-K1"), |_| {});
                segmented_tabs(ui, "test_tabs", &[(0, "One"), (1, "Two")], &mut active);
                toolbar(ui, |ui| {
                    let _ = severity_chip(ui, Level::Error, "1 error", true);
                    let _ = severity_chip(ui, Level::Warning, "2 warnings", false);
                });
                card(ui, |ui| {
                    card_header(ui, "Section");
                    card_header_with(ui, "Device", |ui| chip(ui, "OK"));
                    hairline(ui);
                    let id = ui.make_persistent_id("toggle");
                    let _ = collapse_toggle(ui, id, "Default", "2", false);
                });
            });
        });
        out.textures_delta.clear();
        assert_eq!(active, 0);
    }
}

#[test]
fn a_row_filled_from_the_right_is_one_line_high() {
    let ctx = egui::Context::default();
    let mut height = 0.0;
    let mut text = String::new();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let top = ui.cursor().top();
        row_from_right(ui, |ui| {
            let _ = ui.button("x");
            let w = ui.available_width();
            ui.add(egui::TextEdit::singleline(&mut text).desired_width(w));
        });
        height = ui.cursor().top() - top;
    })
    .textures_delta
    .clear();
    assert!(height > 0.0 && height < 60.0, "{height}");
}
