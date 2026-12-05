use openecraft_analysis::reports;
use openecraft_core::model::*;
use openecraft_core::panel::rack::*;
use openecraft_core::panel::{apply_system, new_enclosure, Face, ENCLOSURE_PART};
use openecraft_core::parts::FnKind;
use openecraft_core::testkit::Kit;

/// A 42 U rack +RACK1 (600 x 2000 x 800) with the switch -KF1 (1 U, 250 mm deep) and
/// the contactor -QA1 (no 19-inch part) in the schematic. Returns the project and
/// the rack.
fn rack() -> (Project, usize) {
    let mut k = Kit::new();
    k.sym("cb1", 100.0, 60.0, "-KF1", "");
    k.sym("cb1", 140.0, 60.0, "-QA1", "");
    k.part("-KF1", FnKind::Generic, "1 2", |p| (p.width, p.height, p.depth) = (RACK_WIDTH, RACK_UNIT, 250.0));
    k.part("-QA1", FnKind::Generic, "1 2", |p| (p.width, p.height, p.depth) = (45.0, 80.0, 80.0));
    let mut prj = k.prj;
    let mut e = new_enclosure(&mut prj, ENCLOSURE_PART, "+RACK1");
    apply_system(&mut e, RACK_SYSTEM, Some((600.0, 2000.0, 800.0)));
    prj.layout.enclosures.push(e);
    (prj, 0)
}

#[test]
fn the_rack_elevation_lists_the_units_from_the_top() {
    let (mut prj, r) = rack();
    mount_in_rack(&mut prj, r, "GEN.RK-SERVER-2U", Some(10)).unwrap();
    mount_in_rack(&mut prj, r, "-KF1", None).unwrap();
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let t = reports::table(&prj, &an, openecraft_core::model::ReportKind::RackElevation);
    let rows: Vec<(&str, &str, &str)> = t.rows.iter().map(|r| (r[1].as_str(), r[2].as_str(), r[3].as_str())).collect();
    assert_eq!(rows, [("42", "-KF1", "TEST.KF1-0"), ("11 – 10", "", "GEN.RK-SERVER-2U"), ("39 / 42 U", "", "")]);
}

#[test]
fn the_rack_elevation_lists_the_rear_after_the_front() {
    let (mut prj, r) = rack();
    mount_in_rack(&mut prj, r, "-KF1", Some(42)).unwrap();
    mount_in_rack_on(&mut prj, r, "GEN.RK-BLANK-1U", Some(7), Face::Rear).unwrap();
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let t = reports::table(&prj, &an, openecraft_core::model::ReportKind::RackElevation);
    let rows: Vec<(&str, &str, &str)> = t.rows.iter().map(|r| (r[1].as_str(), r[3].as_str(), r[4].as_str())).collect();
    assert_eq!(rows[0].0, "42");
    assert_eq!(rows[1], ("41 / 42 U", "", "free"));
    assert_eq!((rows[2].0, rows[2].1), ("7 (rear)", "GEN.RK-BLANK-1U"));
    assert_eq!(rows[3], ("41 / 42 U", "", "free on the rear"));
    assert_eq!(rows.len(), 4);
}
