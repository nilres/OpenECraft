use super::*;
use crate::panel_ui::View;
use openecraft_core::engine::{CopyOnWrite, TypedOp};

const VIEW: egui::Rect = egui::Rect { min: Pos2::ZERO, max: egui::pos2(1200.0, 800.0) };

/// The demo with its door harness laid out in its enclosure, the 3D view open on it.
struct Bench {
    prj: Project,
    an: Analysis,
    ui: PanelUi,
    ctx: egui::Context,
    time: f64,
    /// The ops of each frame that changed the project.
    steps: Vec<Vec<TypedOp>>,
}

impl Bench {
    fn new() -> Bench {
        let mut prj = openecraft_core::sample::demo_project();
        let an = Analysis::build(&prj);
        topology::store(&mut prj, &an, "-WH1").unwrap();
        space::place(&mut prj, &an, "-WH1", 0).unwrap();
        let an = Analysis::build(&prj);
        let ui = PanelUi { view: View::ThreeD, ..Default::default() };
        let mut b = Bench { prj, an, ui, ctx: egui::Context::default(), time: 0.0, steps: Vec::new() };
        b.frame(vec![]);
        b
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.1;
        let input = egui::RawInput { screen_rect: Some(VIEW), time: Some(self.time), events, ..Default::default() };
        let (ui, an) = (&mut self.ui, &self.an);
        let mut prj = CopyOnWrite::new(&self.prj);
        self.ctx.run_ui(input, |u| ui.view_3d(u, &mut prj, 0, an)).textures_delta.clear();
        let ops = prj.ops();
        ops.iter().for_each(|op| op.apply(&mut self.prj).unwrap());
        if !ops.is_empty() {
            self.steps.push(ops);
        }
    }

    /// Takes the last step back.
    fn undo(&mut self) {
        let ops = self.steps.pop().expect("a step");
        ops.iter().rev().for_each(|op| op.inverse().apply(&mut self.prj).unwrap());
        self.an = Analysis::build(&self.prj);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        for k in 1..=4 {
            self.frame(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
        }
        self.frame(vec![button(to, false)]);
        self.frame(vec![]);
    }

    /// Splits the longest segment in the middle and selects its first part; gives the new node.
    fn split(&mut self) -> String {
        let t = self.an.harness_topology(&self.prj, &self.prj.harnesses[0]);
        let name = t.segments.iter().max_by(|a, b| a.physical.total_cmp(&b.physical)).unwrap().name.clone();
        let (node, _) = edit::split(&mut self.prj, &self.an, "-WH1", &name, 0.5).unwrap();
        self.an = Analysis::build(&self.prj);
        self.ui.select_segment(("-WH1".into(), name));
        self.frame(vec![]);
        node
    }

    fn screen(&self, q: V3) -> Pos2 {
        let (eye, right, up, fwd) = self.ui.cam.unwrap().basis();
        let camera = Camera { eye, right, up, fwd, f: VIEW.height() * 1.3 };
        let pos = panel::positions(&self.prj.layout);
        let shown = self.ui.shown_3d(&self.prj, 0);
        camera.project(VIEW.center(), crate::panel_ui::scene3d::layout_to_view(&self.prj, &shown, &pos, 0, None, q)).unwrap().0
    }
}

#[test]
fn a_new_node_dragged_onto_the_corner_of_the_plate_changes_the_cut_lengths() {
    let mut b = Bench::new();
    let lengths = |b: &Bench| b.an.harness_wires(&b.prj, &b.prj.harnesses[0]).iter().map(|w| w.length).collect::<Vec<_>>();
    let node = b.split();
    let before = lengths(&b);
    let stored = b.prj.harnesses.clone();
    let id = b.prj.harnesses[0].nodes.iter().find(|n| n.name == node).unwrap().id;
    let handle = b.ui.segment_edit.drawn.iter().find(|d| d.handle == SegmentHandle::Node(id)).expect("the new node has a handle").clone();
    assert!(handle.free);
    let shown = b.ui.shown_3d(&b.prj, 0);
    let corner = mounting_points(&b.prj, &shown, &panel::positions(&b.prj.layout))[0];
    let camera = b.ui.cam;
    b.drag(handle.screen, b.screen(corner));
    assert_eq!(b.ui.cam, camera, "the view stays");
    let h = &b.prj.harnesses[0];
    let at = add(h.nodes.iter().find(|n| n.id == id).unwrap().pos, space::origin(&b.prj.layout, h));
    assert!(dist(at, corner) < 0.2, "{at:?} {corner:?}");
    b.an = Analysis::build(&b.prj);
    assert_ne!(lengths(&b), before);
    // The whole drag is one step, and undo takes it back.
    assert_eq!(b.steps.len(), 1);
    b.undo();
    assert!(b.prj.harnesses == stored);
    assert_eq!(lengths(&b), before);
}

#[test]
fn a_view_only_looked_at_or_shut_has_no_handles() {
    let mut b = Bench::new();
    b.split();
    assert!(!b.ui.segment_edit.drawn.is_empty());
    b.ui.shut = Some("released".into());
    b.frame(vec![]);
    assert!(b.ui.segment_edit.drawn.is_empty());
    b.ui.shut = None;
    b.ui.look_only = true;
    b.frame(vec![]);
    assert!(b.ui.segment_edit.drawn.is_empty());
}

#[test]
fn a_node_on_a_device_is_not_dragged_off_it() {
    let mut b = Bench::new();
    let t = b.an.harness_topology(&b.prj, &b.prj.harnesses[0]);
    let on = b.prj.harnesses[0].nodes.iter().find(|n| n.item != 0).unwrap().id;
    let segment = t.segments.iter().find(|s| [s.start, s.end].iter().any(|&n| t.nodes[n].id == on)).unwrap();
    b.ui.select_segment(("-WH1".into(), segment.name.clone()));
    b.frame(vec![]);
    let handle = b.ui.segment_edit.drawn.iter().find(|d| d.handle == SegmentHandle::Node(on)).unwrap().clone();
    assert!(!handle.free);
    let before = b.prj.harnesses.clone();
    b.drag(handle.screen, handle.screen + egui::vec2(60.0, 30.0));
    assert!(b.prj.harnesses == before);
}

#[test]
fn a_segment_is_right_clicked_where_it_runs() {
    let mut b = Bench::new();
    b.split();
    let (_, t, i) = b.ui.segment_of(&b.prj, &b.an).unwrap();
    let at = topology::point_at(&t.segments[i].points, 0.25);
    let ptr = b.screen(at);
    let pos = panel::positions(&b.prj.layout);
    let shown = b.ui.shown_3d(&b.prj, 0);
    let (eye, right, up, fwd) = b.ui.cam.unwrap().basis();
    let camera = Camera { eye, right, up, fwd, f: VIEW.height() * 1.3 };
    let prj = b.prj.clone();
    b.ui.segment_clicked(&b.prj, &b.an, ptr, &|room, q| camera.project(VIEW.center(), crate::panel_ui::scene3d::layout_to_view(&prj, &shown, &pos, 0, room, q)).map(|s| s.0));
    let clicked = b.ui.segment_edit.clicked.unwrap();
    assert!((clicked.location - 0.25).abs() < 0.02, "{clicked:?}");
}

#[test]
fn deleting_takes_the_segment_selected() {
    let mut b = Bench::new();
    b.split();
    let (_, name) = b.ui.selected_segment.clone().unwrap();
    let n = b.prj.harnesses[0].segments.len();
    let key = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    b.frame(vec![egui::Event::PointerMoved(VIEW.center())]);
    b.frame(vec![key]);
    assert_eq!(b.prj.harnesses[0].segments.len(), n - 1);
    assert!(b.prj.harnesses[0].segments.iter().all(|s| s.name != name) && b.ui.selected_segment.is_none());
}
