use crate::builtin::testing::{demo_session, run};
use serde_json::{json, Value};

#[test]
fn the_table_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::{Cable, SymbolInst};
    let (p, prj) = setup();
    let word = prj.pages.iter().flat_map(|pg| &pg.texts).find(|t| !t.text.is_empty()).unwrap().text.clone();
    step(&p, &prj, "replace_text", json!({ "find": word, "replace": "Changed", "kinds": "text" }), true, &[]);
    step(&p, &prj, "table_replace", json!({ "table": "devices", "column": "Description", "replace": "Motor" }), true, &[]);
    let mut cabled = openecraft_core::model::Project::default();
    cabled.cables.push(Cable { id: 10, tag: "-Shared".into(), ..Default::default() });
    cabled.pages[0].symbols = vec![SymbolInst { id: 11, sym: "coil".into(), tag: "-Shared".into(), ..Default::default() }];
    step(&p, &cabled, "table_set", json!({ "table": "cables", "key": "10", "column": "Cable", "value": "-W20" }), true, &[]);
}

#[test]
fn find_shorts_names_the_wire_between_two_potentials() {
    use openecraft_core::geom::P;
    use openecraft_core::model::{Project, SymbolInst, Wire};
    let (p, _) = crate::builtin::step_testing::setup();
    let mut prj = Project::default();
    let at = |x: f32, y: f32| P { x, y };
    prj.pages[0].symbols = [(1, "pot_l1", "L1", 20.0), (2, "pot_l2", "L2", 60.0)].map(|(id, sym, label, x)| SymbolInst { id, sym: sym.into(), label: label.into(), pins: vec![String::new()], pos: at(x, 20.0), ..Default::default() }).into();
    prj.pages[0].wires = vec![Wire { id: 3, a: at(20.0, 24.0), b: at(60.0, 24.0), ..Default::default() }];
    let run = |prj: &Project| crate::builtin::step_testing::attempt(&p, prj, "find_shorts", serde_json::json!({})).0.unwrap();
    let found = run(&prj);
    assert_eq!(found["shorts"][0]["potentials"], serde_json::json!(["L1", "L2"]));
    assert_eq!(found["shorts"][0]["joints"], serde_json::json!([{ "kind": "wire", "page": prj.pages[0].name, "id": 3, "ends": [[20.0, 24.0], [60.0, 24.0]] }]));
    prj.pages[0].wires.clear();
    assert_eq!(run(&prj)["shorts"], serde_json::json!([]));
}

#[test]
fn nets_are_listed_by_page_and_potential() {
    let mut s = demo_session();
    let mut nets = |args: Value| run(&mut s, "list_nets", args).unwrap()["pins"].as_array().unwrap().iter().map(|p| p["net"].as_u64().unwrap()).collect::<std::collections::BTreeSet<_>>();
    let all = nets(json!({}));
    let page = nets(json!({ "page": "2" }));
    let l1 = nets(json!({ "potential": "L1" }));
    assert!(!page.is_empty() && page.len() < all.len() && page.is_subset(&all));
    assert!(!l1.is_empty() && l1.len() < all.len() && l1.is_subset(&all));
    assert!(nets(json!({ "potential": "no such potential" })).is_empty());
}
