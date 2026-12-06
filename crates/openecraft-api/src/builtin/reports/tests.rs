use super::*;
use crate::builtin::step_testing::{setup, step};

#[test]
fn removing_a_report_block_is_a_typed_step_that_undoes() {
    let (p, mut prj) = setup();
    prj.report_blocks.push(ReportBlock { name: "Lineup".into(), ..Default::default() });
    let after = step(&p, &prj, "remove_report_block", json!({ "name": "Lineup" }), true, &[]);
    assert!(after.report_blocks.is_empty());
    let mut p2 = prj.clone();
    assert!(p.run(p.command("remove_report_block").unwrap(), &mut p2, json!({ "name": "Nope" }).as_object().unwrap()).is_err());
}
