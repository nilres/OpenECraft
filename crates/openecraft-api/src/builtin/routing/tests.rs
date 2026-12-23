use super::*;
use crate::builtin::testing::*;

fn demo() -> Session {
    let mut s = demo_session();
    s.project_mut().unwrap().info.name = "Demo".into();
    s
}

#[test]
fn project_cable_parts_are_listed_once_with_local_metadata() {
    let mut s=demo();
    let number="GEN.CBL-4G1.5";
    let prj=s.project_mut().unwrap();
    let part=prj.parts.iter_mut().find(|p|p.number==number).unwrap();
    part.group="Cables".into();part.description="Edited project cable".into();part.tech_data="Outer diameter: 6.3 mm".into();
    prj.parts.push(openecraft_core::parts::Part {number:"PROJECT.CABLE".into(),group:"Cables".into(),..Default::default()});
    let before=serde_json::to_value(s.project().unwrap()).unwrap();
    let choices=run(&mut s,"list_cable_parts",json!({})).unwrap();
    let rows=choices.as_array().unwrap();
    let matches:Vec<_>=rows.iter().filter(|p|p["number"]==number).collect();
    assert_eq!(matches.len(),1);
    assert_eq!(matches[0]["description"],"Edited project cable");
    assert!((matches[0]["diameter_mm"].as_f64().unwrap()-6.3).abs()<0.00001);
    assert!(rows.iter().any(|p|p["number"]=="PROJECT.CABLE"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(),before);
}

#[test]
fn catalog_cable_geometry_is_applied_through_the_shared_registry() {
    let mut s=demo();
    s.project_mut().unwrap().parts.push(openecraft_core::parts::Part {number:"DECLARED".into(),group:"Cables".into(),type_number:"Test cable".into(),
        tech_data:"Cores: BN BU\nCross-section: 0.75 mm²\nOuter diameter: 6.3 mm".into(),..Default::default()});
    s.project_mut().unwrap().parts.push(openecraft_core::parts::Part {number:"RELAY".into(),group:"Relays".into(),..Default::default()});
    let old=s.project().unwrap().cable("-W1").unwrap().part.clone();
    s.project_mut().unwrap().pages[0].symbols.push(openecraft_core::model::SymbolInst {id:999_999,sym:"coil".into(),tag:"-W1".into(),
        values:std::collections::BTreeMap::from([("function.part_number".into(),old)]).into(),..Default::default()});
    let result=run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"DECLARED"})).unwrap();
    assert_eq!((result["part"].as_str(),result["cores"].as_str()),(Some("DECLARED"),Some("BN BU")));
    assert!((result["diameter_mm"].as_f64().unwrap()-6.3).abs()<0.00001);
    assert_eq!(s.project().unwrap().cable("-W1").unwrap().diameter,6.3);
    let selected=s.project().unwrap().pages[0].symbols.last().unwrap().selected_part_number(s.project().unwrap());
    assert_eq!(selected,Some("DECLARED"));
    let before=serde_json::to_value(s.project().unwrap()).unwrap();
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"MISSING"})).unwrap_err().contains("No part"));
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"RELAY"})).unwrap_err().contains("not a cable"));
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W99","part":"DECLARED"})).unwrap_err().contains("No cable"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(),before);
    run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"GEN.CBL-4G1.5"})).unwrap();
    assert_eq!(s.project().unwrap().cable("-W1").unwrap().diameter,0.);
}

#[test]
fn rules_paths_and_reservations() {
    let mut s = demo();
    let r = run(&mut s, "routing_rules", json!({ "grid": 20, "segregation": 150, "wires_3d": true })).unwrap();
    assert_eq!((r["grid"].as_f64(), r["segregation"].as_f64(), r["wires_3d"].as_bool()), (Some(20.0), Some(150.0), Some(true)));
    let p = run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "kind": "cables", "classes": "signal, control", "width": 40 })).unwrap();
    assert_eq!((p["kind"].as_str(), p["points"][0][2].as_f64()), (Some("Cables"), Some(70.0)));
    assert!(run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[1, 1]] })).unwrap_err().contains("2 points"));
    assert!(run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[1, 1], [2, 2]], "classes": "mains" })).unwrap_err().contains("Unknown class"));
    let res = run(&mut s, "add_routing_reservation", json!({ "enclosure": "+CAB1", "x": 300, "y": 600, "w": 200, "h": 100, "mode": "power" })).unwrap();
    assert_eq!(res["mode"]["For"], "Power");
    let list = run(&mut s, "list_routing", json!({})).unwrap();
    assert!(list["paths"].as_array().unwrap().iter().any(|x| x["id"] == p["id"]));
    let id = res["id"].as_u64().unwrap();
    run(&mut s, "remove_routing_object", json!({ "enclosure": "+CAB1", "id": id })).unwrap();
    assert!(run(&mut s, "remove_routing_object", json!({ "enclosure": "+CAB1", "id": id })).unwrap_err().contains("No routing path"));
}

#[test]
fn routing_list_freezing_and_shields() {
    let mut s = demo();
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!((items[0]["key"].as_str(), items[0]["class"].as_str()), (Some("-W1"), Some("power")));
    assert!(items[0]["cut_mm"].as_f64().unwrap() >= items[0]["length_mm"].as_f64().unwrap());
    let all = run(&mut s, "list_routing", json!({})).unwrap();
    assert!(!all["bundles"].as_array().unwrap().is_empty());
    let f = run(&mut s, "freeze_routes", json!({ "keys": "-W1" })).unwrap();
    assert_eq!((f["frozen"].as_u64(), f["total"].as_u64()), (Some(1), Some(1)));
    assert!(run(&mut s, "freeze_routes", json!({ "keys": "-W99" })).unwrap_err().contains("No routed item"));
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    assert_eq!(list["items"][0]["status"], "frozen");
    let r = run(&mut s, "freeze_routes", json!({ "release": true })).unwrap();
    assert_eq!(r["released"], 1);
    let c = run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": true, "ends": "first", "diameter": 11.5 })).unwrap();
    assert_eq!((c["shielded"].as_bool(), c["ends"].as_str(), c["diameter_mm"].as_f64()), (Some(true), Some("first"), Some(11.5)));
    let list = run(&mut s, "list_routing", json!({})).unwrap();
    let shield = &list["shields"][0];
    assert_eq!(shield["cable"], "-W1");
    assert_eq!(shield["ends"][1]["termination"], "not connected");
    assert!(run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "ends": "middle" })).unwrap_err().contains("Unknown shield ends"));
}

#[test]
fn laying_and_installation_zones() {
    let mut s = demo();
    let r = run(&mut s, "routing_rules", json!({ "laying": "wall", "slot_depth": 40 })).unwrap();
    assert_eq!((r["laying"].as_str(), r["slot_depth"].as_f64(), r["floor_depth"].as_f64()), (Some("Wall"), Some(40.0), Some(60.0)));
    assert!(run(&mut s, "routing_rules", json!({ "laying": "air" })).unwrap_err().contains("air"));
    // One cable in the floor, back to the default.
    let l = run(&mut s, "set_laying", json!({ "item": "-W1", "laying": "floor" })).unwrap();
    assert_eq!((l["default"].as_str(), l["items"]["-W1"].as_str()), (Some("wall"), Some("floor")));
    let l = run(&mut s, "set_laying", json!({ "item": "-W1", "laying": "default" })).unwrap();
    assert_eq!(l["items"], json!({}));
    // The zones of DIN 18015-3; the middle one switched on, a zone of its own, reset.
    let z = run(&mut s, "installation_zones", json!({})).unwrap();
    let names: Vec<&str> = z.as_array().unwrap().iter().map(|z| z["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ZW-o", "ZW-m", "ZW-u", "ZS-t", "ZS-f", "ZS-e", "ZD-r", "ZF"]);
    let z = run(&mut s, "installation_zones", json!({ "name": "zw-m", "on": true })).unwrap();
    assert_eq!(z[1]["on"], true);
    let z = run(&mut s, "installation_zones", json!({ "name": "ZX", "kind": "above_floor", "from": 600, "to": 800 })).unwrap();
    assert_eq!((z[8]["kind"].as_str(), z[8]["to"].as_f64()), (Some("above_floor"), Some(800.0)));
    assert!(run(&mut s, "installation_zones", json!({ "name": "ZX", "from": 900 })).unwrap_err().contains("ZX"));
    let z = run(&mut s, "installation_zones", json!({ "reset": true })).unwrap();
    assert_eq!((z.as_array().unwrap().len(), z[1]["on"].as_bool()), (8, Some(false)));
}

#[test]
fn failed_search_reuse_is_optional_preserved_and_can_be_disabled() {
    let mut s=demo();assert!(!s.project().unwrap().layout.routing.reuse_failed_searches);
    let on=run(&mut s,"routing_rules",json!({"reuse_failed_searches":true})).unwrap();
    assert_eq!(on["reuse_failed_searches"],true);
    run(&mut s,"routing_rules",json!({"grid":20})).unwrap();
    assert!(s.project().unwrap().layout.routing.reuse_failed_searches);
    run(&mut s,"routing_rules",json!({"reuse_failed_searches":false})).unwrap();
    assert!(!s.project().unwrap().layout.routing.reuse_failed_searches);
}

#[test]
fn cables_are_added_changed_listed_and_keep_their_wires_with_a_part() {
    let mut s = new_session();
    let added = run(&mut s, "add_cable", json!({ "tag": "-W5", "length": 15, "description": "Pump P1" })).unwrap();
    assert_eq!((added["cable"].as_str(), added["length_m"].as_f64(), added["wires"].as_u64()), (Some("-W5"), Some(15.0), Some(0)));
    assert!(run(&mut s, "add_cable", json!({ "tag": "-W5" })).unwrap_err().contains("already exists"));
    let next = run(&mut s, "add_cable", json!({ "part": "GEN.CBL-4G1.5" })).unwrap();
    assert_eq!(next["part"], "GEN.CBL-4G1.5");
    assert_ne!(next["cable"], "-W5");
    assert!(run(&mut s, "add_cable", json!({ "part": "NOPE" })).is_err());
    assert_eq!(s.project().unwrap().cables.len(), 2, "a failed command adds nothing");

    // A cable definition numbers the cores; the part names them, the wires follow.
    for x in [40, 48, 56, 64] {
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 40], [x, 120]] })).unwrap();
    }
    run(&mut s, "add_cable_definition", json!({ "page": "1", "points": [[32, 80], [72, 80]], "cable": "-W9" })).unwrap();
    run(&mut s, "apply_cable_part", json!({ "cable": "-W9", "part": "GEN.CBL-4G1.5" })).unwrap();
    let prj = s.project().unwrap();
    let cores: Vec<&str> = prj.pages[0].wires.iter().filter(|w| w.cable == "-W9").map(|w| w.core.as_str()).collect();
    assert_eq!(cores.join(" "), prj.cable("-W9").unwrap().cores);

    let set = run(&mut s, "set_cable", json!({ "cable": "-W9", "cores": "1 2 3 GNYE", "length": 7.5, "cross_section": "2.5 mm²" })).unwrap();
    assert_eq!((set["length_m"].as_f64(), set["cross_section"].as_str(), set["wires"].as_u64()), (Some(7.5), Some("2.5 mm²"), Some(4)));
    let prj = s.project().unwrap();
    let cores: Vec<&str> = prj.pages[0].wires.iter().filter(|w| w.cable == "-W9").map(|w| w.core.as_str()).collect();
    assert_eq!(cores, ["1", "2", "3", "GNYE"]);
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W99" })).is_err());
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W9", "length": -1 })).is_err());
    let list = run(&mut s, "list_cables", json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3);
}

#[test]
fn the_routing_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo().project().unwrap().clone());
    c.step("routing_rules", json!({ "grid": 20, "segregation": 150, "wires_3d": true }));
    c.step("set_laying", json!({ "item": "-W1", "laying": "floor" }));
    c.step("installation_zones", json!({ "name": "ZX", "kind": "above_floor", "from": 600, "to": 800 }));
    c.step("add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "kind": "cables", "classes": "signal, control", "width": 40 }));
    let id = c.prj.layout.enclosures[0].paths[0].id;
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": true, "width": 60 }));
    c.step("add_routing_reservation", json!({ "enclosure": "+CAB1", "x": 300, "y": 600, "w": 200, "h": 100, "mode": "power" }));
    let id = c.prepare("list_routing", json!({}))["paths"][0]["id"].as_u64().unwrap();
    c.step("remove_routing_object", json!({ "enclosure": "+CAB1", "id": id }));
    let an = Analysis::build(&c.prj);
    let wire = an.wiring.iter().find(|w| w.cable.is_empty()).map(routing3d::wire_key).unwrap();
    let ducts: Vec<String> = c.prj.layout.enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct).map(|i| i.id.to_string()).collect();
    c.step("add_route_rule", json!({ "wire": wire, "through": ducts[0] }));
    c.step("add_route_rule", json!({ "wire": wire, "avoid": ducts[1], "position": 1 }));
    let id = c.prepare("list_route_rules", json!({}))["rules"][0]["id"].as_u64().unwrap();
    c.step("edit_route_rule", json!({ "id": id, "through": ducts[1], "avoid": ducts[2] }));
    c.step("move_route_rule", json!({ "id": id, "position": 2 }));
    c.step("remove_route_rule", json!({ "id": id }));
    c.step("freeze_routes", json!({ "keys": "-W1" }));
    c.step("add_control_point", json!({ "key": "-W1", "enclosure": "+CAB1", "x": 200, "y": 200, "z": 50 }));
    c.step("move_control_point", json!({ "key": "-W1", "index": 1, "enclosure": "+CAB1", "x": 250, "y": 220, "z": 50 }));
    c.step("remove_control_point", json!({ "key": "-W1" }));
    c.step("set_cable_shield", json!({ "cable": "-W1", "shielded": true, "ends": "first", "diameter": 11.5 }));
    c.step("add_cable", json!({ "tag": "-W5", "length": 15, "description": "Pump P1" }));
    c.step("set_cable", json!({ "cable": "-W5", "length": 7.5 }));
    c.step("apply_cable_part", json!({ "cable": "-W5", "part": "GEN.CBL-4G1.5" }));
    c.step("move_cable_core", json!({ "cable": "-W1", "core": "GNYE", "before": "BN" }));
    let key = c.prepare("list_connections", json!({}))[0]["key"].clone();
    c.step("assign_core", json!({ "cable": "-W1", "core": "BN", "connection": key }));
    c.step("set_core_spare", json!({ "cable": "-W1", "core": "GNYE", "spare": true }));
    c.step("add_shield", json!({ "cable": "-W1", "extent": "group", "cores": "BN GNYE" }));
    let shield = c.prepare("list_cable_cores", json!({ "cable": "-W1" }))["shields"][0]["id"].clone();
    c.step("remove_shield", json!({ "cable": "-W1", "shield": shield }));
    c.covers(CTX_COMMANDS);
}

#[test]
fn a_cable_command_adds_the_missing_glands_inside_its_typed_step() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo().project().unwrap().clone());
    // An old file: glands added automatically, but the cable's gland is missing.
    c.prj.layout.auto_glands = true;
    c.prj.layout.enclosures.iter_mut().for_each(|e| e.items.retain(|i| !i.part.starts_with("GEN.GLAND")));
    c.step("set_cable", json!({ "cable": "-W1", "length": 9 }));
    assert!(c.prj.layout.enclosures.iter().flat_map(|e| &e.items).any(|i| i.part.starts_with("GEN.GLAND")), "the gland follows");
}

#[test]
fn cable_cores_are_moved_and_wires_keep_them() {
    let mut s = demo();
    let wires = |s: &Session| s.project().unwrap().pages.iter().flat_map(|pg| &pg.wires).filter(|w| w.cable == "-W1").map(|w| (w.id, w.core.clone())).collect::<Vec<_>>();
    let before = wires(&s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    let last = cores.last().unwrap().clone();
    let out = run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": last, "before": cores[0] })).unwrap();
    let mut moved = cores.clone();
    moved.rotate_right(1);
    assert_eq!(out["cores"], moved.join(" "));
    let out = run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": last })).unwrap();
    assert_eq!(out["cores"], cores.join(" "));
    assert_eq!(wires(&s), before, "wires keep their cores");
    assert_eq!(run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": "RD" })).unwrap_err(), "No core RD on cable -W1");
    assert_eq!(run(&mut s, "move_cable_core", json!({ "cable": "-W9", "core": "1" })).unwrap_err(), "No cable -W9");
}

/// Two different connection keys of the demo, as `list_connections` gives them.
fn two_keys(s: &mut Session) -> (String, String) {
    let all = run(s, "list_connections", json!({})).unwrap();
    let mut keys: Vec<String> = all.as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap().to_string()).collect();
    keys.sort();
    keys.dedup();
    (keys[0].clone(), keys[1].clone())
}

#[test]
fn cable_cores_carry_connections_and_shields_through_a_reload() {
    let mut s = demo();
    let (k1, k2) = two_keys(&mut s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    let (c0, c1, c2) = (cores[0].as_str(), cores[1].as_str(), cores[2].as_str());
    let r = run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c0, "connection": k1 })).unwrap();
    assert_eq!(r["connection"], json!(k1));
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c1, "connection": k2 })).unwrap();
    let before = s.project().unwrap().cable("-W1").unwrap().clone();
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c2, "connection": k1 })).unwrap_err().contains("already carried"));
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c2, "connection": "999:0-998:0" })).unwrap_err().contains("No connection"));
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": "XX" })).unwrap_err().contains("No core"));
    assert_eq!(s.project().unwrap().cable("-W1").unwrap(), &before);
    run(&mut s, "set_core_spare", json!({ "cable": "-W1", "core": c2, "spare": true })).unwrap();
    let shield = run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "group", "cores": format!("{c0} {c1}"), "name": "S1" })).unwrap();
    assert!(run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "half" })).unwrap_err().contains("Unknown shield extent"));
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["cores"][0]["connection"].clone(), listed["cores"][2]["spare"].clone()), (json!(k1), json!(true)));
    assert_eq!((listed["shields"][0]["extent"].clone(), listed["shields"][0]["cores"].clone()), (json!("group"), json!([c0, c1])));
    let prj = s.project().unwrap();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.cable("-W1"), prj.cable("-W1"));
    // Freed again, and the shield gone.
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c0 })).unwrap();
    assert!(s.project().unwrap().cable("-W1").unwrap().core_row(c0).unwrap().connection.is_none());
    run(&mut s, "remove_shield", json!({ "cable": "-W1", "shield": shield["shield"] })).unwrap();
    assert!(s.project().unwrap().cable("-W1").unwrap().shields.is_empty());
}

#[test]
fn renamed_cores_keep_their_connection() {
    let mut s = demo();
    let (k1, _) = two_keys(&mut s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": cores[1], "connection": k1 })).unwrap();
    let renamed: Vec<String> = (1..=cores.len()).map(|i| i.to_string()).collect();
    run(&mut s, "set_cable", json!({ "cable": "-W1", "cores": renamed.join(" ") })).unwrap();
    let c = s.project().unwrap().cable("-W1").unwrap();
    assert_eq!(c.core_row("2").and_then(|r| r.connection).map(|k| k.to_string()), Some(k1));
}

/// Plan 2.29, PR 2: a core taken off a wire leaves the core row of the cable in the same step, and undo puts it back.
#[test]
fn the_core_rows_follow_the_wires_in_the_step_of_the_edit() {
    let (plugins, mut prj) = crate::builtin::step_testing::setup();
    prj.normalize();
    let cable = prj.cable("-W1").unwrap();
    let carried: Vec<String> = cable.core_rows.iter().filter(|r| r.connection.is_some()).map(|r| r.name.clone()).collect();
    assert!(carried.len() > 1, "{carried:?}");
    let (page, w) = prj.pages.iter().find_map(|pg| pg.wires.iter().find(|w| w.cable == "-W1" && w.core == carried[0]).map(|w| (pg.name.clone(), w.id))).unwrap();
    let after = crate::builtin::step_testing::step(&plugins, &prj, "update_wire", json!({ "page": page, "id": w, "cable": "", "core": "" }), false, &[]);
    let row = |p: &Project, core: &str| p.cable("-W1").unwrap().core_row(core).and_then(|r| r.connection);
    assert_eq!(row(&after, &carried[0]), None);
    assert_eq!(row(&after, &carried[1]), row(&prj, &carried[1]));
}

/// Roadmap 2.27: the network is the ducts and the drawn paths; routes and duct fill follow every edit of it.
#[test]
fn a_drawn_path_joins_ducts_and_routes_and_fill_follow_its_edits() {
    use crate::builtin::step_testing::Chain;
    use openecraft_core::panel::{Face, ItemKind};
    let mut prj = demo().project().unwrap().clone();
    // The ducts across the plate alone: no way from one to the next.
    let e = &mut prj.layout.enclosures[0];
    e.items.retain(|i| i.kind != ItemKind::Duct || i.face != Face::Plate || i.horizontal());
    let ducts: Vec<_> = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).map(|i| (i.y + i.h / 2.0, i.id)).collect();
    assert!(ducts.len() > 2, "{ducts:?}");
    let (top, bottom) = (ducts.iter().map(|d| d.0).fold(f32::INFINITY, f32::min), ducts.iter().map(|d| d.0).fold(0.0, f32::max));
    let state = |prj: &Project| {
        let an = Analysis::build(prj);
        let wires: Vec<_> = an.wiring.iter().map(|w| (w.route.via_ducts, w.route.points.clone(), w.length)).collect();
        (wires, an.duct_fill.iter().map(|f| (f.duct, f.total_wires, f.percent)).collect::<Vec<_>>())
    };
    let through = |wires: &[(bool, Vec<openecraft_core::geom::P>, f32)]| wires.iter().filter(|w| w.0).count();
    let mut c = Chain::new(prj);
    let apart = state(&c.prj);

    c.step("add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, top], [300, bottom]] }));
    let id = c.prj.layout.enclosures[0].paths[0].id;
    let joined = state(&c.prj);
    assert!(through(&joined.0) > through(&apart.0), "{} wires in the ducts, then {}", through(&apart.0), through(&joined.0));
    let more = joined.1.iter().filter(|f| apart.1.iter().find(|x| x.0 == f.0).is_none_or(|x| x.1 < f.1)).count();
    let load = |prj: &Project| Analysis::build(prj).routing.paths.iter().find(|u| u.path == id).map(|u| u.items);
    assert!(load(&c.prj).is_some_and(|n| n > 0), "the wires count in the path");
    assert!(more >= 2, "ducts with more wires: {more}, {:?} then {:?}", apart.1, joined.1);

    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": true }));
    assert_eq!(state(&c.prj), apart, "closed");
    assert_eq!(load(&c.prj), Some(0), "still listed");
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": false }));
    assert_eq!(state(&c.prj), joined, "open again");
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "points": [[60, top], [60, bottom]] }));
    let moved = state(&c.prj);
    assert!(moved != joined && moved != apart);
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "length": 900 }));
    assert!(state(&c.prj) != moved, "a set length");

    // The network is stored: the project read again gives the same routes, as a folder and as one file.
    let last = state(&c.prj);
    assert_eq!(c.prj.file_format(), openecraft_core::model::NEWEST_FORMAT, "0.1.7 would drop the set length on a save");
    let (folder, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&c.prj).unwrap()).unwrap();
    let (file, _) = openecraft_core::archive::read_project(c.prj.to_json().as_bytes()).unwrap();
    for (read, name) in [(folder, "folder"), (file, "file")] {
        assert_eq!(read.layout, c.prj.layout, "{name}");
        assert_eq!(state(&read), last, "{name}");
    }
    c.step("remove_routing_object", json!({ "enclosure": "+CAB1", "id": id }));
    assert_eq!(state(&c.prj), apart, "removed");
}

#[test]
fn a_routing_path_is_edited_by_what_is_given() {
    let mut s = demo();
    let p = run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "height": 30, "classes": "signal", "name": "A" })).unwrap();
    assert!(p.get("closed").is_none() && p.get("length").is_none(), "left out while they say nothing: {p}");
    let mut edit = |args: Value| {
        let mut all = json!({ "enclosure": "+CAB1", "id": p["id"] });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "edit_routing_path", all)
    };
    let q = edit(json!({ "width": 20, "kind": "wires", "name": "B" })).unwrap();
    assert_eq!((&q["points"], &q["classes"], q["width"].as_f64(), &q["kind"], &q["name"]), (&p["points"], &p["classes"], Some(20.0), &json!("Wires"), &json!("B")));
    // New corners keep the height, a new height the corners.
    let q = edit(json!({ "points": [[100, 50], [100, 700], [200, 700]] })).unwrap();
    assert_eq!((q["points"].as_array().unwrap().len(), &q["points"][2][2]), (3, &p["points"][0][2]));
    let r = edit(json!({ "height": 50, "classes": "" })).unwrap();
    assert_eq!((r["points"][2][0].as_f64(), r["points"][2][2].as_f64()), (q["points"][2][0].as_f64(), Some(70.0)));
    assert!(r.get("classes").is_none(), "all classes");
    assert!(edit(json!({ "points": [[1, 1]] })).unwrap_err().contains("2 points"));
    assert!(edit(json!({ "length": -1 })).is_err());
    assert!(edit(json!({ "id": 0 })).unwrap_err().contains("No routing path 0"));
}

/// Roadmap 2.27 PR 3: a wire takes the longer duct by a rule, the fill follows, and deleting the duct lays it the
/// short way and reports the rule.
#[test]
fn a_rule_leads_a_wire_and_a_deleted_duct_is_reported() {
    use crate::builtin::step_testing::Chain;
    let mut prj = demo().project().unwrap().clone();
    prj.layout.duct_fill_limit = 1000.0;
    let start = Analysis::build(&prj);
    let runs = |an: &Analysis, key: &str| an.wiring.iter().find(|w| routing3d::wire_key(w) == key).map(|w| (w.route.runs.iter().map(|r| r.duct).collect::<Vec<_>>(), w.length)).unwrap();
    // A single wire on the plate, and a duct off its way that it can be led through.
    let e = &prj.layout.enclosures[0];
    let ducts: Vec<u64> = e.items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.face == openecraft_core::panel::Face::Plate).map(|i| i.id).collect();
    let (key, duct) = start
        .wiring
        .iter()
        .filter(|w| w.enclosure == 0 && w.legs.is_empty() && w.cable.is_empty() && w.route.via_ducts && w.door == (None, None))
        .flat_map(|w| ducts.iter().map(move |&d| (w, d)))
        .filter(|(w, d)| w.route.runs.iter().all(|r| r.duct != *d))
        .find_map(|(w, d)| {
            let mut led = prj.clone();
            let applies_to = RuleTarget::Wire(routing3d::wire_key(w).into());
            led.layout.route_rules.push(RouteRule { id: 1, applies_to, steps: vec![RouteStep { take: Take::Through, object: d }] });
            let key = routing3d::wire_key(w);
            Analysis::build(&led).wiring.iter().any(|x| routing3d::wire_key(x) == key && x.ruled.led).then_some((key, d))
        })
        .expect("a wire that can be led through another duct");
    let problems = |prj: &Project| openecraft_core::panel::route_rules::problems(prj, &Analysis::build(prj).wiring).iter().map(|i| i.message()).collect::<Vec<_>>();
    let wires_in = |an: &Analysis, duct: u64| an.duct_fill.iter().find(|f| f.duct == duct).map_or(0, |f| f.total_wires);
    let (short, length) = runs(&start, &key);
    let mut c = Chain::new(prj);

    c.step("add_route_rule", json!({ "wire": key, "through": duct.to_string() }));
    let led = Analysis::build(&c.prj);
    let (way, longer) = runs(&led, &key);
    assert!(way.contains(&duct) && longer > length, "{short:?} {length}, then {way:?} {longer}");
    assert_eq!(wires_in(&led, duct), wires_in(&start, duct) + 1, "the fill follows");
    assert_eq!(led.routing.item(&key).map(|i| i.length.round()), Some(longer.round()), "the 3D routing lays it there too");
    assert_eq!(problems(&c.prj), Vec::<String>::new());

    // A rule for the same wire that disagrees: the higher one wins.
    c.step("add_route_rule", json!({ "wire": key, "avoid": duct.to_string() }));
    let lower = c.prj.layout.route_rules[1].id;
    assert_eq!(runs(&Analysis::build(&c.prj), &key), (way.clone(), longer));
    assert_eq!(problems(&c.prj), ["Routing rule 2: step 1 is overruled by routing rule 1"]);
    c.step("move_route_rule", json!({ "id": lower, "position": 1 }));
    assert_eq!(runs(&Analysis::build(&c.prj), &key), (short.clone(), length));
    c.step("remove_route_rule", json!({ "id": lower }));

    // Stored: read again, as a folder and as one file, it leads the same way.
    let (folder, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&c.prj).unwrap()).unwrap();
    let (file, _) = openecraft_core::archive::read_project(c.prj.to_json().as_bytes()).unwrap();
    for read in [folder, file] {
        assert_eq!(read.layout, c.prj.layout);
        assert_eq!(runs(&Analysis::build(&read), &key), (way.clone(), longer));
    }

    c.prj.layout.enclosures[0].items.retain(|i| i.id != duct);
    let gone = Analysis::build(&c.prj);
    assert!(!runs(&gone, &key).0.contains(&duct));
    assert_eq!(c.prj.layout.route_rules.len(), 1, "the rule stays");
    assert_eq!(problems(&c.prj), ["Routing rule 1: the cable duct or routing path of step 1 is gone, the step is skipped"]);
}

#[test]
fn a_rule_is_refused_when_it_names_no_wire_or_duct() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let single = an.wiring.iter().find(|w| w.cable.is_empty()).map(routing3d::wire_key).unwrap();
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct).unwrap().id;
    let mut refused = |args: Value, text: &str| {
        let e = run(&mut s, "add_route_rule", args).unwrap_err();
        assert!(e.contains(text), "{e}");
    };
    refused(json!({ "wire": "-K99:1|-K99:2", "through": duct.to_string() }), "No wire");
    refused(json!({ "wire": single, "through": "999999" }), "No cable duct or routing path 999999");
    refused(json!({ "wire": single }), "needs a cable duct");
    refused(json!({ "wire": single, "through": duct.to_string(), "avoid": duct.to_string() }), "twice");
    refused(json!({ "wire": single, "through": duct.to_string(), "position": 0 }), "No place 0");
    if let Some(w) = an.wiring.iter().find(|w| !w.cable.is_empty()) {
        refused(json!({ "wire": routing3d::wire_key(w), "through": duct.to_string() }), "core of the cable");
    }
    assert!(run(&mut s, "remove_route_rule", json!({ "id": 5 })).unwrap_err().contains("No routing rule 5"));
    assert!(s.project().unwrap().layout.route_rules.is_empty());
}

#[test]
fn a_rule_follows_a_renamed_device() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let w = an.wiring.iter().find(|w| w.cable.is_empty() && w.from.starts_with('-') && w.from.contains(':')).unwrap();
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct).unwrap().id;
    let made = run(&mut s, "add_route_rule", json!({ "wire": format!("{}|{}", w.to, w.from), "through": duct.to_string() })).unwrap();
    let id = made["id"].as_u64().unwrap();
    let r = run(&mut s, "edit_route_rule", json!({ "id": id, "wire": routing3d::wire_key(w), "through": "", "avoid": duct.to_string() })).unwrap();
    assert_eq!((r["wire"].as_str(), r["steps"][0]["take"].as_str(), r["steps"][0]["object"].as_u64()), (Some(routing3d::wire_key(w).as_str()), Some("avoid"), Some(duct)));
    let tag = w.from.split(':').next().unwrap();
    run(&mut s, "rename_device", json!({ "tag": tag, "new_tag": "-Z9" })).unwrap();
    let list = run(&mut s, "list_route_rules", json!({})).unwrap();
    let wire = list["rules"][0]["wire"].as_str().unwrap();
    assert!(wire.starts_with("-Z9:"), "{wire}");
    assert!(!list["problems"].to_string().contains("not in the panel wiring"), "{list}");
}
