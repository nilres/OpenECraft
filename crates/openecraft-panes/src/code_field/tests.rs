use super::*;
use egui::Event;

/// A frame of the field in `ctx` with `events`, a button drawn after it.
fn frame(ctx: &egui::Context, field: &mut CodeField<u8>, events: Vec<Event>) -> Option<String> {
    let mut out = None;
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 200.))), events, ..Default::default() };
    ctx.run_ui(input, |ui| {
        out = field.ui(ui, "");
        _ = ui.button("next");
    })
    .drop_without_applying_deltas();
    out
}

fn key(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

/// The field after a click into it.
fn clicked() -> (egui::Context, CodeField<u8>) {
    let (ctx, mut field) = (egui::Context::default(), CodeField::default());
    frame(&ctx, &mut field, Vec::new());
    let click = |pressed| Event::PointerButton { pos: egui::pos2(100., 20.), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, &mut field, vec![Event::PointerMoved(egui::pos2(100., 20.)), click(true)]);
    frame(&ctx, &mut field, vec![click(false)]);
    (ctx, field)
}

#[test]
fn a_scanned_code_is_given_once_and_the_field_takes_the_next_one() {
    let (ctx, mut field) = clicked();
    // A tab hands the keyboard to the button, and the field takes it back.
    for (code, end) in [("W12", Key::Enter), ("-K1:A1", Key::Tab), ("W 13", Key::Tab), ("W14", Key::Enter)] {
        assert_eq!(frame(&ctx, &mut field, vec![Event::Text(code.into())]), None);
        assert_eq!(frame(&ctx, &mut field, vec![key(end)]).as_deref(), Some(code));
        assert_eq!(field.pick(code, &[(1, 0)]), Some(0));
    }
    assert_eq!(frame(&ctx, &mut field, Vec::new()), None);
    // Enter alone: the last code again.
    assert_eq!(frame(&ctx, &mut field, vec![key(Key::Enter)]).as_deref(), Some("W14"));
}

#[test]
fn a_code_and_its_end_in_one_frame_are_one_code() {
    let (ctx, mut field) = clicked();
    for (code, end) in [("W12", Key::Enter), ("-K1:A1", Key::Tab), ("W13", Key::Enter)] {
        let typed = code.chars().map(|c| Event::Text(c.into())).chain([key(end)]).collect();
        assert_eq!(frame(&ctx, &mut field, typed).as_deref(), Some(code));
    }
}

#[test]
fn a_tab_in_the_empty_field_goes_on_to_the_next_widget() {
    let (ctx, mut field) = clicked();
    field.pick("W1", &[(1, 0)]);
    assert_eq!(frame(&ctx, &mut field, vec![key(Key::Tab)]), None);
    assert_eq!(frame(&ctx, &mut field, vec![Event::Text("W2".into())]), None);
    assert_eq!(frame(&ctx, &mut field, vec![key(Key::Enter)]), None);
}

#[test]
fn the_field_is_ready_again_after_a_click_elsewhere_once_codes_are_scanned() {
    let (ctx, mut field) = clicked();
    let away = || ctx.memory_mut(|m| m.stop_text_input());
    let scan = |field: &mut CodeField<u8>| frame(&ctx, field, vec![Event::Text("W1".into())]).or_else(|| frame(&ctx, field, vec![key(Key::Enter)]));
    away();
    field.take_keyboard();
    frame(&ctx, &mut field, Vec::new());
    assert_eq!(scan(&mut field), None, "nothing was scanned yet");
    field.pick("W0", &[(1, 0)]);
    away();
    field.take_keyboard();
    frame(&ctx, &mut field, Vec::new());
    assert_eq!(scan(&mut field).as_deref(), Some("W1"));
}

#[test]
fn the_hits_of_a_code_are_gone_through_from_the_first_of_the_least_rank() {
    let mut field = CodeField::default();
    let hits = [('a', 1), ('b', 0), ('c', 0)];
    assert_eq!([(); 4].map(|()| field.pick("-K1", &hits)), [Some(1), Some(2), Some(0), Some(1)]);
    // The list changed meanwhile: on from the one shown.
    assert_eq!(field.pick("-K1", &[('x', 0), ('a', 1), ('b', 0), ('c', 0)]), Some(3));
    assert_eq!(field.pick("-K2", &[('a', 1), ('b', 1)]), Some(0));
    assert_eq!(field.pick::<u8>("-K3", &[]), None);
    assert_eq!(field.pick::<u8>("-K3", &[]), None);
    assert_eq!(field.pick("-K1", &hits), Some(1));
}
