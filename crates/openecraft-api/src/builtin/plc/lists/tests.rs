use super::*;
use openecraft_core::sample::demo_project;
use openecraft_core::analysis::Analysis;
use openecraft_core::ext::Merge;
use serde_json::{json, Map, Value};

/// The proposal of the import `plc_list` for `list` and the project after all its changes.
fn import(prj: &Project, list: &str, args: Value) -> Result<(Proposal, Project), String> {
    let plugins = crate::Plugins::new(Vec::<String>::new());
    let merger = plugins.merger("plc_list").unwrap();
    let Merge::Own { propose, apply } = &merger.run else { panic!("it compares the file itself") };
    let args: Map<String, Value> = args.as_object().cloned().unwrap();
    let mut an = Analysis::default();
    an.netlist = std::sync::Arc::new(openecraft_core::netlist::Netlist::build(prj, true));
    let p = propose(prj, &an, list.as_bytes(), &Args(&args))?;
    let mut after = prj.clone();
    apply(&mut after, &an, &p, &Args(&args))?;
    Ok((p, after))
}

fn point(prj: &Project, address: &str) -> openecraft_core::plc::Point {
    let nl = openecraft_core::netlist::Netlist::build(prj, true);
    openecraft_core::plc::points(prj, &nl).into_iter().find(|p| p.address == address).unwrap()
}

#[test]
fn a_changed_list_becomes_rows_with_old_and_new_values_and_only_their_points_change() {
    let prj = demo_project();
    let list = "Name;Data Type;Logical Address;Comment\nPart_ok;Bool;%I0.0;-A1 Part in place\nReset;Bool;E 0.1;\nLost;Bool;%I9.0;Gone\n";
    let (p, after) = import(&prj, list, json!({})).unwrap();
    let row = |key: &str| p.rows.iter().find(|r| r.key == key).unwrap();
    let changes: Vec<(&str, &str)> = row("-A1 I0.0").changes.iter().map(|c| (c.field.as_str(), c.new.as_str())).collect();
    assert_eq!(changes, [("plc.symbolic", "Part_ok"), ("function.function_text", "Part in place")]);
    assert_eq!(row("-A1 I0.1").action, Action::Unchanged, "Reset is the name an export makes of its text");
    assert_eq!(row("%I9.0").action, Action::Ambiguous);
    assert_eq!([row("-A1 I0.2").action, row("-A2 Q0.0").action], [Action::Missing; 2]);
    assert_eq!(p.ignored.iter().map(String::as_str).collect::<Vec<_>>(), ["Data Type"]);
    let now = point(&after, "I0.0");
    assert_eq!((now.symbolic.as_str(), now.function_text.as_str()), ("Part_ok", "Part in place"));
    assert_eq!(point(&after, "Q0.0"), point(&prj, "Q0.0"), "a point the list lacks stays");
    assert_eq!(import(&after, list, json!({})).unwrap().0.count(Action::Change), 0);
}

#[test]
fn a_point_the_list_lacks_is_marked_on_request_until_a_list_has_it() {
    let prj = demo_project();
    let marked = |prj: &Project, address: &str| {
        let p = point(prj, address);
        marks::is_marked(prj, &prj.pages[p.page].symbols[p.sym])
    };
    let list = "Name;Logical Address\n;%I0.0\n";
    let (p, after) = import(&prj, list, json!({ "mark_missing": true })).unwrap();
    assert!(marked(&after, "I0.1") && marked(&after, "Q0.0") && !marked(&after, "I0.0"));
    let row = p.rows.iter().find(|r| r.key == "-A1 I0.1").unwrap();
    assert_eq!((row.action, row.changes[0].field.as_str(), row.changes[0].new.as_str()), (Action::Change, marks::POINT, "true"));
    assert_eq!(import(&after, list, json!({ "mark_missing": true })).unwrap().0.count(Action::Change), 0, "marked already");
    let (_, again) = import(&after, "Name;Logical Address\n;%I0.1\n", json!({})).unwrap();
    assert!(!marked(&again, "I0.1") && marked(&again, "Q0.0"), "only what the list has loses its mark");
}

#[test]
fn a_wrong_parameter_is_refused() {
    let prj = demo_project();
    for args in [json!({ "match": "comment" }), json!({ "station": "PLC9" })] {
        assert!(import(&prj, "Name;Address\nx;I0.0\n", args).is_err());
    }
    assert!(import(&prj, "", json!({})).is_err() && import(&prj, "Name;Comment\nx;y\n", json!({})).is_err());
}
