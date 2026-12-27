use super::*;
use crate::geom::{p, P};
use crate::model::JumperLink;
use crate::potentials::{PotentialDef, PotentialKind};

fn sym(prj: &mut Project, key: &str, pos: P, tag: &str, label: &str) -> u64 {
    let def = crate::symbols::builtin(key).unwrap();
    let id = prj.new_id();
    let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos, tag: tag.into(), label: label.into(), pins, ..Default::default() });
    id
}

fn wire(prj: &mut Project, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    id
}

/// L1 and L2, each over three wires to a terminal of a strip.
fn two_potentials() -> Project {
    let mut prj = Project::default();
    for (x, key, name, terminal) in [(20.0, "pot_l1", "L1", "1"), (60.0, "pot_l2", "L2", "2")] {
        sym(&mut prj, key, p(x, 20.0), "", name);
        sym(&mut prj, "term", p(x, 104.0), "-X1", terminal);
        for (from, to) in [(24.0, 60.0), (60.0, 80.0), (80.0, 100.0)] {
            wire(&mut prj, p(x, from), p(x, to));
        }
    }
    prj.strips.entry("-X1".into()).or_default();
    prj
}

#[test]
fn a_wire_between_two_potentials_is_found() {
    let mut prj = two_potentials();
    assert!(shorts(&prj).is_empty(), "{:?}", shorts(&prj));
    let across = wire(&mut prj, p(20.0, 60.0), p(60.0, 60.0));
    let potentials = vec!["L1".to_string(), "L2".into()];
    assert_eq!(shorts(&prj), [Short { potentials: potentials.clone(), joints: vec![Joint::Wire(0, across)], together: false }]);
    // Without a device at L1 its own wire is as likely.
    prj.pages[0].symbols.retain(|s| s.label != "1");
    let found = shorts(&prj);
    assert!(!found[0].together && found[0].joints.len() > 1 && found[0].joints.contains(&Joint::Wire(0, across)), "{found:?}");
}

#[test]
fn two_wires_between_two_potentials_are_named_together() {
    let mut prj = two_potentials();
    wire(&mut prj, p(20.0, 60.0), p(60.0, 60.0));
    let second = wire(&mut prj, p(20.0, 80.0), p(60.0, 80.0));
    let found = shorts(&prj);
    assert!(found[0].together && found[0].joints.len() == 2, "one of each way: {found:?}");
    assert!(found[0].joints.contains(&Joint::Wire(0, second)), "{found:?}");
    prj.pages[0].wires.retain(|w| !found[0].joints.contains(&Joint::Wire(0, w.id)));
    assert!(shorts(&prj).is_empty());
}

#[test]
fn a_jumper_between_two_potentials_is_found() {
    let mut prj = two_potentials();
    let [a, b] = ["1", "2"].map(|t| prj.pages[0].symbols.iter().find(|s| s.label == t).unwrap().id);
    prj.strips.get_mut("-X1").unwrap().links.push(JumperLink::new(a, b, Default::default()));
    let found = shorts(&prj);
    assert!(found[0].joints.contains(&Joint::Jumper("-X1".into(), 0)), "{found:?}");
}

#[test]
fn an_interruption_point_at_another_voltage_is_found_and_an_earthed_neutral_is_not() {
    let mut prj = Project::default();
    for (x, label) in [(20.0, "+24V"), (60.0, "0V")] {
        sym(&mut prj, "intr", p(x, 20.0), "", label);
    }
    let across = wire(&mut prj, p(20.0, 20.0), p(60.0, 20.0));
    prj.potentials = [("+24V", PotentialKind::DcPlus), ("0V", PotentialKind::DcMinus)].map(|(name, kind)| PotentialDef { name: name.into(), kind, ..Default::default() }).into();
    let found = shorts(&prj);
    assert_eq!((found.len(), found[0].potentials.clone()), (1, vec!["+24V".to_string(), "0V".into()]));
    assert!(found[0].joints.contains(&Joint::Wire(0, across)), "{found:?}");

    let mut prj = two_potentials();
    wire(&mut prj, p(20.0, 60.0), p(60.0, 60.0));
    for (label, key, name) in [("L1", "pot_n", "N"), ("L2", "pot_pe", "PE")] {
        let s = prj.pages[0].symbols.iter_mut().find(|s| s.label == label).unwrap();
        (s.sym, s.label) = (key.into(), name.into());
    }
    assert!(shorts(&prj).is_empty(), "N on PE is no short circuit");
}

#[test]
fn three_potentials_are_only_apart_without_both_wires() {
    let mut prj = two_potentials();
    sym(&mut prj, "pot_l3", p(100.0, 20.0), "", "L3");
    sym(&mut prj, "term", p(100.0, 104.0), "-X1", "3");
    for (from, to) in [(24.0, 60.0), (60.0, 80.0), (80.0, 100.0)] {
        wire(&mut prj, p(100.0, from), p(100.0, to));
    }
    let both = [wire(&mut prj, p(20.0, 60.0), p(60.0, 60.0)), wire(&mut prj, p(60.0, 80.0), p(100.0, 80.0))];
    let found = shorts(&prj);
    assert!(found[0].together && both.iter().all(|w| found[0].joints.contains(&Joint::Wire(0, *w))), "{found:?}");
}
