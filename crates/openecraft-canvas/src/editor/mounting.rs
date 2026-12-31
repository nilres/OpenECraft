//! Editing on a mounting layout page (roadmap 4.8): the items of the enclosure are picked and
//! moved where the page draws them. The page keeps no copy of them: what is changed is the item
//! of the panel layout, which the 3D view draws too.

use super::*;
use crate::panel_ui::go_along;
use openecraft_core::panel::{self, Enclosure, PanelItem};
use openecraft_core::render::mounting_page::{self, FaceView};
use openecraft_core::routing3d::manual;

/// What is picked on a mounting layout page, and the drag under way.
#[derive(Default)]
pub(super) struct MountingEdit {
    /// The page the items were picked on (its id).
    page: u64,
    pub(super) selected: BTreeSet<u64>,
    drag: Option<ItemDrag>,
    /// The outlines to mark on the page; `true`: selected, else under the pointer.
    marks: Vec<(R, bool)>,
}

/// Items dragged on the page: where they stood, and how the page showed their face when the drag
/// began (the page is laid out anew with every change).
struct ItemDrag {
    view: FaceView,
    /// The point of the face grabbed.
    start: P,
    from: Vec<PanelItem>,
    routes: Option<manual::Before>,
}

impl MountingEdit {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

/// The items of a mounting layout page that were picked, for the panel layout view and its
/// properties.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutItems {
    /// Row of the enclosure.
    pub enclosure: usize,
    pub ids: BTreeSet<u64>,
    /// Double-clicked: the panel layout view is to come to the front.
    pub open: bool,
}

/// The face under `q` and the item there: the one right under it, else one within `reach`.
fn hit(e: &Enclosure, views: &[FaceView], q: P, reach: f32) -> Option<(FaceView, u64)> {
    let view = views.iter().find(|v| v.area.expand(reach).contains(q))?;
    let at = |tol: f32| crate::panel_ui::item_at(e, view.face, false, view.on_face(q), tol);
    let id = at(0.0).or_else(|| at(reach * view.scale()))?;
    Some((*view, id))
}

impl Editor {
    /// The items picked on the mounting layout page `page_i`; empty on another page.
    pub fn mounted_selection(&self, prj: &Project, page_i: usize) -> BTreeSet<u64> {
        let here = prj.pages.get(page_i).is_some_and(|pg| pg.id == self.mounting.page);
        if here { self.mounting.selected.clone() } else { BTreeSet::new() }
    }

    /// Picks items on the mounting layout page `page_i`, as the panel layout has them selected.
    pub fn pick_mounted(&mut self, prj: &Project, page_i: usize, ids: BTreeSet<u64>) {
        if let Some(pg) = prj.pages.get(page_i) {
            self.mounting = MountingEdit { page: pg.id, selected: ids, ..Default::default() };
        }
    }

    /// Whether the items of page `page_i` can be changed on it now.
    fn mounting_editable(&self, prj: &Project, page_i: usize) -> bool {
        matches!(prj.pages[page_i].kind, PageKind::Mounting(_)) && !prj.pages[page_i].locked && !self.read_only && self.tool == Tool::Select
    }

    /// Picks, moves, turns and removes the items on a mounting layout page. `keys`: the keys
    /// belong to the page.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mounting_page(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, an: &Analysis, page_i: usize, world: Option<P>, keys: bool, out: &mut CanvasOutput) {
        self.mounting.marks.clear();
        let page = prj.pages[page_i].id;
        let shown = if self.mounting_editable(prj, page_i) { mounting_page::views(prj, page_i) } else { None };
        let Some((ei, views)) = shown else {
            if self.mounting.page == page || self.mounting.drag.is_some() {
                self.mounting = MountingEdit::default();
            }
            return;
        };
        if self.mounting.page != page {
            self.mounting = MountingEdit { page, ..Default::default() };
        }
        let e = &prj.layout.enclosures[ei];
        self.mounting.selected.retain(|id| e.item(*id).is_some());
        let before = self.mounting.selected.clone();
        let reach = 5.0 / self.zoom;
        let hover = world.filter(|_| self.mounting.drag.is_none()).and_then(|q| hit(e, &views, q, reach));
        let gestures = crate::gestures::get(ui.ctx());
        let mods = ui.input(|i| i.modifiers);
        let add = gestures.held(Role::AddToSelection, mods);
        let pick = |id: u64| if gestures.held(Role::SingleItem, mods) { vec![id] } else { crate::panel_ui::with_group(e, id) };
        if resp.drag_started_by(PointerButton::Primary) {
            let pressed = ui.input(|i| i.pointer.press_origin()).map(|s| self.s2w(rect, s)).or(world);
            if let Some((q, (view, id))) = pressed.and_then(|q| Some((q, hit(e, &views, q, reach)?))) {
                if !self.mounting.selected.contains(&id) {
                    if !add {
                        self.mounting.selected.clear();
                    }
                    self.mounting.selected.extend(pick(id));
                }
                self.mounting.drag = Some(ItemDrag { view, start: view.on_face(q), from: e.items.clone(), routes: manual::Before::of(prj, ei) });
            }
        }
        if resp.clicked_by(PointerButton::Primary) || (resp.secondary_clicked() && hover.is_some_and(|(_, id)| !self.mounting.selected.contains(&id))) {
            match hover {
                Some((_, id)) if add => {
                    if !self.mounting.selected.remove(&id) {
                        self.mounting.selected.insert(id);
                    }
                }
                Some((_, id)) => self.mounting.selected = pick(id).into_iter().collect(),
                None if !add => self.mounting.selected.clear(),
                None => {}
            }
        }
        self.drag_items(ui, prj, an, ei, world, out);
        if keys && self.mounting.drag.is_none() {
            self.mounting_keys(ui, prj, an, ei);
        }
        if resp.hovered() && self.mounting.drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let open = resp.double_clicked_by(PointerButton::Primary) && hover.is_some();
        if open || self.mounting.selected != before {
            out.layout_items = Some(LayoutItems { enclosure: ei, ids: self.mounting.selected.clone(), open });
        }
        // As the page shows them after what was changed now.
        let views = if prj.written() { mounting_page::views(prj, page_i).map(|v| v.1).unwrap_or_default() } else { views };
        let e = &prj.layout.enclosures[ei];
        let hovered = hover.map(|h| h.1).filter(|id| !self.mounting.selected.contains(id));
        for (id, strong) in self.mounting.selected.iter().map(|id| (*id, true)).chain(hovered.map(|id| (id, false))) {
            let Some(it) = e.item(id) else { continue };
            if let Some(v) = views.iter().find(|v| v.face == it.face) {
                let r = it.rect();
                self.mounting.marks.push((R::from_points(v.at(r.min), v.at(r.max)), strong));
            }
        }
    }

    /// The items follow the pointer in steps of the grid of the panel layout.
    fn drag_items(&mut self, ui: &egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, ei: usize, world: Option<P>, out: &mut CanvasOutput) {
        let Some(drag) = &self.mounting.drag else { return };
        let (held, moved) = ui.input(|i| (i.pointer.button_down(PointerButton::Primary), i.pointer.delta() != Vec2::ZERO));
        if let Some(q) = world.filter(|_| held && moved) {
            let d = drag.view.on_face(q) - drag.start;
            let d = p(panel::snap(d.x), panel::snap(d.y));
            let ids: Vec<u64> = self.mounting.selected.iter().copied().collect();
            let mut e = prj.layout.enclosures[ei].clone();
            panel::move_items(&mut e, &drag.from, &ids, d);
            // A move by less than a step of the grid writes nothing.
            if e.items != prj.layout.enclosures[ei].items {
                prj.write().layout.enclosures[ei].items = e.items;
            }
            out.message = Some(format!("ΔX {:.0}  ΔY {:.0} mm", d.x, d.y));
        }
        if !held {
            let routes = self.mounting.drag.take().and_then(|d| d.routes);
            go_along(prj, an, routes.as_ref());
        }
    }

    /// Esc, Delete, Rotate and the arrow keys (a step of the grid of the panel layout each).
    fn mounting_keys(&mut self, ui: &egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, ei: usize) {
        if self.mounting.selected.is_empty() {
            return;
        }
        let sc = &self.shortcuts;
        let (esc, del, turn, d) = ui.input(|i| {
            let mut d = p(0.0, 0.0);
            for (a, step) in [(Action::NudgeLeft, p(-1.0, 0.0)), (Action::NudgeRight, p(1.0, 0.0)), (Action::NudgeUp, p(0.0, -1.0)), (Action::NudgeDown, p(0.0, 1.0))] {
                if sc.action_pressed(i, a) {
                    d = d + step * panel::SNAP;
                }
            }
            (i.key_pressed(Key::Escape), sc.cmd_pressed(i, Cmd::Delete), sc.cmd_pressed(i, Cmd::Rotate), d)
        });
        if esc {
            self.mounting.selected.clear();
        } else if del {
            self.remove_mounted(prj.write(), ei);
        } else if turn {
            self.turn_mounted(prj, an, ei);
        } else if d != p(0.0, 0.0) {
            let routes = manual::Before::of(prj, ei);
            let ids: Vec<u64> = self.mounting.selected.iter().copied().collect();
            let e = &mut prj.write().layout.enclosures[ei];
            let from = e.items.clone();
            panel::move_items(e, &from, &ids, d);
            go_along(prj, an, routes.as_ref());
        }
    }

    /// Takes the picked items out of the enclosure: devices go back to the devices to place.
    fn remove_mounted(&mut self, prj: &mut Project, ei: usize) {
        let ids: Vec<u64> = std::mem::take(&mut self.mounting.selected).into_iter().collect();
        panel::remove_items(&mut prj.layout.enclosures[ei], &ids);
    }

    fn turn_mounted(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis, ei: usize) {
        let routes = manual::Before::of(prj, ei);
        let ids: Vec<u64> = self.mounting.selected.iter().copied().collect();
        panel::rotate_items(&mut prj.write().layout.enclosures[ei], &ids);
        go_along(prj, an, routes.as_ref());
    }

    /// Marks what is picked and what lies under the pointer on a mounting layout page.
    pub(super) fn paint_mounting_marks(&self, painter: &Painter, rect: Rect, pal: &Palette) {
        for (r, strong) in &self.mounting.marks {
            let sr = Rect::from_min_max(self.w2s(rect, r.min), self.w2s(rect, r.max)).expand(1.5);
            let ink = if *strong { pal.selected } else { pal.selected.gamma_multiply(0.55) };
            painter.with_clip_rect(rect).rect_stroke(sr, 0.0, Stroke::new(if *strong { 2.0 } else { 1.5 }, ink), egui::StrokeKind::Outside);
        }
    }
}

#[cfg(test)]
mod tests;
