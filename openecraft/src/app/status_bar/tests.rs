use super::*;
use crate::app::tests::demo_app;

/// The texts of the status bar in a frame of the application `width` wide, with their places.
fn bar(app: &mut App, ctx: &egui::Context, width: f32, time: f64) -> Vec<(String, egui::Rect)> {
    fn find(shape: &egui::Shape, at: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => at.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
            egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, at)),
            _ => {}
        }
    }
    let mut frame = eframe::Frame::_new_kittest();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 900.))), time: Some(time), ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
    let mut at = Vec::new();
    full.shapes.iter().for_each(|c| find(&c.shape, &mut at));
    full.textures_delta.clear();
    at.retain(|(text, rect)| rect.center().y > 880.0 && !text.is_empty());
    at
}

#[test]
fn a_long_message_leaves_the_other_segments_their_place() {
    // Issue #2801: it was drawn over the command field and the error count.
    let (mut app, ctx) = demo_app();
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    let width = 1700.0;
    (0..4).for_each(|i| drop(bar(&mut app, &ctx, width, f64::from(i) * 0.1)));
    let long = "A message that is much too long for the status bar ".repeat(12);
    let level = crate::style::Level::Error;
    app.post(&ctx, Message { text: long.clone(), detail: String::new(), level });
    let texts = (4..8).map(|i| bar(&mut app, &ctx, width, f64::from(i) * 0.1)).last().unwrap();
    let message = texts.iter().find(|(t, _)| *t == long).unwrap_or_else(|| panic!("not shown: {texts:?}")).1;
    assert!(message.width() > LEAST_MESSAGE, "{message:?}");
    for (text, rect) in texts.iter().filter(|(t, _)| *t != long) {
        assert!(!rect.shrink(1.0).intersects(message), "{text} {rect:?} lies under the message {message:?}");
    }
    assert!(texts.iter().any(|(t, _)| t.contains("warning")), "no count: {texts:?}");
    for (i, (text, rect)) in texts.iter().enumerate() {
        let over = texts[..i].iter().find(|(_, other)| rect.shrink(1.0).intersects(*other));
        assert!(over.is_none(), "{text} {rect:?} lies over {over:?}");
    }
    // A short one takes no more than it needs.
    app.post(&ctx, Message { text: "Saved".into(), detail: String::new(), level });
    let texts = (8..12).map(|i| bar(&mut app, &ctx, width, f64::from(i) * 0.1)).last().unwrap();
    assert!(texts.iter().find(|(t, _)| t == "Saved").unwrap().1.width() < 80.0);
}
