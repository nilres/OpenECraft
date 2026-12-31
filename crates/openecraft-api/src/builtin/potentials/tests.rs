use super::*;
use crate::builtin::testing::*;

#[test]
fn new_projects_start_with_the_iec_60204_preset() {
    let mut s = new_session();
    let v = run(&mut s, "list_potentials", json!({})).unwrap();
    let l2 = v["potentials"].as_array().unwrap().iter().find(|p| p["name"] == "L2").unwrap().clone();
    assert_eq!(l2["color"], "BK");
    assert_eq!(l2["kind"], "l");
    assert_eq!(v["wire_defaults"]["color"], "BU");
}

#[test]
fn potentials_are_set_renamed_and_deleted() {
    let mut s = new_session();
    let d = run(&mut s, "set_potential", json!({ "name": "+48V", "kind": "dc_plus", "color": "RD", "cross_section": "1 mm²" })).unwrap();
    assert_eq!((d["kind"].as_str(), d["color"].as_str()), (Some("dc_plus"), Some("RD")));
    assert!(run(&mut s, "set_potential", json!({ "name": "+48V", "kind": "hot" })).unwrap_err().contains("Unknown potential kind"));
    assert!(run(&mut s, "set_potential", json!({ "name": "+48V", "rename": "L1" })).unwrap_err().contains("already exists"));
    run(&mut s, "set_potential", json!({ "name": "+48V", "rename": "+48VDC" })).unwrap();
    assert!(s.project().unwrap().potential("+48VDC").is_some());
    run(&mut s, "delete_potential", json!({ "name": "+48VDC" })).unwrap();
    assert!(run(&mut s, "delete_potential", json!({ "name": "+48VDC" })).is_err());
}

#[test]
fn presets_and_defaults() {
    let mut s = new_session();
    run(&mut s, "load_potential_preset", json!({ "preset": "IEC 60445" })).unwrap();
    assert_eq!(s.project().unwrap().potential("L1").unwrap().color, "BN");
    assert!(run(&mut s, "load_potential_preset", json!({ "preset": "nec" })).is_err());
    let v = run(&mut s, "set_wire_defaults", json!({ "color": "", "cross_section": "1 mm²" })).unwrap();
    assert_eq!(v["wire_defaults"], json!({ "color": "", "cross_section": "1 mm²", "wire_type": "", "part": "", "through_potentials": false, "termination": "auto", "stripping_length": 0.0 }));
}

#[test]
fn wire_colors_are_switched_on_and_off() {
    let mut s = new_session();
    assert_eq!(run(&mut s, "list_potentials", json!({})).unwrap()["wire_colors"], false);
    assert_eq!(run(&mut s, "set_wire_colors", json!({ "enabled": true })).unwrap()["wire_colors"], true);
    assert!(s.project().unwrap().wire_colors);
    run(&mut s, "set_wire_colors", json!({ "enabled": false })).unwrap();
    assert!(!s.project().unwrap().wire_colors);
}

/// F09.1: the colour of the cores alone leaves the switch as it is; an unknown one and a call without either change nothing.
#[test]
fn the_colour_of_cable_cores_is_set_beside_the_switch() {
    let mut s = new_session();
    assert_eq!(run(&mut s, "list_potentials", json!({})).unwrap()["core_colors"], "cable");
    run(&mut s, "set_wire_colors", json!({ "enabled": true })).unwrap();
    let v = run(&mut s, "set_wire_colors", json!({ "cores": "potential" })).unwrap();
    assert_eq!((&v["wire_colors"], &v["core_colors"]), (&json!(true), &json!("potential")));
    assert!(run(&mut s, "set_wire_colors", json!({ "cores": "rainbow" })).unwrap_err().contains("rainbow"));
    assert!(run(&mut s, "set_wire_colors", json!({})).unwrap_err().contains("enabled"));
    let v = run(&mut s, "set_wire_colors", json!({ "enabled": false })).unwrap();
    assert_eq!((&v["wire_colors"], &v["core_colors"]), (&json!(false), &json!("potential")));
}

#[test]
fn pages_show_the_resulting_wire_properties() {
    let mut s = new_session();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "pot_n", "x": 100, "y": 96 })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 120 })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 100], [100, 116]] })).unwrap();
    let w = &run(&mut s, "get_page", json!({ "page": "1" })).unwrap()["wires"][0];
    assert_eq!(w["color"], "");
    assert_eq!(w["potential"], "N");
    assert_eq!(w["resulting_color"], "BU");
    assert_eq!(w["resulting_cross_section"], "2.5 mm²");
}

#[test]
fn a_wire_keeps_its_own_cross_section_beside_another_page_of_the_potential() {
    // Issue #825: L2 fed on two pages, 50 mm² on the wire of page 1, 6 mm² on page 2.
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "2", "", openecraft_core::model::PageKind::Schematic));
    let mut ids = Vec::new();
    for (page, x) in [("1", 320), ("2", 120)] {
        run(&mut s, "place_symbol", json!({ "page": page, "symbol": "pot_l2", "x": x, "y": 40 })).unwrap();
        let added = run(&mut s, "add_wire", json!({ "page": page, "points": [[x, 44], [x, 100]] })).unwrap();
        ids.push(added["ids"][0].as_u64().unwrap());
    }
    run(&mut s, "update_wire", json!({ "page": "1", "id": ids[0], "cross_section": "50 mm2" })).unwrap();
    let w = |s: &mut Session, page: &str| run(s, "get_page", json!({ "page": page })).unwrap()["wires"][0].clone();
    assert_eq!(w(&mut s, "2")["resulting_cross_section"], "2.5 mm²", "the potential's, not page 1's");
    run(&mut s, "update_wire", json!({ "page": "2", "id": ids[1], "cross_section": "6 mm2" })).unwrap();
    let (w1, w2) = (w(&mut s, "1"), w(&mut s, "2"));
    assert_eq!((w1["potential"].as_str(), w1["resulting_cross_section"].as_str()), (Some("L2"), Some("50 mm2")));
    assert_eq!(w2["resulting_cross_section"], "6 mm2");
}

#[test]
fn colour_codes_of_the_project_are_accepted_wherever_a_wire_colour_is() {
    // Issue #889: light blue for the neutral, dark blue for DC control circuits.
    let mut s = new_session();
    assert!(run(&mut s, "set_potential", json!({ "name": "N", "color": "LBU" })).unwrap_err().starts_with("Unknown wire colour LBU (IEC 60757: BK"));
    assert!(run(&mut s, "set_wire_color_code", json!({ "code": "LBU" })).unwrap_err().contains("color"), "a new code needs its colour");
    assert!(run(&mut s, "set_wire_color_code", json!({ "code": "BU", "color": "#000000" })).unwrap_err().contains("IEC 60757"));
    assert!(run(&mut s, "set_wire_color_code", json!({ "code": "L-1", "color": "#000000" })).is_err());
    let c = run(&mut s, "set_wire_color_code", json!({ "code": "lbu", "name": "light blue", "color": "#78bef0" })).unwrap();
    assert_eq!(c, json!({ "code": "LBU", "name": "light blue", "color": "#78BEF0" }));
    run(&mut s, "set_wire_color_code", json!({ "code": "DBU", "name": "dark blue", "color": "142C8C" })).unwrap();
    assert_eq!(run(&mut s, "set_wire_color_code", json!({ "code": "DBU", "name": "navy" })).unwrap()["color"], "#142C8C", "a change keeps the colour");
    run(&mut s, "set_potential", json!({ "name": "N", "color": "LBU" })).unwrap();
    run(&mut s, "set_wire_defaults", json!({ "color": "DBU" })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "pot_n", "x": 100, "y": 96 })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 120 })).unwrap();
    let added = run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 100], [100, 116]] })).unwrap();
    let id = added["ids"][0].clone();
    assert_eq!(run(&mut s, "get_page", json!({ "page": "1" })).unwrap()["wires"][0]["resulting_color"], "LBU");
    let e = run(&mut s, "update_wire", json!({ "page": "1", "id": id, "color": "MBU" })).unwrap_err();
    assert!(e.ends_with("; project: LBU, DBU)"), "{e}");
    assert_eq!(run(&mut s, "update_wire", json!({ "page": "1", "id": id, "color": "wh/lbu" })).unwrap()["color"], "wh/lbu");
    let codes = run(&mut s, "list_potentials", json!({})).unwrap()["color_codes"].clone();
    assert_eq!(codes, json!([{ "code": "LBU", "name": "light blue", "color": "#78BEF0" }, { "code": "DBU", "name": "navy", "color": "#142C8C" }]));
    // A code in use stays.
    assert!(run(&mut s, "delete_wire_color_code", json!({ "code": "LBU" })).unwrap_err().contains("used 2 times"));
    assert!(run(&mut s, "delete_wire_color_code", json!({ "code": "DBU" })).unwrap_err().contains("used 1 times"));
    assert!(run(&mut s, "delete_wire_color_code", json!({ "code": "XBU" })).is_err());
    run(&mut s, "set_wire_defaults", json!({ "color": "BU" })).unwrap();
    run(&mut s, "delete_wire_color_code", json!({ "code": "dbu" })).unwrap();
    assert_eq!(s.project().unwrap().wire_defaults.colors.len(), 1);
}

#[test]
fn the_potential_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, _) = setup();
    let s = new_session();
    let prj = s.project().unwrap().clone();
    let prj = step(&p, &prj, "set_potential", json!({ "name": "+48V", "kind": "dc_plus", "color": "RD" }), true, &[]);
    let prj = step(&p, &prj, "set_potential", json!({ "name": "+48V", "new_name": "+48VDC" }), true, &[]);
    let prj = step(&p, &prj, "set_wire_defaults", json!({ "color": "RD" }), true, &[]);
    let colors = !prj.wire_colors;
    let prj = step(&p, &prj, "set_wire_colors", json!({ "enabled": colors }), true, &[]);
    let prj = step(&p, &prj, "set_wire_colors", json!({ "cores": "potential" }), true, &[]);
    let prj = step(&p, &prj, "load_potential_preset", json!({ "preset": "iec60445" }), true, &[]);
    let prj = step(&p, &prj, "set_wire_color_code", json!({ "code": "LBU", "color": "#78BEF0" }), true, &[]);
    let prj = step(&p, &prj, "delete_wire_color_code", json!({ "code": "LBU" }), true, &[]);
    step(&p, &prj, "delete_potential", json!({ "name": "+48VDC" }), true, &[]);
}

#[test]
fn wires_crossed_by_a_cable_keep_their_resulting_properties() {
    let mut s = new_session();
    for (sym, x) in [("pot_l1", 40), ("pot_n", 56), ("pot_pe", 72), ("pot_l1", 200)] {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": sym, "x": x, "y": 36 })).unwrap();
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 40], [x, 140]] })).unwrap();
    }
    run(&mut s, "add_cable_definition", json!({ "page": "1", "points": [[32, 100], [80, 100]], "cable": "-W1" })).unwrap();
    let page = run(&mut s, "get_page", json!({ "page": "1" })).unwrap();
    let wires = page["wires"].as_array().unwrap();
    let resulting: Vec<_> = wires.iter().map(|w| (w["cable"].as_str().unwrap(), w["resulting_color"].as_str().unwrap(), w["resulting_cross_section"].as_str().unwrap())).collect();
    // The cores take the colours of their potentials (the cable's cores are numbered)
    // and the cross-section of the new cable; the wire outside the cable keeps its own.
    assert_eq!(resulting, [("-W1", "BK", "1.5 mm²"), ("-W1", "BU", "1.5 mm²"), ("-W1", "GNYE", "1.5 mm²"), ("", "BK", "2.5 mm²")]);
}

/// Page 1 with two coils fed from N and two separate wires below them: (wire on the
/// potential, wire between the coils).
fn two_control_wires(s: &mut Session) -> (u64, u64) {
    run(s, "place_symbol", json!({ "page": "1", "symbol": "pot_n", "x": 100, "y": 36 })).unwrap();
    run(s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 60 })).unwrap();
    run(s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 100 })).unwrap();
    let a = run(s, "add_wire", json!({ "page": "1", "points": [[100, 40], [100, 56]] })).unwrap()["ids"][0].as_u64().unwrap();
    let b = run(s, "add_wire", json!({ "page": "1", "points": [[100, 64], [100, 96]] })).unwrap()["ids"][0].as_u64().unwrap();
    (a, b)
}

fn wire(s: &mut Session, id: u64) -> Value {
    let page = run(s, "get_page", json!({ "page": "1" })).unwrap();
    page["wires"].as_array().unwrap().iter().find(|w| w["id"] == id).unwrap().clone()
}

fn resulting(s: &mut Session, id: u64) -> (String, String) {
    let w = wire(s, id);
    (w["resulting_color"].as_str().unwrap().into(), w["resulting_cross_section"].as_str().unwrap().into())
}

#[test]
fn a_connection_class_sits_between_the_potential_and_the_definition_point() {
    let mut s = new_session();
    let (on_potential, between) = two_control_wires(&mut s);
    let potential = resulting(&mut s, on_potential);
    assert_eq!(resulting(&mut s, between), ("BU".into(), "0.75 mm²".into()), "the project default");
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "color": "RD", "cross_section": "1 mm²", "wire_type": "H07V-K" })).unwrap();
    for id in [on_potential, between] {
        run(&mut s, "update_wire", json!({ "page": "1", "id": id, "class": "Safety" })).unwrap();
        assert_eq!(resulting(&mut s, id), ("RD".into(), "1 mm²".into()), "the class beats the potential and the default");
    }
    assert_eq!(wire(&mut s, between)["class"], "Safety");
    // A definition point's own value goes on the wires and beats the class.
    let v = run(&mut s, "add_connection_definition", json!({ "page": "1", "x": 100, "y": 80, "color": "OG" })).unwrap();
    assert_eq!(v["wires_changed"], 1);
    assert_eq!(resulting(&mut s, between), ("OG".into(), "1 mm²".into()));
    // Without the class the potential and the default take over again.
    run(&mut s, "update_wire", json!({ "page": "1", "id": on_potential, "class": "" })).unwrap();
    assert_eq!(resulting(&mut s, on_potential), potential);
    let prj = s.project().unwrap();
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let conns = openecraft_core::netlist::connections(prj, &openecraft_core::netlist::Netlist::build(prj, true), &open);
    assert!(conns.iter().any(|c| c.wire_type == "H07V-K" && c.color == "OG"), "the wire list takes the class's wire type: {conns:?}");
}

#[test]
fn a_class_edit_reaches_every_wire_of_the_class_and_overrides_stay() {
    let mut s = new_session();
    let (a, b) = two_control_wires(&mut s);
    run(&mut s, "set_connection_class", json!({ "name": "Control 24 V", "color": "BU", "cross_section": "0.75 mm²" })).unwrap();
    for id in [a, b] {
        run(&mut s, "update_wire", json!({ "page": "1", "id": id, "class": "Control 24 V" })).unwrap();
    }
    run(&mut s, "update_wire", json!({ "page": "1", "id": a, "cross_section": "2.5 mm²" })).unwrap();
    let v = run(&mut s, "set_connection_class", json!({ "name": "Control 24 V", "color": "WH", "cross_section": "1 mm²" })).unwrap();
    assert_eq!(v["wires"], 2);
    assert_eq!(resulting(&mut s, a), ("WH".into(), "2.5 mm²".into()), "the explicit cross-section wins");
    assert_eq!(resulting(&mut s, b), ("WH".into(), "1 mm²".into()));
    let list = run(&mut s, "list_connection_classes", json!({})).unwrap();
    assert_eq!(list["connection_classes"][0]["wires"], 2);
    // Two wires of one class stay two nets.
    let prj = s.project().unwrap();
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    assert_ne!(open.wire_net[&a], open.wire_net[&b]);
    let nl = openecraft_core::netlist::Netlist::build(prj, true);
    assert_ne!(nl.wire_net[&a], nl.wire_net[&b]);
}

#[test]
fn a_renamed_class_keeps_its_wires_and_a_removed_one_releases_them() {
    let mut s = new_session();
    let (a, b) = two_control_wires(&mut s);
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "color": "RD" })).unwrap();
    run(&mut s, "set_connection_class", json!({ "name": "Analog", "color": "WH" })).unwrap();
    assert!(run(&mut s, "update_wire", json!({ "page": "1", "id": a, "class": "Nope" })).unwrap_err().contains("No connection class"));
    run(&mut s, "update_wire", json!({ "page": "1", "id": a, "class": "Safety" })).unwrap();
    run(&mut s, "add_connection_definition", json!({ "page": "1", "x": 100, "y": 80, "class": "Safety" })).unwrap();
    assert_eq!(wire(&mut s, b)["class"], "Safety", "the definition point gives its wires the class");
    assert!(run(&mut s, "set_connection_class", json!({ "name": "Safety", "new_name": "Analog" })).unwrap_err().contains("already exists"));
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "new_name": "Safety SIL2" })).unwrap();
    assert_eq!(wire(&mut s, a)["class"], "Safety SIL2");
    assert_eq!(s.project().unwrap().pages[0].conn_defs[0].class, "Safety SIL2");
    let v = run(&mut s, "remove_connection_class", json!({ "name": "Safety SIL2" })).unwrap();
    assert_eq!(v["wires_released"], 2);
    assert_eq!(v["connection_classes"].as_array().unwrap().len(), 1);
    assert_eq!(wire(&mut s, a)["class"], "");
    assert!(s.project().unwrap().pages[0].conn_defs[0].class.is_empty());
    assert_eq!(resulting(&mut s, b), ("BU".into(), "0.75 mm²".into()), "back to the project default");
    assert!(run(&mut s, "remove_connection_class", json!({ "name": "Safety SIL2" })).is_err());
}

#[test]
fn the_connection_class_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let mut s = new_session();
    let (a, _) = two_control_wires(&mut s);
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "color": "RD" })).unwrap();
    run(&mut s, "update_wire", json!({ "page": "1", "id": a, "class": "Safety" })).unwrap();
    let page = s.project().unwrap().pages[0].id;
    let p = &s.plugins;
    let prj = s.project().unwrap().clone();
    let prj = step(p, &prj, "set_connection_class", json!({ "name": "Safety", "color": "OG", "cross_section": "1 mm²" }), true, &[]);
    let prj = step(p, &prj, "set_connection_class", json!({ "name": "Safety", "new_name": "Safety SIL2" }), true, &[page]);
    step(p, &prj, "remove_connection_class", json!({ "name": "Safety SIL2" }), true, &[page]);
}

#[test]
fn a_class_on_released_pages_is_renamed_or_removed_only_in_the_next_revision() {
    use openecraft_core::engine::Origin;
    use openecraft_core::history::History;
    let mut s = new_session();
    let (a, _) = two_control_wires(&mut s);
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "color": "RD" })).unwrap();
    run(&mut s, "set_connection_class", json!({ "name": "Unused", "color": "WH" })).unwrap();
    run(&mut s, "update_wire", json!({ "page": "1", "id": a, "class": "Safety" })).unwrap();
    openecraft_core::revision::create(s.project_mut().unwrap(), "A", "2026-12-01", "T. Tester", "First release", true);
    assert!(s.project().unwrap().pages[0].locked);
    let before = s.project().unwrap().clone();
    for (name, args) in [("set_connection_class", json!({ "name": "Safety", "new_name": "Safety SIL2" })), ("remove_connection_class", json!({ "name": "Safety" }))] {
        let e = run(&mut s, name, args).unwrap_err();
        assert!(e.contains("released pages 1") && e.contains("start_revision"), "{name}: {e}");
        assert_eq!(s.project().unwrap(), &before, "{name} changed nothing");
    }
    // A class no wire of a released page uses, and its values, change freely.
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "color": "OG" })).unwrap();
    run(&mut s, "remove_connection_class", json!({ "name": "Unused" })).unwrap();
    // Yes: the next revision unlocks the page and the wire follows the class.
    let p = &s.plugins;
    let mut prj = s.project().unwrap().clone();
    let mut h = History::new(&prj);
    let args = json!({ "name": "Safety", "new_name": "Safety SIL2", "start_revision": true });
    p.run_txn(p.command("set_connection_class").unwrap(), &mut h, &mut prj, Origin::Mcp, true, args.as_object().unwrap()).unwrap();
    assert_eq!(prj.pages[0].wires.iter().find(|w| w.id == a).unwrap().class, "Safety SIL2");
    assert!(!prj.pages[0].locked);
}

#[test]
fn a_class_needs_a_name() {
    let mut s = new_session();
    run(&mut s, "set_connection_class", json!({ "name": "Safety" })).unwrap();
    assert_eq!(run(&mut s, "set_connection_class", json!({ "name": "Safety", "new_name": " " })).unwrap_err(), "A connection class needs a name");
}

#[test]
fn a_wire_type_set_on_a_wire_of_the_run_beats_the_class_of_another() {
    let mut s = new_session();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 60 })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 140, "y": 100 })).unwrap();
    // Not in line, so that the two wires stay two.
    let a = run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 64], [100, 80]] })).unwrap()["ids"][0].as_u64().unwrap();
    let b = run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 80], [140, 80], [140, 96]] })).unwrap()["ids"][0].as_u64().unwrap();
    run(&mut s, "set_connection_class", json!({ "name": "Safety", "wire_type": "H07V-K" })).unwrap();
    run(&mut s, "update_wire", json!({ "page": "1", "id": a, "class": "Safety" })).unwrap();
    let wire_types = |s: &Session| {
        let prj = s.project().unwrap();
        let open = openecraft_core::netlist::Netlist::build(prj, false);
        let conns = openecraft_core::netlist::connections(prj, &openecraft_core::netlist::Netlist::build(prj, true), &open);
        conns.iter().filter(|c| c.wires.iter().any(|w| w.1 == a)).map(|c| c.wire_type.clone()).collect::<Vec<_>>()
    };
    assert_eq!(wire_types(&s), ["H07V-K"], "the class's wire type");
    // As colour and cross-section: a value set on any wire of the run before a class.
    run(&mut s, "update_wire", json!({ "page": "1", "id": b, "wire_type": "LiYY" })).unwrap();
    assert_eq!(wire_types(&s), ["LiYY"]);
}

#[test]
fn the_connection_list_and_the_page_show_the_same_passed_potential() {
    let mut s = new_session();
    for (symbol, y, tag) in [("pot_l1", 96, ""), ("cb1", 120, "-F3"), ("coil", 144, "-K1")] {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": symbol, "x": 100, "y": y, "tag": tag })).unwrap();
    }
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 100], [100, 116]] })).unwrap();
    let behind = run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 124], [100, 140]] })).unwrap()["ids"][0].clone();
    let page = run(&mut s, "get_page", json!({ "page": "1" })).unwrap();
    let wire = page["wires"].as_array().unwrap().iter().find(|w| w["id"] == behind).unwrap();
    let listed = run(&mut s, "list_connections", json!({})).unwrap();
    let c = listed.as_array().unwrap().iter().find(|c| c["wires"].as_array().unwrap().iter().any(|w| w["id"] == behind)).unwrap();
    assert_eq!((wire["potential"].as_str(), c["potential"].as_str()), (Some("L1"), Some("L1")));
}

/// F06.4: the commands set the wire type and the part on each level, and the lists give them.
#[test]
fn the_commands_set_wire_type_and_part_on_each_level() {
    let mut s = crate::builtin::testing::new_session();
    let mut run = |name: &str, args: serde_json::Value| crate::builtin::testing::run(&mut s, name, args).unwrap();
    let set = run("set_potential", json!({ "name": "L1", "wire_type": "H07V-K", "part": "LAPP.1" }));
    assert_eq!((&set["wire_type"], &set["part"]), (&json!("H07V-K"), &json!("LAPP.1")));
    let class = run("set_connection_class", json!({ "name": "Control", "part": "LAPP.2" }));
    assert_eq!(class["part"], json!("LAPP.2"));
    let all = run("set_wire_defaults", json!({ "wire_type": "H05V-K", "part": "LAPP.3" }));
    assert_eq!((&all["wire_defaults"]["wire_type"], &all["wire_defaults"]["part"]), (&json!("H05V-K"), &json!("LAPP.3")));
    let kept = run("load_potential_preset", json!({ "preset": "iec60204" }));
    assert_eq!(kept["wire_defaults"]["part"], json!("LAPP.3"), "a preset names no part");
}

/// F06.12: the command names the places of a potential, and refuses a name that is none.
#[test]
fn the_places_of_a_potential_are_listed() {
    let mut s = demo_session();
    let all = run(&mut s, "list_potential_places", json!({})).unwrap();
    let drawn = all.as_array().unwrap().iter().find(|p| !p["symbols"].as_array().unwrap().is_empty()).expect("a potential symbol in the demo").clone();
    assert!(!drawn["pages"].as_array().unwrap().is_empty() && !drawn["wires"].as_array().unwrap().is_empty(), "{drawn}");
    assert!(drawn["symbols"][0]["reference"].as_str().unwrap().starts_with('/'), "{drawn}");
    let one = run(&mut s, "list_potential_places", json!({ "name": drawn["name"] })).unwrap();
    assert_eq!(one, json!([drawn]));
    assert_eq!(run(&mut s, "list_potential_places", json!({ "name": "nope" })).unwrap_err(), "No potential nope");
}

/// F06.12: the nets of a potential with their numbers and connection points; an unknown name is refused.
#[test]
fn the_nets_of_a_potential_are_listed() {
    let mut s = demo_session();
    let all = run(&mut s, "list_potential_nets", json!({})).unwrap();
    let l1 = all.as_array().unwrap().iter().find(|p| p["name"] == "L1").expect("L1 in the demo").clone();
    let nets = l1["signals"][0]["nets"].as_array().unwrap();
    assert!(nets.iter().all(|n| !n["wires"].as_array().unwrap().is_empty()) && nets.iter().any(|n| !n["points"].as_array().unwrap().is_empty()), "{l1}");
    assert_eq!(run(&mut s, "list_potential_nets", json!({ "name": "L1" })).unwrap(), json!([l1]));
    assert_eq!(run(&mut s, "list_potential_nets", json!({ "name": "nope" })).unwrap_err(), "No potential nope");
}

/// F06.12: a signal needs a potential that is none itself, and follows its renaming.
#[test]
fn a_potential_is_made_a_signal_of_another() {
    let mut s = new_session();
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "1L1", "signal_of": "L1" })).unwrap()["signal_of"], "L1");
    assert!(run(&mut s, "set_potential", json!({ "name": "2L1", "signal_of": "1L1" })).unwrap_err().contains("no signal itself"));
    assert!(run(&mut s, "set_potential", json!({ "name": "L1", "signal_of": "L2" })).is_err(), "it has a signal");
    assert!(run(&mut s, "set_potential", json!({ "name": "L2", "signal_of": "L2" })).is_err());
    assert!(run(&mut s, "set_potential", json!({ "name": "3L1", "signal_of": "nope" })).is_err());
    assert!(s.project().unwrap().potentials.iter().all(|d| d.name != "2L1" && d.name != "3L1"), "a refused one makes nothing");
    run(&mut s, "set_potential", json!({ "name": "L1", "new_name": "L10" })).unwrap();
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "1L1" })).unwrap()["signal_of"], "L10");
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "1L1", "signal_of": "" })).unwrap()["signal_of"], "");
}

/// D-06-1: the command counts first when asked to, switches the setting and says how many connections changed.
#[test]
fn the_defaults_pass_on_through_the_potentials_by_command() {
    let mut s = demo_session();
    s.project_mut().unwrap().potentials.iter_mut().for_each(|d| d.color.clear());
    let through = |s: &mut Session| s.project().unwrap().wire_defaults.through_potentials;
    let counted = run(&mut s, "set_wire_defaults", json!({ "through_potentials": true, "dry_run": true })).unwrap();
    assert!(counted["connections_changed"].as_u64().unwrap() > 0 && !through(&mut s), "{counted}");
    let done = run(&mut s, "set_wire_defaults", json!({ "through_potentials": true })).unwrap();
    assert_eq!((&done["connections_changed"], &done["wire_defaults"]["through_potentials"]), (&counted["connections_changed"], &json!(true)));
    assert_eq!(run(&mut s, "set_wire_defaults", json!({ "through_potentials": true })).unwrap()["connections_changed"], 0);
    assert!(run(&mut s, "set_wire_defaults", json!({ "dry_run": true })).is_err());
    assert!(run(&mut s, "set_wire_defaults", json!({ "color": "BU" })).unwrap().get("connections_changed").is_none());
    assert!(through(&mut s), "left as it is when not named");
}

/// F06.6: a potential and a definition point take a layer of the project, and no other name.
#[test]
fn a_layer_is_given_to_the_connections_by_command() {
    let mut s = demo_session();
    s.project_mut().unwrap().layers.push(openecraft_core::graphics::Layer::new("Power"));
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "L1", "line_layer": "Power" })).unwrap()["line_layer"], "Power");
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "L1", "line_layer": "nope" })).unwrap_err(), "No layer nope");
    let wire = s.project().unwrap().pages.iter().flat_map(|p| &p.wires).next().unwrap().id;
    run(&mut s, "update_connections", json!({ "wires": [wire], "line_layer": "Power" })).unwrap();
    let given = |s: &Session| s.project().unwrap().pages.iter().flat_map(|p| &p.conn_defs).filter(|c| c.layer == "Power").count();
    assert_eq!(given(&s), 1);
    assert!(run(&mut s, "update_connections", json!({ "wires": [wire], "line_layer": "nope" })).is_err());
    run(&mut s, "update_connections", json!({ "wires": [wire], "line_layer": "" })).unwrap();
    assert_eq!(given(&s), 0);
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "L1", "line_layer": "" })).unwrap()["line_layer"], "");
}

/// F06.12: a type of potential gets a layer of the project, and loses it with an empty name.
#[test]
fn a_type_of_potential_gets_a_layer_by_command() {
    let mut s = demo_session();
    s.project_mut().unwrap().layers.push(openecraft_core::graphics::Layer::new("Power"));
    let set = |s: &mut Session, kind: &str, layer: &str| run(s, "set_potential_type_layer", json!({ "kind": kind, "line_layer": layer }));
    assert_eq!(set(&mut s, "l", "Power").unwrap()["type_layers"], json!([{ "kind": "l", "line_layer": "Power" }]));
    assert_eq!(run(&mut s, "list_potentials", json!({})).unwrap()["type_layers"][0]["line_layer"], "Power");
    assert!(set(&mut s, "l", "nope").is_err() && set(&mut s, "x", "Power").is_err());
    assert_eq!(set(&mut s, "l", "").unwrap()["type_layers"], json!([]));
}

/// F06.12: frequency and counter potentials by command; an unknown potential and the potential itself are refused.
#[test]
fn a_potential_states_its_frequency_and_counter_potentials() {
    let mut s = new_session();
    let set = run(&mut s, "set_potential", json!({ "name": "L1", "frequency": 50, "counter_potentials": ["N", "L2", "N"] })).unwrap();
    assert_eq!((&set["frequency"], &set["counter_potentials"]), (&json!(50.0), &json!(["N", "L2"])));
    for wrong in [json!(["nope"]), json!(["L1"])] {
        assert!(run(&mut s, "set_potential", json!({ "name": "L1", "counter_potentials": wrong })).is_err());
    }
    assert!(run(&mut s, "set_potential", json!({ "name": "L1", "frequency": -1 })).is_err());
    let signal = run(&mut s, "set_potential", json!({ "name": "1L1", "signal_of": "L1" })).unwrap();
    assert_eq!(signal["counter_potentials"], json!([]), "what it sets itself");
    assert_eq!(s.project().unwrap().potential("1L1").unwrap().frequency, 50.0, "taken from its potential");
    assert_eq!(run(&mut s, "set_potential", json!({ "name": "L1", "counter_potentials": [] })).unwrap()["counter_potentials"], json!([]));
}

/// F06.12: a potential definition point is placed on a wire only, with the name of its net or a free one.
#[test]
fn a_potential_definition_point_is_placed_by_command() {
    let mut s = new_session();
    let page = s.project().unwrap().pages[0].name.clone();
    let place = |s: &mut Session, y: f64, label: Option<&str>| {
        let mut args = json!({ "page": page, "symbol": "pot_def", "x": 80, "y": y });
        if let Some(l) = label {
            args["label"] = json!(l);
        }
        run(s, "place_symbol", args)
    };
    assert!(place(&mut s, 40.0, None).unwrap_err().contains("No wire at"));
    let prj = s.project_mut().unwrap();
    for y in [40.0, 60.0] {
        let id = prj.new_id();
        prj.pages[0].wires.push(openecraft_core::model::Wire { id, a: openecraft_core::geom::p(40.0, y), b: openecraft_core::geom::p(120.0, y), ..Default::default() });
    }
    assert_eq!(place(&mut s, 40.0, None).unwrap()["label"], "P1");
    assert_eq!(place(&mut s, 60.0, Some("L1")).unwrap()["label"], "L1");
}

/// F06.4: the cross-sections to choose from with their size in the other measure; an own list is written as at a wire, each
/// size once, and goes with an empty one; a text that is no size is refused.
#[test]
fn the_cross_sections_of_the_project_are_set_by_command() {
    let mut s = new_session();
    let usual = run(&mut s, "list_cross_sections", json!({})).unwrap();
    let row = |v: &serde_json::Value, size: &str| v["cross_sections"].as_array().unwrap().iter().find(|r| r["size"] == size).cloned().unwrap_or_else(|| panic!("{size} in {v}"));
    assert_eq!(usual["own_list"], false);
    assert_eq!((&row(&usual, "14 AWG")["other_unit"], &row(&usual, "2.5 mm²")["other_unit"]), (&json!("2.08 mm²"), &json!("14 AWG")));
    assert!((row(&usual, "250 kcmil")["mm2"].as_f64().unwrap() - 126.7).abs() < 0.1);
    let own = run(&mut s, "set_cross_sections", json!({ "sizes": ["1,5", "14 AWG", "1.5 mm²"] })).unwrap();
    assert_eq!(own["cross_sections"].as_array().unwrap().iter().map(|r| r["size"].as_str().unwrap()).collect::<Vec<_>>(), ["1.5 mm²", "14 AWG"]);
    assert!(run(&mut s, "set_cross_sections", json!({ "sizes": ["thick"] })).is_err());
    assert_eq!(s.project().unwrap().wire_defaults.cross_sections.len(), 2, "a refused list changes nothing");
    assert_eq!(run(&mut s, "set_cross_sections", json!({ "sizes": [] })).unwrap(), usual);
}

/// F06.4: a wire end nothing is chosen at takes termination and stripping length from its class, else its potential, else the
/// project; a termination of a level brings its own stripping length, and one chosen at the end wins over all.
#[test]
fn wire_ends_take_the_default_of_class_potential_and_project() {
    use openecraft_core::potentials::Source;
    use openecraft_core::production::Termination;
    let mut s = demo_session();
    run(&mut s, "set_ferrules", json!({ "ferrules": true, "twin_ferrules": false })).unwrap();
    s.project_mut().unwrap().layout.terminations.clear();
    let prj = s.project().unwrap().clone();
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let c = an.connections.iter().find(|c| c.joint.is_empty() && c.cable.is_empty() && !c.wires.is_empty() && prj.potentials.iter().any(|p| p.name == c.potential && p.signal_of.is_empty())).unwrap().clone();
    let [at, to] = [c.a, c.b].map(|p| openecraft_core::netlist::pin_designation(&prj, p));
    let end = |s: &Session| {
        let prj = s.project().unwrap();
        let ends = openecraft_core::analysis::Analysis::build(prj).ends;
        let e = ends.end(prj, &at, &to, "1.5 mm²").unwrap();
        (e.kind, e.strip, ends.given(&at, &to).source)
    };
    let usual = end(&s);
    assert_eq!((usual.0, &usual.2), (Termination::Ferrule, &Source::None));
    // The project default passes a defined potential by unless the project says so.
    run(&mut s, "set_wire_defaults", json!({ "termination": "pin", "stripping_length": 9, "through_potentials": false })).unwrap();
    assert_eq!(end(&s), usual);
    let changed = run(&mut s, "set_wire_defaults", json!({ "through_potentials": true })).unwrap();
    assert!(changed["connections_changed"].as_u64().unwrap() > 0, "{changed}");
    assert_eq!((changed["wire_defaults"]["termination"].as_str(), changed["wire_defaults"]["stripping_length"].as_f64()), (Some("pin"), Some(9.0)));
    assert_eq!(end(&s), (Termination::Pin, 9.0, Source::Default));
    // A length of the potential goes with the termination of the project, a termination of its own does without its length.
    run(&mut s, "set_potential", json!({ "name": c.potential, "stripping_length": 11 })).unwrap();
    assert_eq!(end(&s), (Termination::Pin, 11.0, Source::Default));
    let p = run(&mut s, "set_potential", json!({ "name": c.potential, "termination": "ring", "stripping_length": 0 })).unwrap();
    assert_eq!((p["termination"].as_str(), p["stripping_length"].as_f64()), (Some("ring"), Some(0.0)));
    let ring = end(&s);
    assert_eq!((ring.0, &ring.2), (Termination::Ring, &Source::Potential(c.potential.clone())));
    assert_ne!(ring.1, 9.0);
    let class = run(&mut s, "set_connection_class", json!({ "name": "Bare ends", "termination": "bare", "stripping_length": 6 })).unwrap();
    assert_eq!(class["termination"], "bare");
    let prj = s.project_mut().unwrap();
    for (page, wire) in c.wires.iter() {
        prj.pages[*page].wires.iter_mut().find(|w| w.id == *wire).unwrap().class = "Bare ends".into();
    }
    assert_eq!(end(&s), (Termination::Bare, 6.0, Source::Class("Bare ends".into())));
    run(&mut s, "set_termination", json!({ "at": at, "to": to, "kind": "fork" })).unwrap();
    let chosen = end(&s);
    assert_eq!(chosen.0, Termination::Fork);
    assert_ne!(chosen.1, 6.0, "a chosen termination brings its own length");
    for args in [json!({ "termination": "twin_ferrule" }), json!({ "termination": "glue" }), json!({ "stripping_length": 400 })] {
        assert!(run(&mut s, "set_wire_defaults", args.clone()).is_err(), "{args}");
    }
    run(&mut s, "set_connection_class", json!({ "name": "Bare ends", "termination": "auto", "stripping_length": 0 })).unwrap();
    assert!(s.project().unwrap().connection_class("Bare ends").unwrap().ends.is_unset());
}
