use super::*;
use openecraft_core::panel::{Enclosure, PanelItem};

fn texts(ctx: &egui::Context, ui: &mut PanelUi, prj: &mut Project, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 600.0))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |x| ui.item_surfaces_section(x, prj, 0, 1));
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
fn a_side_clicked_carries_items_and_is_shown_until_it_is_removed() {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut prj = Project { next_id: 100, ..Default::default() };
    let item = PanelItem { id: 1, kind: ItemKind::Accessory, x: 100.0, y: 100.0, w: 60.0, h: 80.0, d: 70.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+C1".into(), items: vec![item], ..Default::default() });
    let before = prj.clone();
    let mut ui = PanelUi::default();
    click(&ctx, &mut ui, &mut prj, "Mount on its sides");
    assert_eq!(prj, before, "drawing writes nothing");
    click(&ctx, &mut ui, &mut prj, "Left");
    let face = item_surfaces::of(&prj.layout.enclosures[0], 1, Side::Left).unwrap();
    assert_eq!(ui.face, face);
    // Shown again, not made twice.
    ui.face = Face::Plate;
    click(&ctx, &mut ui, &mut prj, "Left");
    assert_eq!((ui.face, prj.layout.enclosures[0].item_surfaces.len()), (face, 1));
    prj.layout.enclosures[0].items.push(PanelItem { id: 2, kind: ItemKind::Accessory, face, w: 10.0, h: 10.0, d: 10.0, ..Default::default() });
    click(&ctx, &mut ui, &mut prj, "Remove");
    assert_eq!((ui.face, prj.layout.enclosures[0].items.len(), prj.layout.enclosures[0].item_surfaces.len()), (Face::Plate, 1, 0));
}
