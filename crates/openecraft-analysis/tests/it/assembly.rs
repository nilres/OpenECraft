use openecraft_core::model::panel::{AssemblyRatings, Separation};
use openecraft_core::model::{Project, ReportKind};

/// The metering example with `ratings` for its assembly +HV.
fn metering(ratings: AssemblyRatings) -> Project {
    let mut prj = openecraft_core::sample::example("pv_transformer_metering").unwrap();
    prj.layout.enclosures.iter_mut().find(|e| e.name == "+HV").unwrap().ratings = ratings;
    prj
}

#[test]
fn the_rating_plate_lists_every_assembly() {
    let mut prj = metering(AssemblyRatings {
        current: 125.0,
        icw: 15.0,
        ipk: 30.0,
        ip: "IP54".into(),
        ..Default::default()
    });
    let hv = prj.layout.enclosures.iter().position(|e| e.name == "+HV").unwrap();
    prj.layout.enclosures[hv].separation = Some(Separation::Form2b);
    prj.electrical.supply.voltage = 400.0;
    prj.electrical.supply.frequency = 50.0;
    let t = openecraft_analysis::checked_analysis(&prj).report(&prj, ReportKind::AssemblyRatings).unwrap();
    assert_eq!(t.rows.len(), 3);
    let row = &t.rows[0];
    assert_eq!(&row[..11], ["+HV", "400", "50", "125", "by table 101", "15 for 1 s", "30", "–", "IP54", "Form 2b", "=MS1+HV-F10 125 A"]);
    assert_eq!(row[11], "317 × RDF 0.7 = 222");
    assert!(row[12].starts_with("9."), "{}", row[12]);
    assert_eq!(t.rows[1][3], "–");
}
