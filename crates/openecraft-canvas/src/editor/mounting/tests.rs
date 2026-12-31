use super::*;
use crate::editor::tests::{button, drag, frame, frame_with, key, SCREEN};
use openecraft_core::panel::{Face, ItemKind};

/// The demo with its mounting layout page, a device on a rail there and the rail.
fn demo() -> (Project, usize, usize, u64, u64) {
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let ei = mounting_page::views(&prj, page).unwrap().0;
    let e = &prj.layout.enclosures[ei];
    let on_rail = |r: &PanelItem| e.items.iter().find(|i| i.kind == ItemKind::Device && i.face == Face::Plate && i.seated_on(r)).map(|i| i.id);
    let (rail, device) = e.items.iter().filter(|i| i.kind == ItemKind::Rail).find_map(|r| Some((r.id, on_rail(r)?))).unwrap();
    (prj, page, ei, device, rail)
}

fn on_page(prj: &Project, page: usize, q: P) -> P {
    mounting_page::views(prj, page).unwrap().1.iter().find(|v| v.face == Face::Plate).unwrap().at(q)
}

fn ready(prj: &mut Project, page: usize) -> (egui::Context, Editor) {
    let (ctx, mut ed) = (egui::Context::default(), Editor { keys_active: true, ..Default::default() });
    frame(&mut ed, &ctx, prj, page, vec![]);
    frame(&mut ed, &ctx, prj, page, vec![]);
    (ctx, ed)
}

fn click(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, at: P) -> CanvasOutput {
    let s = ed.w2s(SCREEN, at);
    frame(ed, ctx, prj, page, vec![egui::Event::PointerMoved(s)]);
    frame(ed, ctx, prj, page, vec![button(s, true)]);
    frame(ed, ctx, prj, page, vec![button(s, false)])
}

#[test]
fn a_device_dragged_on_the_page_moves_in_the_enclosure() {
    let (mut prj, page, ei, device, rail) = demo();
    let (ctx, mut ed) = ready(&mut prj, page);
    let before = prj.layout.enclosures[ei].item(device).unwrap().clone();
    let box_before = panel::item_box(&prj.layout.enclosures[ei], &before);
    let at = before.center();
    // Along its rail towards its middle, a little off its line: it stays on the rail.
    let r = prj.layout.enclosures[ei].item(rail).unwrap().clone();
    let dx = if at.x < r.center().x { 60.0 } else { -60.0 };
    assert!(r.spans(at.x + dx + panel::SNAP) && r.spans(at.x + dx - panel::SNAP), "the rail ends there: {r:?}");
    let (a, b) = (on_page(&prj, page, at), on_page(&prj, page, at + p(dx, 8.0)));
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    let e = &prj.layout.enclosures[ei];
    let now = e.item(device).unwrap();
    assert!((now.x - before.x - dx).abs() <= panel::SNAP, "{} {}", before.x, now.x);
    assert_eq!(now.y, before.y);
    assert!(now.seated_on(e.item(rail).unwrap()));
    // The 3D view shows the same item.
    let moved = panel::item_box(e, now).0[0] - box_before.0[0];
    assert!((moved - (now.x - before.x)).abs() < 0.01);
    assert!(ed.selection.is_empty() && prj.pages[page].symbols.is_empty());
    assert_eq!(ed.mounted_selection(&prj, page), BTreeSet::from([device]));
}

#[test]
fn a_rail_dragged_on_the_page_takes_its_devices_along() {
    let (mut prj, page, ei, device, rail) = demo();
    let (ctx, mut ed) = ready(&mut prj, page);
    let e = &prj.layout.enclosures[ei];
    let r = e.item(rail).unwrap().clone();
    let at = |prj: &Project, id| prj.layout.enclosures[ei].item(id).map(|i| p(i.x, i.y)).unwrap();
    let (device_at, rail_at) = (at(&prj, device), at(&prj, rail));
    // Grabbed where no device covers it.
    let free = (0..200).map(|i| p(r.x + 1.0 + r.w * i as f32 / 200.0, r.center().y)).find(|q| crate::panel_ui::item_at(e, Face::Plate, false, *q, 0.0) == Some(rail)).unwrap();
    // Further than the pointer may move in a click.
    let (a, b) = (on_page(&prj, page, free), on_page(&prj, page, free + p(0.0, 60.0)));
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    let d = at(&prj, rail) - rail_at;
    assert!((d.y - 60.0).abs() <= panel::SNAP && d.x.abs() <= panel::SNAP, "{d:?}");
    assert!((at(&prj, device) - device_at).dist(d) < 0.01);
}

#[test]
fn a_click_picks_an_item_and_the_keys_change_it() {
    let (mut prj, page, ei, device, _) = demo();
    let (ctx, mut ed) = ready(&mut prj, page);
    let it = prj.layout.enclosures[ei].item(device).unwrap().clone();
    let q = on_page(&prj, page, it.center());
    let out = click(&mut ed, &ctx, &mut prj, page, q);
    assert_eq!(out.layout_items, Some(LayoutItems { enclosure: ei, ids: BTreeSet::from([device]), open: false }));
    assert_eq!(ed.mounting.marks.len(), 1);
    // An arrow key: a step of the grid of the panel layout, not the keyboard cursor.
    frame(&mut ed, &ctx, &mut prj, page, vec![key(Key::ArrowLeft)]);
    assert_eq!(prj.layout.enclosures[ei].item(device).unwrap().x, it.x - panel::SNAP);
    assert!(ed.key_cursor.at.is_none());
    frame(&mut ed, &ctx, &mut prj, page, vec![key(Key::Delete)]);
    assert!(prj.layout.enclosures[ei].item(device).is_none());
    assert!(openecraft_core::panel::devices_to_place(&prj).iter().any(|d| d.tag == it.tag));
    assert!(ed.mounted_selection(&prj, page).is_empty());
}

#[test]
fn a_locked_page_and_a_viewer_change_nothing() {
    for viewer in [false, true] {
        let (mut prj, page, ei, device, _) = demo();
        prj.pages[page].locked = !viewer;
        let (ctx, mut ed) = ready(&mut prj, page);
        ed.read_only = viewer;
        let before = prj.layout.enclosures[ei].items.clone();
        let at = prj.layout.enclosures[ei].item(device).unwrap().center();
        let (a, b) = (on_page(&prj, page, at), on_page(&prj, page, at + p(-60.0, 0.0)));
        drag(&mut ed, &ctx, &mut prj, page, a, b);
        frame(&mut ed, &ctx, &mut prj, page, vec![key(Key::Delete)]);
        assert_eq!(prj.layout.enclosures[ei].items, before);
        assert!(ed.mounted_selection(&prj, page).is_empty());
    }
}

/// Roadmap F07.5: Ctrl + click on a reference of the legend opens the page of the main function.
#[test]
fn ctrl_click_on_a_reference_of_the_legend_leads_to_the_main_function() {
    let (mut prj, page, ..) = demo();
    prj.xref.panel_mains = true;
    let (ctx, mut ed) = ready(&mut prj, page);
    let idx = Index::build(&prj);
    let targets = mounting_page::reference_targets(&prj, &idx, page);
    assert!(targets.len() > 5);
    for (r, to, id) in &targets {
        assert_eq!(ed.link_at(&prj, &idx, page, r.center()), Some((*to, *id)));
        assert!(prj.pages[*to].symbols.iter().any(|s| s.id == *id));
    }
    let (r, to, id) = targets[0];
    let s = ed.w2s(SCREEN, r.center());
    let ctrl = egui::Modifiers::COMMAND | egui::Modifiers::CTRL;
    let press = |pressed| egui::Event::PointerButton { pos: s, button: PointerButton::Primary, pressed, modifiers: ctrl };
    frame_with(&mut ed, &ctx, &mut prj, page, vec![egui::Event::PointerMoved(s)], ctrl);
    frame_with(&mut ed, &ctx, &mut prj, page, vec![press(true)], ctrl);
    let out = frame_with(&mut ed, &ctx, &mut prj, page, vec![press(false)], ctrl);
    assert_eq!(out.goto, Some((to, id)));
}
