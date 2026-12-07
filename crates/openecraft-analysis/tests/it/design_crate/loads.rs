#![allow(unused_imports)]
use openecraft_core::loads::*;
// uses of the module
use openecraft_core::electrical::{circuits, mains, value_with_unit};
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::{kind_of_symbol, FnKind, Part};
use openecraft_core::potentials::PotentialKind;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::sizing::{device_parts, is_protective, parse_current, parse_voltage, passes_current};
use openecraft_core::symbols::Func;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::testkit::Kit;

#[test]
fn powers_and_diversity() {
    assert_eq!(parse_power("0.75 kW"), Some(750.0));
    assert_eq!(parse_power("60 W"), Some(60.0));
    assert_eq!(parse_power("100 VA"), None);
    assert_eq!(parse_apparent("1.6 kVA"), Some(1600.0));
    assert_eq!(output_voltage("230 V AC / 24 V DC"), Some(24.0));
    assert_eq!([1, 2, 4, 6, 12].map(rated_diversity), [1.0, 0.9, 0.8, 0.7, 0.6]);
}

/// L1 L2 L3 → -Q1 → motor -M1 (1.9 A); L1 → -F1 → heater -E1 (1 kW) → N.
fn machine(heater: &str) -> Kit {
    let mut k = Kit::new();
    let pots: Vec<u64> = ["L1", "L2", "L3"].iter().enumerate().map(|(i, l)| k.sym(&format!("pot_{}", l.to_lowercase()), 100.0 + 8.0 * i as f32, 20.0, "", l)).collect();
    let q1 = k.sym("mps3", 100.0, 40.0, "-Q1", "");
    let m1 = k.sym("motor3", 100.0, 70.0, "-M1", "");
    for (i, (a, b)) in [("1", "2"), ("3", "4"), ("5", "6")].iter().enumerate() {
        k.wire((pots[i], ""), (q1, a));
        k.wire((q1, b), (m1, ["U1", "V1", "W1"][i]));
    }
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "2.5 - 4 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| {
        p.current = "1.9 A".into();
        p.power = "0.75 kW".into();
    });
    let f1 = k.sym("cb1", 200.0, 40.0, "-F1", "");
    let e1 = k.sym("heater", 200.0, 70.0, "-E1", "");
    let n = k.sym("pot_n", 200.0, 100.0, "", "N");
    k.wire((pots[0], ""), (f1, "1"));
    k.wire((f1, "2"), (e1, "1"));
    k.wire((e1, "2"), (n, ""));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.power = heater.into());
    k
}

#[test]
fn loads_of_the_mains_and_their_feeders() {
    let k = machine("1 kW");
    let c = calculate(&k.prj, &Netlist::build(&k.prj, true));
    assert_eq!(c.loads.len(), 2);
    let m = &c.loads[0];
    assert_eq!((m.device.as_str(), m.feeder.as_str(), m.three_phase), ("-M1", "-Q1", true));
    assert!((m.current - 1.9).abs() < 1e-4);
    assert!((m.apparent - 3f32.sqrt() * 0.4 * 1.9).abs() < 1e-4);
    let e = &c.loads[1];
    let i = 1000.0 / (400.0 / 3f32.sqrt());
    assert_eq!((e.device.as_str(), e.feeder.as_str(), e.three_phase), ("-E1", "-F1", false));
    assert!((e.current - i).abs() < 1e-3 && (e.power - 1.0).abs() < 1e-6);
    assert_eq!(c.feeders.iter().map(|f| f.device.as_str()).collect::<Vec<_>>(), ["-Q1", "-F1"]);
    assert!((c.phases["L1"] - (1.9 + i)).abs() < 1e-3 && (c.phases["L2"] - 1.9).abs() < 1e-4);
    assert!(c.unbalance > 50.0);
    assert_eq!(c.diversity, 0.9);
    assert!((c.demand - 0.9 * c.installed.1).abs() < 1e-5);
}
