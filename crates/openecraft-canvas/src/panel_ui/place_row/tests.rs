use super::*;
use openecraft_core::model::DeviceData;
use openecraft_core::parts::{Part, PartRef};

fn project() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(Part { number: "WIDE".into(), width: 40.0, height: 80.0, depth: 60.0, ..Default::default() });
    for n in 1..=5 {
        prj.devices.insert(format!("-K{n}"), DeviceData { parts: vec![PartRef { number: "WIDE".into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 150.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![rail], ..Default::default() });
    prj
}

#[test]
fn devices_are_chosen_with_ctrl_and_shift() {
    let listed: Vec<String> = panel::devices_to_place(&project()).into_iter().map(|d| d.tag).collect();
    assert_eq!(listed.len(), 5);
    let (none, ctrl, shift) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND, egui::Modifiers::SHIFT);
    let mut ui = PanelUi { view: View::ThreeD, ..Default::default() };
    let row = |tags: &[&str]| Tool::PlaceRow(tags.iter().map(|t| t.to_string()).collect());
    ui.pick_to_place("-K4", &listed, none);
    assert!(ui.tool == Tool::PlaceDevice("-K4".into()) && ui.view == View::ThreeD);
    // Backwards to the second, in that order; a row is placed in the front view.
    ui.pick_to_place("-K2", &listed, shift);
    assert!(ui.tool == row(&["-K4", "-K3", "-K2"]) && ui.view == View::Front);
    ui.pick_to_place("-K5", &listed, ctrl);
    ui.pick_to_place("-K3", &listed, ctrl);
    assert_eq!(ui.tool, row(&["-K4", "-K2", "-K5"]));
    assert!(ui.placing("-K5") && !ui.placing("-K3"));
    ui.pick_to_place("-K1", &listed, none);
    assert_eq!(ui.tool, Tool::PlaceDevice("-K1".into()));
    ui.pick_to_place("-K1", &listed, ctrl);
    assert_eq!(ui.tool, Tool::Select);
    // In a room one by one.
    ui.in_room = true;
    ui.pick_to_place("-K1", &listed, none);
    ui.pick_to_place("-K2", &listed, ctrl);
    assert_eq!(ui.tool, Tool::PlaceDevice("-K2".into()));
}

#[test]
fn what_finds_no_room_stays_to_be_placed() {
    let mut prj = project();
    let mut ui = PanelUi::default();
    let tags: Vec<String> = (1..=5).map(|n| format!("-K{n}")).collect();
    ui.set_place_tool(tags.clone());
    // The preview is what a click places. The rail takes three of 40 mm.
    let ghost = ui.row_at(&prj, 0, &tags, p(70.0, 120.0));
    assert_eq!((ghost.items.len(), ghost.left.len()), (3, 2));
    ui.place_row(&mut prj, 0, &tags, p(70.0, 120.0));
    let placed: Vec<f32> = prj.layout.enclosures[0].items.iter().filter(|i| ui.selection.contains(&i.id)).map(|i| i.x).collect();
    assert_eq!(placed, ghost.items.iter().map(|i| i.x).collect::<Vec<_>>());
    assert_eq!(ui.tool, Tool::PlaceRow(vec!["-K4".into(), "-K5".into()]));
    ui.turn_row();
    assert_eq!(ui.row_options.to, End::Bottom);
}

#[test]
fn a_row_on_the_inside_of_the_door_goes_the_way_it_is_seen() {
    let prj = project();
    let tags: Vec<String> = (1..=2).map(|n| format!("-K{n}")).collect();
    for (door_inside, to_the_right) in [(false, true), (true, false)] {
        let ui = PanelUi { face: Face::Door, door_inside, ..Default::default() };
        let row = ui.row_at(&prj, 0, &tags, p(300.0, 400.0));
        assert_eq!(row.items.len(), 2);
        assert_eq!(row.items[0].x < row.items[1].x, to_the_right);
    }
}
