use super::*;
use openecraft_core::panel::{Enclosure, ItemKind, MountingPlane, PanelItem};

fn texts(ctx: &egui::Context, ui: &mut PanelUi, prj: &mut Project, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 600.0))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |x| ui.similar_section(x, prj, 0));
    out.textures_delta.clear();
    out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.pos + egui::vec2(4.0, 4.0))) } else { None }).collect()
}

fn click(ctx: &egui::Context, ui: &mut PanelUi, prj: &mut Project, text: &str) {
    let pos = texts(ctx, ui, prj, Vec::new()).into_iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("no {text}")).1;
    texts(ctx, ui, prj, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        texts(ctx, ui, prj, vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    texts(ctx, ui, prj, Vec::new());
}

#[test]
fn a_similar_cabinet_is_found_and_taken_over_from() {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut prj = Project { next_id: 100, ..Default::default() };
    let item = |id: u64, x: f32| PanelItem { id, kind: ItemKind::Accessory, x, y: 100.0, w: 60.0, h: 80.0, d: 70.0, ..Default::default() };
    let mut template = Enclosure { id: 8, name: "+C2".into(), items: vec![item(3, 100.0)], ..Default::default() };
    template.planes.push(MountingPlane { id: 4, name: "Upper".into(), w: 100.0, h: 100.0, ..Default::default() });
    prj.layout.enclosures = vec![Enclosure { id: 9, name: "+C1".into(), items: vec![item(1, 100.0), item(2, 300.0)], ..Default::default() }, template].into();
    let before = prj.clone();
    let mut ui = PanelUi::default();
    click(&ctx, &mut ui, &mut prj, "Similar enclosures");
    click(&ctx, &mut ui, &mut prj, "Find similar enclosures");
    assert_eq!((&prj, ui.templates.found.len()), (&before, 1), "looking writes nothing");
    click(&ctx, &mut ui, &mut prj, "Take over");
    assert_eq!(prj.layout.enclosures[0].planes[0].name, "Upper");
    // The item without a counterpart is listed and selected by a click.
    let reason = ui.templates.open[0].reason.clone();
    click(&ctx, &mut ui, &mut prj, &reason);
    assert_eq!(ui.selection, [2].into());
    prj.layout.enclosures[0].items.retain(|i| i.id != 2);
    assert!(texts(&ctx, &mut ui, &mut prj, Vec::new()).iter().all(|t| t.0 != reason));
    // A template deleted since is said to be gone.
    prj.layout.enclosures[1].id = 77;
    click(&ctx, &mut ui, &mut prj, "Take over");
    assert!(ui.templates.found.is_empty());
}
