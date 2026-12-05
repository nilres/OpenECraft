use super::*;
use crate::forms::ReportScheme;
use crate::sample::demo_project;

#[test]
fn wildcards() {
    assert!(matches("", "-X1"));
    assert!(matches("-X*", "-X12"));
    assert!(matches("-x?", "-X1"));
    assert!(!matches("-X?", "-X12"));
    assert!(matches("-A1, -X*", "-X3"));
    assert!(!matches("-A1; -B*", "-X3"));
}

#[test]
fn named_schemes_are_found_by_report_and_name() {
    let mut prj = Project::default();
    prj.forms.reports.insert(ReportKind::DeviceList.into(), ReportForm { title: "Default".into(), ..Default::default() });
    let form = ReportForm { title: "Workshop".into(), ..Default::default() };
    prj.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: ReportKind::DeviceList.into(), form });
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "Workshop").unwrap().title, "Workshop");
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "").unwrap().title, "Default");
    assert_eq!(forms::report_form(&prj, ReportKind::DeviceList, "Other").unwrap().title, "Default");
    assert!(forms::report_form(&prj, ReportKind::BillOfMaterials, "Workshop").is_none());
    assert_eq!(forms::scheme_names(&prj, ReportKind::DeviceList), vec!["Workshop".to_string()]);
}

#[test]
fn totals_sum_numbers_with_their_unit() {
    assert_eq!(cell_number(" 2,5 m"), Some((2.5, "m")));
    assert_eq!(cell_number("-3"), Some((-3.0, "")));
    assert_eq!(cell_number("m 2"), None);
    let table = Table {
        headers: ["Tag", "Length", "Note"].map(crate::params::Text::Borrowed).to_vec(),
        widths: vec![1.0; 3],
        rows: vec![vec!["-W1".into(), "1.5 m".into(), "x".into()], vec!["-W2".into(), "2,25 m".into(), "".into()], vec!["-W3".into(), "".into(), "".into()]],
        targets: vec![None; 3],
        ..Default::default()
    };
    let totals = total_row(&table, &[0, 1, 2], &[0, 1, 2], &["Length".into()]);
    assert_eq!(totals, vec!["Total", "3.75 m", ""]);
    // Only the rows given (e.g. those of one group).
    assert_eq!(total_row(&table, &[1], &[1], &["Length".into()]), vec!["2.25 m"]);
    assert_eq!(total_row(&table, &[0], &[0], &["Nothing".into()]), vec![""]);
}

#[test]
fn frozen_tables_keep_where_their_rows_lead() {
    let mut prj = demo_project();
    let (cover, last) = (prj.pages[0].id, prj.pages.last().unwrap().id);
    let id = prj.new_id();
    let mut page = Page::new(id, "99", "Contents", PageKind::Report(ReportId::new("plugin_contents")));
    let table = PageTable { title: "Contents".into(), headers: vec!["Page".into()], rows: vec![vec!["1".into()], vec!["2".into()], vec!["3".into()]], links: vec![Some([cover, 0]), None, Some([last, 5])], ..Default::default() };
    page.report = Some(ReportPart { frozen: Some(table), ..Default::default() });
    prj.pages.push(page);
    // Saved with the project and led to by page id: moving the pages keeps the links.
    let mut back = Project::from_json(&prj.to_json()).unwrap();
    back.pages.rotate_right(1);
    let at = back.pages.iter().position(|p| p.id == id).unwrap();
    let t = page_table(&back, &Analysis::default(), at).unwrap();
    let pos = |id: u64| back.pages.iter().position(|p| p.id == id).unwrap();
    assert_eq!(t.targets, [Some((pos(cover), 0)), None, Some((pos(last), 5))]);
    // A page that was deleted leads nowhere.
    back.pages.retain(|p| p.id != cover);
    let at = back.pages.iter().position(|p| p.id == id).unwrap();
    assert_eq!(page_table(&back, &Analysis::default(), at).unwrap().targets[0], None);
    // Output into another project, the rows lead nowhere.
    let mut target = Project::default();
    output_to_project(&prj, &Analysis::default(), &[prj.pages.len() - 1], &mut target).unwrap();
    assert!(target.pages[1].report.as_ref().and_then(|r| r.frozen.as_ref()).is_some_and(|f| f.links.is_empty()));
}
