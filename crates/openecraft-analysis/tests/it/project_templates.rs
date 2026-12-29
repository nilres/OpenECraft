use openecraft_core::model::{PageKind, ReportKind};
use openecraft_core::project_templates::{builtin, instantiate};
use std::collections::BTreeMap;

fn given(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn the_distribution_board_is_an_assembly_with_its_ratings() {
    let t = builtin("Distribution board (IEC 61439)").unwrap();
    let prj = instantiate(&t, "", "", &given(&[])).unwrap();
    // Its enclosure with the ratings, the supply, the incoming fuse and three feeders.
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.name.as_str(), e.ratings.current, e.ratings.icc), ("+DB1", 32.0, 10.0));
    assert_eq!(e.items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Device).count(), 5);
    let an = openecraft_analysis::checked_analysis(&prj);
    let problems: Vec<String> = an.issues.iter().filter(|i| i.severity <= openecraft_core::issue::Severity::Warning && !crate::sample::known_gap(i)).map(|i| i.message()).collect();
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
    assert!(an.issues.iter().any(|i| i.check == "assembly_ratings" && i.severity == openecraft_core::issue::Severity::Error), "{:?}", an.issues);
}
