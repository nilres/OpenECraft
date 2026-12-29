use super::*;
use openecraft_core::model::Project;

fn project(names: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.layout.enclosures.clear();
    for name in names {
        let e = openecraft_core::panel::new_enclosure(&mut prj, "", name);
        prj.layout.enclosures.push(e);
    }
    prj
}

#[test]
fn enclosures_are_switched_on_and_off_in_the_order_of_the_project() {
    let prj = project(&["+CAB1", "+CAB2", "+CAB3", "+CAB2"]);
    assert_eq!(toggled(&prj, &[], 2, true), "+CAB3");
    assert_eq!(toggled(&prj, &[2], 0, true), "+CAB1, +CAB3");
    assert_eq!(toggled(&prj, &[0], 3, true), "+CAB1, +CAB2", "both of one name, named once");
    assert_eq!(toggled(&prj, &[0, 1, 3], 1, false), "+CAB1");
    assert_eq!(toggled(&prj, &[0], 0, false), "", "none chosen: all of them");
}

/// The middles of the texts `text` drawn in `shape`.
fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
        _ => {}
    }
}

fn click(ctx: &egui::Context, prj: &Project, names: &mut String, text: &str) {
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 400.))), events, ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| enclosures_combo(ui, prj, names));
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        full.textures_delta.clear();
        at
    };
    for _ in 0..2 {
        frame(Vec::new());
    }
    let pos = *frame(Vec::new()).last().unwrap_or_else(|| panic!("{text} is shown"));
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(vec![egui::Event::PointerMoved(pos), button(true)]);
    frame(vec![button(false)]);
}

#[test]
fn the_list_of_enclosures_stays_open_for_several() {
    let prj = project(&["+CAB1", "+CAB2", "+CAB3"]);
    let ctx = egui::Context::default();
    let mut names = String::new();
    click(&ctx, &prj, &mut names, tr("All enclosures"));
    click(&ctx, &prj, &mut names, "+CAB3");
    assert_eq!(names, "+CAB3");
    click(&ctx, &prj, &mut names, "+CAB1");
    assert_eq!(names, "+CAB1, +CAB3");
    click(&ctx, &prj, &mut names, tr("All enclosures"));
    assert_eq!(names, "");
}
