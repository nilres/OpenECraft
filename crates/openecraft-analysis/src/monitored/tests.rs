use super::*;
use crate::builtin_analysis;
use openecraft_core::model::monitored::MonitoredPart;
use openecraft_core::sample::demo_project;

fn found(prj: &Project) -> (Monitor, Vec<(Severity, String)>) {
    let an = builtin_analysis(prj);
    let issues = problems(prj, &an.index, &an, &an.ends);
    (compare(prj, &an.index, &an, &an.ends), issues.iter().map(|i| (i.severity, i.message())).collect())
}

#[test]
fn a_project_without_a_list_has_no_findings() {
    assert_eq!(found(&demo_project()).1, []);
}

#[test]
fn the_parts_used_are_compared_with_those_allowed() {
    let mut prj = demo_project();
    let part = prj.devices["-K1"].parts[0].number.clone();
    let other = prj.devices["-Q1"].parts[0].number.clone();
    let entry = |part: &str, allowed: u32| MonitoredPart { part: part.into(), allowed, ..Default::default() };
    // Two entries of a part are one sum.
    prj.monitored_parts = vec![entry(&part, 2), entry(&other, 0), entry(&part, 3), entry("NOT.USED", 1)];
    let (m, issues) = found(&prj);
    let used = m.of(&part).unwrap().used;
    assert!(used >= 1.0);
    assert_eq!((m.of(&part).unwrap().allowed, m.of(&part).unwrap().spare()), (5, 5.0 - used));
    assert!(m.of(&other).unwrap().spare() < 0.0);
    assert_eq!(m.of("NOT.USED").unwrap().spare(), 1.0);
    assert!(!m.unlisted.is_empty() && m.unlisted.iter().all(|(p, _)| *p != part && *p != other));
    let surplus: Vec<_> = issues.iter().filter(|i| i.0 == Severity::Warning).collect();
    assert!(surplus.len() == 1 && surplus[0].1.contains(&other), "{issues:?}");
    let notes: Vec<_> = issues.iter().filter(|i| i.0 == Severity::Info).collect();
    assert!(notes.iter().any(|i| i.1.contains("NOT.USED")));
    assert_eq!(notes.iter().filter(|i| i.1.ends_with(&format!(": {}", m.unlisted.len()))).count(), 1, "one note for all parts not listed: {notes:?}");
}
