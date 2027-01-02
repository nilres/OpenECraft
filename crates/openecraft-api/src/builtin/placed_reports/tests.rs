use super::*;
use crate::builtin::step_testing::{setup, step};

/// A page items can be placed on.
fn drawing(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic).unwrap()
}

#[test]
fn a_report_table_is_placed_and_changed_each_as_a_step_that_undoes() {
    let (p, prj) = setup();
    let i = drawing(&prj);
    let page = prj.pages[i].name.clone();
    let placed = step(&p, &prj, "add_report_table", json!({ "page": page, "x": 20, "y": 32, "report": "device_list", "rows": 5, "title": "Devices" }), true, &[]);
    let t = placed.pages[i].texts.last().unwrap();
    let table = t.table.as_deref().unwrap();
    assert_eq!((table.report.as_str(), table.rows, t.text.as_str(), t.pos.x), ("device_list", 5, "Devices", 20.0));

    let changed = step(&p, &placed, "update_report_table", json!({ "page": page, "id": t.id, "this_page": true, "width": 120, "x": 40 }), true, &[]);
    let t = changed.pages[i].texts.last().unwrap();
    let table = t.table.as_deref().unwrap();
    assert!(table.this_page);
    assert_eq!((t.width, t.pos.x, t.pos.y, table.rows), (120.0, 40.0, 32.0, 5), "what is not given stays");
}

#[test]
fn a_report_table_takes_no_unknown_report_scheme_or_size() {
    let (p, mut prj) = setup();
    let i = drawing(&prj);
    let page = prj.pages[i].name.clone();
    let text = prj.new_id();
    prj.pages[i].texts.push(TextItem { id: text, text: "Note".into(), ..Default::default() });
    let mut fails = |command: &str, args: Value| p.run(p.command(command).unwrap(), &mut prj, args.as_object().unwrap()).is_err();
    for more in [json!({ "report": "rockets" }), json!({ "scheme": "None" }), json!({ "rows": 0 }), json!({ "rows": 5000 }), json!({ "width": 1 }), json!({ "size": 99 })] {
        let mut args = json!({ "page": page, "x": 20, "y": 30, "report": "device_list" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        assert!(fails("add_report_table", args), "{more}");
    }
    assert!(fails("update_report_table", json!({ "page": page, "id": text, "rows": 3 })), "a plain text is no report table");
}
