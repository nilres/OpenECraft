//! The lighting view: the rooms of a level from above with the calculated light as a map
//! (`render::lighting_plan`, drawn through `Draw`), all levels beside each other when
//! asked for, or the rooms in 3D with the light of their surfaces as colours
//! ([`crate::panel_ui::faces3d`]: the camera and the renderers of the layout space). From
//! above it pans and zooms like the layout space, picks a room or a luminaire, moves a
//! luminaire on the ceiling and tells the illuminance under the pointer; in 3D it orbits,
//! picks and tells the illuminance of the surface under the pointer. The view writes
//! nothing: it reports what was asked for ([`Action`]); who shows it owns the project and
//! the results.

use crate::editor::{EguiDraw, Palette};
use crate::gestures::MouseAction;
use crate::panel_ui::faces3d::{Face, Faces, Seen, Space};
use egui::{vec2, Align2, Color32, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use openecraft_core::geom::{p, P};
use openecraft_core::lighting::{self, isolines};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::render::installation_plan::Map;
use openecraft_core::render::lighting_plan::{self as plan, RoomMap, Show};
use openecraft_core::render::{Draw, Ink, VAnchor};
use openecraft_core::symbols::Anchor;
use openecraft_i18n::{tr, tr_fmt};

/// The plan is laid out 1 : 50; the view zooms on top of it.
const SCALE: f32 = 50.0;
/// Height of a band of the legend, pixels.
const LEGEND_ROW: f32 = 16.0;
/// Between two levels shown beside each other, and the height of their names, mm on the plan.
const BETWEEN: f32 = 16.0;
const CAPTION: f32 = 3.2;
/// How near the pointer has to be to a luminaire in 3D to pick it, pixels.
const NEAR: f32 = 10.0;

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
    /// Index of its room and the map of its level.
    room: usize,
    map: Map,
    item: u64,
    /// Its middle less the point pressed, in the plant.
    grab: [f32; 2],
    /// Where its middle is now, in the plant.
    at: [f32; 2],
    moved: bool,
}

/// A luminaire as the view shows it.
struct Spot {
    room: usize,
    item: u64,
    /// Its middle in the plant and on the plan.
    at: [f32; 2],
    on_plan: P,
    map: Map,
    ceiling: bool,
}

/// A level as the view lays it out.
struct Sheet {
    name: String,
    rooms: Vec<usize>,
    map: Map,
    /// Where its plan begins along x, mm on the plan.
    x: f32,
}

/// The surfaces of the rooms shown, ready for the 3D view.
struct Lit {
    /// What they were made from.
    key: u64,
    faces: Faces,
    /// For each face the index of its room and its illuminance, lx.
    of: Vec<(usize, f32)>,
}

pub struct LightingUi {
    /// The level shown (0: the rooms on no level).
    pub level: u64,
    /// All levels beside each other; in 3D: all of them as they stand.
    pub all: bool,
    /// The rooms in 3D with the light of their surfaces.
    pub space: bool,
    /// The 3D view is drawn by the graphics card where it can.
    pub gpu_3d: bool,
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
    camera: Space,
    lit: Option<Lit>,
}

impl Default for LightingUi {
    fn default() -> Self {
        LightingUi {
            level: 0,
            all: false,
            space: false,
            gpu_3d: false,
            show: Show::default(),
            picked: None,
            zoom: 4.0,
            offset: Vec2::ZERO,
            fit_pending: true,
            drag: None,
            status: String::new(),
            camera: Space::default(),
            lit: None,
        }
    }
}

/// The level a room is shown on: its level, 0 without one.
pub fn level_of(prj: &Project, ri: usize) -> u64 {
    let layout = &prj.layout;
    layout.enclosures.get(ri).map(|e| e.level).filter(|l| panel::buildings::level_by_id(layout, *l).is_some()).unwrap_or(0)
}

impl LightingUi {
    /// Shows level `level` whole, and that level alone.
    pub fn set_level(&mut self, level: u64) {
        if self.level != level || self.all {
            self.level = level;
            self.all = false;
            self.picked = None;
            self.drag = None;
            self.fit_pending = true;
        }
    }

    /// Shows all levels: beside each other from above, as they stand in 3D.
    pub fn set_all(&mut self) {
        if !self.all {
            self.all = true;
            self.drag = None;
            self.fit_pending = true;
        }
    }

    /// From above (`false`) or in 3D.
    pub fn set_space(&mut self, space: bool) {
        if self.space != space {
            self.space = space;
            self.drag = None;
            self.fit_pending = true;
        }
    }

    /// Shows room `ri` and picks it: its level, unless all levels are shown.
    pub fn show_room(&mut self, prj: &Project, ri: usize) {
        let Some(e) = prj.layout.enclosures.get(ri) else { return };
        if !self.all {
            self.set_level(level_of(prj, ri));
        }
        self.picked = Some(Picked::Room(e.id));
    }

    /// A level that has rooms, and nothing picked that is gone.
    pub fn settle(&mut self, prj: &Project) {
        let levels = plan::levels(prj);
        if !levels.iter().any(|l| l.0 == self.level) {
            let all = self.all;
            self.set_level(levels.first().map_or(0, |l| l.0));
            self.all = all;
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

    /// The rooms the view shows: those of its level, or of all levels.
    pub fn rooms(&self, prj: &Project) -> Vec<usize> {
        plan::levels(prj).into_iter().filter(|l| self.all || l.0 == self.level).flat_map(|l| plan::rooms_of(prj, l.0)).collect()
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

    /// Shows the part of the plan from `lo` to `hi` (mm) whole, beside the legend where
    /// there is one.
    fn fit(&mut self, rect: Rect, lo: P, hi: P) {
        let (w, h) = ((hi.x - lo.x).max(1.0), (hi.y - lo.y).max(1.0));
        let legend = if self.show.colours { plan::legend_size(LEGEND_ROW).0 + 10.0 } else { 0.0 };
        let wide = (rect.width() - legend).max(100.0);
        self.zoom = ((wide - 60.0) / w).min((rect.height() - 60.0) / h).clamp(0.2, 200.0);
        self.offset = vec2((wide - w * self.zoom) / 2.0 - lo.x * self.zoom, (rect.height() - h * self.zoom) / 2.0 - lo.y * self.zoom);
    }

    /// The levels shown, each with its place on the plan: the one of the view at the
    /// corner of the plan, or all of them from the left to the right.
    fn sheets(&self, prj: &Project) -> Vec<Sheet> {
        let mut out = Vec::new();
        let mut x = 0.0;
        for (level, name) in plan::levels(prj).into_iter().filter(|l| self.all || l.0 == self.level) {
            let rooms = plan::rooms_of(prj, level);
            let Some((lo, hi)) = plan::extent(prj, &rooms) else { continue };
            out.push(Sheet { name, rooms, map: Map::new(lo, p(x, 0.0), SCALE), x });
            x += (hi[0] - lo[0]) / SCALE + BETWEEN;
        }
        out
    }

    /// Draws the rooms shown with `maps`, the results of the rooms, and handles the pointer.
    pub fn show(&mut self, ui: &mut egui::Ui, prj: &Project, maps: &[RoomMap]) -> Option<Action> {
        let pal = Palette::new(ui.visuals().dark_mode);
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        painter.rect_filled(rect, 0.0, pal.canvas);
        self.status.clear();
        self.settle(prj);
        let sheets = self.sheets(prj);
        if sheets.is_empty() {
            self.drag = None;
            let text = tr("No rooms: draw the rooms in the layout space and place luminaires on their ceilings");
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), pal.text);
            return None;
        }
        if self.space {
            self.show_space(ui, &resp, &painter, &pal, prj, &sheets, maps);
            return None;
        }
        if self.fit_pending && rect.width() > 100.0 && rect.height() > 100.0 {
            // With their names above when there are several.
            let top = if self.all { -CAPTION * 2.0 } else { 0.0 };
            let far = sheets.iter().filter_map(|s| plan::extent(prj, &s.rooms).map(|(_, hi)| s.map.at(hi))).fold(p(0.0, 0.0), |a, b| p(a.x.max(b.x), a.y.max(b.y)));
            self.fit(rect, p(0.0, top), far);
            self.fit_pending = false;
        }
        let action = self.navigate(ui, &resp, prj, &sheets);

        let origin = rect.min + self.offset;
        let picked = match self.picked {
            Some(Picked::Luminaire(_, item)) => Some(item),
            _ => None,
        };
        let mut d = EguiDraw { painter: &painter, origin, zoom: self.zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
        for sheet in &sheets {
            plan::draw(&mut d, prj, &sheet.rooms, maps, &sheet.map, self.show, picked);
            if self.all {
                d.text(p(sheet.x, -CAPTION * 0.6), &sheet.name, CAPTION, Anchor::Left, VAnchor::Bottom, Ink::Text);
            }
        }
        let poses = panel::site_poses(prj);
        if let Some(Picked::Room(id)) = self.picked {
            let found = sheets.iter().find_map(|s| s.rooms.iter().copied().find(|&ri| prj.layout.enclosures[ri].id == id).map(|ri| (s, ri)));
            if let Some((sheet, ri)) = found {
                let pts: Vec<Pos2> = panel::outline(&prj.layout.enclosures[ri]).iter().map(|q| self.on_screen(rect, sheet.map.at(plant(&poses[ri], *q)))).collect();
                painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0, pal.selected)));
            }
        }
        if let Some(drag) = self.drag.filter(|d| d.moved) {
            let mut ghost = EguiDraw { painter: &painter, origin, zoom: self.zoom, pal: &pal, force: Some(Ink::Ghost), mirror: None, textures: None, links: Vec::new() };
            let c = drag.map.at(drag.at);
            ghost.circle(c, plan::SYMBOL, 0.3, Ink::Ghost, false);
            ghost.line(c - p(plan::SYMBOL, 0.0), c + p(plan::SYMBOL, 0.0), 0.3, Ink::Ghost, false);
            ghost.line(c - p(0.0, plan::SYMBOL), c + p(0.0, plan::SYMBOL), 0.3, Ink::Ghost, false);
            let local = poses[drag.room].local([drag.at[0], 0.0, drag.at[1]]);
            self.status = tr_fmt!("x {} mm, z {} mm", format!("{:.0}", local[0]), format!("{:.0}", local[2]));
        } else if let Some(at) = resp.hover_pos() {
            self.value_under(&painter, &pal, prj, &sheets, maps, rect, at);
        }
        if self.show.colours && !maps.is_empty() {
            legend(&painter, &pal, rect);
        }
        action
    }

    /// The room of the sheets whose floor is at point `q` of the plan, and the point of
    /// the plant there.
    fn room_on(&self, prj: &Project, sheets: &[Sheet], poses: &[panel::SitePose], q: P) -> Option<(usize, [f32; 2])> {
        sheets.iter().find_map(|s| {
            let at = s.map.plant(q);
            room_at(prj, &s.rooms, poses, at).map(|ri| (ri, at))
        })
    }

    /// Pans, zooms, picks and drags.
    fn navigate(&mut self, ui: &egui::Ui, resp: &egui::Response, prj: &Project, sheets: &[Sheet]) -> Option<Action> {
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
        for sheet in sheets {
            for &ri in &sheet.rooms {
                for l in lighting::luminaires(prj, ri) {
                    let at = plant(&poses[ri], l.at);
                    spots.push(Spot { room: ri, item: l.item, at, on_plan: sheet.map.at(at), map: sheet.map, ceiling: l.suspension.is_some() });
                }
            }
        }
        let reach = (plan::SYMBOL * 1.3 * self.zoom).max(9.0);
        let spot_at = |ui: &LightingUi, s: Pos2| spots.iter().map(|spot| (spot, ui.on_screen(rect, spot.on_plan).distance(s))).filter(|(_, far)| *far <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(spot, _)| spot);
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
                    let q = spot.map.plant(self.plan_at(rect, s));
                    self.drag = Some(Drag { room: spot.room, map: spot.map, item: spot.item, grab: [spot.at[0] - q[0], spot.at[1] - q[1]], at: spot.at, moved: false });
                }
            }
        }
        let pointer = resp.interact_pointer_pos();
        if let (Some(drag), Some(s)) = (&mut self.drag, pointer.filter(|_| resp.dragged_by(PointerButton::Primary))) {
            let q = drag.map.plant(p((s.x - rect.min.x - self.offset.x) / self.zoom, (s.y - rect.min.y - self.offset.y) / self.zoom));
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
                None => self.room_on(prj, sheets, &poses, self.plan_at(rect, s)).map(|(ri, _)| Picked::Room(id_of(ri))),
            });
        }
        if self.drag.is_none() && resp.hover_pos().and_then(|s| spot_at(self, s)).is_some_and(|spot| spot.ceiling) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        action
    }

    /// The illuminance under the pointer: beside it and in the status.
    #[allow(clippy::too_many_arguments)]
    fn value_under(&mut self, painter: &egui::Painter, pal: &Palette, prj: &Project, sheets: &[Sheet], maps: &[RoomMap], rect: Rect, at: Pos2) {
        let poses = panel::site_poses(prj);
        let Some((ri, q)) = self.room_on(prj, sheets, &poses, self.plan_at(rect, at)) else { return };
        let Some(m) = maps.iter().find(|m| m.room == ri) else { return };
        let local = poses[ri].local([q[0], 0.0, q[1]]);
        let Some(lux) = isolines::value_at(m.result, [f64::from(local[0]) / 1000.0, f64::from(local[2]) / 1000.0]) else { return };
        self.tell(painter, pal, prj, ri, lux, at);
    }

    /// Says the illuminance `lux` of room `ri` beside the pointer at `at` and in the status.
    fn tell(&mut self, painter: &egui::Painter, pal: &Palette, prj: &Project, ri: usize, lux: f64, at: Pos2) {
        let text = tr_fmt!("{} lx", format!("{lux:.0}"));
        self.status = tr_fmt!("{}: {}", prj.layout.enclosures[ri].name, text);
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), pal.text);
        let corner = at + vec2(14.0, -8.0 - galley.size().y);
        painter.rect_filled(Rect::from_min_size(corner, galley.size()).expand(3.0), 3.0, pal.canvas.gamma_multiply(0.85));
        painter.galley(corner, galley, pal.text);
    }

    /// The surfaces of the rooms of `sheets` with a result, made again when a room, its
    /// place or its result is another.
    fn lit(&mut self, prj: &Project, sheets: &[Sheet], maps: &[RoomMap]) -> &Lit {
        use std::hash::{Hash, Hasher};
        let poses = panel::site_poses(prj);
        let shown: Vec<&RoomMap> = sheets.iter().flat_map(|s| &s.rooms).filter_map(|ri| maps.iter().find(|m| m.room == *ri)).collect();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for m in &shown {
            (m.room, m.result.patches.len()).hash(&mut h);
            m.result.patches.iter().for_each(|patch| patch.lux.to_bits().hash(&mut h));
            let pose = &poses[m.room];
            [[0.0; 3], [1000.0, 0.0, 0.0], [0.0, 0.0, 1000.0]].iter().flat_map(|q| pose.apply(*q)).for_each(|v| v.to_bits().hash(&mut h));
        }
        let key = h.finish();
        if self.lit.as_ref().is_none_or(|l| l.key != key) {
            let mut faces = Vec::new();
            let mut of = Vec::new();
            for m in &shown {
                for f in plan::faces(&poses[m.room], m.result) {
                    faces.push(Face { corners: f.corners, normal: f.normal, colour: Color32::from_rgb(f.colour[0], f.colour[1], f.colour[2]) });
                    of.push((m.room, f.lux));
                }
            }
            self.lit = Some(Lit { key, faces: Faces::new(&faces), of });
        }
        self.lit.as_ref().expect("made above")
    }

    /// The rooms in 3D: their surfaces in the colours of their light, the luminaires as
    /// dots, the same legend as from above. A click picks, the pointer tells the
    /// illuminance of the surface under it.
    #[allow(clippy::too_many_arguments)]
    fn show_space(&mut self, ui: &egui::Ui, resp: &egui::Response, painter: &egui::Painter, pal: &Palette, prj: &Project, sheets: &[Sheet], maps: &[RoomMap]) {
        self.drag = None;
        let faces = self.lit(prj, sheets, maps).faces.clone();
        if faces.len() == 0 {
            painter.text(resp.rect.center(), Align2::CENTER_CENTER, tr("Calculating …"), FontId::proportional(14.0), pal.text);
            return;
        }
        if self.fit_pending {
            self.camera.fit(&faces);
            self.fit_pending = false;
        }
        let seen = self.camera.show(ui, resp, painter, &faces, self.gpu_3d);
        let poses = panel::site_poses(prj);
        let id_of = |ri: usize| prj.layout.enclosures[ri].id;
        // The luminaires where they hang, the picked one marked.
        let mut dots: Vec<(Pos2, usize, u64)> = Vec::new();
        for &ri in sheets.iter().flat_map(|s| &s.rooms) {
            for l in lighting::luminaires(prj, ri) {
                if let Some(s) = seen.at(poses[ri].apply([l.at[0], l.height, l.at[1]])) {
                    dots.push((s, ri, l.item));
                }
            }
        }
        for (s, ri, item) in &dots {
            let picked = self.picked == Some(Picked::Luminaire(id_of(*ri), *item));
            painter.circle(*s, 4.5, pal.paper, Stroke::new(if picked { 2.5 } else { 1.2 }, if picked { pal.selected } else { pal.line }));
        }
        let dot_at = |s: Pos2| dots.iter().filter(|d| d.0.distance(s) <= NEAR).min_by(|a, b| a.0.distance(s).total_cmp(&b.0.distance(s)));
        let surface = |seen: &Seen, s: Pos2| seen.face_at(&faces, s).and_then(|(i, _)| self.lit.as_ref().and_then(|l| l.of.get(i).copied()));
        if resp.clicked() {
            let at = resp.interact_pointer_pos();
            self.picked = at.and_then(|s| match dot_at(s) {
                Some((_, ri, item)) => Some(Picked::Luminaire(id_of(*ri), *item)),
                None => surface(&seen, s).map(|(ri, _)| Picked::Room(id_of(ri))),
            });
        }
        if let Some((ri, lux)) = resp.hover_pos().filter(|_| !resp.dragged()).and_then(|s| surface(&seen, s)) {
            let at = resp.hover_pos().unwrap_or_default();
            self.tell(painter, pal, prj, ri, f64::from(lux), at);
        }
        legend(painter, pal, resp.rect);
    }
}

/// The legend of the colours in the lower right corner of the view: the same from above
/// and in 3D.
fn legend(painter: &egui::Painter, pal: &Palette, rect: Rect) {
    let (w, h) = plan::legend_size(LEGEND_ROW);
    let mut l = EguiDraw { painter, origin: rect.right_bottom() - vec2(w + 10.0, h + 10.0), zoom: 1.0, pal, force: None, mirror: None, textures: None, links: Vec::new() };
    plan::legend(&mut l, p(0.0, 0.0), LEGEND_ROW);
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
