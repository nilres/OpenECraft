use openecraft_core::forms::*;
use openecraft_core::sample::demo_project;

use openecraft_i18n::tr;
use openecraft_core::geom::p;
use openecraft_core::model::{PageKind, Project, ReportKind};
use openecraft_core::symbols::Anchor;

#[test]
fn a_drawn_form_replaces_the_table_of_a_report_page() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Report(ReportKind::DeviceList.into())).unwrap();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let table = an.report(&prj, ReportKind::DeviceList).unwrap();
    let keys = table.header_keys();
    let mut layout = starting_layout(&keys, &table.header_texts(), &table.widths, 380.0);
    // A mark only the drawn form has, with a column and a project placeholder.
    layout.row.push(FormItem::text(p(300.0, 3.0), &format!("#{{{}}}@{{project}}", keys[0]), 2.0, Anchor::Left));
    prj.forms.reports.insert(ReportKind::DeviceList.into(), ReportForm { layout: Some(layout.clone()), ..Default::default() });
    let t = openecraft_core::report_blocks::page_table(&prj, &an, page).unwrap();
    assert_eq!(t.layout.as_ref(), Some(&layout));
    assert_eq!(t.keys.len(), t.headers.len());
    let first = &t.rows[0][0];
    let svg = openecraft_core::svg::page_svg_with(&prj, &an, page);
    assert!(svg.contains(&format!("#{first}@Demo conveyor")), "row placeholders filled");
    assert!(svg.contains(&tr("Device list").to_string()), "{{report}} is the page heading");
    let (a, b) = items_bounds(&layout.row).unwrap();
    assert!(a.x <= 0.0 && b.x >= 300.0);
    // Without the layout the page is the table again.
    prj.forms.reports.clear();
    assert!(!openecraft_core::svg::page_svg_with(&prj, &an, page).contains(&format!("#{first}@")));
}

#[test]
fn report_pages_use_their_form() {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "99", "Devices", PageKind::Report(ReportKind::DeviceList.into())));
    let page = prj.pages.len() - 1;
    let form = ReportForm { title: "Our device list".into(), columns: vec!["Part number".into(), "Device tag".into()], rows: 10, ..Default::default() };
    prj.forms.reports.insert(ReportKind::DeviceList.into(), form);
    let svg = openecraft_core::svg::page_svg_with(&prj, &openecraft_analysis::builtin_analysis(&prj), page);
    assert!(svg.contains("Our device list"));
    let (part, tag) = (svg.find(">Part number<").unwrap(), svg.find(">Device tag<").unwrap());
    assert!(part < tag, "columns in the order of the form");
    assert!(!svg.contains(">Function text<"));
    // The forms are saved with the project (report kinds as keys).
    let json = serde_json::to_string(&prj).unwrap();
    let back: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(back.forms, prj.forms);
}
