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

/// The header keys of the device list of `prj`.
fn device_list_headers(prj: &Project) -> Vec<String> {
    let kind: openecraft_core::model::ReportId = openecraft_core::model::ReportKind::DeviceList.into();
    openecraft_analysis::builtin_analysis(prj).report(prj, kind).unwrap().header_keys().iter().map(|h| h.to_string()).collect()
}

#[test]
fn move_report_column_is_a_typed_step_of_the_report_form() {
    use openecraft_core::model::ReportKind;
    let (p, prj) = setup();
    let h = device_list_headers(&prj);
    let last = h.last().unwrap().clone();
    let moved = step(&p, &prj, "move_report_column", json!({ "kind": "device_list", "column": last, "before": h[0] }), true, &[]);
    let form = &moved.forms.reports[&ReportKind::DeviceList.into()];
    assert_eq!(form.columns[0], last);
    assert_eq!(form.columns.len(), h.len());
    // Back to the end: the header order again, so the form keeps no list (and no form).
    let back = step(&p, &moved, "move_report_column", json!({ "kind": "device_list", "column": last, "before": "" }), true, &[]);
    assert!(!back.forms.reports.contains_key(&ReportKind::DeviceList.into()));
}

#[test]
fn move_report_column_moves_in_a_named_scheme() {
    use openecraft_core::forms::{ReportForm, ReportScheme};
    use openecraft_core::model::ReportKind;
    let (p, mut prj) = setup();
    let h = device_list_headers(&prj);
    prj.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: ReportKind::DeviceList.into(), form: ReportForm { columns: vec![h[0].clone(), h[1].clone()], ..Default::default() } });
    let moved = step(&p, &prj, "move_report_column", json!({ "kind": "device_list", "scheme": "Workshop", "column": h[0] }), true, &[]);
    assert_eq!(moved.forms.schemes[0].form.columns, vec![h[1].clone(), h[0].clone()]);
    assert!(moved.forms.reports.is_empty());
}

#[test]
fn move_report_column_refuses_unknown_reports_schemes_and_columns() {
    let (p, prj) = setup();
    let h = device_list_headers(&prj);
    let refused = [
        (json!({ "kind": "nope", "column": h[0] }), "Unknown report: nope"),
        (json!({ "kind": "device_list", "scheme": "Nope", "column": h[0] }), "Unknown report scheme: Nope"),
        (json!({ "kind": "device_list", "column": "Colour" }), "Colour is not a column of the report"),
        (json!({ "kind": "device_list", "column": h[0], "before": "Colour" }), "Colour is not a column of the report"),
    ];
    for (args, error) in refused {
        let mut work = prj.clone();
        assert_eq!(p.run(p.command("move_report_column").unwrap(), &mut work, args.as_object().unwrap()).unwrap_err(), error, "{args}");
        assert_eq!(work, prj);
    }
}
