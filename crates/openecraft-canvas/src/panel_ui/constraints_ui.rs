//! Constraints between the items of an enclosure in the views of the panel layout (roadmap 2.26,
//! [`openecraft_core::panel::constraints`]): made with a tool from two chosen points, drawn in both views with
//! their state, listed and changed in the properties. They measure and are checked, no item moves by them.

use super::pairs_ui::{point_title, Seen3d};
use super::{PanelUi, Tool};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke};
use openecraft_core::geom::{p, P};
use openecraft_core::model::panel::{Axis, Constraint, ConstraintKind, ConstraintRef};
use openecraft_core::model::Project;
use openecraft_core::panel::constraints::{self, evaluate, needs_axis, takes_axis, Change};
use openecraft_core::panel::{self, Enclosure, ItemKind, PanelItem};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// How far (points on the screen) the pointer is from a point that a click chooses.
const CATCH: f32 = 12.0;

/// What the tool makes of the points clicked next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Making {
    pub kind: ConstraintKind,
    pub axis: Option<Axis>,
    /// The first point, once it is chosen.
    first: Option<ConstraintRef>,
}

impl Making {
    /// The axis the constraint gets: one it needs is X until another is chosen.
    fn axis(&self) -> Option<Axis> {
        if needs_axis(self.kind) { self.axis.or(Some(Axis::X)) } else { self.axis.filter(|_| takes_axis(self.kind)) }
    }
}

pub fn kind_title(kind: ConstraintKind) -> &'static str {
    tr(match kind {
        ConstraintKind::Coincide => tr_const!("Points on each other"),
        ConstraintKind::Align => tr_const!("In line"),
        ConstraintKind::Distance => tr_const!("Distance"),
        ConstraintKind::Offset => tr_const!("Offset"),
        ConstraintKind::Angle => tr_const!("Angle"),
        ConstraintKind::Fix => tr_const!("Stays in its place"),
    })
}

fn axis_title(axis: Option<Axis>) -> &'static str {
    tr(match axis {
        None => tr_const!("straight line"),
        Some(Axis::X) => tr_const!("across (X)"),
        Some(Axis::Y) => tr_const!("downwards (Y)"),
        Some(Axis::Z) => tr_const!("in depth (Z)"),
    })
}

/// Whether a constraint holds; `None` where an item or a point of it is gone.
fn holds(prj: &Project, e: &Enclosure, c: &Constraint) -> Option<bool> {
    evaluate(prj, e, c).map(|f| f.holds())
}

fn color(c: &Constraint, holds: bool) -> Color32 {
    match (c.driving, holds) {
        (true, true) => crate::style::ok(),
        (true, false) => crate::style::error(),
        // It only measures.
        (false, _) => crate::style::info(),
    }
}

fn amount(kind: ConstraintKind, v: f32) -> String {
    let v = (v * 100.0).round() / 100.0;
    if kind == ConstraintKind::Angle { format!("{v}°") } else { tr_fmt!("{} mm", v) }
}

/// The text beside a constraint in the views: what is measured, and what it is to be where it differs.
fn text(prj: &Project, e: &Enclosure, c: &Constraint) -> Option<String> {
    let found = evaluate(prj, e, c)?;
    Some(match (constraints::measures(c.kind), c.driving && !found.holds()) {
        (true, false) => amount(c.kind, found.measured),
        (true, true) => tr_fmt!("{} instead of {}", amount(c.kind, found.measured), amount(c.kind, c.value)),
        (false, false) => kind_title(c.kind).to_string(),
        (false, true) => tr_fmt!("{}: off by {}", kind_title(c.kind), amount(c.kind, found.off)),
    })
}

/// Draws a constraint between the places of its points on the screen; one that stays in its place at one.
fn draw(painter: &Painter, at: &[Pos2], text: &str, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    for q in at {
        painter.circle_stroke(*q, 3.5, stroke);
    }
    let mid = match at {
        [a, b] => {
            painter.line_segment([*a, *b], stroke);
            *a + (*b - *a) * 0.5
        }
        [a] => *a,
        _ => return,
    };
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let r = Align2::CENTER_BOTTOM.anchor_size(mid - egui::vec2(0.0, 5.0), galley.size());
    painter.rect_filled(r.expand(2.0), 2.0, painter.ctx().global_style().visuals.extreme_bg_color.gamma_multiply(0.85));
    painter.galley(r.min, galley, color);
}

/// A point the tool can take, where it is on the screen and how deep it lies in the view.
struct Near {
    r: ConstraintRef,
    at: Pos2,
    depth: f32,
}

/// The item under the pointer or next to it: the one whose point is nearest, with all its points.
fn near(all: Vec<Near>, ptr: Pos2) -> (Option<ConstraintRef>, Vec<Pos2>) {
    let by = |n: &&Near| (n.at.distance(ptr) / 2.0).round() * 1000.0 + n.depth / 1000.0;
    let Some(best) = all.iter().min_by(|a, b| by(a).total_cmp(&by(b))) else { return (None, Vec::new()) };
    let points = all.iter().filter(|n| n.r.item == best.r.item).map(|n| n.at).collect();
    ((best.at.distance(ptr) <= CATCH).then(|| best.r.clone()), points)
}

fn mark(painter: &Painter, points: &[Pos2], caught: Option<Pos2>) {
    for (q, r) in points.iter().map(|q| (*q, 3.0)).chain(caught.map(|q| (q, 5.5))) {
        painter.rect(Rect::from_center_size(q, egui::Vec2::splat(2.0 * r)), 1.0, crate::style::snap(), Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
    }
}

fn can_relate(item: &PanelItem) -> bool {
    item.kind != ItemKind::Cutout
}

/// What the list asks for.
enum Asked {
    Change(u64, Change),
    /// No axis: the straight line.
    Straight(u64),
    Delete(u64),
}

impl PanelUi {
    /// What the tool says it waits for.
    pub(super) fn constraint_hint(&self) -> String {
        let kind = kind_title(self.making.kind);
        match (&self.making.first, self.making.kind) {
            (_, ConstraintKind::Fix) => tr_fmt!("{}: click a point of an item · Esc: stop", kind),
            (None, _) => tr_fmt!("{}: click a point of the first item · Esc: stop", kind),
            (Some(_), _) => tr_fmt!("{}: click a point of the second item · Esc: stop", kind),
        }
    }

    /// Gives up the first point; whether there was one.
    pub(super) fn forget_first_point(&mut self) -> bool {
        self.making.first.take().is_some()
    }

    /// Takes the point clicked; with the last one of its kind the constraint is made. Gives whether one was.
    fn take_point(&mut self, prj: &mut openecraft_core::engine::CopyOnWrite<'_>, ei: usize, r: ConstraintRef) -> bool {
        let refs = match self.making.first.take() {
            _ if self.making.kind == ConstraintKind::Fix => vec![r],
            Some(first) if first.item == r.item => {
                // Another point of the first item takes the place of the one chosen.
                self.making.first = Some(r);
                return false;
            }
            Some(first) => vec![first, r],
            None => {
                self.making.first = Some(r);
                return false;
            }
        };
        match constraints::add(prj.write(), ei, self.making.kind, refs, Change { axis: self.making.axis(), ..Default::default() }) {
            Ok(_) => true,
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// The constraints of the face shown in the front view and, with the tool, the points to click.
    pub(super) fn constraints_2d(&mut self, resp: &egui::Response, painter: &Painter, prj: &mut openecraft_core::engine::CopyOnWrite<'_>, ei: usize, to_screen: &dyn Fn(P) -> Pos2) {
        let e = &prj.layout.enclosures[ei];
        let seen = |id: u64| e.item(id).filter(|i| i.face == self.face && !self.hidden(i));
        for c in &e.constraints {
            let at: Option<Vec<Pos2>> = c.refs.iter().map(|r| constraints::point_on_face(prj, seen(r.item)?, &r.point).map(|q| to_screen(p(q[0], q[1])))).collect();
            if let Some((at, text)) = at.zip(text(prj, e, c)) {
                draw(painter, &at, &text, color(c, holds(prj, e, c) == Some(true)));
            }
        }
        if self.tool != Tool::Constraint {
            return;
        }
        let place = |r: &ConstraintRef| constraints::point_on_face(prj, seen(r.item)?, &r.point).map(|q| to_screen(p(q[0], q[1])));
        let ptr = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let mut all = Vec::new();
        for item in e.items.iter().filter(|i| i.face == self.face && !self.hidden(i) && can_relate(i)) {
            all.extend(constraints::choices(prj, item).into_iter().map(|(point, q)| Near { r: ConstraintRef { item: item.id, point }, at: to_screen(p(q[0], q[1])), depth: -q[2] }));
        }
        let caught = self.offer(painter, all, ptr, &place);
        self.status = self.constraint_hint();
        if let Some(r) = caught.filter(|_| resp.clicked()) {
            self.take_point(prj, ei, r);
        }
    }

    /// Marks the first point and those next to the pointer; the one a click would take.
    fn offer(&self, painter: &Painter, all: Vec<Near>, ptr: Option<Pos2>, place: &dyn Fn(&ConstraintRef) -> Option<Pos2>) -> Option<ConstraintRef> {
        let first = self.making.first.as_ref().and_then(place);
        if let Some(q) = first {
            painter.circle_filled(q, 5.0, crate::style::snap());
            if let Some(ptr) = ptr {
                painter.line_segment([q, ptr], Stroke::new(1.0, crate::style::snap()));
            }
        }
        let (caught, points) = near(all, ptr?);
        mark(painter, &points, caught.as_ref().and_then(place));
        caught
    }

    /// [`Self::constraints_2d`] in the 3D view, for the items drawn in their place (not those on an open door).
    /// Whether the click was one on a point.
    pub(super) fn constraints_3d(&mut self, resp: &egui::Response, painter: &Painter, prj: &mut openecraft_core::engine::CopyOnWrite<'_>, ei: usize, seen: &Seen3d, clicked: bool) -> bool {
        let e = &prj.layout.enclosures[ei];
        let shown = |id: u64| e.item(id).filter(|i| self.in_place_3d(e, i.face));
        let place = |r: &ConstraintRef| -> Option<(Pos2, f32)> { seen.at(e, constraints::point(prj, e, shown(r.item)?, &r.point)?) };
        for c in &e.constraints {
            let at: Option<Vec<Pos2>> = c.refs.iter().map(|r| place(r).map(|q| q.0)).collect();
            if let Some((at, text)) = at.zip(text(prj, e, c)) {
                draw(painter, &at, &text, color(c, holds(prj, e, c) == Some(true)));
            }
        }
        if self.tool != Tool::Constraint {
            return false;
        }
        let mut all = Vec::new();
        for item in e.items.iter().filter(|i| can_relate(i) && self.in_place_3d(e, i.face)) {
            for (point, on_face) in constraints::choices(prj, item) {
                if let Some((at, depth)) = seen.at(e, panel::face_point(e, item.face, on_face)) {
                    all.push(Near { r: ConstraintRef { item: item.id, point }, at, depth });
                }
            }
        }
        let ptr = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let caught = self.offer(painter, all, ptr, &|r| place(r).map(|q| q.0));
        self.status = self.constraint_hint();
        if let Some(r) = caught.filter(|_| clicked) {
            self.take_point(prj, ei, r);
            return true;
        }
        false
    }

    /// The constraints of the enclosure, or those of the item `of`: made, changed and deleted here.
    pub(super) fn constraints_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize, of: Option<u64>) {
        let e = &prj.layout.enclosures[ei];
        let shown: Vec<Constraint> = e.constraints.iter().filter(|c| of.is_none_or(|id| c.refs.iter().any(|r| r.item == id))).cloned().collect();
        let broken = shown.iter().filter(|c| c.driving && holds(prj, e, c) != Some(true)).count();
        let title = if broken == 0 { tr_fmt!("Constraints ({})", shown.len()) } else { tr_fmt!("Constraints ({}, {} broken)", shown.len(), broken) };
        let mut asked = None;
        let mut select = None;
        egui::CollapsingHeader::new(title).id_salt(("constraints", of.is_some())).default_open(!shown.is_empty()).show(ui, |ui| {
            self.making_row(ui);
            for c in &shown {
                ui.push_id(c.id, |ui| constraint_row(ui, prj, ei, c, &mut asked, &mut select));
            }
        });
        if let Some(ids) = select {
            self.selection = ids;
        }
        let list = &mut prj.layout.enclosures[ei].constraints;
        let failed = match asked {
            Some(Asked::Delete(id)) => {
                list.retain(|c| c.id != id);
                None
            }
            Some(Asked::Straight(id)) => {
                list.iter_mut().filter(|c| c.id == id && !needs_axis(c.kind)).for_each(|c| c.axis = None);
                None
            }
            Some(Asked::Change(id, to)) => list.iter_mut().find(|c| c.id == id).and_then(|c| constraints::change(c, to).err()),
            None => None,
        };
        if let Some(e) = failed {
            self.status = e;
        }
    }

    /// The kind of the next constraint and the tool that makes it.
    fn making_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("constraint_kind").selected_text(kind_title(self.making.kind)).show_ui(ui, |ui| {
                for kind in ConstraintKind::ALL {
                    if ui.selectable_label(self.making.kind == kind, kind_title(kind)).clicked() {
                        self.making = Making { kind, axis: self.making.axis, first: None };
                    }
                }
            });
            if takes_axis(self.making.kind) {
                if let Some(axis) = axis_choice(ui, "constraint_axis", self.making.axis(), needs_axis(self.making.kind)) {
                    self.making.axis = axis;
                }
            }
            let on = self.tool == Tool::Constraint;
            if ui.selectable_label(on, tr("Choose the points")).on_hover_text(tr("Click a point of the first item and one of the second, in the front view or the 3D view")).clicked() {
                self.set_tool(if on { Tool::Select } else { Tool::Constraint });
            }
        });
    }
}

/// The axes to choose from; `Some` when one was chosen.
fn axis_choice(ui: &mut egui::Ui, id: &str, now: Option<Axis>, needed: bool) -> Option<Option<Axis>> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id).selected_text(axis_title(now)).show_ui(ui, |ui| {
        for axis in std::iter::once(None).filter(|_| !needed).chain(Axis::ALL.into_iter().map(Some)) {
            if ui.selectable_label(now == axis, axis_title(axis)).clicked() && now != axis {
                chosen = Some(axis);
            }
        }
    });
    chosen
}

fn constraint_row(ui: &mut egui::Ui, prj: &Project, ei: usize, c: &Constraint, asked: &mut Option<Asked>, select: &mut Option<std::collections::BTreeSet<u64>>) {
    let e = &prj.layout.enclosures[ei];
    let state = holds(prj, e, c);
    let end = |r: &ConstraintRef| if e.item(r.item).is_some() { format!("{} ({})", panel::item_name(e, r.item), if r.point == constraints::ORIGIN { point_title("top_left") } else { point_title(&r.point) }) } else { tr("item gone").to_string() };
    ui.horizontal_wrapped(|ui| {
        let name = format!("{}: {}", kind_title(c.kind), c.refs.iter().map(end).collect::<Vec<_>>().join(" – "));
        if ui.link(name).on_hover_text(tr("Selects the items")).clicked() {
            *select = Some(c.refs.iter().map(|r| r.item).filter(|id| e.item(*id).is_some()).collect());
        }
        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
            *asked = Some(Asked::Delete(c.id));
        }
    });
    ui.indent("constraint", |ui| {
        ui.horizontal_wrapped(|ui| {
            if constraints::measures(c.kind) {
                let mut v = c.value;
                let field = egui::DragValue::new(&mut v).speed(0.5).max_decimals(2).suffix(if c.kind == ConstraintKind::Angle { "°" } else { " mm" });
                if ui.add(field).changed() {
                    let v = if c.kind == ConstraintKind::Distance { v.max(0.0) } else { v };
                    *asked = Some(Asked::Change(c.id, Change { value: Some(v), ..Default::default() }));
                }
            }
            if takes_axis(c.kind) {
                match axis_choice(ui, "axis", c.axis, needs_axis(c.kind)) {
                    Some(None) => *asked = Some(Asked::Straight(c.id)),
                    Some(axis) => *asked = Some(Asked::Change(c.id, Change { axis, ..Default::default() })),
                    None => {}
                }
            }
            let mut driving = c.driving;
            if ui.checkbox(&mut driving, tr("is to hold")).on_hover_text(tr("Off: it only measures and is not checked")).changed() {
                *asked = Some(Asked::Change(c.id, Change { driving: Some(driving), ..Default::default() }));
            }
            match text(prj, e, c) {
                Some(text) => ui.colored_label(color(c, state == Some(true)), text),
                None => ui.colored_label(crate::style::error(), tr("An item or a point of it is gone")),
            };
        });
    });
}

#[cfg(test)]
mod tests;
