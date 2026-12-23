use super::*;
use openecraft_client::pins::{self, Reason};

/// One frame of the dialog at `time`.
fn frame(ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> egui::FullOutput {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let input = egui::RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| trust_dialog(ui.ctx()));
    out.textures_delta.clear();
    out
}

fn click(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Where the text `name` is drawn.
fn place(out: &egui::FullOutput, name: &str) -> Option<egui::Pos2> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == name => Some(t.visual_bounding_rect().center()),
        _ => None,
    })
}

#[test]
fn a_double_click_does_not_trust_the_next_question_unread() {
    let ctx = egui::Context::default();
    let (one, two) = ("https://one.lan", "https://two.lan");
    pins::refuse(one, "11:11:11:11:11:11:11:11:11:11:11:11:11", Reason::SelfSigned);
    pins::refuse(two, "22:22:22:22:22:22:22:22:22:22:22:22:22", Reason::SelfSigned);
    // A window sizes itself in its first frames.
    frame(&ctx, 0.0, Vec::new());
    frame(&ctx, 0.1, Vec::new());
    let at = place(&frame(&ctx, 2.0, Vec::new()), tr("Trust")).expect("the button");
    let press = |time: f64| {
        frame(&ctx, time, vec![egui::Event::PointerMoved(at), click(at, true)]);
        frame(&ctx, time + 0.05, vec![click(at, false)]);
    };
    press(2.1);
    assert!(pins::get(one).is_some(), "the first question is answered");
    assert_eq!(pins::pending().map(|q| q.origin).as_deref(), Some(two));
    // The next question is drawn before the second click comes.
    (0..5).for_each(|n| drop(frame(&ctx, 2.2 + 0.02 * n as f64, Vec::new())));
    press(2.3);
    assert_eq!(pins::get(two), None, "the second click of a double click");
    frame(&ctx, 2.5, Vec::new());
    let at = place(&frame(&ctx, 4.0, Vec::new()), tr("Trust")).expect("the button");
    frame(&ctx, 4.1, vec![egui::Event::PointerMoved(at), click(at, true)]);
    frame(&ctx, 4.2, vec![click(at, false)]);
    assert!(pins::get(two).is_some(), "read and answered");
}
