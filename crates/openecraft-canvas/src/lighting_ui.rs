//! The lighting view: the rooms of one level from above with the calculated light as a
//! map (`render::lighting_plan`, drawn through `Draw`). It pans and zooms like the layout
//! space, picks a room or a luminaire, moves a luminaire on the ceiling and tells the
//! illuminance under the pointer. The view writes nothing: it reports what was asked for
//! ([`Action`]); who shows it owns the project and the results.

use crate::editor::{EguiDraw, Palette};
use crate::gestures::MouseAction;
use egui::{vec2, Align2, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use openecraft_core::geom::{p, P};
use openecraft_core::lighting::{self, isolines};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::render::installation_plan::Map;
use openecraft_core::render::lighting_plan::{self as plan, RoomMap, Show};
use openecraft_core::render::{Draw, Ink};
use openecraft_i18n::{tr, tr_fmt};

/// The plan is laid out 1 : 50; the view zooms on top of it.
const SCALE: f32 = 50.0;
/// Height of a band of the legend, pixels.
const LEGEND_ROW: f32 = 16.0;

/// What is picked in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// A room, by its id.
    Room(u64),
    /// A luminaire: the id of its room and its item.
    Luminaire(u64, u64),
}

/// What the user asked for in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Luminaire `item` was dragged: its middle goes to `x`, `z` of the floor plan of its
    /// room, mm.
    Move { item: u64, x: f32, z: f32 },
}

/// A luminaire being dragged.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// Index of its room.
    room: usize,
    item: u64,
    /// Its middle less the point pressed, in the plant.
    grab: [f32; 2],
    /// Where its middle is now, in the plant.
    at: [f32; 2],
    moved: bool,
}

/// A luminaire of the level.
struct Spot {
    room: usize,
    item: u64,
    /// Its middle in the plant.
    at: [f32; 2],
    ceiling: bool,
}

pub struct LightingUi {
    /// The level shown (0: the rooms on no level).
    pub level: u64,
    pub show: Show,
    pub picked: Option<Picked>,
    /// Pixels per mm of the plan.
    pub zoom: f32,
    pub offset: Vec2,
    /// The next frame shows all rooms of the level.
    pub fit_pending: bool,
    drag: Option<Drag>,
    /// For the status bar: the illuminance under the pointer, the place of a dragged luminaire.
    pub status: String,
}

impl Default for LightingUi {
    fn default() -> Self {
        LightingUi { level: 0, show: Show::default(), picked: None, zoom: 4.0, offset: Vec2::ZERO, fit_pending: true, drag: None, status: String::new() }
    }
}

/// The level a room is shown on: its level, 0 without one.
pub fn level_of(prj: &Project, ri: usize) -> u64 {
    let layout = &prj.layout;
    layout.enclosures.get(ri).map(|e| e.level).filter(|l| panel::buildings::level_by_id(layout, *l).is_some()).unwrap_or(0)
}

impl LightingUi {
    /// Shows level `level` whole.
    pub fn set_level(&mut self, level: u64) {
        if self.level != level {
            self.level = level;
            self.picked = None;
            self.drag = None;
            self.fit_pending = true;
        }
    }

    /// Shows the level of room `ri` and picks the room.
    pub fn show_room(&mut self, prj: &Project, ri: usize) {
        let Some(e) = prj.layout.enclosures.get(ri) else { return };
        self.set_level(level_of(prj, ri));
        self.picked = Some(Picked::Room(e.id));
    }

    /// A level that has rooms, and nothing picked that is gone.
    pub fn settle(&mut self, prj: &Project) {
        let levels = plan::levels(prj);
        if !levels.iter().any(|l| l.0 == self.level) {
            self.set_level(levels.first().map_or(0, |l| l.0));
        }
        let room = |id: u64| prj.layout.enclosures.iter().position(|e| e.id == id && e.is_room());
        let there = match self.picked {
            None => true,
            Some(Picked::Room(id)) => room(id).is_some(),
            Some(Picked::Luminaire(id, item)) => room(id).is_some_and(|ri| lighting::luminaires(prj, ri).iter().any(|l| l.item == item)),
        };
        if !there {
            self.picked = None;
        }
    }

    /// A luminaire is being dragged.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The point of the plan (mm) at `s` of the screen.
    fn plan_at(&self, rect: Rect, s: Pos2) -> P {
        p((s.x - rect.min.x - self.offset.x) / self.zoom, (s.y - rect.min.y - self.offset.y) / self.zoom)
    }

    /// Where a point of the plan (mm) is on the screen.
    pub fn on_screen(&self, rect: Rect, q: P) -> Pos2 {
        rect.min + self.offset + vec2(q.x, q.y) * self.zoom
    }

    /// Shows a plan of `size` (mm) whole, beside the legend where there is one.
    fn fit(&mut self, rect: Rect, size: P) {
        let (w, h) = (size.x.max(1.0), size.y.max(1.0));
        let legend = if self.show.colours { plan::legend_size(LEGEND_ROW).0 + 10.0 } else { 0.0 };
        let wide = (rect.width() - legend).max(100.0);
        self.zoom = ((wide - 60.0) / w).min((rect.height() - 60.0) / h).clamp(0.2, 200.0);
        self.offset = vec2((wide - w * self.zoom) / 2.0, (rect.height() - h * self.zoom) / 2.0);
    }

    /// Draws the rooms of the level with `maps`, the results of its rooms, and handles the
    /// pointer.
    pub fn show(&mut self, ui: &mut egui::Ui, prj: &Project, maps: &[RoomMap]) -> Option<Action> {
        let pal = Palette::new(ui.visuals().dark_mode);
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        painter.rect_filled(rect, 0.0, pal.canvas);
        self.status.clear();
        self.settle(prj);
        let rooms = plan::rooms_of(prj, self.level);
        let Some((lo, hi)) = plan::extent(prj, &rooms) else {
            self.drag = None;
            let text = tr("No rooms: draw the rooms in the layout space and place luminaires on their ceilings");
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), pal.text);
            return None;
        };
        let map = Map::new(lo, p(0.0, 0.0), SCALE);
        if self.fit_pending && rect.width() > 100.0 && rect.height() > 100.0 {
            self.fit(rect, map.at(hi));
            self.fit_pending = false;
        }
        let action = self.navigate(ui, &resp, prj, &rooms, &map);

        let origin = rect.min + self.offset;
        let picked = match self.picked {
            Some(Picked::Luminaire(_, item)) => Some(item),
            _ => None,
        };
        let mut d = EguiDraw { painter: &painter, origin, zoom: self.zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
        plan::draw(&mut d, prj, &rooms, maps, &map, self.show, picked);
        let poses = panel::site_poses(prj);
        if let Some(Picked::Room(id)) = self.picked {
            if let Some(ri) = rooms.iter().copied().find(|&ri| prj.layout.enclosures[ri].id == id) {
                let pts: Vec<Pos2> = panel::outline(&prj.layout.enclosures[ri]).iter().map(|q| self.on_screen(rect, map.at(plant(&poses[ri], *q)))).collect();
                painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0, pal.selected)));
            }
        }
        if let Some(drag) = self.drag.filter(|d| d.moved) {
            let mut ghost = EguiDraw { painter: &painter, origin, zoom: self.zoom, pal: &pal, force: Some(Ink::Ghost), mirror: None, textures: None, links: Vec::new() };
            let c = map.at(drag.at);
            ghost.circle(c, plan::SYMBOL, 0.3, Ink::Ghost, false);
            ghost.line(c - p(plan::SYMBOL, 0.0), c + p(plan::SYMBOL, 0.0), 0.3, Ink::Ghost, false);
            ghost.line(c - p(0.0, plan::SYMBOL), c + p(0.0, plan::SYMBOL), 0.3, Ink::Ghost, false);
            let local = poses[drag.room].local([drag.at[0], 0.0, drag.at[1]]);
            self.status = tr_fmt!("x {} mm, z {} mm", format!("{:.0}", local[0]), format!("{:.0}", local[2]));
        } else if let Some(at) = resp.hover_pos() {
            self.value_under(&painter, &pal, prj, &rooms, maps, &map, rect, at);
        }
        if self.show.colours && !maps.is_empty() {
            let (w, h) = plan::legend_size(LEGEND_ROW);
            let mut l = EguiDraw { painter: &painter, origin: rect.right_bottom() - vec2(w + 10.0, h + 10.0), zoom: 1.0, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
            plan::legend(&mut l, p(0.0, 0.0), LEGEND_ROW);
        }
        action
    }

    /// Pans, zooms, picks and drags.
    fn navigate(&mut self, ui: &egui::Ui, resp: &egui::Response, prj: &Project, rooms: &[usize], map: &Map) -> Option<Action> {
        let rect = resp.rect;
        let gesture = openecraft_ui::nav::read(ui, resp);
        self.offset += gesture.pan;
        if let (true, Some(at)) = (gesture.zooms(), gesture.at) {
            let before = self.plan_at(rect, at);
            self.zoom = (self.zoom * gesture.zoom).clamp(0.2, 200.0);
            self.offset = at - rect.min - vec2(before.x, before.y) * self.zoom;
        }
        // While a luminaire is moved only the middle button pans.
        let mods = ui.input(|i| i.modifiers);
        let gestures = crate::gestures::get(ui.ctx());
        if gestures.dragged(MouseAction::PanView, resp, mods) && (self.drag.is_none() || resp.dragged_by(PointerButton::Middle)) {
            self.offset += resp.drag_delta();
        }
        let poses = panel::site_poses(prj);
        let mut spots: Vec<Spot> = Vec::new();
        for &ri in rooms {
            for l in lighting::luminaires(prj, ri) {
                spots.push(Spot { room: ri, item: l.item, at: plant(&poses[ri], l.at), ceiling: l.suspension.is_some() });
            }
        }
        let reach = (plan::SYMBOL * 1.3 * self.zoom).max(9.0);
        let spot_at = |ui: &LightingUi, s: Pos2| {
            spots.iter().map(|spot| (spot, ui.on_screen(rect, map.at(spot.at)).distance(s))).filter(|(_, far)| *far <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(spot, _)| spot)
        };
        let id_of = |ri: usize| prj.layout.enclosures[ri].id;

        // Fingers navigating and Esc end a move where it began.
        if gesture.touch || (self.drag.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.drag = None;
        }
        if resp.drag_started_by(PointerButton::Primary) {
            let pressed = ui.input(|i| i.pointer.press_origin());
            if let Some((spot, s)) = pressed.and_then(|s| spot_at(self, s).map(|spot| (spot, s))) {
                self.picked = Some(Picked::Luminaire(id_of(spot.room), spot.item));
                if spot.ceiling {
                    let q = map.plant(self.plan_at(rect, s));
                    self.drag = Some(Drag { room: spot.room, item: spot.item, grab: [spot.at[0] - q[0], spot.at[1] - q[1]], at: spot.at, moved: false });
                }
            }
        }
        let pointer = resp.interact_pointer_pos();
        if let (Some(drag), Some(s)) = (&mut self.drag, pointer.filter(|_| resp.dragged_by(PointerButton::Primary))) {
            let q = map.plant(p((s.x - rect.min.x - self.offset.x) / self.zoom, (s.y - rect.min.y - self.offset.y) / self.zoom));
            let at = [q[0] + drag.grab[0], q[1] + drag.grab[1]];
            drag.moved |= at != drag.at;
            drag.at = at;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        let mut action = None;
        if resp.drag_stopped() {
            if let Some(drag) = self.drag.take().filter(|d| d.moved) {
                let local = poses[drag.room].local([drag.at[0], 0.0, drag.at[1]]);
                action = Some(Action::Move { item: drag.item, x: local[0], z: local[2] });
            }
        }
        if resp.clicked() {
            self.picked = pointer.and_then(|s| match spot_at(self, s) {
                Some(spot) => Some(Picked::Luminaire(id_of(spot.room), spot.item)),
                None => room_at(prj, rooms, &poses, map.plant(self.plan_at(rect, s))).map(|ri| Picked::Room(id_of(ri))),
            });
        }
        if self.drag.is_none() && resp.hover_pos().and_then(|s| spot_at(self, s)).is_some_and(|spot| spot.ceiling) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        action
    }

    /// The illuminance under the pointer: beside it and in the status.
    #[allow(clippy::too_many_arguments)]
    fn value_under(&mut self, painter: &egui::Painter, pal: &Palette, prj: &Project, rooms: &[usize], maps: &[RoomMap], map: &Map, rect: Rect, at: Pos2) {
        let poses = panel::site_poses(prj);
        let q = map.plant(self.plan_at(rect, at));
        let Some(ri) = room_at(prj, rooms, &poses, q) else { return };
        let Some(m) = maps.iter().find(|m| m.room == ri) else { return };
        let local = poses[ri].local([q[0], 0.0, q[1]]);
        let Some(lux) = isolines::value_at(m.result, [f64::from(local[0]) / 1000.0, f64::from(local[2]) / 1000.0]) else { return };
        let text = tr_fmt!("{} lx", format!("{lux:.0}"));
        self.status = tr_fmt!("{}: {}", prj.layout.enclosures[ri].name, text);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), pal.text);
        let corner = at + vec2(14.0, -8.0 - galley.size().y);
        painter.rect_filled(Rect::from_min_size(corner, galley.size()).expand(3.0), 3.0, pal.canvas.gamma_multiply(0.85));
        painter.galley(corner, galley, pal.text);
    }
}

/// A point of the floor plan of a room (x, z, mm) in the plant.
fn plant(pose: &panel::SitePose, q: [f32; 2]) -> [f32; 2] {
    let w = pose.apply([q[0], 0.0, q[1]]);
    [w[0], w[2]]
}

/// The room of `rooms` whose floor holds point `q` of the plant.
fn room_at(prj: &Project, rooms: &[usize], poses: &[panel::SitePose], q: [f32; 2]) -> Option<usize> {
    rooms.iter().copied().find(|&ri| {
        let local = poses[ri].local([q[0], 0.0, q[1]]);
        panel::inside_outline(&panel::outline(&prj.layout.enclosures[ri]), [local[0], local[2]])
    })
}

#[cfg(test)]
mod tests;
