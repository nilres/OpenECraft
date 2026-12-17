use openecraft_core::harness::*;
use openecraft_core::sample::demo_project;


#[test]
fn door_harness_of_the_demo() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let ws = wires(&prj, &an, "-WH1");
    assert!(!ws.is_empty());
    // Every wire has a door device at least on one connection of its potential, and
    // all of them have a length (routed in the panel or the harness length).
    assert!(ws.iter().all(|w| w.length > 0.0));
    assert!(ws.iter().any(|w| w.routed));
    let cons = connectors(&ws);
    assert!(cons.iter().any(|c| c.device == "-S1"));
    // Each wire appears at both of its ends.
    assert_eq!(cons.iter().map(|c| c.pins.len()).sum::<usize>(), 2 * ws.len());
    let d = bundle_diameter(&ws);
    assert!(d > outer_diameter("1.5 mm²") && d < 50.0);
    // Report and check.
    let t = &an.report(&prj, openecraft_core::model::ReportKind::HarnessData).unwrap();
    assert_eq!(t.rows.len(), ws.len() + 1);
    assert!(!an.issues.iter().any(|i| i.message().contains("harness")));
}

#[test]
fn renamed_devices_keep_and_stale_assignments_are_reported() {
    let mut prj = demo_project();
    let before = wires(&prj, &openecraft_analysis::checked_analysis(&prj), "-WH1").len();
    openecraft_core::ops::rename_device(&mut prj, "-S1", "-S11");
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(wires(&prj, &an, "-WH1").len(), before);
    assert!(stale(&prj, &an).is_empty());
    // An assignment of a connection that does not exist.
    prj.harnesses[0].connections.push(key("-X9:1", "-K9:A1").map(Into::into));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(stale(&prj, &an), vec![("-WH1".to_string(), key("-K9:A1", "-X9:1"))]);
    assert!(an.issues.iter().any(|i| i.message().contains("-K9:A1 – -X9:1 does not exist")));
    // A harness without connections.
    prj.harnesses.push(Harness { id: 999, tag: "-WH2".into(), ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "Harness -WH2 has no wires"));
}
