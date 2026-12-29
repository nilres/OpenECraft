use super::*;
use crate::parts::{Component, Part};

fn part(number: &str, of: &[(&str, &str, f32)]) -> Part {
    let components = of.iter().map(|(tag, number, quantity)| Component { number: number.to_string(), quantity: *quantity, tag: tag.to_string() }).collect();
    Part { number: number.into(), components, ..Default::default() }
}

/// The starter `M` on `-A1`: a contactor, a breaker with two locks, the module `U` with a relay, and a loose screw.
fn starter() -> Project {
    let mut prj = Project { parts: vec![part("M", &[("-K1", "K", 1.0), ("-Q1", "Q", 1.0), ("-Q1", "LOCK", 1.5), ("-U1", "U", 1.0), ("", "SCREW", 4.0)]), part("U", &[("-K1", "R", 1.0)])], ..Default::default() };
    prj.parts.extend(["K", "Q", "LOCK", "R", "SCREW", "OTHER"].map(|n| part(n, &[])));
    give(&mut prj, "-A1", "M");
    prj
}

fn give(prj: &mut Project, tag: &str, number: &str) {
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: number.into(), count: 1, ..Default::default() });
    prj.settle_part_refs();
}

fn parts_of(prj: &Project, tag: &str) -> Vec<(String, u32)> {
    prj.devices.get(tag).map(|d| d.parts.iter().map(|r| (r.number.clone(), r.count)).collect()).unwrap_or_default()
}

#[test]
fn a_module_gives_the_devices_nested_in_it_their_parts() {
    let mut prj = starter();
    let there = |t: &str| t != "-A1-Q1";
    let done = distribute_module(&mut prj, &PartsDb::default(), "-A1", false, &there);
    assert_eq!(done.iter().map(|p| p.tag.as_str()).collect::<Vec<_>>(), ["-A1-K1", "-A1-U1", "-A1-U1-K1"], "also those of the module in it");
    assert_eq!((parts_of(&prj, "-A1-K1"), parts_of(&prj, "-A1-U1-K1")), (vec![("K".into(), 1)], vec![("R".into(), 1)]));
    assert!(!prj.devices.contains_key("-A1-Q1"), "no device is made up");
    let gaps = module_gaps(&prj, None, "-A1", &there);
    assert_eq!(gaps.iter().map(|g| (g.at.number.as_str(), g.reason)).collect::<Vec<_>>(), [("Q", GapReason::NoDevice), ("LOCK", GapReason::NoDevice)]);
    // Now it is there: both of its parts, a part of a piece as a whole one.
    distribute_module(&mut prj, &PartsDb::default(), "-A1", false, &|_| true);
    assert_eq!(parts_of(&prj, "-A1-Q1"), [("Q".into(), 1), ("LOCK".into(), 2)]);
    let before = prj.to_json();
    assert!(distribute_module(&mut prj, &PartsDb::default(), "-A1", true, &|_| true).is_empty());
    assert_eq!(prj.to_json(), before, "nothing is left to do");
}

#[test]
fn a_device_with_another_part_keeps_it_unless_it_is_replaced() {
    let mut prj = starter();
    give(&mut prj, "-A1-K1", "OTHER");
    distribute_module(&mut prj, &PartsDb::default(), "-A1", false, &|_| true);
    assert_eq!(parts_of(&prj, "-A1-K1"), [("OTHER".into(), 1)]);
    assert_eq!(module_gaps(&prj, None, "-A1", &|_| true).iter().map(|g| g.reason).collect::<Vec<_>>(), [GapReason::OtherPart]);
    distribute_module(&mut prj, &PartsDb::default(), "-A1", true, &|_| true);
    assert_eq!(parts_of(&prj, "-A1-K1"), [("K".into(), 1)]);
}

#[test]
fn a_part_comes_with_the_module_only_at_its_device() {
    let mut prj = starter();
    distribute_module(&mut prj, &PartsDb::default(), "-A1", false, &|_| true);
    let count = |prj: &Project, tag: &str, number: &str| in_modules(prj, tag, number, &|_| true);
    assert_eq!([count(&prj, "-A1-K1", "K"), count(&prj, "-A1-Q1", "LOCK"), count(&prj, "-A1-U1-K1", "R")], [1, 2, 1]);
    assert_eq!([count(&prj, "-A1-K2", "K"), count(&prj, "-A1-K1", "OTHER"), count(&prj, "-K1", "K"), count(&prj, "=S-K1", "K")], [0; 4]);
    assert_eq!(in_modules(&prj, "-A1-K1", "K", &|_| false), 0, "the module is not in the bill");
    // Without the module the part is one of its own again.
    prj.devices.get_mut("-A1").unwrap().parts.clear();
    assert_eq!(count(&prj, "-A1-K1", "K"), 0);
}

#[test]
fn a_module_that_contains_itself_ends_there() {
    let prj = Project { parts: vec![part("A", &[("-U1", "B", 1.0)]), part("B", &[("-U1", "A", 1.0)])], ..Default::default() };
    assert_eq!(module_positions(&prj, None, "-A1", "A").len(), 1);
}
