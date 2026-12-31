use super::super::gpu3d::Camera;
use super::*;
use egui::vec2;
use openecraft_core::analysis::Analysis;
use openecraft_core::parts::vec3::Orbit;

const DEVICE: u64 = 2;
const RAIL: u64 = 1;
const PLATE: u64 = 5;

/// A cabinet with a rail (100 … 500 across at y 217.5) and a loose device of 40 × 90 mm below it.
fn cabinet() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let rail = PanelItem { id: RAIL, kind: ItemKind::Rail, x: 100.0, y: 200.0, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    let device = PanelItem { id: DEVICE, kind: ItemKind::Device, tag: "-K1".into(), x: 200.0, y: 500.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+C1".into(), width: 700.0, height: 900.0, depth: 300.0, items: vec![rail, device], ..Default::default() });
    prj
}

struct Bench {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    time: f64,
    three_d: bool,
}

/// Where a rail is taken: beside the device on it, on its upper edge (its middle has slots).
const FLANGE: [f32; 2] = [60.0, -15.0];
const VIEW: egui::Vec2 = egui::vec2(900.0, 1000.0);

impl Bench {
    fn new(prj: Project, three_d: bool) -> Bench {
        let an = Analysis::build(&prj);
        let view = if three_d { super::super::View::ThreeD } else { super::super::View::Front };
        let ui = PanelUi { offset: egui::Vec2::ZERO, zoom: 1.0, fit_pending: false, gpu_3d: false, view, ..Default::default() };
        let mut b = Bench { ctx: egui::Context::default(), ui, prj, an, time: 0.0, three_d };
        b.frame(Vec::new());
        b
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEW)), time: Some(self.time), events, ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        self.ctx
            .run_ui(input, |x| {
                let prj = &mut CopyOnWrite::direct(prj);
                if self.three_d { ui.view_3d(x, prj, 0, an) } else { ui.front_view(x, prj, 0, an, &PartsDb::default()) }
            })
            .textures_delta
            .clear();
    }

    /// Where a point of the mounting plate (x, y, distance from it) is on the screen.
    fn screen(&self, v: V3) -> Pos2 {
        let e = &self.prj.layout.enclosures[0];
        if !self.three_d {
            let m = e.face_offset(Face::Plate);
            return Pos2::new(v[0] + m.x, v[1] + m.y);
        }
        let q = panel::face_point(e, Face::Plate, v);
        let (eye, right, up, fwd) = self.ui.cam.unwrap().basis();
        let pose = self.ui.shown_3d(&self.prj, 0)[0].1;
        Camera { eye, right, up, fwd, f: VIEW.y * 1.3 }.project((VIEW / 2.0).to_pos2(), pose.apply([q[0], e.height - q[1], q[2]])).unwrap().0
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }

    fn key(&mut self, key: egui::Key) {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    }

    fn item(&self, id: u64) -> &PanelItem {
        self.prj.layout.enclosures[0].item(id).unwrap()
    }

    /// Takes an item in the middle of its front, `aside` from there, and moves it by `(dx, dy)`
    /// mm without releasing it; where the pointer is then.
    fn take(&mut self, id: u64, aside: [f32; 2], dx: f32, dy: f32) -> Pos2 {
        let it = self.item(id).clone();
        let at = [it.x + it.w / 2.0 + aside[0], it.y + it.h / 2.0 + aside[1], it.z + it.d];
        let (from, to) = (self.screen(at), self.screen([at[0] + dx, at[1] + dy, at[2]]));
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.button(from, true);
        self.frame(vec![egui::Event::PointerMoved(from + (to - from) / 2.0)]);
        self.frame(vec![egui::Event::PointerMoved(to)]);
        to
    }

    fn pair(&self, id: u64) -> (u64, &str, &str) {
        let it = self.item(id);
        (it.mounted_on, &it.pair.handle, &it.pair.receiver)
    }

    fn holds(&self, id: u64) -> Option<bool> {
        pairs::holds(&self.prj.layout.enclosures[0], self.item(id), &self.prj.parts)
    }
}

#[test]
fn a_device_is_dragged_by_its_left_edge_onto_the_end_of_a_rail_in_both_views() {
    for three_d in [false, true] {
        let mut b = Bench::new(cabinet(), three_d);
        b.ui.selection = [DEVICE].into();
        let before = b.prj.clone();
        // The left edge 3 mm beside the end of the rail, 2 mm below its middle.
        let to = b.take(DEVICE, [0.0; 2], -97.0, -325.5);
        let drag = if three_d { &b.ui.drag_3d.as_ref().unwrap().drag } else { b.ui.drag.as_ref().unwrap() };
        let aim = drag.aim.clone().unwrap();
        assert_eq!(aim.caught.as_ref().map(|c| (c.support, c.receiver.as_ref())), Some((RAIL, pairs::START)), "3D {three_d}: {aim:?}");
        assert!(!aim.points.is_empty() && b.ui.status.contains(&point_title(pairs::START)), "{}", b.ui.status);
        if three_d {
            assert_eq!(b.prj, before, "written when it is dropped");
        }
        b.button(to, false);
        assert_eq!(b.pair(DEVICE), (RAIL, pairs::START, pairs::START), "3D {three_d}");
        assert_eq!(b.holds(DEVICE), Some(true));
        assert!(b.item(DEVICE).seated_on(b.item(RAIL)));
        assert!((b.item(DEVICE).x - 100.0).abs() < 1e-3);
        assert!(!b.ui.busy());
        // The next drag takes it by the handle of its pair; away from the point the pair ends.
        let to = b.take(DEVICE, [0.0; 2], 150.0, 0.0);
        b.button(to, false);
        assert_eq!((b.pair(DEVICE), b.item(DEVICE).x), ((RAIL, "", ""), 250.0), "3D {three_d}: along the rail");
    }
}

#[test]
fn the_key_takes_the_next_handle_while_the_pointer_rests() {
    for three_d in [false, true] {
        let mut b = Bench::new(cabinet(), three_d);
        b.ui.selection = [DEVICE].into();
        // The right edge near the right end of the rail: the left one is near to nothing there.
        let to = b.take(DEVICE, [0.0; 2], 263.0, -325.5);
        b.key(egui::Key::A);
        b.key(egui::Key::A);
        b.button(to, false);
        assert_eq!(b.pair(DEVICE), (RAIL, pairs::END, pairs::END), "3D {three_d}");
        assert_eq!(b.item(DEVICE).x, 460.0);
        assert_eq!(b.ui.handle.as_deref(), Some(pairs::END), "kept for the next item");
    }
}

#[test]
fn a_point_passed_over_leaves_nothing_behind() {
    let mut b = Bench::new(cabinet(), false);
    let to = b.take(DEVICE, [0.0; 2], -97.0, -325.5);
    assert!(b.ui.drag.as_ref().unwrap().aim.as_ref().unwrap().caught.is_some());
    b.frame(vec![egui::Event::PointerMoved(to + vec2(97.0, 305.5))]);
    b.button(to + vec2(97.0, 305.5), false);
    let it = b.item(DEVICE);
    assert_eq!((it.x, it.y, it.z, it.mounted_on, it.seated_on_rail, it.pair.is_empty()), (200.0, 480.0, 0.0, 0, false, true));
}

#[test]
fn a_device_dragged_from_its_plate_over_a_rail_back_onto_the_plate_is_mounted_on_it_still() {
    let mut prj = with_plate();
    pairs::mount(&mut prj.layout.enclosures[0], &[], DEVICE, Some(PLATE), "middle", "middle", None).unwrap();
    let mut b = Bench::new(prj, false);
    let to = b.take(DEVICE, [0.0; 2], 40.0, -482.5);
    assert_eq!(b.item(DEVICE).mounted_on, RAIL);
    b.frame(vec![egui::Event::PointerMoved(to + vec2(-140.0, 432.5))]);
    b.button(to + vec2(-140.0, 432.5), false);
    let it = b.item(DEVICE);
    assert_eq!((it.x, it.y, it.z, it.mounted_on, it.seated_on_rail, it.pair.is_empty()), (155.0, 605.0, 3.0, PLATE, false, true));
}

/// The cabinet with a mounting plate at 50, 600 and the device on the rail.
fn with_plate() -> Project {
    let mut prj = cabinet();
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { id: PLATE, kind: ItemKind::MountingPlate, x: 50.0, y: 600.0, w: 450.0, h: 200.0, d: 3.0, ..Default::default() });
    pairs::mount(e, &[], DEVICE, Some(RAIL), pairs::START, pairs::START, None).unwrap();
    prj
}

#[test]
fn a_rail_dragged_onto_the_corner_of_a_plate_takes_its_devices_along() {
    for three_d in [false, true] {
        let mut b = Bench::new(with_plate(), three_d);
        b.ui.selection = [RAIL].into();
        // Its left end 2 mm beside the corner of the plate.
        let to = b.take(RAIL, FLANGE, -48.0, 384.5);
        b.button(to, false);
        assert_eq!(b.pair(RAIL), (PLATE, "left", "top_left"), "3D {three_d}");
        assert_eq!((b.item(RAIL).x, b.item(RAIL).center().y, b.item(RAIL).z), (50.0, 600.0, 3.0));
        // The device is still on the end of its rail.
        assert_eq!((b.pair(DEVICE), b.holds(DEVICE)), ((RAIL, pairs::START, pairs::START), Some(true)), "3D {three_d}");
        // The plate takes both along.
        b.ui.selection = [PLATE].into();
        let to = b.take(PLATE, [0.0; 2], 30.0, -60.0);
        b.button(to, false);
        assert_eq!((b.item(PLATE).x, b.item(PLATE).y), (80.0, 540.0), "3D {three_d}");
        assert_eq!((b.holds(RAIL), b.holds(DEVICE)), (Some(true), Some(true)), "3D {three_d}");
        // Dragged off the plate the rail is on the face again.
        b.ui.selection = [RAIL].into();
        let to = b.take(RAIL, FLANGE, 0.0, -300.0);
        b.button(to, false);
        assert_eq!((b.pair(RAIL), b.item(RAIL).z), ((0, "", ""), 0.0), "3D {three_d}");
        assert_eq!(b.holds(DEVICE), Some(true), "3D {three_d}");
    }
}

#[test]
fn a_neighbour_nearer_than_the_point_keeps_the_device_flush() {
    let mut prj = cabinet();
    // Its right edge 2 mm beside the middle of the rail.
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { id: 7, tag: "-K2".into(), x: 262.0, ..e.items[1].clone() });
    let rail = e.items[0].clone();
    e.items[2].seat_on(&rail);
    let mut b = Bench::new(prj, false);
    // The left edge at the neighbour: 2 mm from the middle of the rail.
    let to = b.take(DEVICE, [0.0; 2], 102.0, -325.5);
    b.button(to, false);
    assert_eq!((b.item(DEVICE).x, b.pair(DEVICE)), (302.0, (RAIL, "", "")));
}

#[test]
fn a_drag_beside_the_selection_or_in_an_assistant_turns_the_view() {
    for (selected, look_only) in [(false, false), (true, true)] {
        let mut b = Bench::new(cabinet(), true);
        if selected {
            b.ui.selection = [DEVICE].into();
        }
        b.ui.look_only = look_only;
        let (before, cam): (Project, Orbit) = (b.prj.clone(), b.ui.cam.unwrap());
        let to = b.take(DEVICE, [0.0; 2], -97.0, -325.5);
        assert!(b.ui.drag_3d.is_none());
        b.button(to, false);
        assert!(b.prj == before && b.ui.cam != Some(cam));
    }
}

#[test]
fn a_device_placed_hangs_on_the_pointer_by_its_handle_in_both_views() {
    for three_d in [false, true] {
        let mut b = Bench::new(cabinet(), three_d);
        b.ui.tool = Tool::PlaceDevice("-K9".into());
        let end = b.screen([102.0, 218.0, 7.5]);
        b.frame(vec![egui::Event::PointerMoved(end)]);
        assert!(b.ui.status.contains(&point_title(pairs::START)), "{}", b.ui.status);
        b.button(end, true);
        b.button(end, false);
        let it = b.prj.layout.find_device("-K9").unwrap();
        assert_eq!((it.1.mounted_on, it.1.pair.handle.as_str(), it.1.pair.receiver.as_str(), it.1.x), (RAIL, pairs::START, pairs::START, 100.0), "3D {three_d}");
        // Elsewhere it goes where its handle was held, on the grid.
        b.ui.tool = Tool::PlaceDevice("-K10".into());
        let free = b.screen([400.0, 600.0, 0.0]);
        b.frame(vec![egui::Event::PointerMoved(free)]);
        b.button(free, true);
        b.button(free, false);
        let it = b.prj.layout.find_device("-K10").unwrap().1;
        assert!((it.x - 400.0).abs() <= 2.5 && (it.center().y - 600.0).abs() <= 2.5 && it.pair.is_empty() && it.mounted_on == 0, "3D {three_d}: {it:?}");
    }
}

#[test]
fn an_accessory_is_placed_on_the_corner_of_a_device() {
    let mut b = Bench::new(cabinet(), false);
    b.ui.tool = Tool::Accessory("NO.PART".into());
    b.ui.handle = Some("top_left".into());
    let corner = b.screen([201.0, 502.0, 0.0]);
    b.frame(vec![egui::Event::PointerMoved(corner)]);
    b.button(corner, true);
    b.button(corner, false);
    let id = *b.ui.selection.first().unwrap();
    assert_eq!((b.pair(id), b.holds(id)), ((DEVICE, "top_left", "top_left"), Some(true)));
}

#[test]
fn the_properties_offer_the_points_and_change_the_pair() {
    let mut b = Bench::new(with_plate(), false);
    let e = &b.prj.layout.enclosures[0];
    let clip = offered(e, &[], b.item(DEVICE), pairs::START);
    assert_eq!(clip.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>(), [pairs::LINE, pairs::START, pairs::CENTER, pairs::END].map(|k| (RAIL, k)));
    // A back goes on a surface: the rail offers none, the face its nine points.
    assert!(offered(e, &[], b.item(DEVICE), "middle").iter().all(|o| o.0 == 0));
    // The rail grew at its left end: the pair no longer holds until it is chosen again.
    let rail = b.prj.layout.enclosures[0].items.iter_mut().find(|i| i.id == RAIL).unwrap();
    (rail.x, rail.w) = (60.0, 440.0);
    assert_eq!(b.holds(DEVICE), Some(false));
    let on = |key: &str| PairAsk { handle: pairs::START.into(), on: Some((RAIL, key.into())) };
    b.ui.pair_asked(&mut b.prj, 0, DEVICE, on(pairs::START));
    assert_eq!((b.item(DEVICE).x, b.holds(DEVICE)), (60.0, Some(true)));
    // On no point it stays where it is.
    b.ui.pair_asked(&mut b.prj, 0, DEVICE, PairAsk { handle: pairs::START.into(), on: None });
    assert_eq!((b.item(DEVICE).x, b.pair(DEVICE)), (60.0, (RAIL, "", "")));
    // A point it cannot be on is told and changes nothing.
    b.ui.pair_asked(&mut b.prj, 0, DEVICE, on(pairs::END));
    assert!(b.item(DEVICE).x == 60.0 && !b.ui.status.is_empty());
}

#[test]
fn drawing_the_properties_changes_no_pair() {
    let mut b = Bench::new(with_plate(), false);
    let before = b.prj.clone();
    for id in [DEVICE, RAIL, PLATE] {
        b.ui.selection = [id].into();
        let (ui, prj, an) = (&mut b.ui, &mut b.prj, &b.an);
        b.ctx.run_ui(egui::RawInput::default(), |x| ui.properties(x, prj, an, &PartsDb::default())).textures_delta.clear();
    }
    assert_eq!(b.prj, before);
}

#[test]
fn a_drag_in_the_3d_view_goes_on_while_the_whole_view_is_drawn_and_ends_with_the_button() {
    let mut b = Bench::new(cabinet(), true);
    b.ui.selection = [DEVICE].into();
    let to = b.take(DEVICE, [0.0; 2], -97.0, -325.5);
    let whole = |b: &mut Bench, view, events| {
        b.ui.view = view;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEW)), events, ..Default::default() };
        let (ui, prj, an) = (&mut b.ui, &mut b.prj, &b.an);
        b.ctx.run_ui(input, |x| ui.canvas_on(x, &mut CopyOnWrite::direct(prj), an, &PartsDb::default())).textures_delta.clear();
    };
    let before = b.prj.clone();
    whole(&mut b, super::super::View::ThreeD, Vec::new());
    whole(&mut b, super::super::View::Front, Vec::new());
    assert!(b.ui.drag_3d.is_some() && b.ui.busy());
    // Left before the button was released: nothing is moved, and nothing is under way.
    let up = egui::Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Default::default() };
    whole(&mut b, super::super::View::Front, vec![up]);
    assert!(b.ui.drag_3d.is_none() && !b.ui.busy() && b.prj == before);
}

#[test]
fn the_slot_of_a_wire_laid_by_hand_goes_along_with_a_dragged_device_in_both_views() {
    use openecraft_core::routing3d::{ControlPoint, Surface};
    let key = "-K1:2|-X1:1";
    for three_d in [false, true] {
        let mut b = Bench::new(openecraft_core::sample::demo_project(), three_d);
        let e = &b.prj.layout.enclosures[0];
        let device = e.items.iter().find(|i| i.tag == "-K1").unwrap().clone();
        let duct = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.w > i.h && i.y > 400.0).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let (step, enclosure) = (panel::duct_fingers(duct.w).1, e.id);
        let slot = |x: f32| ControlPoint { enclosure, at: [x, 0.0, 30.0], on: Some(Surface::Duct(duct.id, 1)), ..Default::default() };
        let points = vec![slot(80.0), slot(280.0)];
        manual::lay(&mut b.prj, &b.an.routing, key, points, false).unwrap();
        b.an = Analysis::build(&b.prj);
        b.ui.selection = [device.id].into();
        let to = b.take(device.id, [0.0; 2], 3.0 * step, 0.0);
        b.button(to, false);
        let went = b.item(device.id).x - device.x;
        let at: Vec<f32> = manual::control(&b.prj.layout, key).unwrap().points.iter().map(|p| p.at[0]).collect();
        assert!(went > step, "3D {three_d}: {went}");
        assert!((at[0] - 80.0 - went).abs() <= step && at[0] > 80.0 && at[1] == 280.0, "3D {three_d}: {went} {at:?}");
    }
}

#[test]
fn a_group_is_dragged_by_its_handle_onto_the_corner_of_a_plate_in_both_views() {
    for three_d in [false, true] {
        let mut prj = cabinet();
        let e = &mut prj.layout.enclosures[0];
        let member = |id: u64, x: f32| PanelItem { id, kind: ItemKind::Accessory, x, y: 600.0, w: 50.0, h: 50.0, d: 20.0, group: 30, ..Default::default() };
        e.items.extend([member(21, 100.0), member(22, 170.0)]);
        e.items.push(PanelItem { id: PLATE, kind: ItemKind::MountingPlate, x: 400.0, y: 500.0, w: 200.0, h: 200.0, d: 3.0, ..Default::default() });
        e.groups.push(panel::ItemGroup { id: 30, name: "Pair".into(), ..Default::default() });
        let mut b = Bench::new(prj, three_d);
        b.ui.selection = [21, 22].into();
        // The left top corner of the group 3 mm right of that of the plate and 2 mm over it.
        let to = b.take(21, [0.0; 2], 303.0, -102.0);
        let title = point_title("top_left");
        assert!(b.ui.status.contains(&title), "3D {three_d}: {}", b.ui.status);
        b.button(to, false);
        for (id, x) in [(21, 400.0), (22, 470.0)] {
            let it = b.item(id);
            assert!((it.x - x).abs() < 1e-3 && (it.y - 500.0).abs() < 1e-3, "3D {three_d}: {} {}", it.x, it.y);
            assert_eq!((it.mounted_on, it.z), (PLATE, 3.0), "3D {three_d}");
        }
    }
}
