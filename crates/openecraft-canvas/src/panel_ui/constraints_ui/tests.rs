use super::super::gpu3d::Camera;
use super::super::View;
use super::*;
use egui::PointerButton;
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::panel::{EnclosureExt, Face};
use openecraft_core::parts::PartsDb;

const VIEW: egui::Vec2 = egui::vec2(900.0, 1000.0);

/// A cabinet with two devices of 40 × 90 mm on its plate, 160 mm between their left edges.
fn cabinet() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let device = |id: u64, tag: &str, x: f32| PanelItem { id, kind: ItemKind::Device, tag: tag.into(), x, y: 500.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+C1".into(), width: 700.0, height: 900.0, depth: 300.0, items: vec![device(1, "-K1", 200.0), device(2, "-K2", 360.0)], ..Default::default() });
    prj
}

struct Bench {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    time: f64,
    texts: Vec<String>,
}

impl Bench {
    fn new(three_d: bool) -> Bench {
        let prj = cabinet();
        let an = Analysis::build(&prj);
        let view = if three_d { View::ThreeD } else { View::Front };
        let ui = PanelUi { offset: egui::Vec2::ZERO, zoom: 1.0, fit_pending: false, gpu_3d: false, view, ..Default::default() };
        let mut b = Bench { ctx: egui::Context::default(), ui, prj, an, time: 0.0, texts: Vec::new() };
        b.frame(Vec::new());
        b
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEW)), time: Some(self.time), events, ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        let three_d = ui.view == View::ThreeD;
        let mut out = self.ctx.run_ui(input, |x| {
            let prj = &mut CopyOnWrite::direct(prj);
            if three_d { ui.view_3d(x, prj, 0, an) } else { ui.front_view(x, prj, 0, an, &PartsDb::default()) }
        });
        out.textures_delta.clear();
        self.texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    }

    /// Where a point of an item is on the screen.
    fn screen(&self, id: u64, key: &str) -> Pos2 {
        let e = &self.prj.layout.enclosures[0];
        let item = e.item(id).unwrap();
        if self.ui.view != View::ThreeD {
            let (q, m) = (constraints::point_on_face(&self.prj, item, key).unwrap(), e.face_offset(Face::Plate));
            return Pos2::new(q[0] + m.x, q[1] + m.y);
        }
        let q = constraints::point(&self.prj, e, item, key).unwrap();
        let (eye, right, up, fwd) = self.ui.cam.unwrap().basis();
        let pose = self.ui.shown_3d(&self.prj, 0)[0].1;
        Camera { eye, right, up, fwd, f: VIEW.y * 1.3 }.project((VIEW / 2.0).to_pos2(), pose.apply([q[0], e.height - q[1], q[2]])).unwrap().0
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
    }

    fn made(&self) -> &[Constraint] {
        &self.prj.layout.enclosures[0].constraints
    }
}

#[test]
fn a_distance_made_from_two_points_is_seen_broken_after_a_move_in_both_views() {
    for three_d in [false, true] {
        let mut b = Bench::new(three_d);
        b.ui.making.kind = ConstraintKind::Distance;
        b.ui.choose_tool(Tool::Constraint);
        b.frame(Vec::new());
        let (one, two) = (b.screen(1, "top_right"), b.screen(2, "top_left"));
        b.click(one);
        assert!(b.made().is_empty(), "one point is no distance yet");
        b.click(two);
        assert_eq!(b.made().len(), 1, "3D: {three_d}");
        let c = b.made()[0].clone();
        assert_eq!(c.refs.iter().map(|r| r.item).collect::<Vec<_>>(), [1, 2]);
        assert!((c.value - 120.0).abs() < 0.01, "what is measured: {}", c.value);
        b.frame(Vec::new());
        assert_eq!(holds(&b.prj, &b.prj.layout.enclosures[0], &c), Some(true));
        assert!(b.texts.contains(&tr_fmt!("{} mm", 120)), "{:?}", b.texts);

        b.prj.layout.enclosures[0].items.iter_mut().find(|i| i.id == 2).unwrap().x += 30.0;
        b.frame(Vec::new());
        assert_eq!(holds(&b.prj, &b.prj.layout.enclosures[0], &c), Some(false));
        assert!(b.texts.contains(&tr_fmt!("{} instead of {}", tr_fmt!("{} mm", 150), tr_fmt!("{} mm", 120))), "{:?}", b.texts);
    }
}

#[test]
fn escape_gives_up_the_first_point_and_then_the_tool() {
    let mut b = Bench::new(false);
    b.ui.keys_active = true;
    b.ui.choose_tool(Tool::Constraint);
    b.frame(Vec::new());
    b.click(b.screen(1, "top_left"));
    // Another point of the same item takes its place, nothing is made.
    b.click(b.screen(1, "bottom_right"));
    assert_eq!((b.ui.making.first.as_ref().map(|r| r.point.as_str()), b.made().len()), (Some("bottom_right"), 0));
    let escape = || vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
    b.frame(escape());
    assert_eq!((b.ui.making.first.is_none(), &b.ui.tool), (true, &Tool::Constraint));
    b.frame(escape());
    assert_eq!(b.ui.tool, Tool::Select);
}

#[test]
fn each_kind_is_made_with_what_it_needs() {
    for kind in ConstraintKind::ALL {
        let mut prj = cabinet();
        let mut ui = PanelUi { making: Making { kind, ..Default::default() }, ..Default::default() };
        let mut write = CopyOnWrite::direct(&mut prj);
        let r = |item: u64| ConstraintRef { item, point: "top_left".into() };
        let one = ui.take_point(&mut write, 0, r(1));
        assert_eq!(one, kind == ConstraintKind::Fix);
        assert!(one || ui.take_point(&mut write, 0, r(2)), "{kind:?}: {}", ui.status);
        let e = &prj.layout.enclosures[0];
        let c = &e.constraints[0];
        assert_eq!((c.kind, c.axis.is_some()), (kind, needs_axis(kind)));
        // Those that measure hold as they are made; so does what stays in its place.
        assert_eq!(holds(&prj, e, c), Some(constraints::measures(kind) || kind == ConstraintKind::Fix), "{kind:?}");
    }
}

/// What is wider than the pane widened the rows below it: the button that deletes a constraint went out of reach.
#[test]
fn the_buttons_of_an_item_and_its_constraints_stay_within_a_narrow_pane() {
    let mut b = Bench::new(false);
    let refs = [1, 2].map(|item| ConstraintRef { item, ..Default::default() }).to_vec();
    b.prj.layout.enclosures[0].constraints.push(Constraint { id: 50, refs, ..Default::default() });
    b.ui.selection = [1].into();
    let mut texts: Vec<(String, Rect)> = Vec::new();
    for frame in 0..8 {
        let mut events = Vec::new();
        if frame == 2 {
            let pos = texts.iter().find(|t| t.0.starts_with(tr("Constraints"))).unwrap().1.center();
            events.push(egui::Event::PointerMoved(pos));
            events.extend([true, false].map(|pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }));
        }
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(260.0, 1400.0)));
        let input = egui::RawInput { screen_rect, time: Some(f64::from(frame)), events, ..Default::default() };
        let (ui, prj, an) = (&mut b.ui, &mut b.prj, &b.an);
        let mut out = b.ctx.run_ui(input, |x| ui.properties(x, prj, an, &PartsDb::default()));
        out.textures_delta.clear();
        texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect();
    }
    for name in [tr("Rotate"), tr("Delete"), tr("Choose the points"), kind_title(ConstraintKind::Coincide)] {
        let right = texts.iter().filter(|t| t.0.starts_with(name)).map(|t| t.1.right()).fold(0.0, f32::max);
        assert!(right > 0.0 && right <= 260.0, "{name} ends at {right}");
    }
}
