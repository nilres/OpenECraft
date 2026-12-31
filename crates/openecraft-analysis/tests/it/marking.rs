use openecraft_core::marking::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Project;

/// The demo with numbered wires, its markers and its analysis.
fn demo() -> (Project, Analysis) {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    openecraft_core::wirenum::renumber(&mut prj, &an.open, &an.netlist, true);
    let an = openecraft_analysis::checked_analysis(&prj);
    (prj, an)
}

#[test]
fn marker_material_in_the_bill_of_materials_and_report() {
    let (prj, an) = demo();
    let markers = markers(&prj, &an.index, &an.connections);
    let bom = &an.report(&prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap();
    for (part, n) in material(&markers) {
        let row = bom.rows.iter().find(|r| r[3] == part).unwrap_or_else(|| panic!("{part} in the BOM"));
        assert_eq!(row[1], n.to_string(), "{part}");
    }
    assert_eq!(an.report(&prj, openecraft_core::model::ReportKind::Marking).unwrap().rows.len(), markers.len());
}

#[test]
fn the_rows_of_a_report_are_labels() {
    use openecraft_core::forms::{FilterOp, ReportForm, ReportScheme, RowFilter};
    use openecraft_core::model::ReportKind;
    let mut prj = demo_project();
    let form = ReportForm { columns: vec!["Device tag".into(), "Function text".into()], filters: vec![RowFilter { column: "Device tag".into(), op: FilterOp::StartsWith, value: "-K".into(), ..Default::default() }], ..Default::default() };
    prj.forms.schemes.push(ReportScheme { name: "Relays".into(), kind: ReportKind::DeviceList.into(), form });
    let an = openecraft_analysis::checked_analysis(&prj);
    let mut s = Scheme { file: Box::new(LabelFile { report: "device_list".into(), report_scheme: "Relays".into(), label: "{Device tag}: {Location}".into(), ..Default::default() }), ..Default::default() };
    let table = an.report(&prj, ReportKind::DeviceList).unwrap();
    let rows: Vec<_> = table.rows.iter().filter(|r| r[0].starts_with("-K")).collect();
    assert!(!rows.is_empty());
    assert_eq!(label_file(&prj, &an, &s, None).unwrap().lines().collect::<Vec<_>>(), rows.iter().map(|r| format!("{}: {}", r[0], r[3])).collect::<Vec<_>>());
    // Without a text of its own: the columns of the scheme.
    s.file.label.clear();
    let file = label_file(&prj, &an, &s, None).unwrap();
    assert_eq!(file.lines().take(2).collect::<Vec<_>>(), [format!("{};{}", table.headers[0], table.headers[2]), format!("{};{}", rows[0][0], rows[0][2])]);
    s.header = false;
    assert_eq!(label_file(&prj, &an, &s, None).unwrap(), file.split_once('\n').unwrap().1);
}
