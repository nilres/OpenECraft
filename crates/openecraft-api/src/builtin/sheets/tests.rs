use super::*;

#[test]
fn the_sheet_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_frame", json!({ "name": "Low", "title_height": 16.0 }), true, &[]);
    let prj = step(&p, &prj, "set_default_frame", json!({ "name": "Low" }), true, &[]);
    let prj = step(&p, &prj, "set_title_block", json!({ "name": "Mine", "based_on": "Compact" }), true, &[]);
    let prj = step(&p, &prj, "set_default_title_block", json!({ "name": "Mine" }), true, &[]);
    let prj = step(&p, &prj, "set_default_title_block", json!({ "name": "Mine", "page_type": "cover" }), true, &[]);
    let prj = step(&p, &prj, "set_cover_logo", json!({ "x": 10, "y": 20, "width": 40 }), true, &[]);
    let prj = step(&p, &prj, "set_stamp", json!({ "draft": "DRAFT", "angle": 45.0 }), true, &[]);
    let prj = step(&p, &prj, "save_page_template", json!({ "page": "1", "name": "T1" }), true, &[]);
    let prj = step(&p, &prj, "delete_page_template", json!({ "name": "T1" }), true, &[]);
    let prj = step(&p, &prj, "rename_title_block", json!({ "name": "Mine", "new_name": " Ours " }), true, &[]);
    assert_eq!(prj.forms.default_title_block, "Ours");
    let prj = step(&p, &prj, "delete_title_block", json!({ "name": "Ours" }), true, &[]);
    let prj = step(&p, &prj, "set_frame", json!({ "name": "Spare", "title_height": 20.0 }), true, &[]);
    step(&p, &prj, "delete_frame", json!({ "name": "Spare" }), true, &[]);
}
