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
