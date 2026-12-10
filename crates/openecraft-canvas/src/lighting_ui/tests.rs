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
    drawn(ui, ctx, prj, events).0
}

/// One frame: what the view asked for and what it drew.
fn drawn(ui: &mut LightingUi, ctx: &egui::Context, prj: &Project, events: Vec<Event>) -> (Option<Action>, Vec<egui::Shape>) {
    let rooms = (0..prj.layout.enclosures.len()).filter(|&ri| prj.layout.enclosures[ri].is_room());
    let results: Vec<(usize, lighting::Calculation)> = rooms.filter_map(|ri| Some((ri, lighting::calculate(prj, ri)?))).collect();
    let maps: Vec<RoomMap> = results.iter().map(|(ri, c)| RoomMap { room: *ri, result: c, current: true }).collect();
    let mut action = None;
    let mut out = ctx.run_ui(RawInput { screen_rect: Some(SCREEN), events, ..Default::default() }, |root| {
        action = ui.show(root, prj, &maps);
    });
    out.textures_delta.clear();
    (action, out.shapes.into_iter().map(|s| s.shape).collect())
}

/// The project with a second room, +R2 of 5 × 3 m with a ceiling light, on a level of a building.
fn two_levels() -> (Project, usize, usize, u64) {
    let (mut prj, first, _) = project();
    panel::buildings::add_building(&mut prj, "B1").unwrap();
    let level = prj.layout.buildings[0].levels[0].id;
    let room = panel::new_room(&mut prj, "+R2", 5000.0, 3000.0, 2800.0);
    prj.layout.enclosures.push(room);
    let second = prj.layout.enclosures.len() - 1;
    prj.layout.enclosures[second].level = level;
    let q = plant(&panel::site_poses(&prj)[second], [2500.0, 1500.0]);
    let item = installation::place(&mut prj, second, LAMP, q).unwrap();
    (prj, first, second, item)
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
    let sheets = ui.sheets(prj);
    let sheet = sheets.iter().find(|s| s.rooms.contains(&ri)).unwrap();
    ui.on_screen(SCREEN, sheet.map.at(plant(&panel::site_poses(prj)[ri], q)))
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

#[test]
fn all_levels_lie_beside_each_other() {
    let (prj, first, second, item) = two_levels();
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    frame(&mut ui, &ctx, &prj, vec![]);
    // A level alone: the room of the other one is not shown.
    assert_eq!(ui.sheets(&prj).iter().map(|s| s.rooms.clone()).collect::<Vec<_>>(), vec![vec![first]]);
    assert_eq!(ui.rooms(&prj), vec![first]);
    ui.set_all();
    assert!(ui.all && ui.fit_pending);
    assert_eq!({ let mut rooms = ui.rooms(&prj); rooms.sort_unstable(); rooms }, vec![first, second]);
    frame(&mut ui, &ctx, &prj, vec![]);
    let sheets = ui.sheets(&prj);
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), plan::levels(&prj).into_iter().map(|l| l.1).collect::<Vec<_>>());
    // Both rooms lie in the view, the one of the second level to the right of the first.
    let (left, right) = if sheets[0].rooms.contains(&first) { (first, second) } else { (second, first) };
    let size = |ri: usize| [prj.layout.enclosures[ri].width, prj.layout.enclosures[ri].depth];
    let corners = |ri: usize| (screen(&ui, &prj, ri, [0.0, 0.0]), screen(&ui, &prj, ri, size(ri)));
    let ((a0, a1), (b0, b1)) = (corners(left), corners(right));
    assert!([a0, a1, b0, b1].iter().all(|q| SCREEN.contains(*q)), "{a0:?} {a1:?} {b0:?} {b1:?}");
    assert!(a0.x.max(a1.x) + BETWEEN * ui.zoom * 0.9 < b0.x.min(b1.x), "{a0:?} {a1:?} {b0:?} {b1:?}");
    // The room of the second level is picked, read and worked in as the first.
    let id = prj.layout.enclosures[second].id;
    let at = screen(&ui, &prj, second, [600.0, 600.0]);
    click(&mut ui, &ctx, &prj, at);
    assert_eq!(ui.picked, Some(Picked::Room(id)));
    let c = lighting::calculate(&prj, second).unwrap();
    assert_eq!(ui.status, format!("+R2: {:.0} lx", isolines::value_at(&c, [0.6, 0.6]).unwrap()));
    let (from, to) = (screen(&ui, &prj, second, [2500.0, 1500.0]), screen(&ui, &prj, second, [1500.0, 1000.0]));
    let asked = drag(&mut ui, &ctx, &prj, from, to);
    assert_eq!(asked.len(), 1, "{asked:?}");
    let Action::Move { item: moved, x, z } = asked[0];
    assert!(moved == item && (x - 1500.0).abs() < 1.0 && (z - 1000.0).abs() < 1.0, "{moved} {x} {z}");
    // Showing a room keeps all levels; choosing a level shows it alone again.
    ui.show_room(&prj, first);
    assert!(ui.all && ui.picked == Some(Picked::Room(prj.layout.enclosures[first].id)));
    ui.set_level(level_of(&prj, second));
    assert!(!ui.all && ui.picked.is_none());
    frame(&mut ui, &ctx, &prj, vec![]);
    assert_eq!(ui.sheets(&prj).iter().map(|s| s.rooms.clone()).collect::<Vec<_>>(), vec![vec![second]]);
}

#[test]
fn in_3d_the_surfaces_show_their_light() {
    let (prj, ri, item) = project();
    let id = prj.layout.enclosures[ri].id;
    let ctx = egui::Context::default();
    let mut ui = LightingUi::default();
    ui.set_space(true);
    assert_eq!(frame(&mut ui, &ctx, &prj, vec![]), None);
    assert!(!ui.fit_pending);
    let c = lighting::calculate(&prj, ri).unwrap();
    let lit = ui.lit.as_ref().unwrap();
    assert_eq!((lit.faces.len(), lit.of.len()), (c.patches.len(), c.patches.len()));
    let key = lit.key;
    let seen = ui.camera.seen(SCREEN).unwrap();
    let pose = panel::site_poses(&prj)[ri];
    // The pointer on the floor reads the light of the piece under it.
    let at = seen.at(pose.apply([1000.0, 0.0, 1000.0])).unwrap();
    frame(&mut ui, &ctx, &prj, vec![Event::PointerMoved(at)]);
    frame(&mut ui, &ctx, &prj, vec![]);
    let inside = |patch: &lighting::result::Lit, k: usize| patch.corners.iter().any(|q| q[k] <= 1.0) && patch.corners.iter().any(|q| q[k] >= 1.0);
    let patch = c.patches.iter().find(|patch| patch.normal[2] > 0.5 && inside(patch, 0) && inside(patch, 1)).unwrap();
    assert_eq!(ui.status, format!("+R1: {:.0} lx", patch.lux));
    // A click there picks the room, one on the luminaire the luminaire, one beside nothing.
    click(&mut ui, &ctx, &prj, at);
    assert_eq!(ui.picked, Some(Picked::Room(id)));
    let l = &lighting::luminaires(&prj, ri)[0];
    let lamp = seen.at(pose.apply([l.at[0], l.height, l.at[1]])).unwrap();
    click(&mut ui, &ctx, &prj, lamp);
    assert_eq!(ui.picked, Some(Picked::Luminaire(id, item)));
    click(&mut ui, &ctx, &prj, pos2(4.0, 4.0));
    assert_eq!(ui.picked, None);
    // Nothing changed: the surfaces are the ones made first.
    assert_eq!(ui.lit.as_ref().unwrap().key, key);
    // A drag turns the camera and moves nothing.
    let corner = pose.apply([4000.0, 0.0, 3000.0]);
    let before = seen.at(corner).unwrap();
    let asked = drag(&mut ui, &ctx, &prj, pos2(500.0, 350.0), pos2(640.0, 350.0));
    assert!(asked.is_empty() && !ui.dragging());
    assert!(ui.camera.seen(SCREEN).unwrap().at(corner).unwrap().distance(before) > 20.0);
    // Back from above the level is fitted again.
    ui.set_space(false);
    assert!(ui.fit_pending);
}

#[test]
fn the_legend_is_the_same_from_above_and_in_3d() {
    let (prj, ..) = project();
    let (w, h) = plan::legend_size(LEGEND_ROW);
    let area = Rect::from_min_max(SCREEN.max - vec2(w + 14.0, h + 14.0), SCREEN.max);
    let legend_of = |space: bool| {
        let ctx = egui::Context::default();
        let mut ui = LightingUi::default();
        ui.set_space(space);
        drawn(&mut ui, &ctx, &prj, vec![]);
        let shapes = drawn(&mut ui, &ctx, &prj, vec![]).1;
        // What is drawn where: the corners and the fill of an area, the place and the words of a text.
        let brief = |s: &egui::Shape| match s {
            egui::Shape::Path(path) => format!("{:?} {:?}", path.points, path.fill),
            egui::Shape::Text(text) => format!("{:?} {}", text.pos, text.galley.text()),
            other => format!("{other:?}"),
        };
        shapes.iter().filter(|s| area.contains_rect(s.visual_bounding_rect())).map(brief).collect::<Vec<_>>()
    };
    let (above, space) = (legend_of(false), legend_of(true));
    // A band and a limit for every colour of the scale.
    assert!(above.len() >= 2 * isolines::COLOURS.len() - 1, "{}", above.len());
    assert_eq!(above, space);
}
