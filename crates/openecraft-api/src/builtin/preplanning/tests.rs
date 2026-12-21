use super::*;
use crate::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;
use serde_json::Map;

fn run(p: &Plugins, prj: &mut Project, name: &str, args: Value) -> Result<Value, String> {
    let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    p.run(p.command(name).ok_or("no command")?, prj, &args)
}

#[test]
fn segments_and_planned_devices_through_commands() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    run(&p, &mut prj, "add_segment", json!({ "name": "Plant" })).unwrap();
    let area = run(&p, &mut prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" })).unwrap();
    assert_eq!(area["path"], "Plant/Area 1");
    assert!(run(&p, &mut prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" })).is_err());
    assert!(run(&p, &mut prj, "add_segment", json!({ "name": "A/B" })).is_err());
    run(&p, &mut prj, "set_segment", json!({ "segment": "Plant/Area 1", "function": "=A5", "location": "+L2" })).unwrap();
    let d = run(&p, &mut prj, "plan_device", json!({ "segment": "Plant/Area 1", "tag": "-M1", "kind": "Motor", "power": 5.5 })).unwrap();
    assert_eq!(d["tag"], "=A5+L2-M1");
    assert_eq!(d["segment_power"], 5.5);
    run(&p, &mut prj, "save_segment_template", json!({ "segment": "Plant/Area 1", "name": "Drive" })).unwrap();
    run(&p, &mut prj, "add_segment", json!({ "name": "Area 2", "parent": "Plant" })).unwrap();
    assert_eq!(run(&p, &mut prj, "apply_segment_template", json!({ "segment": "Plant/Area 2", "template": "Drive" })).unwrap()["added"], 1);
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    assert_eq!(tree["segments"].as_array().unwrap().len(), 3);
    assert_eq!(tree["segments"][0]["power"], 11.0);
    assert_eq!(tree["segments"][1]["devices"][0]["state"], "planned");
    assert!(run(&p, &mut prj, "set_segment", json!({ "segment": "Plant", "parent": "Plant/Area 1" })).is_err());
    let table = (p.report("preplanning").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap();
    assert_eq!(table.rows.len(), 2);
    run(&p, &mut prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" })).unwrap();
    assert!(run(&p, &mut prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" })).is_err());
    assert_eq!(run(&p, &mut prj, "remove_segment", json!({ "segment": "Plant" })).unwrap()["removed"], 3);
    assert!(run(&p, &mut prj, "remove_segment", json!({ "segment": "Plant" })).is_err());
}

#[test]
fn the_preplanning_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Area 2", "parent": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "set_segment", json!({ "segment": "Plant/Area 1", "function": "=A5", "location": "+L2" }), true, &[]);
    let prj = step(&p, &prj, "plan_device", json!({ "segment": "Plant/Area 1", "tag": "-M1", "kind": "Motor", "power": 5.5 }), true, &[]);
    let prj = step(&p, &prj, "save_segment_template", json!({ "segment": "Plant/Area 1", "name": "Drive" }), true, &[]);
    let prj = step(&p, &prj, "apply_segment_template", json!({ "segment": "Plant/Area 2", "template": "Drive" }), true, &[]);
    let prj = step(&p, &prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" }), true, &[]);
    step(&p, &prj, "remove_segment", json!({ "segment": "Plant/Area 2" }), true, &[]);
}

#[test]
fn the_preplanning_tree_reads_through_a_context_and_makes_no_step() {
    use crate::builtin::step_testing::{read, setup, step};
    let (p, mut prj) = setup();
    prj.normalize();
    assert_eq!(read(&p, &prj, "preplanning", json!({})).unwrap(), tree_json(&prj));
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    assert_eq!(read(&p, &prj, "preplanning", json!({})).unwrap(), tree_json(&prj));
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    let name = "preplanning";
    assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
}

#[test]
fn a_planned_device_is_refined_into_an_existing_device_in_one_typed_step() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let tag = prj.device_tags().into_iter().next().unwrap().to_string();
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "plan_device", json!({ "segment": "Plant", "tag": "-X1", "description": "Planned drive" }), true, &[]);
    let mut prj = step(&p, &prj, "refine_planned_device", json!({ "segment": "Plant", "tag": "-X1", "device": tag }), true, &[]);
    let d = prj.preplanning.segments[0].devices[0].clone();
    assert_ne!(d.id, 0);
    assert_eq!(Some(d.refined), prj.device_id(&tag));
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    assert_eq!(tree["segments"][0]["devices"][0]["refined"], tag.as_str());
    assert_eq!(tree["segments"][0]["devices"][0]["state"], "engineered");
    assert!(run(&p, &mut prj, "refine_planned_device", json!({ "segment": "Plant", "tag": "-X1", "device": "=NO-SUCH" })).is_err());
}

#[test]
fn planning_objects_are_created_and_levelled_in_typed_steps() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "segment", "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "function", "name": "-M1", "segment": "Plant", "level": 1 }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "container", "name": "-U1", "segment": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "loop", "name": "FIC1", "segment": "Plant", "container": "-U1" }), true, &[]);
    let mut prj = step(&p, &prj, "set_planning_level", json!({ "segment": "Plant", "tag": "FIC1", "level": 2 }), true, &[]);
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "function", "name": "-M2", "segment": "Plant", "container": "-M1" })).is_err());
    // A planned device of `plan_device` has no id; it is no parent either.
    run(&p, &mut prj, "plan_device", json!({ "segment": "Plant", "tag": "-M3" })).unwrap();
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "function", "name": "-M4", "segment": "Plant", "container": "-M3" })).is_err());
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "cabinet", "name": "-M2", "segment": "Plant" })).is_err());
    assert!(run(&p, &mut prj, "set_planning_level", json!({ "segment": "Plant", "level": 100 })).is_err());
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    let loop_ = &tree["segments"][0]["devices"][2];
    assert_eq!((loop_["object"].as_str(), loop_["container"].as_str(), loop_["level"].as_u64()), (Some("loop"), Some("-U1"), Some(2)));
}
