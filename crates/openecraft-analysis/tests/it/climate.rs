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

#[test]
fn a_simultaneity_factor_that_cannot_be_used_is_reported() {
    use openecraft_core::properties::{set, Object};
    let mut prj = demo_project();
    prj.layout.enclosures[0].climate.simultaneity = 0.5;
    set(&mut prj, &Object::Device("-T1".into()), "device.simultaneity_factor", "1.5").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let found: Vec<String> = an.issues.iter().map(|i| i.message()).filter(|m| m.contains("simultaneity factor")).collect();
    assert_eq!(found, ["+CAB1: the simultaneity factor 1.5 of -T1 is not a number from 0 to 1, its whole power loss counts"]);
    let t = an.report(&prj, openecraft_core::model::ReportKind::Climate).unwrap();
    let (loss, all_on) = (&t.rows[0][2], t.rows[0].last().unwrap());
    assert!(loss.parse::<f32>().unwrap() < all_on.parse::<f32>().unwrap(), "{loss} {all_on}");
}
