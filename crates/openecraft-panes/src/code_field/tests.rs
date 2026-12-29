use super::*;

/// A frame of the field in `ctx` with `events`.
fn frame(ctx: &egui::Context, field: &mut CodeField, events: Vec<egui::Event>) -> Option<String> {
    let mut out = None;
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 200.))), events, ..Default::default() };
    ctx.run_ui(input, |ui| out = field.ui(ui, "")).drop_without_applying_deltas();
    out
}

fn key(key: Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

#[test]
fn a_scanned_code_is_given_once_and_the_field_takes_the_next_one() {
    let (ctx, mut field) = (egui::Context::default(), CodeField::default());
    frame(&ctx, &mut field, Vec::new());
    let click = |pressed| egui::Event::PointerButton { pos: egui::pos2(100., 20.), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, &mut field, vec![egui::Event::PointerMoved(egui::pos2(100., 20.)), click(true)]);
    frame(&ctx, &mut field, vec![click(false)]);
    for (code, end) in [("W12", Key::Enter), ("-K1:A1", Key::Tab), ("W13", Key::Enter)] {
        assert_eq!(frame(&ctx, &mut field, vec![egui::Event::Text(code.into())]), None);
        assert_eq!(frame(&ctx, &mut field, vec![key(end)]).as_deref(), Some(code));
        assert_eq!(field.pick(code, &[true]), Some(0));
        assert_eq!(frame(&ctx, &mut field, Vec::new()), None);
    }
    // Enter alone: the last code again.
    assert_eq!(frame(&ctx, &mut field, vec![key(Key::Enter)]).as_deref(), Some("W13"));
}

#[test]
fn the_hits_of_a_code_are_gone_through_from_the_first_that_needs_work() {
    let mut field = CodeField::default();
    let hits = [false, true, true];
    assert_eq!([field.pick("-K1", &hits), field.pick("-K1", &hits), field.pick("-K1", &hits), field.pick("-K1", &hits)], [Some(1), Some(2), Some(0), Some(1)]);
    assert_eq!(field.pick("-K2", &[false, false]), Some(0));
    assert_eq!(field.pick("-K3", &[]), None);
    assert_eq!(field.pick("-K3", &[]), None);
    assert_eq!(field.pick("-K1", &hits), Some(1));
}
