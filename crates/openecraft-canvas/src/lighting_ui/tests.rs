use super::*;
use egui::{pos2, Event, Modifiers, RawInput};
use openecraft_core::installation;

const LAMP: &str = "GEN.LAMP-CEILING-LED";
const WALL_LAMP: &str = "GEN.LAMP-WALL-LED";
const SCREEN: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1000.0, 700.0) };

/// A project with the room +R1 of 4 × 3 m on no level and a ceiling light in its middle.
fn project() -> (Project, usize, u64) {
    let mut prj = Project::default();
    let room = panel::new_room(&mut prj, "+R1", 4000.0, 3000.0, 2800.0);
    prj.layout.enclosures.push(room);
    let ri = prj.layout.enclosures.len() - 1;
    let q = plant(&panel::site_poses(&prj)[ri], [2000.0, 1500.0]);
    let item = installation::place(&mut prj, ri, LAMP, q).unwrap();
    (prj, ri, item)
}

/// One frame of the view with the result of every room.
fn frame(ui: &mut LightingUi, ctx: &egui::Context, prj: &Project, events: Vec<Event>) -> Option<Action> {
    let results: Vec<(usize, lighting::Calculation)> = plan::rooms_of(prj, ui.level).into_iter().filter_map(|ri| Some((ri, lighting::calculate(prj, ri)?))).collect();
    let maps: Vec<RoomMap> = results.iter().map(|(ri, c)| RoomMap { room: *ri, result: c, current: true }).collect();
    let mut action = None;
    let mut out = ctx.run_ui(RawInput { screen_rect: Some(SCREEN), events, ..Default::default() }, |root| {
        action = ui.show(root, prj, &maps);
    });
    out.textures_delta.clear();
    action
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() }
}

fn click(ui: &mut LightingUi, ctx: &egui::Context, prj: &Project, at: Pos2) {
    frame(ui, ctx, prj, vec![Event::PointerMoved(at)]);
    frame(ui, ctx, prj, vec![button(at, true)]);
    frame(ui, ctx, prj, vec![button(at, false)]);
    frame(ui, ctx, prj, vec![]);
}

/// Drags from `a` to `b`; what the view asked for on the way.
fn drag(ui: &mut LightingUi, ctx: &egui::Context, prj: &Project, a: Pos2, b: Pos2) -> Vec<Action> {
    let mut asked = Vec::new();
    asked.extend(frame(ui, ctx, prj, vec![Event::PointerMoved(a)]));
    asked.extend(frame(ui, ctx, prj, vec![button(a, true)]));
    for i in 1..=5 {
        asked.extend(frame(ui, ctx, prj, vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))]));
    }
    asked.extend(frame(ui, ctx, prj, vec![button(b, false)]));
    asked.extend(frame(ui, ctx, prj, vec![]));
    asked
}

/// Where point `q` of the floor plan of room `ri` (mm) is on the screen.
fn screen(ui: &LightingUi, prj: &Project, ri: usize, q: [f32; 2]) -> Pos2 {
    let (lo, _) = plan::extent(prj, &plan::rooms_of(prj, ui.level)).unwrap();
    ui.on_screen(SCREEN, Map::new(lo, p(0.0, 0.0), SCALE).at(plant(&panel::site_poses(prj)[ri], q)))
}

#[test]
fn the_level_is_shown_whole() {
    let (prj, ri, _) = project();
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    assert_eq!(frame(&mut ui, &ctx, &prj, vec![]), None);
    assert!(!ui.fit_pending);
    // The corners of the room lie inside the view, the room fills most of one side.
    let (a, b) = (screen(&ui, &prj, ri, [0.0, 0.0]), screen(&ui, &prj, ri, [4000.0, 3000.0]));
    let area = SCREEN;
    assert!(area.contains(a) && area.contains(b), "{a:?} {b:?} {area:?}");
    assert!((b.x - a.x) > area.width() * 0.6 || (b.y - a.y) > area.height() * 0.6);
    // The legend in the lower right corner covers nothing of it.
    assert!(b.x < area.max.x - plan::legend_size(LEGEND_ROW).0 - 10.0, "{b:?}");
    // A project without rooms: nothing to show, nothing asked for.
    let mut empty = LightingUi::default();
    assert_eq!(frame(&mut empty, &ctx, &Project::default(), vec![]), None);
    assert!(empty.fit_pending);
}

#[test]
fn a_click_picks_the_luminaire_the_room_or_nothing() {
    let (prj, ri, item) = project();
    let id = prj.layout.enclosures[ri].id;
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    frame(&mut ui, &ctx, &prj, vec![]);
    let at = screen(&ui, &prj, ri, [2000.0, 1500.0]);
    click(&mut ui, &ctx, &prj, at);
    assert_eq!(ui.picked, Some(Picked::Luminaire(id, item)));
    let at = screen(&ui, &prj, ri, [500.0, 500.0]);
    click(&mut ui, &ctx, &prj, at);
    assert_eq!(ui.picked, Some(Picked::Room(id)));
    let at = screen(&ui, &prj, ri, [4200.0, 1500.0]);
    click(&mut ui, &ctx, &prj, at);
    assert_eq!(ui.picked, None);
}

#[test]
fn the_pointer_reads_the_illuminance() {
    let (prj, ri, _) = project();
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    frame(&mut ui, &ctx, &prj, vec![]);
    let at = screen(&ui, &prj, ri, [2000.0, 1500.0]);
    frame(&mut ui, &ctx, &prj, vec![Event::PointerMoved(at)]);
    frame(&mut ui, &ctx, &prj, vec![]);
    let c = lighting::calculate(&prj, ri).unwrap();
    let lux = isolines::value_at(&c, [2.0, 1.5]).unwrap();
    assert_eq!(ui.status, format!("+R1: {lux:.0} lx"));
    // Outside the rooms there is nothing to read.
    let outside = screen(&ui, &prj, ri, [4200.0, 1500.0]);
    frame(&mut ui, &ctx, &prj, vec![Event::PointerMoved(outside)]);
    frame(&mut ui, &ctx, &prj, vec![]);
    assert_eq!(ui.status, "");
}

#[test]
fn a_luminaire_on_the_ceiling_is_dragged_to_its_new_place() {
    let (prj, ri, item) = project();
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    frame(&mut ui, &ctx, &prj, vec![]);
    // Pressed a little beside its middle: it keeps that distance to the pointer.
    let from = screen(&ui, &prj, ri, [2000.0, 1500.0]) + vec2(3.0, 2.0);
    let to = screen(&ui, &prj, ri, [1000.0, 2000.0]) + vec2(3.0, 2.0);
    let asked = drag(&mut ui, &ctx, &prj, from, to);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let Action::Move { item: moved, x, z } = asked[0];
    assert_eq!(moved, item);
    assert!((x - 1000.0).abs() < 1.0 && (z - 2000.0).abs() < 1.0, "{x} {z}");
    assert_eq!(ui.picked, Some(Picked::Luminaire(prj.layout.enclosures[ri].id, item)));
    assert!(!ui.dragging());
    // A drag that begins on the floor moves nothing.
    let (from, to) = (screen(&ui, &prj, ri, [500.0, 500.0]), screen(&ui, &prj, ri, [900.0, 900.0]));
    let asked = drag(&mut ui, &ctx, &prj, from, to);
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn a_luminaire_on_a_wall_is_picked_but_not_dragged() {
    let (mut prj, ri, _) = project();
    let q = plant(&panel::site_poses(&prj)[ri], [2000.0, 0.0]);
    let wall = installation::place(&mut prj, ri, WALL_LAMP, q).unwrap();
    let at = lighting::luminaires(&prj, ri).iter().find(|l| l.item == wall).map(|l| l.at).unwrap();
    assert!(lighting::luminaires(&prj, ri).iter().any(|l| l.item == wall && l.suspension.is_none()));
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    frame(&mut ui, &ctx, &prj, vec![]);
    let (from, to) = (screen(&ui, &prj, ri, at), screen(&ui, &prj, ri, [1000.0, 1000.0]));
    let asked = drag(&mut ui, &ctx, &prj, from, to);
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(ui.picked, Some(Picked::Luminaire(prj.layout.enclosures[ri].id, wall)));
}

#[test]
fn the_view_follows_the_levels_and_what_is_left() {
    let (mut prj, ri, item) = project();
    let id = prj.layout.enclosures[ri].id;
    let mut ui = LightingUi { level: 77, picked: Some(Picked::Luminaire(id, item)), fit_pending: false, ..Default::default() };
    // No such level: the first one with rooms, and nothing of the other picked.
    ui.settle(&prj);
    assert_eq!((ui.level, ui.picked, ui.fit_pending), (0, None, true));
    ui.picked = Some(Picked::Luminaire(id, item));
    ui.settle(&prj);
    assert_eq!(ui.picked, Some(Picked::Luminaire(id, item)));
    // The luminaire is deleted: no longer picked.
    prj.layout.enclosures[ri].items.retain(|i| i.id != item);
    ui.settle(&prj);
    assert_eq!(ui.picked, None);
    // A room on a level of a building is shown with its level.
    panel::buildings::add_building(&mut prj, "B1").unwrap();
    let level = prj.layout.buildings[0].levels[0].id;
    prj.layout.enclosures[ri].level = level;
    assert_eq!(level_of(&prj, ri), level);
    ui.fit_pending = false;
    ui.show_room(&prj, ri);
    assert_eq!((ui.level, ui.picked, ui.fit_pending), (level, Some(Picked::Room(id)), true));
}
