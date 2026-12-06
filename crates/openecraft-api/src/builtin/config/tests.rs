use serde_json::json;

#[test]
fn the_configurator_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    for name in ["set_option", "delete_option", "add_rule", "delete_rule"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let prj = step(&p, &prj, "set_option", json!({ "name": "Opt", "choices": "a,b", "value": "a" }), true, &[]);
    let with_rule = step(&p, &prj, "add_rule", json!({ "macro": "M", "condition": "Opt=a" }), true, &[]);
    step(&p, &with_rule, "delete_rule", json!({ "number": 1 }), true, &[]);
    step(&p, &prj, "delete_option", json!({ "name": "Opt" }), true, &[]);
}
