//! The voltage drop from the supply to a load over several cables. Per metre a load of 10 A drops 2 x 10 A x 0.0225 / 2.5
//! = 0.18 V on 2.5 mm², 0.078 % of 230 V.

use crate::sizing::{drops_of, heater};
use openecraft_core::issue::{Severity, Verdict};
use openecraft_core::parts::FnKind;
use openecraft_core::sizing::CableDrop;
use openecraft_core::testkit::Kit;

/// The messages about voltage drops, and those that something is not verified.
fn told(k: &Kit) -> Vec<String> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    issues.into_iter().filter(|i| i.check == "cable_sizing" && i.severity == Severity::Warning).map(|i| i.message()).collect()
}

fn cable(k: &mut Kit, tag: &str, length: f32) {
    k.cable(tag, "1 2 GNYE", "2.5 mm²", length);
}

/// Terminal of -X1 with the sides "in" and "out".
fn terminal(k: &mut Kit, x: f32, y: f32, label: &str) -> u64 {
    let id = k.sym("term", x, y, "-X1", label);
    k.prj.pages[0].symbols.last_mut().unwrap().pins = vec!["in".into(), "out".into()];
    id
}

/// Breaker -F`n` of 16 A at `x`, `y`; its id.
fn breaker(k: &mut Kit, x: f32, y: f32, n: usize) -> u64 {
    let tag = format!("-F{n}");
    let f = k.sym("cb1", x, y, &tag, "");
    k.part(&tag, FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    f
}

/// L1 -> -F1 -> -W1 (`length`) -> terminal 1; the terminal.
fn supplied(length: f32) -> (Kit, u64) {
    let mut k = Kit::new();
    let l = k.sym("pot_l1", 60.0, 20.0, "", "L1");
    let f = breaker(&mut k, 60.0, 40.0, 1);
    let t = terminal(&mut k, 60.0, 80.0, "1");
    k.wire((l, ""), (f, "1"));
    k.core((f, "2"), (t, "in"), "-W1", "1");
    cable(&mut k, "-W1", length);
    (k, t)
}

fn of<'a>(drops: &'a [CableDrop], tag: &str) -> &'a CableDrop {
    drops.iter().find(|d| d.cable == tag).unwrap()
}

fn own(drops: &[CableDrop], tag: &str) -> f32 {
    of(drops, tag).drop.unwrap().1
}

fn whole(drops: &[CableDrop], tag: &str) -> f32 {
    of(drops, tag).from_supply().unwrap().1
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn cables_in_series_are_added_to_the_load() {
    let (mut k, t) = supplied(57.5);
    let e = heater(&mut k, 60.0, 160.0, "-E1", "10 A");
    k.core((t, "out"), (e, "1"), "-W2", "1");
    cable(&mut k, "-W2", 48.5);
    let d = drops_of(&k);
    let (one, two) = (own(&d, "-W1"), own(&d, "-W2"));
    assert!((4.4..4.6).contains(&one) && (3.7..3.9).contains(&two), "{one} {two}");
    assert!(near(whole(&d, "-W1"), one) && near(whole(&d, "-W2"), one + two), "{d:?}");
    assert_eq!((of(&d, "-W1").verdict(5.0), of(&d, "-W2").verdict(5.0)), (Some(Verdict::Pass), Some(Verdict::Fail)));
    let volts = of(&d, "-W2").from_supply().unwrap().0;
    assert_eq!(told(&k), [format!("-W2: voltage drop {volts:.1} V ({:.1} %) from the supply to -E1, above 5 %: {two:.1} % in this cable, {one:.1} % in -W1", one + two)]);
    let an = openecraft_analysis::checked_analysis(&k.prj);
    let rows = an.report(&k.prj, openecraft_core::model::ReportKind::CableSizing).unwrap().rows.clone();
    assert_eq!(rows[1][7..9], [format!("{two:.2}"), format!("{:.2}", one + two)]);
    // Within the limit together.
    k.prj.cables[0].length = 10.0;
    assert_eq!(told(&k), Vec::<String>::new());
    // A cable without a length is told by itself, the others count still.
    k.prj.cables[0].length = 0.0;
    k.prj.cables[1].length = 80.0;
    let said = told(&k);
    assert!(said.len() == 2 && said.iter().any(|m| m == "-W1: voltage drop not verified, length missing") && said.iter().any(|m| m.starts_with("-W2: voltage drop") && m.ends_with("above 5 %")), "{said:?}");
}

/// -W1 -> terminal 1, bridged to terminal 2: -W2 to -E1 and -W3 to -E2, 5 A each.
#[test]
fn a_branch_to_another_load_is_not_added() {
    let (mut k, one) = supplied(50.0);
    let two = terminal(&mut k, 140.0, 80.0, "2");
    k.wire((one, "in"), (two, "in"));
    for (t, x, load, tag) in [(one, 60.0, "-E1", "-W2"), (two, 140.0, "-E2", "-W3")] {
        let e = heater(&mut k, x, 160.0, load, "5 A");
        k.core((t, "out"), (e, "1"), tag, "1");
        cable(&mut k, tag, 40.0);
    }
    let d = drops_of(&k);
    for tag in ["-W2", "-W3"] {
        assert_eq!(of(&d, tag).line.as_ref().unwrap().before, ["-W1"]);
        assert!(near(whole(&d, tag), own(&d, "-W1") + own(&d, tag)), "{d:?}");
    }
    // One message for each load, none for -W1.
    let said = told(&k);
    assert!(said.len() == 2 && said[0].starts_with("-W2: ") && said[0].contains(" to -E1, ") && said[1].starts_with("-W3: ") && said[1].contains(" to -E2, "), "{said:?}");
}

/// The loads behind the protective devices of a sub-distribution: with their own currents, not the ratings.
#[test]
fn the_cable_to_a_sub_distribution_counts_for_the_loads_behind_its_breakers() {
    let (mut k, t) = supplied(57.5);
    let f2 = breaker(&mut k, 60.0, 130.0, 2);
    let e = heater(&mut k, 60.0, 200.0, "-E1", "10 A");
    k.wire((t, "out"), (f2, "1"));
    k.core((f2, "2"), (e, "1"), "-W2", "1");
    cable(&mut k, "-W2", 48.5);
    let d = drops_of(&k);
    let line = of(&d, "-W2").line.clone().unwrap();
    assert_eq!((line.load.as_str(), line.before), ("-E1", vec!["-W1".to_string()]));
    assert!((8.2..8.4).contains(&line.percent) && near(line.own, own(&d, "-W2")), "{d:?}");
    let said = told(&k);
    assert_eq!(said.iter().filter(|m| m.contains(" from the supply to -E1, above 5 %")).count(), 1, "{said:?}");
    // With a second one of 10 A the diversity factor of two circuits, 0.9, and no more than the 16 A of -F1.
    let two = terminal(&mut k, 140.0, 80.0, "2");
    k.wire((t, "in"), (two, "in"));
    let f3 = breaker(&mut k, 140.0, 130.0, 3);
    let e2 = heater(&mut k, 140.0, 200.0, "-E2", "10 A");
    k.wire((two, "out"), (f3, "1"));
    k.wire((f3, "2"), (e2, "1"));
    let front = |k: &Kit| { let l = of(&drops_of(k), "-W2").line.clone().unwrap(); (l.percent - l.own) / (line.percent - line.own) };
    assert!(near(front(&k), 1.6), "{}", front(&k));
    k.prj.electrical.diversity = 0.7;
    assert!(near(front(&k), 1.4), "{}", front(&k));
    // Its own current alone at least.
    k.prj.electrical.diversity = 0.3;
    assert!(near(front(&k), 1.0), "{}", front(&k));
}

/// -W1 -> two contactors -> -W2 and -W3 to the windings of one motor.
#[test]
fn the_cables_of_a_star_delta_starter_are_no_series() {
    let mut k = Kit::new();
    let m = k.sym("motor3_6", 60.0, 300.0, "-M1", "");
    for (i, (phase, one, two)) in [("L1", "U1", "W2"), ("L2", "V1", "U2"), ("L3", "W1", "V2")].into_iter().enumerate() {
        let x = 60.0 + 60.0 * i as f32;
        let core = (i + 1).to_string();
        let l = k.sym(&format!("pot_{}", phase.to_lowercase()), x, 20.0, "", phase);
        let t = terminal(&mut k, x, 80.0, &core);
        let f = breaker(&mut k, x, 40.0, i + 1);
        k.wire((l, ""), (f, "1"));
        k.core((f, "2"), (t, "in"), "-W1", &core);
        for (tag, at, y, cable, end) in [("-K1", x, 120.0, "-W2", one), ("-K2", x + 20.0, 180.0, "-W3", two)] {
            let c = k.sym("main1", at, y, tag, "");
            let (line, load) = ((2 * i + 1).to_string(), (2 * i + 2).to_string());
            k.prj.pages[0].symbols.last_mut().unwrap().pins = vec![line.clone(), load.clone()];
            k.wire((t, "out"), (c, &line));
            k.core((c, &load), (m, end), cable, &core);
        }
    }
    k.part("-M1", FnKind::Motor3, "", |p| (p.current, p.voltage) = ("9 A".into(), "400 V AC".into()));
    for (tag, length) in [("-W1", 100.0), ("-W2", 60.0), ("-W3", 50.0)] {
        k.cable(tag, "1 2 3 GNYE", "2.5 mm²", length);
    }
    let d = drops_of(&k);
    let line = of(&d, "-W2").line.clone().unwrap();
    assert_eq!(line.before, ["-W1"], "{d:?}");
    assert!(near(line.percent, own(&d, "-W1") + own(&d, "-W2")), "{d:?}");
    // The load is told once, at the longer way.
    assert!(of(&d, "-W3").line.is_none(), "{d:?}");
}

/// Two supplies on a changeover switch, each over a cable of its own, and -W3 to the load.
#[test]
fn two_supplies_of_a_load_are_no_series() {
    let mut k = Kit::new();
    let s = k.sym("co", 100.0, 120.0, "-S1", "");
    let pins = k.prj.pages[0].symbols.last().unwrap().pins.clone();
    let common = pins.iter().position(|p| p.ends_with('1')).unwrap();
    let ways: Vec<&String> = pins.iter().enumerate().filter(|(i, _)| *i != common).map(|x| x.1).collect();
    for (i, (phase, pin)) in ["L1", "L2"].into_iter().zip(ways).enumerate() {
        let x = 60.0 + 80.0 * i as f32;
        let l = k.sym(&format!("pot_{}", phase.to_lowercase()), x, 20.0, "", phase);
        let f = breaker(&mut k, x, 40.0, i + 1);
        k.wire((l, ""), (f, "1"));
        let tag = format!("-W{}", i + 1);
        k.core((f, "2"), (s, pin), &tag, "1");
        cable(&mut k, &tag, 30.0 + 10.0 * i as f32);
    }
    let e = heater(&mut k, 100.0, 200.0, "-E1", "10 A");
    k.core((s, &pins[common]), (e, "1"), "-W3", "1");
    cable(&mut k, "-W3", 10.0);
    let d = drops_of(&k);
    let line = of(&d, "-W3").line.clone().unwrap();
    // The longer one of the two.
    assert_eq!(line.before, ["-W2"], "{d:?}");
    assert!(near(line.percent, own(&d, "-W2") + own(&d, "-W3")), "{d:?}");
    assert_eq!(told(&k).iter().filter(|m| m.contains("voltage drop")).count(), 0, "{:?}", told(&k));
}

/// 230 V -> -W1 -> power supply -> -W2 -> lamp: the drop in front of the power supply does not reach the lamp.
#[test]
fn a_power_supply_starts_a_line_anew() {
    let (mut k, t) = supplied(40.0);
    let g = k.sym("psu", 60.0, 140.0, "-T1", "");
    let pins = k.prj.pages[0].symbols.last().unwrap().pins.clone();
    k.wire((t, "out"), (g, &pins[0]));
    k.part("-T1", FnKind::PowerSupply, "L N PE L+ M", |p| (p.current, p.voltage) = ("5 A".into(), "230 V AC / 24 V DC".into()));
    let lamp = k.sym("lamp", 60.0, 260.0, "-P1", "");
    let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
    k.core((g, "L+"), (lamp, &pin), "-W2", "1");
    cable(&mut k, "-W2", 60.0);
    k.part("-P1", FnKind::Signal, "", |p| (p.voltage, p.tech_data) = ("24 V DC".into(), "Current consumption: 1 A".into()));
    let d = drops_of(&k);
    assert!(of(&d, "-W2").drop.is_some() && d.iter().all(|d| d.line.is_none()), "{d:?}");
}

/// The coil whose part states only the 9 A of its contacts: enough to pass, not to fail.
#[test]
fn a_load_known_by_an_upper_limit_does_not_fail_the_line() {
    let line = |tech: &str, length: f32| {
        let mut k = Kit::new();
        let l = k.sym("pot_24", 100.0, 20.0, "", "+24V");
        let ids: Vec<u64> = (0..2).map(|i| k.sym("term", 100.0, 40.0 + 60.0 * i as f32, "-X1", &(i + 1).to_string())).collect();
        let c = k.sym("coil", 100.0, 180.0, "-K1", "");
        k.wire((l, ""), (ids[0], ""));
        k.core((ids[0], ""), (ids[1], ""), "-W1", "1");
        k.core((ids[1], ""), (c, "A1"), "-W2", "1");
        cable(&mut k, "-W1", length);
        cable(&mut k, "-W2", length);
        k.part("-K1", FnKind::Coil, "A1 A2", |p| (p.current, p.tech_data) = ("9 A".into(), tech.into()));
        (of(&drops_of(&k), "-W2").verdict(5.0), told(&k))
    };
    // 9 A over 6 m: 4 % of 24 V in each.
    let (verdict, said) = line("", 6.0);
    assert_eq!(verdict, Some(Verdict::NotVerified));
    assert_eq!(said, ["-W2: voltage drop from the supply to -K1 not verified: 8.1 % where the loads draw the most they can, above 5 %"]);
    assert_eq!(line("", 3.0), (Some(Verdict::Pass), vec![]));
    assert_eq!(line("Coil power: 2.4 W", 6.0), (Some(Verdict::Pass), vec![]));
}
