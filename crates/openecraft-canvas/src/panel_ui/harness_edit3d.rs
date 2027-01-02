//! Editing the bundle of a harness in the 3D view: the handles of the segment selected (its nodes and the points of its
//! curve) are dragged, also onto the mounting points of plates and items; the context menu splits and joins segments, draws
//! new ones, puts protections and fixings on them, closes them and leads wires through them.

use super::gpu3d::Camera;
use super::routing_ui::pick;
use super::PanelUi;
use egui::{Color32, Pos2, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::geom::{p, P};
use openecraft_core::harness::{edit, joined, rules, space, topology, Fixing, FixingKind, Place, Protection, ProtectionKind, Wired};
use openecraft_core::model::routing3d::Take;
use openecraft_core::model::Project;
use openecraft_core::panel::{self, pairs, Face, SitePose};
use openecraft_core::parts::vec3::{add, dist, dot, sub, V3};
use openecraft_i18n::{tr, tr_fmt};

/// A handle of a segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SegmentHandle {
    /// A node, by its ID.
    Node(u64),
    /// A point of the curve between the nodes.
    Point(usize),
}

/// A handle as it was drawn: on the screen, in layout and in view coordinates, its depth, and whether it can be dragged (a
/// node mounted on a device goes with that).
#[derive(Clone, Debug)]
struct Drawn {
    screen: Pos2,
    handle: SegmentHandle,
    at: V3,
    view: V3,
    depth: f32,
    free: bool,
}

#[derive(Clone, Debug)]
pub(super) struct SegmentDrag {
    from: Drawn,
    to: V3,
}

/// Where the segment selected was right-clicked: along its length and on which handle.
#[derive(Clone, Copy, Debug)]
struct Clicked {
    location: f32,
    handle: Option<SegmentHandle>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SegmentEdit {
    drawn: Vec<Drawn>,
    pub drag: Option<SegmentDrag>,
    clicked: Option<Clicked>,
}

/// What the handles need of a frame of the 3D view.
pub(super) struct Seen<'a> {
    pub shown: &'a [(usize, SitePose)],
    pub pos: &'a [V3],
    pub to_view: &'a dyn Fn(Option<usize>, V3) -> V3,
    pub camera: &'a Camera,
    pub centre: Pos2,
}

impl SegmentEdit {
    fn near(&self, at: Pos2) -> Option<&Drawn> {
        self.drawn.iter().filter(|d| d.screen.distance(at) <= pick()).min_by(|a, b| a.screen.distance(at).total_cmp(&b.screen.distance(at)))
    }

    /// Takes the handle at `origin` (where it was drawn in the last frame).
    pub fn start(&mut self, origin: Pos2) {
        self.drag = self.near(origin).filter(|d| d.free).map(|d| SegmentDrag { from: d.clone(), to: d.at });
    }
}

/// The mounting points of the plates and items of the enclosures shown, layout coordinates.
fn mounting_points(prj: &Project, shown: &[(usize, SitePose)], pos: &[V3]) -> Vec<V3> {
    let mut out = Vec::new();
    for &(k, _) in shown {
        let e = &prj.layout.enclosures[k];
        let on = |face: Face, at: [f32; 3]| add(panel::face_point(e, face, at), pos[k]);
        out.extend(pairs::face_points(e, Face::Plate).into_iter().map(|m| on(Face::Plate, m.at)));
        for it in e.items.iter().filter(|it| it.face != Face::Door) {
            out.extend(pairs::receivers(it, &prj.parts).into_iter().filter(|m| m.to.is_none()).map(|m| on(it.face, m.at)));
        }
    }
    out
}

impl PanelUi {
    /// Draws the handles of the segment selected and moves the one dragged; gives the handle dropped and where.
    pub(super) fn segment_handles(&mut self, ui: &egui::Ui, resp: &egui::Response, painter: &egui::Painter, prj: &Project, an: &Analysis, seen: &Seen) -> Option<(SegmentHandle, V3)> {
        self.segment_edit.drawn.clear();
        // Nothing is edited in a view only looked at.
        let Some((h, t, i)) = self.segment_of(prj, an).filter(|_| !self.look_only && self.shut.is_none()) else {
            self.segment_edit.drag = None;
            return None;
        };
        let segment = &t.segments[i];
        let room = space::space_of(&prj.layout, h).filter(|k| prj.layout.enclosures[*k].is_room());
        let view = |q: V3| (seen.to_view)(room, q);
        let screen = |v: V3| seen.camera.project(seen.centre, v);
        if let (Some(drag), Some(ptr)) = (&mut self.segment_edit.drag, ui.input(|i| i.pointer.hover_pos()).or_else(|| resp.interact_pointer_pos())) {
            let moved = sub(seen.camera.unproject(ptr - seen.centre, drag.from.depth), drag.from.view);
            let from = drag.from.at;
            let axis = |k: usize| {
                let mut q = from;
                q[k] += 1.0;
                sub(view(q), view(from))
            };
            drag.to = std::array::from_fn(|k| from[k] + dot(moved, axis(k)));
            // A mounting point under the pointer takes it.
            let mut points: Vec<(f32, V3)> = mounting_points(prj, seen.shown, seen.pos).into_iter().filter_map(|q| Some((screen(view(q))?.0.distance(ptr), q))).filter(|(d, _)| *d <= pick()).collect();
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, q)) = points.first() {
                drag.to = *q;
                if let Some((s, _)) = screen(view(*q)) {
                    painter.circle_stroke(s, 2.0 * pick(), Stroke::new(2.0, super::wire_highlight()));
                }
            }
            ui.ctx().request_repaint();
        }
        let dragged = self.segment_edit.drag.as_ref().map(|d| (d.from.handle, d.to));
        let last = segment.points.len() - 1;
        let points: Vec<(SegmentHandle, V3, bool)> = segment
            .points
            .iter()
            .enumerate()
            .map(|(k, q)| {
                let (handle, free) = match k {
                    0 => node_handle(h, t.nodes[segment.start].id),
                    k if k == last => node_handle(h, t.nodes[segment.end].id),
                    k => (SegmentHandle::Point(k - 1), true),
                };
                (handle, dragged.filter(|d| d.0 == handle).map_or(*q, |d| d.1), free)
            })
            .collect();
        // The curve as it will be.
        if dragged.is_some() {
            for w in points.windows(2) {
                if let (Some(a), Some(b)) = (screen(view(w[0].1)), screen(view(w[1].1))) {
                    painter.line_segment([a.0, b.0], Stroke::new(2.0, super::wire_highlight()));
                }
            }
        }
        for (handle, at, free) in points {
            let v = view(at);
            let Some((s, depth)) = screen(v) else { continue };
            let fill = if dragged.is_some_and(|d| d.0 == handle) { super::wire_highlight() } else { Color32::WHITE };
            match (handle, free) {
                (_, false) => _ = painter.circle_filled(s, crate::env::grip_size() * 0.5, super::wire_highlight()),
                (SegmentHandle::Node(_), true) => _ = painter.circle(s, crate::env::grip_size() * 0.9, fill, Stroke::new(2.0, super::wire_highlight())),
                (SegmentHandle::Point(_), true) => _ = painter.circle(s, crate::env::grip_size() * 0.6, fill, Stroke::new(1.5, super::wire_highlight())),
            }
            self.segment_edit.drawn.push(Drawn { screen: s, handle, at, view: v, depth, free });
        }
        if ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
            return None;
        }
        self.segment_edit.drag.take().filter(|d| dist(d.to, d.from.at) > 0.01).map(|d| (d.from.handle, d.to))
    }

    /// The segment selected: its harness, the topology and its index there.
    fn segment_of<'a>(&self, prj: &'a Project, an: &Analysis) -> Option<(&'a openecraft_core::harness::Harness, std::sync::Arc<topology::Topology>, usize)> {
        let (tag, name) = self.selected_segment.as_ref()?;
        let h = prj.harnesses.iter().find(|h| h.tag == *tag && !h.nodes.is_empty())?;
        let t = an.harness_topology(prj, h);
        let i = t.segments.iter().position(|s| s.name == *name)?;
        Some((h, t, i))
    }

    /// A handle dropped at `to` (layout coordinates).
    pub(super) fn move_handle(&mut self, prj: &mut Project, an: &Analysis, handle: SegmentHandle, to: V3) {
        let Some((tag, name)) = self.selected_segment.clone() else { return };
        let to = to.map(|v| (v * 10.0).round() / 10.0);
        match handle {
            SegmentHandle::Node(id) => edit::move_node(prj, an, &tag, id, to),
            SegmentHandle::Point(k) => edit::move_point(prj, &tag, &name, k, to),
        }
    }

    /// Remembers where the segment selected was right-clicked (`screen`: a layout point on the screen).
    pub(super) fn segment_clicked(&mut self, prj: &Project, an: &Analysis, ptr: Pos2, screen: &dyn Fn(Option<usize>, V3) -> Option<Pos2>) {
        self.segment_edit.clicked = None;
        let Some((h, t, i)) = self.segment_of(prj, an).filter(|_| !self.look_only) else { return };
        let room = space::space_of(&prj.layout, h).filter(|k| prj.layout.enclosures[*k].is_room());
        let points = &t.segments[i].points;
        let flat = |_: (), q: V3| -> Option<P> { screen(room, q).map(|s| p(s.x, s.y)) };
        let Some((at, _)) = super::routing_ui::nearest_on(points.windows(2).map(|w| ((), w[0], w[1])), flat, p(ptr.x, ptr.y)) else { return };
        let mut run = 0.0;
        let mut best = (f32::INFINITY, 0.0);
        for w in points.windows(2) {
            let (len, to) = (dist(w[0], w[1]), dist(w[0], at));
            // How far the point lies off this stretch.
            let off = to + dist(at, w[1]) - len;
            if off < best.0 {
                best = (off, run + to);
            }
            run += len;
        }
        let handle = self.segment_edit.near(ptr).map(|d| d.handle);
        self.segment_edit.clicked = Some(Clicked { location: (best.1 / run.max(1e-6)).clamp(0.0, 1.0), handle });
    }

    /// The entries of the context menu for the segment right-clicked.
    pub(super) fn segment_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis) {
        let (Some(at), Some((tag, name))) = (self.segment_edit.clicked, self.selected_segment.clone()) else { return };
        let Some((h, t, i)) = self.segment_of(prj, an) else { return };
        let (segment, hid) = (t.segments[i].clone(), h.id);
        let wires = an.harness_wires(prj, h);
        let node = match at.handle {
            Some(SegmentHandle::Node(id)) => t.nodes.iter().find(|n| n.id == id).cloned(),
            _ => None,
        };
        let put = |prj: &mut CopyOnWrite<'_>, f: &mut dyn FnMut(&mut openecraft_core::harness::Harness)| {
            if let Some(h) = prj.write().harnesses.iter_mut().find(|h| h.id == hid) {
                f(h);
            }
        };
        let mut done: Option<String> = None;
        if let Some(n) = &node {
            if ui.button(tr("Join the segments here")).clicked() {
                done = Some(match edit::join(prj.write(), an, &tag, &n.name) {
                    Ok(left) => {
                        self.selected_segment = Some((tag.clone(), left.clone()));
                        tr_fmt!("Segments joined to {}", left)
                    }
                    Err(e) => e,
                });
            }
            ui.menu_button(tr("New segment to"), |ui| {
                for other in t.nodes.iter().filter(|o| o.id != n.id) {
                    if ui.button(node_text(other)).clicked() {
                        if let Some(new) = edit::connect(prj.write(), &tag, n.id, other.id) {
                            self.selected_segment = Some((tag.clone(), new.clone()));
                            done = Some(tr_fmt!("Segment {} added", new));
                        }
                    }
                }
            });
        } else if ui.button(tr("Split the segment here")).clicked() {
            done = Some(match edit::split(prj.write(), an, &tag, &name, at.location) {
                Ok((node, new)) => tr_fmt!("Node {} and segment {} added", node, new),
                Err(e) => e,
            });
        }
        ui.menu_button(tr("Add a fixing here"), |ui| {
            for kind in FixingKind::ALL {
                if ui.button(kind.title()).clicked() {
                    let id = prj.write().new_id();
                    put(prj, &mut |h| {
                        let name = edit::free_name("F", h.fixings.iter().map(|f| f.name.as_str()));
                        done = Some(tr_fmt!("Fixing {} added", name));
                        h.fixings.push(Fixing { id, name, kind, segment: Place::Id(segment.id), location: at.location, ..Default::default() });
                    });
                }
            }
        });
        ui.menu_button(tr("Add a protection"), |ui| {
            for kind in ProtectionKind::ALL {
                if ui.button(kind.title()).clicked() {
                    let id = prj.write().new_id();
                    put(prj, &mut |h| {
                        let name = edit::free_name("P", h.protections.iter().map(|p| p.name.as_str()));
                        done = Some(tr_fmt!("Protection {} added", name));
                        h.protections.push(Protection { id, name, kind, segment: Place::Id(segment.id), start: 0.0, end: 1.0, ..Default::default() });
                    });
                }
            }
        });
        for (title, take) in [(tr("Lead a wire through it"), Take::Through), (tr("Keep a wire out of it"), Take::Avoid)] {
            let of: Vec<String> = (0..wires.len()).filter(|k| wires[*k].cable.is_empty() && segment.wires.contains(k) == (take == Take::Avoid)).map(|k| format!("{}|{}", joined(&wires[k].from), joined(&wires[k].to))).collect();
            ui.add_enabled_ui(!of.is_empty(), |ui| {
                ui.menu_button(title, |ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for key in &of {
                            let wire = key.replace('|', " – ");
                            if ui.button(&wire).clicked() {
                                rules::lead(prj.write(), key, take, segment.id);
                                done = Some(tr_fmt!("Routing rule set for the wire {}", wire));
                            }
                        }
                    });
                });
            });
        }
        let mut closed = segment.closed;
        if ui.checkbox(&mut closed, tr("Closed: nothing is routed along it")).clicked() {
            put(prj, &mut |h| h.segments.iter_mut().filter(|s| s.id == segment.id).for_each(|s| s.closed = closed));
            done = Some(String::new());
        }
        if ui.button(tr("Delete the segment")).clicked() {
            put(prj, &mut |h| h.segments.retain(|s| s.id != segment.id));
            self.selected_segment = None;
            done = Some(tr_fmt!("Segment {} deleted", name));
        }
        ui.separator();
        if let Some(status) = done {
            if !status.is_empty() {
                self.status = status;
            }
            self.segment_edit.clicked = None;
            ui.close();
        }
    }
}

/// The handle of the node `id`, and whether it can be dragged: one on a device goes with that.
fn node_handle(h: &openecraft_core::harness::Harness, id: u64) -> (SegmentHandle, bool) {
    (SegmentHandle::Node(id), h.nodes.iter().any(|n| n.id == id && n.item == 0))
}

/// A node in a menu: its name and its connectors.
fn node_text(n: &topology::Node) -> String {
    if n.connectors.is_empty() { n.name.clone() } else { format!("{} ({})", n.name, n.connectors.join(", ")) }
}

#[cfg(test)]
mod tests;
