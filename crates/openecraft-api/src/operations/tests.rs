use crate::external::External;
use crate::params::{param, Args, Kind, Text};
use crate::{Ctx, Info, Origin, Plugin, Plugins, Registry};
use openecraft_core::engine::journal::Line;
use openecraft_core::history::History;
use openecraft_core::model::Project;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

fn info() -> Info {
    Info { id: "meter".into(), name: Text::Owned("Meter".into()), version: "1".into(), description: Text::Owned(String::new()) }
}

/// An external plugin with the record kind `point` and the operation `add_point` that answers `answer`.
fn meter(changes: Value, answer: Value) -> (External, Arc<Mutex<Vec<Value>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    let plugin = External::new(info(), Arc::new(move |request: &Value| {
        if request["method"] == "describe" {
            return Ok(json!({
                "record_kinds": [{ "name": "point", "title": "Measuring point", "version": 1, "fields": { "label": { "type": "text" } } }],
                "operations": [{ "name": "add_point", "title": "Add a point", "help": "Adds a measuring point", "params": [{ "name": "label", "kind": "str", "required": true, "help": "Its label" }], "changes": changes.clone() }]
            }));
        }
        seen.lock().unwrap().push(request.clone());
        Ok(answer.clone())
    }));
    (plugin, log)
}

fn run(plugins: &Plugins, name: &str, args: Value, prj: &mut Project, history: &mut History) -> Result<Value, String> {
    plugins.run_txn(plugins.command(name).unwrap(), history, prj, openecraft_core::engine::Origin::Cli, false, args.as_object().unwrap()).map(|(v, _)| v)
}

fn with(plugin: &dyn Plugin) -> Plugins {
    let mut plugins = Plugins::new([] as [&str; 0]);
    plugins.add(plugin, Origin::External("meter".into())).unwrap();
    plugins
}

#[test]
fn an_operation_of_a_plugin_is_one_step_that_names_its_kind_and_parameters() {
    let (plugin, log) = meter(json!(["point"]), json!({ "records": [{ "kind": "point", "fields": { "label": "P1" } }], "result": { "added": "P1" } }));
    let plugins = with(&plugin);
    let mut prj = Project::default();
    let before = prj.clone();
    let mut h = History::new(&prj);
    let answer = run(&plugins, "add_point", json!({ "label": "P1" }), &mut prj, &mut h).unwrap();
    assert_eq!(answer, json!({ "added": "P1" }));
    let request = log.lock().unwrap()[0].clone();
    assert_eq!((&request["method"], &request["name"], &request["params"]), (&json!("apply"), &json!("add_point"), &json!({ "label": "P1" })));
    assert!(request["project"]["pages"].is_array());
    let record = prj.records.values().next().unwrap();
    assert_eq!((record.kind.as_str(), &record.fields["label"]), ("meter.point", &json!("P1")));

    // The log, the journal line and the event name it.
    let entry = h.log().entries().last().unwrap().clone();
    let operation = entry.txn.operation.clone().unwrap();
    assert_eq!((operation.kind.as_str(), &operation.params), ("meter.add_point", json!({ "label": "P1" }).as_object().unwrap()));
    let json = Line::at(1, 1, "a1b2", &entry.txn, 0).encode().unwrap();
    assert_eq!(serde_json::from_str::<Line>(&json).unwrap().operation, Some(operation.clone()));

    // Undo and redo take the ops alone: the plugin is not asked again.
    let after = prj.clone();
    assert!(h.undo(&mut prj).is_some());
    assert_eq!(prj.records, before.records);
    assert!(h.redo(&mut prj).is_some());
    assert_eq!(prj.records, after.records);
    assert_eq!(log.lock().unwrap().len(), 1);

    // The next step is of no kind, and its line has no such field.
    run(&plugins, "set_record", json!({ "kind": "meter.point", "fields": { "label": "P2" } }), &mut prj, &mut h).unwrap();
    let txn = h.log().entries().last().unwrap().txn.clone();
    assert_eq!(txn.operation, None);
    assert!(!Line::at(2, 1, "a1b2", &txn, 0).encode().unwrap().contains("operation"));
}

#[test]
fn an_operation_deletes_records_of_its_plugin() {
    let (plugin, _) = meter(json!(["point"]), json!({}));
    let mut prj = Project::default();
    let mut h = History::new(&prj);
    let id = run(&with(&plugin), "set_record", json!({ "kind": "meter.point", "fields": {} }), &mut prj, &mut h).unwrap()["id"].as_u64().unwrap();
    let (plugin, _) = meter(json!(["point"]), json!({ "deleted_records": [id] }));
    run(&with(&plugin), "add_point", json!({ "label": "x" }), &mut prj, &mut h).unwrap();
    assert!(prj.records.is_empty());
}

#[test]
fn an_operation_that_changes_more_than_it_declares_changes_nothing() {
    // Only the pages are declared, a record is written.
    let (plugin, _) = meter(json!(["pages"]), json!({ "records": [{ "kind": "point", "fields": {} }] }));
    let mut prj = Project::default();
    let before = prj.clone();
    let mut h = History::new(&prj);
    let e = run(&with(&plugin), "add_point", json!({ "label": "x" }), &mut prj, &mut h).unwrap_err();
    assert!(e.contains("add_point") && e.contains("meter.point"), "{e}");
    assert!(prj == before && h.log().entries().is_empty());
}

struct Renames;

impl Plugin for Renames {
    fn info(&self) -> Info {
        info()
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let rename = |ctx: &mut Ctx, a: &Args| {
            let name = a.str("name").unwrap_or_default().to_string();
            ctx.edit(|p| {
                p.pages[0].name = name;
                Ok(Value::Null)
            })
        };
        let params = || vec![param("name", Kind::Str, "Name")];
        reg.operation_kind("declared", ("Declared", "Renames the page"), params(), &["pages"], rename);
        reg.operation_kind("silent", ("Silent", "Renames the page"), params(), &["layout"], rename);
        Ok(())
    }
}

#[test]
fn a_plugin_in_rust_registers_the_same() {
    let plugins = with(&Renames);
    let mut prj = Project::default();
    if prj.pages.is_empty() {
        prj = openecraft_core::sample::demo_project();
    }
    let mut h = History::new(&prj);
    run(&plugins, "declared", json!({ "name": "77" }), &mut prj, &mut h).unwrap();
    assert_eq!(prj.pages[0].name, "77");
    assert_eq!(h.log().entries().last().unwrap().txn.operation.as_ref().unwrap().kind, "meter.declared");
    let e = run(&plugins, "silent", json!({ "name": "78" }), &mut prj, &mut h).unwrap_err();
    assert!(e.contains("pages"), "{e}");
    assert_eq!(prj.pages[0].name, "77");
}

#[test]
fn a_change_nobody_knows_is_refused_when_the_plugin_is_added() {
    let (plugin, _) = meter(json!(["point", "no_such_part"]), json!({}));
    let e = Plugins::new([] as [&str; 0]).add(&plugin, Origin::External("meter".into())).unwrap_err();
    assert!(e.contains("no_such_part"), "{e}");
}
