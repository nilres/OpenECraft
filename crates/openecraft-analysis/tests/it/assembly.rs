use openecraft_core::issue::Severity;
use openecraft_core::model::panel::{AssemblyRatings, ItemKind, Separation};
use openecraft_core::model::{PageKind, ReportKind};
use openecraft_core::project_templates::{builtin, instantiate};

#[test]
fn the_rating_plate_lists_every_assembly() {
    let mut prj = openecraft_core::sample::example("pv_transformer_metering").unwrap();
    let hv = prj.layout.enclosures.iter().position(|e| e.name == "+HV").unwrap();
    prj.layout.enclosures[hv].ratings = AssemblyRatings {
        current: 125.0,
        icw: 15.0,
        ipk: 30.0,
        ip: "IP54".into(),
        ..Default::default()
    };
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

#[test]
fn the_distribution_board_is_an_assembly_with_its_ratings() {
    let t = builtin("Distribution board (IEC 61439)").unwrap();
    let prj = instantiate(&t, "", "", &Default::default()).unwrap();
    // Its enclosure with the ratings, the supply, the incoming fuse and three feeders.
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.name.as_str(), e.ratings.current, e.ratings.icc), ("+DB1", 32.0, 10.0));
    assert_eq!(e.items.iter().filter(|i| i.kind == ItemKind::Device).count(), 5);
    let an = openecraft_analysis::checked_analysis(&prj);
    let problems: Vec<String> = an.issues.iter().filter(|i| i.severity <= Severity::Warning).map(|i| i.message()).collect();
    assert!(problems.is_empty(), "{problems:#?}");
    let short = an.report(&prj, ReportKind::ShortCircuit).unwrap();
    assert_eq!(short.rows.len(), 4);
    let plate = an.report(&prj, ReportKind::AssemblyRatings).unwrap();
    assert_eq!(plate.rows.len(), 1);
    assert_eq!(&plate.rows[0][..4], ["+DB1", "400", "50", "32"]);
    assert_eq!(plate.rows[0][10], "+DB1-F1 32 A");
    assert_eq!(plate.rows[0][11], "32 × RDF 0.9 = 29");
    assert!(prj.pages.iter().any(|p| p.kind == PageKind::Report(ReportKind::AssemblyRatings.into())));
    // Above its rated conditional short-circuit current the check speaks up.
    let mut prj = prj;
    prj.electrical.supply.ik_max = 12.0;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.check == "assembly_ratings" && i.severity == Severity::Error), "{:?}", an.issues);
}
