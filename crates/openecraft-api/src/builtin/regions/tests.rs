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
