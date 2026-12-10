use super::*;
use crate::builtin::step_testing::{setup, step};
use crate::builtin::TYPED;
use crate::Plugins;
use openecraft_core::sample::demo_project;

#[test]
fn the_region_commands_are_typed_and_have_a_context_body() {
    let (p, _) = setup();
    for s in CTX_COMMANDS {
        assert!(TYPED.contains(&s.name) && p.command(s.name).unwrap().ctx.is_some(), "{}", s.name);
    }
}

/// Runs a command as the command line does, with the fixups after it (devices follow the regions).
fn run(p: &Plugins, prj: &mut Project, name: &str, args: Value) -> Result<Value, String> {
    let mut h = openecraft_core::history::History::new(prj);
    p.run_txn(p.command(name).unwrap(), &mut h, prj, openecraft_core::engine::Origin::Cli, true, args.as_object().unwrap()).map(|(v, _)| v)
}

#[test]
fn a_device_inside_a_region_takes_its_structure_and_moving_it_out_changes_it() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    prj.pages[0].function = "SYS".into();
    prj.pages[0].location = "CAB1".into();
    let coil = run(&p, &mut prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 100 })).unwrap();
    assert_eq!(coil["tag"], "=SYS+CAB1-K1");
    // A triangle around the coil.
    let r = run(&p, &mut prj, "add_region", json!({ "page": "1", "points": [[60, 140], [140, 140], [100, 60]], "location": "+FIELD", "name": "Field" })).unwrap();
    assert_eq!((r["identifiers"].as_str(), r["kind"].as_str()), (Some("+FIELD"), Some("structure_box")));
    assert_eq!(r["devices"], json!(["=SYS+FIELD-K1"]));
    let at = run(&p, &mut prj, "get_regions_at", json!({ "page": "1", "symbol": coil["id"] })).unwrap();
    assert_eq!((at["regions"].as_array().unwrap().len(), at["structure"].as_str()), (1, Some("=SYS+FIELD")));
    // Moved out of the triangle: back to the page's structure.
    run(&p, &mut prj, "move_items", json!({ "page": "1", "ids": [coil["id"]], "dx": 0, "dy": 60 })).unwrap();
    assert_eq!(prj.all_tags(), vec!["=SYS+CAB1-K1".to_string()]);
    // And back in.
    run(&p, &mut prj, "move_items", json!({ "page": "1", "ids": [coil["id"]], "dx": 0, "dy": -60 })).unwrap();
    assert_eq!(prj.all_tags(), vec!["=SYS+FIELD-K1".to_string()]);
}

#[test]
fn nested_regions_give_the_innermost_value_and_bad_outlines_are_refused() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    let outer = run("add_region", json!({ "page": "1", "points": [[0, 0], [200, 0], [200, 200], [0, 200]], "function": "A1", "location": "L1" })).unwrap();
    run("add_region", json!({ "page": "1", "points": [[50, 50], [150, 50], [150, 150], [50, 150]], "location": "L2", "kind": "mounting_panel" })).unwrap();
    let at = run("get_regions_at", json!({ "page": "1", "x": 100, "y": 100 })).unwrap();
    assert_eq!(at["structure"], "=A1+L2");
    assert_eq!(at["regions"][0]["kind"], "mounting_panel");
    let at = run("get_regions_at", json!({ "page": "1", "x": 10, "y": 10 })).unwrap();
    assert_eq!(at["structure"], "=A1+L1");
    assert!(run("add_region", json!({ "page": "1", "points": [[0, 0], [10, 0]] })).unwrap_err().contains("3 corners"));
    assert!(run("add_region", json!({ "page": "1", "points": [[0, 0], [20, 10], [20, 0], [0, 20]] })).unwrap_err().contains("crosses itself"));
    assert!(run("update_region", json!({ "page": "1", "id": outer["id"], "location": "A B" })).is_err());
    assert!(run("update_region", json!({ "page": "1", "id": 999 })).is_err());
    assert_eq!(run("list_regions", json!({})).unwrap().as_array().unwrap().len(), 2);
    run("delete_region", json!({ "page": "1", "id": outer["id"] })).unwrap();
    assert_eq!(run("list_regions", json!({ "page": "1" })).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn a_property_that_opts_in_takes_the_value_of_its_region() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let coil = run("place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 100 })).unwrap();
    let r = run("add_region", json!({ "page": "1", "points": [[0, 0], [200, 0], [200, 200]], "values": { "user.zone": "Z1" } })).unwrap();
    assert_eq!(r["values"]["user.zone"], "Z1");
    assert!(run("add_region", json!({ "page": "1", "points": [[0, 0], [20, 0], [20, 20]], "values": { "user.nope": "x" } })).is_err());
    let props = run("get_properties", json!({ "object": format!("function:{}", coil["id"]) }));
    let text = props.map(|v| v.to_string()).unwrap_or_default();
    assert!(text.contains("Z1") && text.contains("\"region\""), "{text}");
}

#[test]
fn region_edits_are_typed_steps_that_undo() {
    let (p, _) = setup();
    let prj = demo_project();
    let page = prj.pages.iter().find(|pg| pg.is_editable()).unwrap();
    let args = json!({ "page": page.name, "points": [[10, 10], [300, 10], [300, 200], [10, 200]], "function": "ZZ" });
    let after = step(&p, &prj, "add_region", args, true, &[page.id]);
    let id = after.pages.iter().find(|pg| pg.id == page.id).unwrap().regions[0].id;
    let after = step(&p, &after, "update_region", json!({ "page": page.name, "id": id, "points": [[10, 10], [60, 10], [10, 60]] }), true, &[page.id]);
    step(&p, &after, "delete_region", json!({ "page": page.name, "id": id }), true, &[page.id]);
}

#[test]
fn region_values_need_a_key_that_is_inherited_from_regions() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    run("define_property", json!({ "key": "user.plain", "name": "Plain", "class": "function" })).unwrap();
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let square = json!([[0, 0], [20, 0], [20, 20], [0, 20]]);
    let err = run("add_region", json!({ "page": "1", "points": square, "values": { "user.plain": "x" } })).unwrap_err();
    assert!(err.contains("not inherited from regions"), "{err}");
    assert!(run("add_region", json!({ "page": "1", "points": square, "values": { "user.zone[3]": "x" } })).is_err());
    let r = run("add_region", json!({ "page": "1", "points": square, "values": { "user.zone": "Z1" } })).unwrap();
    // A client that sends every field: `points: null` leaves the outline.
    let r = run("update_region", json!({ "page": "1", "id": r["id"], "name": "Zone", "points": null })).unwrap();
    assert_eq!((r["name"].as_str(), r["points"].as_array().map(Vec::len)), (Some("Zone"), Some(4)));
    // A locked property takes no new region value; the value it has may be sent again.
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "protection": "locked" })).unwrap();
    let err = run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": "Z2" } })).unwrap_err();
    assert!(err.contains("is locked"), "{err}");
    run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": "Z1" } })).unwrap();
}

#[test]
fn redefining_a_property_without_the_flag_keeps_it() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let d = run("define_property", json!({ "key": "user.zone", "name": "Zone name", "class": "function" })).unwrap();
    assert_eq!(d["inherit_from_region"], true);
    let d = run("define_property", json!({ "key": "user.zone", "name": "Zone name", "class": "function", "inherit_from_region": false })).unwrap();
    assert_eq!(d["inherit_from_region"], false);
    assert!(run("define_property", json!({ "key": "user.route", "name": "Route", "class": "cable", "inherit_from_region": true })).is_err());
}

#[test]
fn a_device_is_listed_under_the_innermost_box_or_region_of_its_main_function() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    prj.pages[0].function = "SYS".into();
    let coil = run(&p, &mut prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 30, "y": 30 })).unwrap();
    run(&p, &mut prj, "place_symbol", json!({ "page": "1", "symbol": "no", "x": 300, "y": 250, "tag": coil["tag"] })).unwrap();
    run(&p, &mut prj, "add_structure_box", json!({ "page": "1", "x1": 0, "y1": 0, "x2": 200, "y2": 150, "function": "A1" })).unwrap();
    let r = run(&p, &mut prj, "add_region", json!({ "page": "1", "points": [[10, 10], [60, 10], [60, 60], [10, 60]], "function": "A2" })).unwrap();
    assert_eq!(r["devices"], json!(["=A2-K1"]));
    let boxes = run(&p, &mut prj, "list_structure_boxes", json!({})).unwrap();
    assert_eq!(boxes[0]["devices"], json!([]));
    // A contact of the device inside another region does not make it one of its devices.
    let other = run(&p, &mut prj, "add_region", json!({ "page": "1", "points": [[280, 230], [320, 230], [320, 270], [280, 270]], "location": "X" })).unwrap();
    assert_eq!(other["devices"], json!([]));
}

#[test]
fn a_value_can_always_be_removed_and_the_flag_is_refused_where_it_cannot_apply() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let square = json!([[0, 0], [20, 0], [20, 20], [0, 20]]);
    let r = run("add_region", json!({ "page": "1", "points": square, "values": { "user.zone": "Z1", "user.area": "" } })).unwrap();
    // The property no longer takes region values: its value is still removed, by null or "".
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": false })).unwrap();
    assert!(run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": "Z2" } })).is_err());
    let r = run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": null, "user.gone": "" } })).unwrap();
    assert_eq!(r["values"], json!({}));
    // Asking for the flag where it cannot apply is refused; a redefinition keeping it drops it.
    let err = run("define_property", json!({ "key": "user.plan", "name": "Plan", "class": "function", "overrides": "project", "inherit_from_region": true })).unwrap_err();
    assert!(err.contains("per object") && err.contains("terminals"), "{err}");
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let d = run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "overrides": "project" })).unwrap();
    assert_eq!(d["inherit_from_region"], false);
}

#[test]
fn a_region_with_values_lists_the_devices_that_take_one_of_them() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    run(&p, &mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    run(&p, &mut prj, "define_property", json!({ "key": "user.hall", "name": "Hall", "class": "function", "inherit_from_region": true })).unwrap();
    run(&p, &mut prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 50, "y": 50 })).unwrap();
    let outer = run(&p, &mut prj, "add_region", json!({ "page": "1", "points": [[0, 0], [200, 0], [200, 200], [0, 200]], "values": { "user.hall": "H1" } })).unwrap();
    // An inner region with another key: the device still takes the hall of the outer one.
    let inner = run(&p, &mut prj, "add_region", json!({ "page": "1", "points": [[20, 20], [80, 20], [80, 80], [20, 80]], "values": { "user.zone": "Z1" } })).unwrap();
    assert_eq!(inner["devices"], json!(["-K1"]));
    let list = run(&p, &mut prj, "list_regions", json!({})).unwrap();
    let outer = list.as_array().unwrap().iter().find(|r| r["id"] == outer["id"]).unwrap();
    assert_eq!(outer["devices"], json!(["-K1"]));
}

#[test]
fn a_closing_corner_is_left_out_and_list_values_are_refused() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    let mut run = |name: &str, args: Value| p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
    run("define_property", json!({ "key": "user.zone", "name": "Zone", "class": "function", "inherit_from_region": true })).unwrap();
    let r = run("add_region", json!({ "page": "1", "points": [[0, 0], [100, 0], [100, 80], [0, 80], [0, 0]] })).unwrap();
    assert_eq!(r["points"].as_array().map(Vec::len), Some(4));
    for bad in [json!(["Z1", "Z2"]), json!({ "v": "Z1" })] {
        let err = run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": bad } })).unwrap_err();
        assert!(err.contains("user.zone"), "{err}");
    }
    let r = run("update_region", json!({ "page": "1", "id": r["id"], "values": { "user.zone": 7 } })).unwrap();
    assert_eq!(r["values"]["user.zone"], "7");
    let err = run("add_region", json!({ "page": "1", "points": [[0, 0], [200000000, 0], [200000000, 1000]] })).unwrap_err();
    assert!(err.contains("1000000"), "{err}");
}

#[test]
fn a_structure_box_without_identifiers_lists_the_devices_in_it() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = Project::default();
    run(&p, &mut prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 30, "y": 30 })).unwrap();
    run(&p, &mut prj, "add_structure_box", json!({ "page": "1", "x1": 0, "y1": 0, "x2": 200, "y2": 150 })).unwrap();
    let boxes = run(&p, &mut prj, "list_structure_boxes", json!({})).unwrap();
    assert_eq!(boxes[0]["devices"], json!(["-K1"]));
}
