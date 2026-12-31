use super::*;
use openecraft_core::panel::{Enclosure, ItemKind};

/// A cabinet with an accessory further right on its plate than a side of it is deep.
fn cabinet() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let item = PanelItem { id: 1, kind: ItemKind::Accessory, x: 400.0, y: 100.0, w: 60.0, h: 40.0, d: 20.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+C1".into(), width: 600.0, height: 800.0, depth: 300.0, items: vec![item], ..Default::default() });
    prj
}

/// The texts of the section and of the list under it with their places, after `events`.
fn texts(ctx: &egui::Context, ui: &mut PanelUi, prj: &mut Project, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 600.0))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |x| {
        ui.surfaces_section(x, prj, 0);
        ui.misfits_list(x, prj, 0);
    });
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
fn an_exchange_shows_the_other_surface_and_lists_what_does_not_fit_until_it_is_put_right() {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let (mut ui, mut prj) = (PanelUi::default(), cabinet());
    let before = prj.clone();
    click(&ctx, &mut ui, &mut prj, "Mounting surfaces");
    assert_eq!(prj, before);
    ui.exchange.with = Some(Face::Left);
    click(&ctx, &mut ui, &mut prj, "Exchange");
    assert_eq!((ui.face, prj.layout.enclosures[0].items[0].face), (Face::Left, Face::Left));
    let warned = |ui: &mut PanelUi, prj: &mut Project| texts(&ctx, ui, prj, Vec::new()).iter().any(|t| t.0 == "Does not fit after the exchange:");
    assert!(warned(&mut ui, &mut prj));
    // A click on a reason selects the item.
    let reason = ui.exchange.done.as_ref().unwrap().misfits[0].reason.clone();
    click(&ctx, &mut ui, &mut prj, &reason);
    assert_eq!(ui.selection, [1].into());
    // The list is read again once the item was moved.
    prj.layout.enclosures[0].items[0].x = 100.0;
    assert!(!warned(&mut ui, &mut prj));
    // The other surface is the one it came from: moved over it is back.
    click(&ctx, &mut ui, &mut prj, "Move over");
    assert_eq!((ui.face, prj.layout.enclosures[0].items[0].face), (Face::Plate, Face::Plate));
    ui.exchange_surface(&mut prj, 0, Face::Plate, true);
    assert!(!ui.status.is_empty() && prj.layout.enclosures[0].items[0].face == Face::Plate);
}
