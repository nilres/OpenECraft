use openecraft_core::shortcircuit::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::electrical::Transformer;
use openecraft_core::testkit::Kit;

use openecraft_core::electrical::{Coordination, Earthing, Supply};
use openecraft_core::model::*;
use openecraft_core::parts::FnKind;
use openecraft_core::issue::{Severity, Verdict};
use crate::design_crate::shortcircuit::chain;

/// L1 → -F1 → cable -W1 (one core) → heater -E1.
fn feeder(protection: (FnKind, &str, &str), cross_section: &str, length: f32) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((l1, ""), (f1, "1"));
    k.core((f1, "2"), (e1, "1"), "-W1", "1");
    k.cable("-W1", "1 2 GNYE", cross_section, length);
    let (kind, current, tech) = protection;
    k.part("-F1", kind, "1 2", |p| {
        p.current = current.into();
        p.tech_data = tech.into();
    });
    k
}

fn faults_of(k: &Kit) -> Vec<Fault> {
    let an = openecraft_analysis::checked_analysis(&k.prj);
    faults(&k.prj, &an.netlist, &an.connections)
}

/// The energy let through into the only cable and what it withstands.
fn energy(f: &Fault) -> (f32, f32) {
    (f.thermal[0].energy.unwrap(), f.thermal[0].withstands)
}

fn messages(k: &Kit) -> Vec<String> {
    openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().map(|i| i.message()).collect()
}

#[test]
fn breaking_capacity_below_the_short_circuit_current() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Breaking capacity: 6 kA"), "2.5 mm²", 10.0);
    assert!(messages(&k).iter().any(|m| m == "-F1: breaking capacity 6 kA below the short-circuit current 10.00 kA"));
    k.prj.electrical.supply.ik_max = 6.0;
    assert!(!messages(&k).iter().any(|m| m.contains("below the short-circuit current")));
    k.prj.parts[0].tech_data.clear();
    assert!(messages(&k).iter().any(|m| m == "-F1: not verified, breaking capacity missing"));
}

#[test]
fn cables_must_withstand_the_energy_let_through() {
    let k = feeder((FnKind::Fuse, "32 A", "Utilisation category: gG\nBreaking capacity: 100 kA\nLet-through energy: 9000 A²s"), "0.75 mm²", 18.0);
    let f = &faults_of(&k)[0];
    let (e, allowed) = energy(f);
    assert_eq!(allowed, (115.0f32 * 0.75).powi(2));
    assert!(e > allowed && f.withstands() == Some(false));
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: lets through") && m.ends_with(&format!("cable -W1 withstands {allowed:.0} A²s"))));
    let k = feeder((FnKind::Fuse, "32 A", "Utilisation category: gG\nBreaking capacity: 100 kA\nLet-through energy: 9000 A²s"), "6 mm²", 18.0);
    assert!(faults_of(&k)[0].withstands() == Some(true));
}

#[test]
fn coordination_tables_of_the_manufacturer() {
    let mut k = chain(0.0, 30.0);
    let (up, down) = (k.prj.parts[0].number.clone(), k.prj.parts[1].number.clone());
    k.prj.electrical.coordination.push(Coordination { upstream: up, downstream: down, selectivity: 3.0, backup: 10.0 });
    let fs = faults_of(&k);
    assert_eq!((fs[1].backup.as_deref(), fs[1].breaks()), (Some("-F0"), Some(true)));
    assert!(!messages(&k).iter().any(|m| m.contains("below the short-circuit current")));
    let an = openecraft_analysis::checked_analysis(&k.prj);
    let s = &selectivity(&k.prj, &an.netlist, &an.connections)[0];
    assert_eq!((s.limit, s.basis), (3000.0, Basis::Table));
    assert!(an.issues.iter().any(|i| i.message() == "-F1 is selective to -F0 only up to 3000 A (short-circuit current 10000 A)"));
    // Back-up only up to 8 kA does not cover 10 kA.
    k.prj.electrical.coordination[0].backup = 8.0;
    assert_eq!(faults_of(&k)[1].breaks(), Some(false));
}

#[test]
fn long_cables_do_not_disconnect_in_time() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "1.5 mm²", 300.0);
    let f = &faults_of(&k)[0];
    assert!(!f.disconnects() && f.ik_min_end < 160.0);
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: fault current") && m.contains("at -W1 does not disconnect within 0.4 s (needs 160 A)")));
    // A residual current device disconnects.
    let l1 = k.prj.pages[0].symbols[0].id;
    let q1 = k.sym("rcd4", 60.0, 40.0, "-Q1", "");
    k.wire((l1, ""), (q1, "1"));
    let f1 = k.prj.pages[0].symbols[1].id;
    k.prj.pages[0].wires.remove(0);
    k.wire((q1, "2"), (f1, "1"));
    k.part("-Q1", FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| p.current = "40 A".into());
    let f = &faults_of(&k)[0];
    assert_eq!(f.residual, Some(30.0));
    assert!(f.disconnects());
    // IT system: the second fault is checked like a TN system.
    k.prj.electrical.supply.earthing = Earthing::It;
    let f = &faults_of(&k)[0];
    assert!(f.second_fault && f.limit == Some(0.4));
}

#[test]
fn peak_current_against_the_making_capacity() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA\nMaking capacity: 20 kA"), "2.5 mm²", 0.0);
    // The R/X as given, not the preset: κ = 1.02 + 0.98 e^-3R/X.
    k.prj.electrical.supply.rx = 0.11;
    let f = &faults_of(&k)[0];
    let kappa = 1.02 + 0.98 * (-0.33f32).exp();
    assert!((f.ip - kappa * 2f32.sqrt() * 10000.0).abs() < 1.0, "{}", f.ip);
    assert_eq!(f.makes(), Some(false));
    assert!(messages(&k).iter().any(|m| m == "-F1: making capacity 20.0 kA below the peak short-circuit current 24.39 kA"));
    // A resistive supply has a smaller peak.
    k.prj.electrical.supply.rx = 1.0;
    assert_eq!(faults_of(&k)[0].makes(), Some(true));
}

#[test]
fn second_fault_in_it_systems() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 50.0);
    k.prj.electrical.supply.earthing = Earthing::It;
    let f = &faults_of(&k)[0];
    // U / (2 Zs) without neutral: twice the cable loop and the source in series.
    let zs = 2.0 * 0.0225 * 50.0 / 2.5;
    assert!(f.ik_min_end < C_MIN * 400.0 / (2.0 * zs) && f.ik_min_end > 0.9 * C_MIN * 400.0 / (2.0 * zs), "{}", f.ik_min_end);
    assert!(f.disconnects());
    // With a distributed neutral at U0 the current falls below the trip current.
    k.prj.electrical.supply.neutral = true;
    let f = &faults_of(&k)[0];
    assert!(!f.disconnects() && f.ik_min_end < 160.0);
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: second fault current") && m.ends_with("within 0.4 s (needs 160 A)")));
}

#[test]
fn selectivity_with_the_device_upstream() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f0 = k.sym("cb1", 100.0, 40.0, "-F0", "");
    let f1 = k.sym("cb1", 100.0, 60.0, "-F1", "");
    k.wire((l1, ""), (f0, "1"));
    k.wire((f0, "2"), (f1, "1"));
    k.part("-F0", FnKind::Breaker1, "1 2", |p| {
        p.current = "32 A".into();
        p.tech_data = "Characteristic: C\nBreaking capacity: 10 kA".into();
    });
    k.part("-F1", FnKind::Breaker1, "1 2", |p| {
        p.current = "16 A".into();
        p.tech_data = "Characteristic: B\nBreaking capacity: 10 kA".into();
    });
    let an = openecraft_analysis::checked_analysis(&k.prj);
    let s = selectivity(&k.prj, &an.netlist, &an.connections);
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].upstream.as_str(), s[0].downstream.as_str()), ("-F0", "-F1"));
    assert!(!s[0].is_total());
    let partial = |an: &Analysis| an.issues.iter().find(|i| i.message().starts_with("-F1 is selective to -F0 only up to")).map(|i| i.severity);
    assert_eq!(partial(&an), Some(Severity::Info));
    assert_eq!(an.report(&k.prj, ReportKind::Selectivity).unwrap().rows.len(), 1);
    // A customer rule set asks for total selectivity.
    k.prj.electrical.rule_sets.push(openecraft_core::rules::RuleSet {
        name: "Customer".into(),
        active: true,
        limits: openecraft_core::rules::LimitOverrides { total_selectivity: Some(true), ..Default::default() },
        ..Default::default()
    });
    assert_eq!(partial(&openecraft_analysis::checked_analysis(&k.prj)), Some(Severity::Warning));
}

#[test]
fn transformer_and_network_as_source() {
    let mut s = Supply::default();
    let src = Source::of(&s);
    assert_eq!(src.ik3, 10000.0);
    s.transformer = Some(Transformer { power: 630.0, uk: 6.0, losses: 6500.0, network: 500.0 });
    let src = Source::of(&s);
    // About In / uk = 909 A / 0.06 with c max and the network.
    assert!(src.ik3 > 15000.0 && src.ik3 < 17500.0, "{}", src.ik3);
    assert!(src.ik1 < src.ik3 && src.ik1 > 0.8 * src.ik3, "{}", src.ik1);
    // An infinite network gives more, a weak one less.
    let ik = |network: f32| {
        let mut s = s.clone();
        s.transformer.as_mut().unwrap().network = network;
        Source::of(&s).ik3
    };
    assert!(ik(0.0) > src.ik3 && ik(50.0) < src.ik3);
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 10.0);
    k.prj.electrical.supply = s;
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: breaking capacity 10 kA below the short-circuit current 1")));
}

#[test]
fn tt_systems_need_a_residual_current_device() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 10.0);
    k.prj.electrical.supply.earthing = Earthing::Tt;
    let f = &faults_of(&k)[0];
    assert!(f.needs_rcd && !f.disconnects());
    assert!((f.limit.unwrap() - 0.2).abs() < 1e-6);
    assert!(messages(&k).contains(&"-F1: a TT system needs a residual current device".to_string()));
}

#[test]
fn fuses_beyond_their_curve_disconnect_faster_than_its_shortest_time() {
    let k = feeder((FnKind::Fuse, "10 A", "Utilisation category: gG\nBreaking capacity: 100 kA\nLet-through energy: 9000 A²s"), "16 mm²", 2.0);
    let f = &faults_of(&k)[0];
    assert!(f.ik_min_end > 2000.0, "{}", f.ik_min_end);
    assert_eq!((f.time, f.beyond_curve), (openecraft_core::protection::FUSE_MIN_TIME, true));
    // The checks compare the shortest time: within the limit.
    assert!(f.disconnects() && f.withstands() == Some(true));
    let (e, _) = energy(f);
    // The energy its maker states, not the square of the current over 4 ms.
    assert_eq!(e, 9000.0);
    let an = openecraft_analysis::checked_analysis(&k.prj);
    let row = &an.report(&k.prj, ReportKind::ShortCircuit).unwrap().rows[0];
    assert!(row.contains(&"< 0.004".to_string()), "{row:?}");
    // A manufacturer's curve ending below 0.5 ms is rounded up, not shown as 0.
    let k = feeder((FnKind::Fuse, "10 A", "Breaking capacity: 100 kA\nTrip curve max: 2: 100; 10: 0.5; 100: 0.0003"), "16 mm²", 2.0);
    let f = &faults_of(&k)[0];
    assert_eq!((f.time, f.beyond_curve), (0.0003, true));
    let row = &openecraft_analysis::checked_analysis(&k.prj).report(&k.prj, ReportKind::ShortCircuit).unwrap().rows[0];
    assert!(row.contains(&"< 0.001".to_string()), "{row:?}");
    // Within the curve the time is shown as before.
    let k = feeder((FnKind::Fuse, "10 A", "Utilisation category: gG\nBreaking capacity: 100 kA\nLet-through energy: 9000 A²s"), "1.5 mm²", 60.0);
    let f = &faults_of(&k)[0];
    assert!(!f.beyond_curve && f.time > openecraft_core::protection::FUSE_MIN_TIME, "{}", f.time);
}

#[test]
fn the_short_circuit_report_lists_every_fault() {
    // The strips and breakers behind the fuse switch disconnectors and the transformers
    // of the metering are listed too.
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let all = faults(&prj, &an.netlist, &an.connections);
    let rows = an.report(&prj, ReportKind::ShortCircuit).unwrap().rows.len();
    assert_eq!(rows, all.len());
    assert!(rows > 10, "{rows}");
}

/// A copy of the energy meter whose connection points are retyped 1 … 8: its pairs no longer
/// fit, so no phases are linked inside the meter and the check says so (#644).
#[test]
fn pairs_that_no_longer_fit_link_nothing_and_are_reported() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let p1 = k.sym("kwh3", 100.0, 40.0, "-P1", "");
    k.wire((l1, ""), (p1, "1"));
    let base = openecraft_core::functions::derive(&k.prj, openecraft_core::functions::builtin_def("fn.energy_meter").unwrap());
    let mut d = openecraft_core::functions::FunctionDef { key: "user.meter".into(), pins: "1 2 3 4 5 6 7 8".into(), ..base.clone() };
    openecraft_core::functions::follow_through(&base, &mut d);
    openecraft_core::functions::define(&mut k.prj, d).unwrap();
    k.prj.pages[0].symbols.iter_mut().find(|s| s.id == p1).unwrap().function_def = "user.meter".into();
    let s = k.prj.pages[0].symbols.iter().find(|s| s.id == p1).unwrap();
    assert!((0..8).all(|i| openecraft_core::sizing::declared_partner(&k.prj, s, i).is_none()));
    assert!(messages(&k).iter().any(|m| m == "-P1: the pairs the current passes through do not fit the connection points of its function definition, the calculations stop there"), "{:?}", messages(&k));
}

/// The pole pairs of a breaker carry its potential on; the calculations keep following the
/// breaker as a protective device, once (#1058).
#[test]
fn the_pole_pairs_of_a_breaker_change_no_fault() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 6 kA"), "1.5 mm²", 60.0);
    let before = format!("{:?}", faults_of(&k));
    let base = openecraft_core::functions::derive(&k.prj, openecraft_core::functions::builtin_def("fn.cb1").unwrap());
    let key = base.key.clone();
    openecraft_core::functions::define(&mut k.prj, openecraft_core::functions::FunctionDef { through: Some("1:2".into()), ..base }).unwrap();
    k.prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F1").unwrap().function_def = key;
    let s = k.prj.pages[0].symbols.iter().find(|s| s.tag == "-F1").unwrap();
    assert_eq!(openecraft_core::potentials::potential_partner(&k.prj, s, 0), Some(1));
    assert_eq!(openecraft_core::sizing::conductor_partner(&k.prj, s, 0), None);
    assert_eq!(format!("{:?}", faults_of(&k)), before);
}

/// What the short-circuit check says is not verified, all of it errors.
fn not_verified(k: &Kit) -> Vec<String> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    let of: Vec<_> = issues.into_iter().filter(|i| i.check == "short_circuit" && i.message().contains("not verified")).collect();
    assert!(of.iter().all(|i| i.severity == Severity::Error), "{of:?}");
    of.into_iter().map(|i| i.message()).collect()
}

const FULL: &str = "Characteristic: C\nBreaking capacity: 10 kA\nMaking capacity: 30 kA\nLet-through energy: 0.1 kA: 500; 20 kA: 30000";

fn result(k: &Kit) -> Verdict {
    faults_of(k)[0].verdict()
}

#[test]
fn a_device_passes_only_with_all_its_data() {
    let k = feeder((FnKind::Breaker1, "16 A", FULL), "2.5 mm²", 30.0);
    assert_eq!((result(&k), not_verified(&k)), (Verdict::Pass, Vec::new()));
    for (line, missing) in [
        ("Breaking capacity: 10 kA\n", "-F1: not verified, breaking capacity missing"),
        ("Let-through energy: 0.1 kA: 500; 20 kA: 30000", "-F1: not verified, let-through energy for cable -W1 missing"),
    ] {
        let k = feeder((FnKind::Breaker1, "16 A", &FULL.replace(line, "")), "2.5 mm²", 30.0);
        assert_eq!((result(&k), not_verified(&k)), (Verdict::NotVerified, vec![missing.to_string()]));
        let row = openecraft_analysis::checked_analysis(&k.prj).report(&k.prj, ReportKind::ShortCircuit).unwrap().rows[0].clone();
        assert_eq!(row[10..], ["Not verified", missing]);
    }
    // A fuse has no making capacity, and its energy follows from its curve.
    let k = feeder((FnKind::Fuse, "16 A", "Utilisation category: gG\nBreaking capacity: 100 kA\nLet-through energy: 9000 A²s"), "2.5 mm²", 30.0);
    assert_eq!((result(&k), not_verified(&k)), (Verdict::Pass, Vec::new()));
}

#[test]
fn a_making_capacity_nobody_states_is_derived_and_said_to_be() {
    use openecraft_core::shortcircuit::making_factor;
    let mut k = feeder((FnKind::Breaker1, "16 A", &FULL.replace("Making capacity: 30 kA\n", "")), "2.5 mm²", 30.0);
    let f = &faults_of(&k)[0];
    assert_eq!((f.verdict(), f.makes(), f.making()), (Verdict::Pass, Some(true), Some(17.0)));
    let said = "-F1: making capacity 17.0 kA assumed from its breaking capacity 10 kA with the factor 1.7 of IEC 60947-2";
    assert_eq!(f.assumptions().iter().map(|t| t.text()).collect::<Vec<_>>(), [said]);
    // A data sheet that states just that value passes too while the R/X is the preset.
    k.prj.parts[0].tech_data = FULL.replace("Making capacity: 30 kA", "Making capacity: 17 kA");
    assert_eq!((result(&k), faults_of(&k)[0].assumptions().len()), (Verdict::Pass, 0));
    // A given R/X with a higher peak is held against the derived value.
    k.prj.parts[0].tech_data = FULL.replace("Making capacity: 30 kA\n", "");
    k.prj.electrical.supply.rx = 0.05;
    assert_eq!((result(&k), faults_of(&k)[0].makes()), (Verdict::Fail, Some(false)));
    assert_eq!([4.5, 6.0, 10.0, 20.0, 50.0, 100.0].map(making_factor), [1.5, 1.5, 1.7, 2.0, 2.1, 2.2]);
}

#[test]
fn an_energy_known_only_at_the_lowest_current_is_no_pass() {
    // 150 m: the lowest fault current trips the thermal release, whose energy is known; at the
    // highest one the breaker trips at once and nobody says what it lets through.
    let k = feeder((FnKind::Breaker1, "16 A", "Characteristic: D\nBreaking capacity: 10 kA\nMaking capacity: 30 kA"), "2.5 mm²", 60.0);
    let f = &faults_of(&k)[0];
    assert!(f.thermal[0].energy.is_some() && !f.thermal[0].complete, "{f:?}");
    assert_eq!(f.withstands(), None);
}

#[test]
fn cables_without_length_or_cross_section_are_not_verified() {
    let k = feeder((FnKind::Breaker1, "16 A", FULL), "2.5 mm²", 0.0);
    assert_eq!((result(&k), not_verified(&k)), (Verdict::NotVerified, vec!["-F1: not verified, length of cable -W1 missing".to_string()]));
    let k = feeder((FnKind::Breaker1, "16 A", FULL), "", 30.0);
    assert_eq!((result(&k), not_verified(&k)), (Verdict::NotVerified, vec!["-F1: not verified, cross-section of cable -W1 missing or unreadable".to_string()]));
    // The cable on the way to the device counts for it too.
    let mut k = chain(0.0, 30.0);
    for p in &mut k.prj.parts {
        p.tech_data = FULL.into();
    }
    assert_eq!(not_verified(&k), ["-F0: not verified, length of cable -W0 missing", "-F1: not verified, length of cable -W0 missing"]);
}

#[test]
fn a_device_without_a_rated_current_is_not_left_out() {
    let mut k = chain(20.0, 30.0);
    k.prj.parts[1].tech_data = FULL.into();
    k.prj.parts[0].current.clear();
    assert_eq!(not_verified(&k), ["-F1: not verified, no protection data of -F0 upstream", "-F0: not verified, rated current missing"]);
    let rows = openecraft_analysis::checked_analysis(&k.prj).report(&k.prj, ReportKind::ShortCircuit).unwrap().rows.clone();
    assert_eq!(rows.iter().map(|r| (r[0].as_str(), r[10].as_str())).collect::<Vec<_>>(), [("-F1", "Not verified"), ("-F0", "Not verified")]);
}

#[test]
fn the_defaults_a_result_rests_on_are_listed() {
    let infos = |k: &Kit| -> Vec<String> {
        openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.severity == Severity::Info && i.message().contains("assumed")).map(|i| i.message()).collect()
    };
    let mut k = feeder((FnKind::Breaker1, "16 A", &FULL.replace("Characteristic: C\n", "")), "2.5 mm²", 30.0);
    let characteristic = "-F1: characteristic C assumed, its part states none";
    let rx = "R/X of the supply: the preset 0.1 is assumed";
    let pe = "Protective conductors of the cables: assumed as thick as the phase conductors";
    let conditions = "Current-carrying capacities: the preset 40 °C ambient temperature and 1 loaded circuit without others beside it are assumed";
    assert_eq!(infos(&k), [conditions, characteristic, "Short-circuit current at the supply point: the preset 10 kA is assumed", rx, pe]);
    assert_eq!(faults_of(&k)[0].assumptions().iter().map(|t| t.text()).collect::<Vec<_>>(), [characteristic]);
    k.prj.parts[0].tech_data = FULL.into();
    k.prj.electrical.supply.ik_max = 6.0;
    k.prj.electrical.supply.rx = 0.3;
    k.prj.electrical.conditions.ambient = 35.0;
    assert_eq!(infos(&k), [pe]);
    k.prj.electrical.supply.ik_min = 0.0;
    let derived = "Lowest fault current at the supply point: not given, derived from the highest one with twice its impedance";
    assert_eq!(assumptions(&k.prj, false).iter().map(|t| t.text()).collect::<Vec<_>>(), [derived]);
    k.prj.electrical.supply.ik_min = 5.0;
    // A residual current device before it that states no rated residual current.
    let (l1, f1) = (k.prj.pages[0].symbols[0].id, k.prj.pages[0].symbols[1].id);
    let q1 = k.sym("rcd4", 60.0, 40.0, "-Q1", "");
    k.prj.pages[0].wires.remove(0);
    k.wire((l1, ""), (q1, "1"));
    k.wire((q1, "2"), (f1, "1"));
    k.part("-Q1", FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| p.current = "40 A".into());
    assert_eq!(infos(&k), ["-Q1: rated residual current 30 mA assumed, its data states none", pe]);
}

#[test]
fn a_fuse_beyond_its_curve_without_a_stated_energy_is_not_verified() {
    let k = feeder((FnKind::Fuse, "10 A", "Utilisation category: gG\nBreaking capacity: 100 kA"), "16 mm²", 2.0);
    assert_eq!((result(&k), not_verified(&k)), (Verdict::NotVerified, vec!["-F1: not verified, let-through energy for cable -W1 missing".to_string()]));
}

#[test]
fn a_residual_current_device_in_a_tt_system_needs_the_earth_resistance() {
    let mut k = feeder((FnKind::Breaker1, "16 A", FULL), "2.5 mm²", 30.0);
    let (l1, f1) = (k.prj.pages[0].symbols[0].id, k.prj.pages[0].symbols[1].id);
    let q1 = k.sym("rcd4", 60.0, 40.0, "-Q1", "");
    k.prj.pages[0].wires.remove(0);
    k.wire((l1, ""), (q1, "1"));
    k.wire((q1, "2"), (f1, "1"));
    k.part("-Q1", FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| p.tech_data = "Rated residual current: 3000 mA".into());
    k.prj.electrical.supply.earthing = Earthing::Tt;
    assert_eq!((result(&k), not_verified(&k)), (Verdict::NotVerified, vec!["-F1: not verified, earth resistance RA of the TT system missing, at most 17 Ω are permitted".to_string()]));
    k.prj.electrical.supply.earth_resistance = 10.0;
    assert_eq!(result(&k), Verdict::Pass);
    k.prj.electrical.supply.earth_resistance = 30.0;
    assert_eq!(result(&k), Verdict::Fail);
    assert!(messages(&k).contains(&"-F1: earth resistance RA 30 Ω above the 17 Ω its residual current device permits in the TT system".to_string()));
}

/// The connection point `i` of a symbol on the page.
fn point(k: &Kit, id: u64, i: usize) -> openecraft_core::geom::P {
    let s = k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    k.prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
}

/// L1 → -F1 → a bar over the terminals -X1:1, :2 … of the branches of cables (tag, cross-section,
/// length) in series, a terminal between two and a heater -E1, -E2 … at the end.
fn branches(current: &str, branches: &[&[(&str, &str, f32)]]) -> Kit {
    use openecraft_core::geom::p;
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
    k.wire((l1, ""), (f1, "1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| {
        p.current = current.into();
        p.tech_data = FULL.into();
    });
    let line = |k: &mut Kit, a, b, cable: &str| {
        let id = k.prj.new_id();
        let mut w = Wire { id, a, b, ..Default::default() };
        if !cable.is_empty() {
            w.set_cable(cable);
            w.core = "1".into();
        }
        k.prj.pages[0].wires.push(w);
    };
    if branches.len() > 1 {
        line(&mut k, p(100.0, 52.0), p(100.0 + 40.0 * (branches.len() - 1) as f32, 52.0), "");
    }
    for (b, cables) in branches.iter().enumerate() {
        let x = 100.0 + 40.0 * b as f32;
        let mut at = k.sym("term", x, 60.0, "-X1", &(b + 1).to_string());
        let top = point(&k, at, 0);
        line(&mut k, if b == 0 { p(100.0, 44.0) } else { p(x, 52.0) }, top, "");
        for (c, (tag, cross_section, length)) in cables.iter().enumerate() {
            let y = 100.0 + 40.0 * c as f32;
            let next = if c + 1 == cables.len() { k.sym("heater", x, y, &format!("-E{}", b + 1), "") } else { k.sym("term", x, y, &format!("-X{}", c + 2), &(b + 1).to_string()) };
            let (from, to) = (point(&k, at, 1), point(&k, next, 0));
            line(&mut k, from, to, tag);
            k.cable(tag, "1 2 GNYE", cross_section, *length);
            at = next;
        }
    }
    k
}

#[test]
fn cables_in_series_add_up() {
    let one = faults_of(&branches("16 A", &[&[("-W1", "2.5 mm²", 60.0)]])).remove(0);
    assert_eq!(one.disconnection(), Some(true));
    let two = faults_of(&branches("16 A", &[&[("-W1", "2.5 mm²", 60.0), ("-W2", "2.5 mm²", 50.0)]])).remove(0);
    let sum = faults_of(&branches("16 A", &[&[("-W1", "2.5 mm²", 110.0)]])).remove(0);
    assert_eq!((two.cable.as_str(), two.disconnection()), ("-W2", Some(false)));
    assert!((two.ik_min_end - sum.ik_min_end).abs() < 0.1, "{} {}", two.ik_min_end, sum.ik_min_end);
    // Side by side each counts for itself.
    let beside = faults_of(&branches("16 A", &[&[("-W1", "2.5 mm²", 60.0)], &[("-W2", "2.5 mm²", 50.0)]])).remove(0);
    assert_eq!((beside.cable.as_str(), beside.ik_min_end, beside.disconnection()), ("-W1", one.ik_min_end, Some(true)));
}

#[test]
fn each_cable_withstands_the_energy_at_its_start() {
    // The thin short cable beside a long one, at the full current of the device.
    let k = branches("16 A", &[&[("-W1", "10 mm²", 90.0)], &[("-W2", "0.5 mm²", 1.0)]]);
    let f = faults_of(&k).remove(0);
    assert_eq!((f.cable.as_str(), f.withstands()), ("-W1", Some(false)));
    assert_eq!(f.weakest().map(|t| t.cable.as_str()), Some("-W2"));
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: lets through") && m.contains("cable -W2 withstands")));
    // Behind the long cable the energy is that of the lower current.
    let energy = |k: &Kit| faults_of(k)[0].thermal.iter().find(|t| t.cable == "-W2").and_then(|t| t.energy).unwrap();
    let behind = branches("16 A", &[&[("-W1", "10 mm²", 90.0), ("-W2", "0.5 mm²", 1.0)]]);
    assert!(energy(&behind) < energy(&k), "{} {}", energy(&behind), energy(&k));
}

#[test]
fn cables_in_parallel_are_not_verified() {
    let mut k = branches("16 A", &[&[("-W1", "2.5 mm²", 30.0)], &[("-W2", "2.5 mm²", 30.0)]]);
    assert_eq!(result(&k), Verdict::Pass);
    // The far ends joined: a ring.
    let ends: Vec<_> = k.prj.pages[0].symbols.iter().filter(|s| s.sym == "heater").map(|s| s.id).collect();
    k.wire((ends[0], "1"), (ends[1], "1"));
    let f = faults_of(&k).remove(0);
    assert_eq!((f.unordered.len(), f.disconnection(), f.withstands(), result(&k)), (2, None, None, Verdict::NotVerified));
    let text = "-F1: not verified, the drawing does not tell how cable -W1, -W2 lies to the other cables of the circuit (in parallel or in a ring)";
    assert!(not_verified(&k).contains(&text.to_string()), "{:?}", not_verified(&k));
}

#[test]
fn a_cable_no_connection_names_is_not_left_out() {
    // Two cables drawn over each other: the connections name one of them only.
    let mut k = feeder((FnKind::Breaker1, "16 A", FULL), "2.5 mm²", 30.0);
    assert_eq!(result(&k), Verdict::Pass);
    let (f1, e1) = (k.prj.pages[0].symbols[1].id, k.prj.pages[0].symbols[2].id);
    k.core((f1, "2"), (e1, "1"), "-W2", "1");
    k.cable("-W2", "1 2 GNYE", "0.5 mm²", 1.0);
    assert_eq!(result(&k), Verdict::NotVerified);
}

#[test]
fn every_cable_on_the_way_to_a_device_lowers_its_current() {
    let mut k = branches("63 A", &[&[("-W1", "10 mm²", 20.0), ("-W2", "10 mm²", 20.0)]]);
    let f2 = k.sym("cb1", 100.0, 180.0, "-F2", "");
    let end = k.prj.pages[0].symbols.iter().rposition(|s| s.sym == "heater").unwrap();
    k.prj.pages[0].symbols.remove(end);
    k.prj.pages[0].wires.last_mut().unwrap().b = point(&k, f2, 0);
    k.part("-F2", FnKind::Breaker1, "1 2", |p| {
        p.current = "16 A".into();
        p.tech_data = FULL.into();
    });
    let f = faults_of(&k).into_iter().find(|f| f.device == "-F2").unwrap();
    assert_eq!(f.feeders, ["-W1", "-W2"]);
    let direct = faults_of(&chain(40.0, 30.0)).remove(1);
    assert!((f.ik_max - direct.ik_max).abs() < 0.5, "{} {}", f.ik_max, direct.ik_max);
}

/// The findings of the check `short_circuit` about -F1.
fn about_f1(k: &Kit) -> Vec<(Severity, String)> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    issues.into_iter().filter(|i| i.check == "short_circuit" && i.severity <= Severity::Warning && i.message().starts_with("-F1")).map(|i| (i.severity, i.message())).collect()
}

#[test]
fn a_protective_device_without_data_is_reported_once() {
    let mut k = feeder((FnKind::Breaker1, "", "Breaking capacity: 6 kA"), "2.5 mm²", 10.0);
    assert_eq!(about_f1(&k), [(Severity::Error, "-F1: not verified, rated current missing".to_string())]);
    // Off the mains nothing is calculated for it: the message of the devices left out.
    k.prj.pages[0].symbols.retain(|s| s.sym != "pot_l1");
    let found = about_f1(&k);
    assert!(found.len() == 1 && found[0].0 == Severity::Warning && found[0].1.starts_with("-F1: drawn as a protective device"), "{found:?}");
}

#[test]
fn the_breaker_of_a_feed_has_the_rated_current_set_for_the_device() {
    let mut k = feeder((FnKind::Breaker1, "16 - 100 A", "Characteristic: LSI\nBreaking capacity: 6 kA"), "2.5 mm²", 10.0);
    let (rated, trip) = (faults_of(&k)[0].protection.rated, faults_of(&k)[0].trip_current);
    assert_eq!(rated, 100.0);
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F1".into()), "device.rated_current", "63").unwrap();
    let f = &faults_of(&k)[0];
    assert!(f.protection.rated == 63.0 && (f.trip_current / trip - 0.63).abs() < 0.001, "{} {trip}", f.trip_current);
}

/// Sets a value of -F1 by hand.
fn by_hand(k: &mut Kit, key: &str, value: &str) {
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F1".into()), key, value).unwrap();
}

/// Rated and tripping current of -F1 in the short circuit, with its rated current in the sizing.
fn currents(k: &Kit) -> (f32, f32, Option<f32>) {
    let f = &faults_of(k)[0];
    (f.protection.rated, f.trip_current, openecraft_core::sizing::protective_current(&k.prj, "-F1"))
}

const C63: &str = "Characteristic: C\nBreaking capacity: 10 kA\nLet-through energy: 0.1 kA: 5000; 10 kA: 1000000";

#[test]
fn a_breaker_that_cannot_be_set_keeps_the_current_of_its_part() {
    // Without a characteristic C is assumed, and it is not known whether the breaker can be set.
    let mut k = feeder((FnKind::Breaker1, "63 A", C63.split_once('\n').unwrap().1), "2.5 mm²", 60.0);
    let was = currents(&k);
    by_hand(&mut k, "device.rated_current", "10");
    assert_eq!(currents(&k), was);
    assert!(messages(&k).iter().any(|m| m.ends_with("states 63 A and not whether it can be set: the calculations take the larger, 63 A")));
    let mut k = feeder((FnKind::Breaker1, "63 A", C63), "2.5 mm²", 60.0);
    k.part("-E1", FnKind::Heater, "1 2", |p| (p.current, p.voltage) = ("8 A".into(), "230 V AC".into()));
    let errors = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.severity == Severity::Error).map(|i| i.message()).collect::<Vec<_>>();
    let (before, was) = (errors(&k), currents(&k));
    assert_eq!((was.0, was.2), (63.0, Some(63.0)));
    assert!(before.len() >= 3, "{before:?}");
    for key in ["device.rated_current", "device.current_setting"] {
        for value in ["10", "100"] {
            let mut k = Kit { prj: k.prj.clone() };
            by_hand(&mut k, key, value);
            assert_eq!((errors(&k), currents(&k)), (before.clone(), was), "{key} {value}");
            assert!(messages(&k).contains(&format!("-F1: {value} A set for the device, but its part {} is rated 63 A and cannot be set to that: the calculations take 63 A", k.prj.devices["-F1"].parts[0].number)), "{:?}", messages(&k));
        }
    }
    // The value of the part again: no contradiction.
    by_hand(&mut k, "device.rated_current", "63");
    assert!(!messages(&k).iter().any(|m| m.contains("set for the device")));
}

#[test]
fn a_fuse_and_a_device_with_two_protective_parts_keep_the_currents_of_their_parts() {
    let mut k = feeder((FnKind::Fuse, "63 A", "Utilisation category: gG\nBreaking capacity: 100 kA"), "2.5 mm²", 60.0);
    let was = currents(&k);
    by_hand(&mut k, "device.rated_current", "16");
    assert_eq!(currents(&k), was);
    // The link in a fuse base.
    let mut k = feeder((FnKind::Fuse, "160 A", ""), "2.5 mm²", 60.0);
    k.part("-F1", FnKind::Generic, "", |p| (p.current, p.subgroup, p.tech_data) = ("63 A".into(), openecraft_core::sizing::FUSE_LINK.into(), "Utilisation category: gG\nBreaking capacity: 100 kA".into()));
    assert_eq!((currents(&k).0, currents(&k).2), (63.0, Some(63.0)));
    by_hand(&mut k, "device.rated_current", "16");
    assert_eq!((currents(&k).0, currents(&k).2), (63.0, Some(63.0)));
    // The smaller part first.
    let mut k = feeder((FnKind::Breaker1, "16 A", C63), "2.5 mm²", 60.0);
    k.part("-F1", FnKind::Breaker1, "1 2", |p| (p.current, p.tech_data) = ("63 A".into(), C63.into()));
    assert_eq!((currents(&k).0, currents(&k).2), (63.0, Some(63.0)));
    by_hand(&mut k, "device.rated_current", "10");
    assert_eq!((currents(&k).0, currents(&k).2), (63.0, Some(63.0)));
}

#[test]
fn an_adjustable_release_counts_with_one_value_within_its_range() {
    let lsi = "Characteristic: LSI\nBreaking capacity: 36 kA\nInstantaneous trip: 10 x In";
    for (kind, tech, range, part) in [(FnKind::Breaker1, lsi, "100 - 250 A", (100.0, 250.0)), (FnKind::MotorProtection, "Breaking capacity: 36 kA", "40 - 63 A", (40.0, 63.0))] {
        for key in ["device.rated_current", "device.current_setting"] {
            let rated = |value: &str| {
                let mut k = feeder((kind, range, tech), "70 mm²", 500.0);
                by_hand(&mut k, key, value);
                (currents(&k).0, currents(&k).2, messages(&k).iter().any(|m| m.contains("outside the setting range")))
            };
            assert_eq!(rated("10"), (part.0, Some(part.0), true), "{range} {key}");
            assert_eq!(rated("50000"), (part.1, Some(part.1), true), "{range} {key}");
            let within = part.0 + 10.0;
            assert_eq!(rated(&within.to_string()), (within, Some(within), false), "{range} {key}");
        }
    }
    // The setting goes before the rated current.
    let mut k = feeder((FnKind::Breaker1, "100 - 250 A", lsi), "70 mm²", 500.0);
    by_hand(&mut k, "device.rated_current", "250");
    by_hand(&mut k, "device.current_setting", "120");
    assert_eq!((currents(&k).0, currents(&k).2), (120.0, Some(120.0)));
}

#[test]
fn a_part_with_one_current_that_may_be_the_top_of_a_range_is_not_verified_below_it() {
    let mut k = feeder((FnKind::Breaker1, "250 A", "Characteristic: LSI\nBreaking capacity: 36 kA"), "70 mm²", 50.0);
    assert_eq!(currents(&k).0, 250.0);
    by_hand(&mut k, "device.rated_current", "100");
    let said = "-F1: not verified, 100 A set, but its part states 250 A only and no setting range";
    assert!(faults_of(&k).is_empty());
    assert_eq!(about_f1(&k), [(Severity::Error, said.to_string())]);
    let sizing: Vec<_> = openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.check == "cable_sizing" && i.message() == said).map(|i| i.severity).collect();
    assert_eq!(sizing, [Severity::Warning]);
}

#[test]
fn a_current_setting_that_is_no_number_above_zero_is_told() {
    let mut k = feeder((FnKind::MotorProtection, "4 - 6 A", ""), "2.5 mm²", 5.0);
    for value in ["0", "-3"] {
        by_hand(&mut k, "device.current_setting", value);
        assert!(messages(&k).iter().any(|m| m.starts_with(&format!("-F1: the current setting \"{value}\" of the device is no number above 0"))), "{:?}", messages(&k));
    }
}

#[test]
fn results_with_the_values_of_an_invented_part_name_it() {
    let mut k = feeder((FnKind::Breaker1, "16 A", C63), "2.5 mm²", 5.0);
    let about = |k: &Kit| messages(k).into_iter().filter(|m| m.contains("invented part")).collect::<Vec<_>>();
    assert!(about(&k).is_empty());
    let number = k.prj.devices["-F1"].parts[0].number.clone();
    k.prj.parts.iter_mut().find(|p| p.number == number).unwrap().number = "GEN.MCB".into();
    k.prj.devices.get_mut("-F1").unwrap().parts[0].number = "GEN.MCB".into();
    assert_eq!(about(&k), ["-F1: calculated with the example values of the invented part GEN.MCB"]);
}

#[test]
fn devices_behind_a_short_circuit_of_two_phases_are_not_verified() {
    let mut k = feeder((FnKind::Breaker1, "16 A", "Breaking capacity: 10 kA\nLet-through energy: 0.1 kA: 5000; 10 kA: 28000"), "2.5 mm²", 10.0);
    let is_shorted = |k: &Kit| about_f1(k).iter().any(|(s, m)| *s == Severity::Error && m == "-F1: not verified, fed by the short circuit L1 / L2");
    assert!(!is_shorted(&k) && faults_of(&k).len() == 1);
    let l1 = k.prj.pages[0].symbols[0].id;
    let l2 = k.sym("pot_l2", 60.0, 20.0, "", "L2");
    k.wire((l1, ""), (l2, ""));
    assert!(faults_of(&k).is_empty() && is_shorted(&k), "{:?}", about_f1(&k));
    // The wires behind it have no cross-section but the default: not verified, no error.
    k.prj.cables.clear();
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.set_cable(""));
    let sizing: Vec<_> = openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.check == "cable_sizing" && i.severity <= Severity::Warning).map(|i| (i.severity, i.message())).collect();
    assert_eq!(sizing, [(Severity::Warning, "-F1: not verified, cross-section of wires behind it missing".to_string())]);
}

#[test]
fn a_current_set_by_hand_hides_no_error_of_a_breaker_that_cannot_be_set() {
    // Without a characteristic C is assumed, and it is not known whether the breaker can be set.
    for tech in ["Characteristic: C\nBreaking capacity: 10 kA", "Breaking capacity: 10 kA"] {
        hides_no_error(feeder((FnKind::Breaker1, "63 A", tech), "2.5 mm²", 60.0));
    }
}

fn hides_no_error(mut k: Kit) {
    k.part("-E1", FnKind::Heater, "1 2", |p| (p.current, p.voltage) = ("8 A".into(), "230 V AC".into()));
    let errors = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.severity == Severity::Error).map(|i| i.message()).collect::<Vec<_>>();
    let before = errors(&k);
    assert!(before.iter().any(|m| m == "Cross-section 2.5 mm² carries 18.3 A, less than the 63 A of -F1"), "{before:?}");
    assert!(before.iter().any(|m| m.starts_with("-F1: fault current ") && m.contains("does not disconnect")), "{before:?}");
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F1".into()), "device.rated_current", "10").unwrap();
    assert_eq!(errors(&k), before);
    assert!(messages(&k).iter().any(|m| m.starts_with("-F1: 10 A set for the device, but its part ")), "{:?}", messages(&k));
}

#[test]
fn a_device_that_does_not_disconnect_names_what_would() {
    let hint = |tech: &str, length: f32| {
        let k = feeder((FnKind::Breaker1, "16 A", tech), "1.5 mm²", length);
        let f = &faults_of(&k)[0];
        let hints: Vec<String> = messages(&k).into_iter().filter(|m| m.starts_with("-F1: characteristic")).collect();
        (f.ik_min_end, f.disconnects(), hints)
    };
    // 16 A trips at 160 A as C and at 80 A as B.
    let (ik, ok, hints) = hint("Characteristic: C\nBreaking capacity: 10 kA", 70.0);
    assert!(!ok && (80.0..160.0).contains(&ik), "{ik}");
    assert_eq!(hints, ["-F1: characteristic B disconnects within 0.4 s at the same rated current"]);
    // B is not enough either: the highest rated current of the characteristic it has.
    let (ik, ok, hints) = hint("Characteristic: C\nBreaking capacity: 10 kA", 300.0);
    assert!(!ok && ik < 80.0, "{ik}");
    let [m] = &hints[..] else { panic!("{hints:?}") };
    let rated: f32 = m.strip_prefix("-F1: characteristic C disconnects within 0.4 s up to a rated current of ").unwrap().strip_suffix(" A").unwrap().parse().unwrap();
    assert!(rated * 10.0 <= ik && (rated + 0.1) * 10.0 > ik * 0.999, "{rated} {ik}");
    // Curves of the manufacturer hold for the characteristic of the device.
    let (_, ok, hints) = hint("Characteristic: C\nBreaking capacity: 10 kA\nTrip curve max: 1.45:60 10:0.1", 70.0);
    assert!(ok || hints.iter().all(|m| m.contains("up to a rated current")), "{hints:?}");
    assert!(hint("Characteristic: B\nBreaking capacity: 10 kA", 10.0).2.is_empty());
}

#[test]
fn no_characteristic_is_promised_on_missing_data() {
    let hints = |length: f32| {
        let k = branches("16 A", &[&[("-W1", "1.5 mm²", 70.0), ("-W2", "1.5 mm²", length)]]);
        assert_eq!(faults_of(&k)[0].disconnection(), Some(false));
        messages(&k).into_iter().filter(|m| m.starts_with("-F1: characteristic")).collect::<Vec<_>>()
    };
    assert_eq!(hints(1.0), ["-F1: characteristic B disconnects within 0.4 s at the same rated current"]);
    // Without its length the fault current is lower than calculated by nobody knows how much.
    assert_eq!(hints(0.0), Vec::<String>::new());
}
