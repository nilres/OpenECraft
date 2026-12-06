use serde_json::json;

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
