use super::*;
use openecraft_core::harness::{topology, Fixing, Place, Protection};
use std::sync::Arc;

/// The demo with its door harness laid out in its enclosure, with a protection and a fixing on its first segment.
fn designed() -> (Project, Analysis) {
    let mut prj = openecraft_core::sample::demo_project();
    let an = Analysis::build(&prj);
    topology::store(&mut prj, &an, "-WH1").unwrap();
    space::place(&mut prj, &an, "-WH1", 0).unwrap();
    let segment = Place::Id(prj.harnesses[0].segments[0].id);
    prj.harnesses[0].protections.push(Protection { id: 90_001, name: "P1".into(), segment: segment.clone(), start: 0.0, end: 1.0, ..Default::default() });
    prj.harnesses[0].fixings.push(Fixing { id: 90_002, name: "F1".into(), segment, location: 0.5, ..Default::default() });
    let an = Analysis::build(&prj);
    (prj, an)
}

fn scene(ui: &mut PanelUi, prj: &Project, an: &Analysis) -> (Arc<Scene3d>, Vec<(usize, SitePose)>) {
    let shown = ui.shown_3d(prj, 0);
    (ui.scene_3d(&egui::Context::default(), prj, an, 0, &shown), shown)
}

/// The names of the segments drawn, each with its way.
fn bundles(s: &Scene3d) -> Vec<(String, Vec<V3>)> {
    s.tube_paths.iter().filter_map(|(p, _, t)| if let RouteRef::Segment((_, n)) = t { Some((n.clone(), p.clone())) } else { None }).collect()
}

#[test]
fn a_designed_harness_is_drawn_with_its_segments_and_can_be_hidden() {
    let (prj, an) = designed();
    let mut ui = PanelUi::default();
    let (shown, _) = scene(&mut ui, &prj, &an);
    let names: Vec<String> = bundles(&shown).into_iter().map(|b| b.0).collect();
    assert_eq!(names, prj.harnesses[0].segments.iter().map(|s| s.name.clone()).collect::<Vec<_>>());
    // The protection is a tube of its own over the first segment.
    assert_eq!(shown.round_tubes.iter().filter(|t| t.sides == BUNDLE_SIDES).count(), names.len() + 1);
    ui.toggle_view_setting(openecraft_shell::commands::Cmd::LayoutHideHarnesses);
    let (hidden, _) = scene(&mut ui, &prj, &an);
    assert!(bundles(&hidden).is_empty() && hidden.faces.len() < shown.faces.len());
}

#[test]
fn a_cable_in_the_bundle_is_drawn_where_that_runs() {
    use openecraft_core::model::{line::Core, Cable};
    let (mut prj, an) = designed();
    // Two wires between the same two devices become the cores of a cable of the harness.
    let wires = an.harness_wires(&prj, &prj.harnesses[0]);
    let ends = |w: &HarnessWire| (w.from.0.clone().min(w.to.0.clone()), w.from.0.clone().max(w.to.0.clone()));
    let keys = wires.iter().filter(|w| w.bundled).map(|w| wires.iter().filter(|o| o.bundled && ends(o) == ends(w)).map(|o| o.key).take(2).collect::<Vec<_>>()).find(|k| k.len() == 2).expect("two wires side by side");
    let id = prj.new_id();
    let core_rows = keys.iter().enumerate().map(|(n, key)| Core { id: prj.new_id(), name: (n + 1).to_string(), connection: Some(*key), ..Default::default() }).collect();
    prj.cables.push(Cable { id, tag: "-W77".into(), cores: "1 2".into(), cross_section: "0.75".into(), core_rows, ..Default::default() });
    openecraft_core::harness::assign_line(&mut prj, id, "-WH1");
    let an = Analysis::build(&prj);
    let mut ui = PanelUi::default();
    let as_is = |ui: &PanelUi| {
        let lines = ui.routing_lines_3d(&prj, &an, &[0], &|_, q| q, None, Some("-W77"));
        lines.iter().filter(|l| matches!(&l.target, RouteRef::Item(key) if key == "-W77")).map(|l| l.as_is).collect::<Vec<_>>()
    };
    let drawn = as_is(&ui);
    assert!(!drawn.is_empty() && drawn.iter().all(|a| *a), "{drawn:?}");
    ui.hide_harnesses = true;
    assert!(as_is(&ui).iter().all(|a| !*a));
}

#[test]
fn a_harness_without_a_topology_of_its_own_has_no_bundle() {
    let prj = openecraft_core::sample::demo_project();
    let an = Analysis::build(&prj);
    assert!(!prj.harnesses.is_empty());
    assert!(bundles(&scene(&mut PanelUi::default(), &prj, &an).0).is_empty());
}

#[test]
fn a_wire_selected_marks_the_segments_it_runs_through() {
    let (prj, an) = designed();
    let t = an.harness_topology(&prj, &prj.harnesses[0]);
    let wires = an.harness_wires(&prj, &prj.harnesses[0]);
    let (wi, route) = (0..an.wiring.len())
        .find_map(|wi| {
            let (a, b) = an.wiring[wi].key();
            Some((wi, t.routes[wire_of(&wires, &a, &b)?].clone()?))
        })
        .expect("a wire of the harness");
    let mut ui = PanelUi::default();
    ui.select_wire(an.wiring[wi].key());
    let (scene, shown) = scene(&mut ui, &prj, &an);
    let h = ui.highlight_3d(&prj, &an, &shown);
    let marked: Vec<&WayOf> = scene.ways.iter().map(|w| &w.of).filter(|w| matches!(w, WayOf::Segment(_)) && h.state(w) == super::super::scene3d::State::Selected).collect();
    assert!(!route.is_empty());
    assert_eq!(marked.len(), route.len());
    assert!(route.iter().all(|i| marked.contains(&&WayOf::Segment(("-WH1".into(), t.segments[*i].name.clone())))));
}

/// Draws the 3D view of the first enclosure with `events`, one frame each.
fn frames(ui: &mut PanelUi, prj: &mut Project, an: &Analysis, events: &[Vec<egui::Event>]) {
    let ctx = egui::Context::default();
    for (k, events) in events.iter().enumerate() {
        let input = egui::RawInput { screen_rect: Some(VIEW), time: Some(0.1 * k as f64), events: events.clone(), ..Default::default() };
        ctx.run_ui(input, |u| ui.view_3d(u, &mut openecraft_core::engine::CopyOnWrite::direct(prj), 0, an)).textures_delta.clear();
    }
}

const VIEW: egui::Rect = egui::Rect { min: egui::Pos2::ZERO, max: egui::pos2(1200.0, 800.0) };

#[test]
fn clicking_a_segment_shows_its_wires() {
    let (mut prj, an) = designed();
    // Nothing but the bundle can be picked: the wires are off, the front walls hidden.
    let mut ui = PanelUi { view: crate::panel_ui::View::ThreeD, hide_front_walls: true, ..Default::default() };
    frames(&mut ui, &mut prj, &an, &[vec![]]);
    let (scene, basis) = (ui.scene.clone().unwrap(), ui.cam.unwrap().basis());
    let camera = crate::panel_ui::gpu3d::Camera { eye: basis.0, right: basis.1, up: basis.2, fwd: basis.3, f: VIEW.height() * 1.3 };
    let mut name = None;
    // A stretch in front of the devices: the first whose middle picks it.
    for (segment, path) in bundles(&scene) {
        for stretch in path.windows(2) {
            let Some((at, _)) = camera.project(VIEW.center(), scale(add(stretch[0], stretch[1]), 0.5)) else { continue };
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            ui.deselect();
            frames(&mut ui, &mut prj, &an, &[vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]]);
            if ui.selected_segment == Some(("-WH1".into(), segment.clone())) {
                name = Some(segment.clone());
            }
        }
    }
    let name = name.expect("a segment in front of the devices");
    ui.select_segment(("-WH1".into(), name.clone()));
    let t = an.harness_topology(&prj, &prj.harnesses[0]);
    let segment = t.segments.iter().find(|s| s.name == name).unwrap().clone();
    let wires = an.harness_wires(&prj, &prj.harnesses[0]);
    let texts = texts(&mut ui, &prj, &an);
    for want in [name.clone(), format!("{:.0} mm", segment.length), format!("{:.1} mm", segment.diameter)] {
        assert!(texts.contains(&want), "{want}: {texts:?}");
    }
    for w in &segment.wires {
        let ends = format!("{} – {}", joined(&wires[*w].from), joined(&wires[*w].to));
        assert!(texts.contains(&ends), "{ends}: {texts:?}");
    }
    // A segment that is gone is not selected any longer.
    prj.harnesses[0].segments.retain(|s| s.name != name);
    let an = Analysis::build(&prj);
    ui.drop_missing(&prj, &an);
    assert_eq!(ui.selected_segment, None);
}

/// The texts of the properties of the segment selected.
fn texts(ui: &mut PanelUi, prj: &Project, an: &Analysis) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |u| {
        assert!(ui.segment_properties(u, prj, an));
    });
    output.textures_delta.clear();
    output.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
}

#[test]
fn a_moved_device_takes_its_end_of_the_bundle_along() {
    let (mut prj, an) = designed();
    let mut ui = PanelUi { door_angle: 0.0, ..Default::default() };
    let before = bundles(&scene(&mut ui, &prj, &an).0);
    let node = prj.harnesses[0].nodes.iter().find(|n| n.item != 0).unwrap().clone();
    let at = prj.layout.enclosures[0].items.iter().position(|i| i.id == node.item).unwrap();
    prj.layout.enclosures[0].items[at].x += 15.0;
    let an = Analysis::build(&prj);
    let after = bundles(&scene(&mut ui, &prj, &an).0);
    let t = an.harness_topology(&prj, &prj.harnesses[0]);
    let n = t.nodes.iter().position(|m| m.id == node.id).unwrap();
    let mut moved = 0;
    for (k, s) in t.segments.iter().enumerate().filter(|(_, s)| s.start == n || s.end == n) {
        let end = |p: &[V3]| if s.start == n { p[0] } else { p[p.len() - 1] };
        let d = sub(end(&after[k].1), end(&before[k].1));
        assert!((d[0].abs() - 15.0).abs() < 0.1 && d[1].abs() < 0.1 && d[2].abs() < 0.1, "{d:?}");
        moved += 1;
    }
    assert!(moved > 0);
}
