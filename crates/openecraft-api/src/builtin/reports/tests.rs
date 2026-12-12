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

/// The demo project with the report page K9 (a terminal diagram).
fn with_report_page() -> (crate::Plugins, Project) {
    use openecraft_core::model::{PageKind, ReportKind};
    let (p, mut prj) = setup();
    let at = prj.pages.len();
    openecraft_core::ops::add_page(&mut prj, PageKind::Report(ReportKind::TerminalDiagram.into()), at);
    prj.pages[at].name = "K9".into();
    (p, prj)
}

#[test]
fn the_report_page_commands_are_one_named_step_with_exact_undo() {
    use crate::builtin::step_testing::attempt;
    let (p, prj) = with_report_page();
    for name in ["set_report_page", "continue_report_page"] {
        assert!(p.command(name).unwrap().ctx.is_some(), "{name} has no context body");
    }
    let args = json!({ "page": "K9", "groups": "-X1", "hidden_columns": "Location, Function text", "tag_parts": "product", "graphic": "table", "colors": true, "direct": true });
    assert_eq!(attempt(&p, &prj, "set_report_page", args.clone()).2, 1);
    let set = step(&p, &prj, "set_report_page", args, true, &[]);
    let part = set.pages.iter().find(|pg| pg.name == "K9").unwrap().report.clone().unwrap();
    assert_eq!((part.groups.as_str(), part.view.hidden.len(), part.view.colors, part.view.potential), ("-X1", 2, true, false));
    // The page becomes a report block that follows the project: the block and its pages are one step.
    assert_eq!(attempt(&p, &set, "continue_report_page", json!({ "page": "K9" })).2, 1);
    let block = step(&p, &set, "continue_report_page", json!({ "page": "K9", "per_group": true }), true, &[]);
    assert_eq!(block.report_blocks.len(), 1);
    // The groups, the form and the pages of the block change together.
    let grouped = step(&p, &block, "set_report_page", json!({ "page": "K9", "per_group": false, "follow": false, "groups": "-X2" }), true, &[]);
    assert_eq!((grouped.report_blocks[0].per_group, grouped.report_blocks[0].auto, grouped.report_blocks[0].groups.as_str()), (false, false, "-X2"));
}

#[test]
fn a_failing_report_page_command_changes_nothing_and_makes_no_step() {
    use crate::builtin::step_testing::refused;
    let (p, prj) = with_report_page();
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "groups": "-X2", "hidden_columns": "Nope" })).contains("Nope"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "tree": true, "graphic": "maybe" })).contains("maybe"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "1", "tree": true })).contains("no report page"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "tree": true, "per_group": true })).contains("continue_report_page"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "No such page" })).contains("No such page"));
    assert!(refused(&p, &prj, "continue_report_page", json!({ "page": "1" })).contains("no report page"));
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for name in ["set_report_page", "continue_report_page"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
}

#[test]
fn run_report_definition_lists_the_objects_a_definition_keeps_without_storing_it() {
    let (p, prj) = setup();
    let def = json!({ "root": "page", "filter": "page.symbols > 0", "columns": [{ "header": "Page", "format": "page.name" }] }).to_string();
    let mut after = prj.clone();
    let out = p.run(p.command("run_report_definition").unwrap(), &mut after, json!({ "definition": def }).as_object().unwrap()).unwrap();
    assert_eq!(out["headers"], json!(["Page"]));
    let names: Vec<&str> = out["rows"].as_array().unwrap().iter().map(|r| r[0].as_str().unwrap()).collect();
    let expected: Vec<&str> = prj.pages.iter().filter(|pg| !pg.symbols.is_empty()).map(|pg| pg.name.as_str()).collect();
    assert_eq!(names, expected);
    assert_eq!(after, prj);
    let bad = json!({ "definition": "{\"root\": \"nothing\"}" });
    assert!(p.run(p.command("run_report_definition").unwrap(), &mut after, bad.as_object().unwrap()).is_err());
}
