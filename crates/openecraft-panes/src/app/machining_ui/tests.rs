use super::*;
use egui::{pos2, Context, Event, PointerButton, Pos2, RawInput, Rect, Shape};

/// One frame of the table, 0.2 s after the last: the texts drawn, with their middles.
fn frame(ctx: &Context, rows: &[SheetRow], events: Vec<Event>, out: &mut MachiningOut) -> Vec<(String, Pos2)> {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 500.0))), events, time: Some(ctx.input(|i| i.time) + 0.2), ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| sheets_table(ui, rows, &[], out, &mut Vec::new()));
    full.textures_delta.clear();
    full.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None }).collect()
}

fn click(ctx: &Context, rows: &[SheetRow], pos: Pos2, button: PointerButton, out: &mut MachiningOut) -> Vec<(String, Pos2)> {
    let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
    for events in [vec![Event::PointerMoved(pos)], vec![event(true)], vec![event(false)], Vec::new()] {
        frame(ctx, rows, events, out);
    }
    frame(ctx, rows, Vec::new(), out)
}

/// The two programs of a face have entries of their own in the menu of its row, and each saves its file.
#[test]
fn the_menu_of_a_face_tells_its_program_from_the_rework_program() {
    let file = |name: &str| Some((name.to_string(), format!("({name})")));
    let row = SheetRow { title: "Door".into(), face: None, machine: "m".into(), operations: 3, time: 60.0, problems: Vec::new(), assumed: Vec::new(), left_out: Vec::new(), other_size: Vec::new(), tabs: 4, program: file("door.nc"), rework: file("door_rework.nc") };
    let rows = [row];
    for (entry, name) in [(tr("Save this program"), "door.nc"), (tr("Save the program that mills the holding tabs away once the pieces are broken out"), "door_rework.nc")] {
        let (ctx, mut out) = (Context::default(), MachiningOut::default());
        frame(&ctx, &rows, Vec::new(), &mut out);
        let texts = frame(&ctx, &rows, Vec::new(), &mut out);
        let door = texts.iter().find(|t| t.0 == "Door").expect("the row").1;
        let menu = click(&ctx, &rows, pos2(door.x, door.y), PointerButton::Secondary, &mut out);
        let found: Vec<_> = menu.iter().filter(|t| t.0 == entry).collect();
        assert_eq!(found.len(), 1, "{entry}: {menu:?}");
        click(&ctx, &rows, found[0].1, PointerButton::Primary, &mut out);
        assert_eq!(out.save, Some((name.to_string(), "nc".to_string(), format!("({name})").into_bytes())));
    }
}
