//! Floor plans on paper under the levels of a building, in the Buildings pane: a scan
//! or drawing (PDF, picture) put under a level, its scale (or measured on two points of
//! a known distance), place and area, the walls, doors, windows and rooms found in it
//! and the rooms made of them (`openecraft_core::panel::floorplan`).

use super::buildings_ui::{buildings_step, same, Change, Step};
use crate::panel_ui::site_plan;
use crate::session::Session;
use egui::{vec2, Pos2, RichText, Sense, Stroke};
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::panel::{buildings as bld, floorplan, FloorPlan};
use openecraft_core::wallscan::{GapKind, Scan};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_scan::Sheet;
use openecraft_ui::icons::{self, Icon};

/// What clicks in the site plan pick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    None,
    /// Two points of a known distance: the scale.
    Calibrate,
    /// Two corners of the part the rooms are found in.
    Area,
}

#[derive(Default)]
pub struct FloorPlanUi {
    /// The pages of a file read for a level (its id), one to choose.
    pub pending: Option<(u64, String, Vec<Sheet>)>,
    pub page: usize,
    /// What was found in the floor plan of a level (its id) as it was then.
    pub found: Option<(u64, FloorPlan, Scan)>,
    pub pick: Pick,
    /// The points picked (pixels of the picture).
    pub points: Vec<[f32; 2]>,
    /// Distance of the two points of a measure, mm.
    pub distance: f32,
    pub status: String,
}

pub fn level_name(prj: &Project, id: u64) -> String {
    bld::level_by_id(&prj.layout, id).map(|l| l.name.clone()).unwrap_or_default()
}

/// The floor plan of `sheet` of file `name` for level `level`: a plan put again keeps its
/// scale, place, turn and opacity.
pub fn plan_of_sheet(prj: &Project, level: u64, name: &str, sheet: &Sheet) -> FloorPlan {
    let mut plan = floorplan::new_plan(name, &sheet.img, sheet.paper);
    if let Some(old) = floorplan::plan_of(&prj.layout, level) {
        (plan.scale, plan.x, plan.z, plan.angle, plan.opacity) = (old.scale, old.x, old.z, old.angle, old.opacity);
    }
    plan
}

/// Whether `a` and `b` hold the same floor plan, a value that is not a number too: the
/// settings compare by their text, the picture by its content (never as text).
pub fn same_plan(a: &FloorPlan, b: &FloorPlan) -> bool {
    let settings = |p: &FloorPlan| FloorPlan { image: Default::default(), ..p.clone() };
    a == b || (a.image == b.image && same(&settings(a), &settings(b)))
}

impl FloorPlanUi {
    /// The sheets of a file read for level `level`: a single one goes under it as one
    /// undo step, of several the page is chosen in the pane. Gives the message to show.
    pub fn read(&mut self, session: &mut Session, plugins: &Plugins, level: u64, name: String, sheets: Vec<Sheet>) -> String {
        if sheets.len() == 1 {
            let plan = plan_of_sheet(&session.prj, level, &name, &sheets[0]);
            let command = "put_floor_plan";
            let done = buildings_step(session, plugins, Step::FloorPlan { level, plan: Some(Box::new(plan)), command });
            self.done(command, level, done.map(|d| d.note));
            return std::mem::take(&mut self.status);
        }
        let n = sheets.len();
        self.pending = Some((level, name.clone(), sheets));
        self.page = 0;
        tr_fmt!("{} has {} pages: choose one in the Buildings pane", name, n)
    }

    /// What a step of the floor plans (named `command`) of level `level` did: on `Ok` its
    /// message, what it finished is done; on an error the pane stays as it was and shows why.
    pub fn done(&mut self, command: &str, level: u64, result: Result<String, String>) {
        match result {
            Ok(note) => {
                if matches!(command, "put_floor_plan" | "remove_floor_plan" | "trace_floor_plan") && self.found.as_ref().is_some_and(|f| f.0 == level) {
                    self.found = None;
                }
                match command {
                    "put_floor_plan" => {
                        if self.pending.as_ref().is_some_and(|p| p.0 == level) {
                            self.pending = None;
                        }
                        self.pick = Pick::None;
                    }
                    "remove_floor_plan" => self.pick = Pick::None,
                    "calibrate_floor_plan" | "set_floor_plan_area" => self.stop_picking(),
                    _ => {}
                }
                self.status = note;
            }
            Err(e) => {
                // The corners of an area are picked again rather than tried every frame.
                if command == "set_floor_plan_area" {
                    self.points.clear();
                }
                self.status = e;
            }
        }
    }

    /// The floor plan of level `level` with its settings and actions; gives whether a
    /// file is to be opened for it.
    #[allow(clippy::too_many_lines)]
    pub fn section(&mut self, ui: &mut egui::Ui, prj: &Project, level: u64, steps: &mut Vec<Step>, changes: &mut Vec<Change>) -> bool {
        let mut open = false;
        ui.label(RichText::new(tr("Floor plan on paper")).strong());
        if let Some((l, name, sheets)) = &self.pending {
            if *l == level {
                let (name, n) = (name.clone(), sheets.len());
                let mut chosen = None;
                let mut cancel = false;
                ui.horizontal(|ui| {
                    ui.label(name.as_str());
                    let mut page = self.page + 1;
                    ui.add(egui::DragValue::new(&mut page).range(1..=n).clamp_existing_to_range(true).prefix(format!("{} ", tr("Page"))));
                    self.page = page - 1;
                    ui.weak(tr_fmt!("of {}", n));
                    if ui.button(tr("Put under the level")).clicked() {
                        chosen = Some(self.page);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
                if let Some(sheet) = chosen.and_then(|k| sheets.get(k)) {
                    let plan = plan_of_sheet(prj, level, &name, sheet);
                    steps.push(Step::FloorPlan { level, plan: Some(Box::new(plan)), command: "put_floor_plan" });
                } else if cancel {
                    self.pending = None;
                }
            }
        }
        let Some(fp) = floorplan::plan_of(&prj.layout, level).cloned() else {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::FolderOpen, tr("Floor plan…")).clicked() {
                    open = true;
                }
                ui.weak(tr("A scan or drawing (PDF, PNG, JPEG) under the level: the rooms are drawn on it or found in it."));
            });
            return open;
        };
        let mut plan = fp.clone();
        // A button that changes the plan names its undo step; typing and dragging stay open.
        let mut clicked = None;
        egui::Grid::new("bldfloorplan").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(tr("File"));
            ui.horizontal(|ui| {
                ui.label(plan.image.name.as_str());
                ui.weak(tr_fmt!("{} × {} pixels", plan.px[0], plan.px[1]));
                if icons::button(ui, Icon::FolderOpen, tr("Put another file under the level (scale and place stay)")).clicked() {
                    open = true;
                }
            });
            ui.end_row();
            ui.label(tr("Scale"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut plan.scale).range(1.0..=10_000.0).clamp_existing_to_range(false).speed(1.0).prefix("1 : "));
                let measuring = self.pick == Pick::Calibrate;
                if ui.selectable_label(measuring, tr("Measure")).on_hover_text(tr("Click two points of a known distance in the site plan below, then give the distance")).clicked() {
                    self.pick = if measuring { Pick::None } else { Pick::Calibrate };
                    self.points.clear();
                }
                ui.weak(tr_fmt!("{} mm per pixel", format!("{:.2}", plan.mm_per_px())));
            });
            ui.end_row();
            ui.label(tr("Resolution"));
            let mut dpi = 25.4 / plan.paper;
            if ui.add(egui::DragValue::new(&mut dpi).range(10.0..=2400.0).clamp_existing_to_range(false).speed(1.0).suffix(" dpi")).changed() {
                plan.paper = floorplan::paper_of_dpi(dpi);
            }
            ui.end_row();
            ui.label(tr("Top left corner"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut plan.x).speed(50.0).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut plan.z).speed(50.0).prefix("z ").suffix(" mm"));
            });
            ui.end_row();
            ui.label(tr("Turn"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut plan.angle).speed(0.5).suffix("°"));
                if icons::button(ui, Icon::Rotate, tr("Turn a quarter counter-clockwise")).clicked() {
                    plan.angle = (plan.angle + 90.0).rem_euclid(360.0);
                    clicked = Some("turn_floor_plan");
                }
            });
            ui.end_row();
            ui.label(tr("Shown"));
            ui.add(egui::Slider::new(&mut plan.opacity, 0.0..=1.0).show_value(false));
            ui.end_row();
            ui.label(tr("Area"));
            ui.horizontal(|ui| {
                match plan.area {
                    Some([l, t, r, b]) => ui.label(format!("{l}, {t} … {r}, {b}")),
                    None => ui.weak(tr("All of the picture")),
                };
                let picking = self.pick == Pick::Area;
                if ui.selectable_label(picking, tr("Pick")).on_hover_text(tr("Click two corners of the part with the floor plan in the site plan below (leaving out title block, sections and other drawings)")).clicked() {
                    self.pick = if picking { Pick::None } else { Pick::Area };
                    self.points.clear();
                }
                if plan.area.is_some() && ui.button(tr("All")).clicked() {
                    plan.area = None;
                    clicked = Some("set_floor_plan_area");
                }
            });
            ui.end_row();
            ui.label(tr("Smallest room"));
            let mut least = plan.min_room.unwrap_or(floorplan::MIN_ROOM);
            if ui.add(egui::DragValue::new(&mut least).range(0.1..=100.0).clamp_existing_to_range(false).speed(0.05).max_decimals(2).suffix(" m²")).on_hover_text(tr("Rooms found smaller than this are left out (a WC or a closet may be smaller than 1 m²)")).changed() {
                plan.min_room = Some(least);
            }
            ui.end_row();
        });
        if self.pick == Pick::Calibrate && self.points.len() == 2 {
            ui.horizontal(|ui| {
                ui.label(tr("Distance of the two points"));
                ui.add(egui::DragValue::new(&mut self.distance).range(0.0..=1_000_000.0).clamp_existing_to_range(false).speed(10.0).suffix(" mm"));
                if ui.button(tr("Set scale")).clicked() {
                    match floorplan::calibrated(&plan, self.points[0], self.points[1], self.distance) {
                        Ok(scale) => {
                            plan.scale = scale;
                            clicked = Some("calibrate_floor_plan");
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
        }
        plan_edit(level, &plan, &fp, clicked, steps, changes);
        // Found in the plan as it is now.
        let current = self.found.as_ref().filter(|(l, p, _)| *l == level && same_plan(p, &plan)).map(|f| &f.2);
        let mut find = false;
        let mut make = false;
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Find rooms")).on_hover_text(tr("Finds the walls, doors, windows and rooms in the floor plan and shows them in the site plan")).clicked() {
                find = true;
            }
            if ui.add_enabled(current.is_some_and(|f| !f.rooms.is_empty()), egui::Button::new(tr("Make rooms"))).on_hover_text(tr("Makes rooms on the level of the rooms found, with their doors and windows")).clicked() {
                make = true;
            }
            if icons::button(ui, Icon::Delete, tr("Remove the floor plan; the rooms stay")).clicked() {
                remove = true;
            }
            if let Some(f) = current {
                let doors = f.openings.iter().filter(|g| g.kind == GapKind::Door).count();
                ui.weak(tr_fmt!("Found: {} rooms, {} doors, {} windows", f.rooms.len(), doors, f.openings.len() - doors));
            }
        });
        if find {
            match floorplan::detect(&plan) {
                Ok(scan) => {
                    self.status = if scan.rooms.is_empty() { tr("No rooms found: check the scale and the area").to_string() } else { String::new() };
                    self.found = Some((level, plan.clone(), scan));
                }
                Err(e) => self.status = e,
            }
        }
        if make {
            if let Some((_, p, scan)) = &self.found {
                steps.push(Step::MakeRooms { level, plan: Box::new(p.clone()), scan: Box::new(scan.clone()) });
            }
        }
        if remove {
            steps.push(Step::FloorPlan { level, plan: None, command: "remove_floor_plan" });
        }
        if !self.status.is_empty() {
            ui.weak(self.status.as_str());
        }
        open
    }

    /// The site plan of building `bi` with level `level` highlighted, its floor plan
    /// under it, what was found in it and the points picked; clickable also when
    /// `click` (for the installation). Gives its response and rectangle.
    pub fn site_plan(&mut self, ui: &mut egui::Ui, prj: &Project, bi: usize, level: u64, click: bool) -> (egui::Response, egui::Rect) {
        let fp = floorplan::plan_of(&prj.layout, level).filter(|_| level != 0).cloned();
        let picking = fp.is_some() && self.pick != Pick::None;
        let (size, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 360.0), if picking || click { Sense::click() } else { Sense::hover() });
        let plan = site_plan::level_plan(prj, bi, level);
        site_plan::paint(ui, size, prj, &plan, None);
        let Some(fp) = fp else { return (resp, size) };
        if let Some((_, _, scan)) = self.found.as_ref().filter(|(l, p, _)| *l == level && same_plan(p, &fp)) {
            site_plan::paint_scan(ui, size, prj, &plan, bi, &fp, scan);
        }
        if !picking {
            return (resp, size);
        }
        let frame = site_plan::frame(size, prj, &plan);
        if resp.clicked() {
            if let Some(q) = resp.interact_pointer_pos().and_then(|p| site_plan::picture_point(prj, bi, &fp, &frame, p)) {
                let q = [q[0].clamp(0.0, fp.px[0] as f32), q[1].clamp(0.0, fp.px[1] as f32)];
                if self.points.len() >= 2 {
                    self.points.clear();
                }
                self.points.push(q);
            }
        }
        let pts: Vec<Pos2> = self.points.iter().map(|&q| site_plan::picture_on_screen(prj, bi, &fp, &frame, q)).collect();
        let color = ui.visuals().selection.stroke.color;
        let painter = ui.painter_at(size);
        for p in &pts {
            painter.circle_stroke(*p, 4.0, Stroke::new(2.0, color));
        }
        if let [a, b] = pts[..] {
            match self.pick {
                Pick::Calibrate => {
                    painter.line_segment([a, b], Stroke::new(1.5, color));
                }
                Pick::Area => {
                    painter.rect_stroke(egui::Rect::from_two_pos(a, b), 0.0, Stroke::new(1.5, color), egui::StrokeKind::Middle);
                }
                Pick::None => {}
            }
        }
        let hint = match (self.pick, self.points.len()) {
            (Pick::Calibrate, 2) => tr("Give the distance of the two points above"),
            (Pick::Calibrate, _) => tr("Click two points of a known distance (a dimension of the drawing)"),
            (_, _) => tr("Click two corners of the part with the floor plan"),
        };
        painter.text(size.left_top() + vec2(8.0, 8.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(12.0), color);
        (resp, size)
    }

    /// Clicks in the site plan pick no more points (another tab is shown).
    pub fn stop_picking(&mut self) {
        self.pick = Pick::None;
        self.points.clear();
    }

    /// The area picked, once both corners are: a step that takes it into the plan of
    /// `level`.
    pub fn take_area(&mut self, prj: &Project, level: u64, steps: &mut Vec<Step>) {
        if self.pick != Pick::Area || self.points.len() != 2 {
            return;
        }
        let Some(mut plan) = floorplan::plan_of(&prj.layout, level).cloned() else {
            self.stop_picking();
            return;
        };
        let [a, b] = [self.points[0], self.points[1]];
        plan.area = Some([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])].map(|v| v.round() as u32));
        steps.push(Step::FloorPlan { level, plan: Some(Box::new(plan)), command: "set_floor_plan_area" });
    }
}

/// The floor plan of level `level` as the pane left it (`plan`, drawn from `fp`): a
/// button clicked (`clicked`, the command it runs) is a step, also when it changed
/// nothing, so that what it finishes ends; typing and dragging stay an open edit.
pub fn plan_edit(level: u64, plan: &FloorPlan, fp: &FloorPlan, clicked: Option<&'static str>, steps: &mut Vec<Step>, changes: &mut Vec<Change>) {
    match clicked {
        Some(command) => steps.push(Step::FloorPlan { level, plan: Some(Box::new(plan.clone())), command }),
        None if !same_plan(plan, fp) => changes.push(Change::Plan(level, Box::new(plan.clone()))),
        None => {}
    }
}
