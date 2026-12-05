use serde_json::json;

#[test]
fn the_management_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let defined = step(&p, &prj, "define_model_option", json!({ "name": "PLC", "description": "With PLC" }), true, &[]);
    let assigned = step(&p, &defined, "assign_model_option", json!({ "name": "PLC", "pages": "4" }), true, &[]);
    let hidden = step(&p, &assigned, "set_model_option", json!({ "name": "PLC", "active": false }), true, &[]);
    step(&p, &hidden, "unassign_model_option", json!({ "pages": "4" }), true, &[]);
    step(&p, &defined, "remove_model_option", json!({ "name": "PLC" }), true, &[]);
    // A condition of the configurator switches the option.
    let configured = step(&p, &assigned, "set_option", json!({ "name": "X", "choices": "0,1", "value": "0" }), true, &[]);
    let conditional = step(&p, &configured, "define_model_option", json!({ "name": "PLC", "condition": "X=1" }), true, &[]);
    step(&p, &conditional, "apply_model_options", json!({}), true, &[]);
    step(&p, &prj, "set_accept_properties_from_macros", json!({ "value": "always" }), true, &[]);
    let mut orphan = prj.clone();
    orphan.devices.insert("-Q99".into(), Default::default());
    step(&p, &orphan, "check_project_data", json!({ "repair": true }), true, &[]);
    let mut with_child = prj.clone();
    with_child.subprojects.children.push(Default::default());
    with_child.subprojects.children[0].name = "Ctrl".into();
    step(&p, &with_child, "discard_subproject", json!({ "name": "Ctrl" }), true, &[]);
}
