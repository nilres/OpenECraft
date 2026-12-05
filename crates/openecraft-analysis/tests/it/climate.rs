use openecraft_core::sample::demo_project;


#[test]
fn too_warm_enclosures_are_reported() {
    let mut prj = demo_project();
    prj.layout.enclosures[0].climate.extra_loss = 500.0;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message().contains("needed")));
    let t = &an.report(&prj, openecraft_core::model::ReportKind::Climate).unwrap();
    assert_eq!(t.rows.len(), prj.layout.enclosures.len());
}
