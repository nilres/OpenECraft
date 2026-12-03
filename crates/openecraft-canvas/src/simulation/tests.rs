use super::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::simulation::{Circuit, Run};

/// The texts drawn.
fn drawn(mut content: impl FnMut(&mut egui::Ui)) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| content(ui));
    out.textures_delta.clear();
    out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
}

#[test]
fn a_page_that_shows_a_simulation_cannot_be_edited() {
    let prj = openecraft_core::sample::demo_project();
    let nl = Netlist::build(&prj, true);
    let run = Run::new(Circuit::build(&prj, &nl));
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag.ends_with("-K1"))).expect("page");
    let mut editor = Editor::default();
    editor.selection.insert(prj.pages[page].symbols[0].id);
    editor.show_live(None, 0.5);
    assert!(!editor.read_only && editor.live.is_none() && !editor.selection.is_empty());
    editor.show_live(Some(live::page(&run, &prj, &nl, page)), 0.5);
    assert!(editor.read_only && editor.live.is_some() && editor.selection.is_empty());
    assert!(editor.read_only_reason.starts_with("Simulation: click a push button"));
    assert_eq!(editor.live_phase, Some(0.5));
    // Nothing is under a pointer that is not on the page.
    assert_eq!(editor.hovered(&prj, page), None);
    let symbol = &prj.pages[page].symbols[0];
    editor.hover = Some(symbol.pos);
    assert_eq!(editor.hovered(&prj, page), editor.hit(&prj, page, symbol.pos));
}

#[test]
fn a_reading_lists_what_an_instrument_shows() {
    let reading = Reading { name: "-P1".into(), voltage: Some(24.0), current: Some(0.05), power: Some(1.2), works: Some(true), ..Default::default() };
    assert_eq!(drawn(|ui| reading_ui(ui, &reading)), ["-P1", "Voltage: 24 V DC", "Current: 0.05 A", "Power: 1.2 W", "Working"]);
    let reading = Reading { name: "W1".into(), ..Default::default() };
    assert_eq!(drawn(|ui| reading_ui(ui, &reading)), ["W1", "No voltage: no source reaches this wire"]);
    let reading = Reading { name: "-M1".into(), voltage: Some(400.0), alternating: true, forward: Some(false), fault: Some(Fault::Earth), ..Default::default() };
    assert_eq!(drawn(|ui| reading_ui(ui, &reading)), ["-M1", "Voltage: 400 V AC", "Turns in reverse", "Earth fault"]);
}

#[test]
fn a_cylinder_shows_its_position_under_the_pointer() {
    let reading = Reading { name: "-MM1".into(), position: Some(40.0), ..Default::default() };
    assert_eq!(drawn(|ui| reading_ui(ui, &reading)), ["-MM1", "Position: 40 %"]);
}
