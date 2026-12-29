//! Whole circuits after NFPA 79 and NFPA 70, calculated by hand in the comments.

use openecraft_core::geom::{p, P};
use openecraft_core::issue::{Severity, Verdict};
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::parts::FnKind;
use openecraft_core::sizing::{cable_drops, problems, size_wires};
use openecraft_core::testkit::Kit;

/// A US project: 75 °C insulation, terminals for 60 °C, 30 °C ambient, so that the values are those of the tables.
fn us() -> Kit {
    let mut k = Kit::new();
    k.prj.electrical.standards = vec!["nfpa79".into()];
    k.prj.electrical.supply.voltage = 480.0;
    k.prj.electrical.conditions.ambient = 30.0;
    k.prj.electrical.conditions.nfpa.insulation = Some(75);
    k.prj.electrical.conditions.nfpa.terminals = Some(60);
    k
}

/// The findings but the one that stands in every US project and that no potential is drawn.
fn all_found(k: &Kit) -> Vec<(Severity, String)> {
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let mut all: Vec<_> = problems(&k.prj, &nl, &open, &connections(&k.prj, &nl, &open)).into_iter().map(|i| (i.severity, i.message())).collect();
    all.retain(|i| !i.1.starts_with("Neutral and other return conductors") && !i.1.starts_with("No potential is drawn"));
    all
}

/// The findings without what a result rests on.
fn found(k: &Kit) -> Vec<(Severity, String)> {
    all_found(k).into_iter().filter(|i| !i.1.contains("the result")).collect()
}

/// What the results rest on.
fn rests(k: &Kit) -> Vec<String> {
    all_found(k).into_iter().filter(|i| i.0 == Severity::Info && i.1.contains("the result")).map(|i| i.1).collect()
}

fn size_all(k: &mut Kit, size: &str) {
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.cross_section = size.into());
}

fn set_current(k: &mut Kit, tag: &str, current: &str) {
    let number = k.prj.devices[tag].parts[0].number.clone();
    k.prj.parts.iter_mut().find(|p| p.number == number).unwrap().current = current.into();
}

fn set_tech(k: &mut Kit, tag: &str, data: &str) {
    let number = k.prj.devices[tag].parts[0].number.clone();
    k.prj.parts.iter_mut().find(|p| p.number == number).unwrap().tech_data = data.into();
}

const POLES: [(&str, &str); 3] = [("1", "2"), ("3", "4"), ("5", "6")];

/// Breaker -Q`n`, contactor -K`n`, overload relay -F`n` and motor -M`n` of `hp` at `x`; returns the breaker.
fn branch(k: &mut Kit, n: usize, x: f32, y: f32, hp: &str, breaker: &str) -> u64 {
    let q = k.sym("cb3", x, y, &format!("-Q{n}"), "");
    let c = k.sym("main3", x, y + 20.0, &format!("-K{n}"), "");
    let f = k.sym("ol3", x, y + 40.0, &format!("-F{n}"), "");
    let m = k.sym("motor3", x, y + 80.0, &format!("-M{n}"), "");
    for ((line, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (c, line));
        k.wire((c, load), (f, line));
        k.wire((f, load), (m, u));
    }
    k.part(&format!("-Q{n}"), FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
    let relay = |p: &mut openecraft_core::parts::Part| (p.current, p.tech_data) = ("1 - 25 A".into(), "Trip class: 10".into());
    k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", relay);
    k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = (hp.into(), "460 V".into()));
    q
}

fn point(k: &Kit, id: u64, pin: &str) -> P {
    let s = k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    k.prj.symbol(&s.sym).unwrap().pin_world(s.pins.iter().position(|x| x == pin).unwrap(), s.pos, s.rot, s.mirror)
}

fn draw(k: &mut Kit, a: P, b: P) {
    let id = k.prj.new_id();
    k.prj.pages[0].wires.push(openecraft_core::model::Wire { id, a, b, ..Default::default() });
}

const TAPS: &str = "-Q0: not verified, wires for less than its ";

/// The findings but the one about the taps of the feeder, which has to be there.
fn but_taps(k: &Kit) -> Vec<(Severity, String)> {
    let mut all = found(k);
    let n = all.len();
    all.retain(|i| !i.1.starts_with(TAPS));
    assert_eq!(all.len() + 1, n, "{all:?}");
    all
}

/// The feeder -Q0 of 45 A with the first `count` of three motor branches: 10, 5 and 3 hp.
fn feeder(count: usize) -> Kit {
    let mut k = us();
    let q0 = k.sym("cb3", 20.0, 20.0, "-Q0", "");
    k.part("-Q0", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "45 A".into());
    let branches: Vec<u64> = [(1, 60.0, "10 hp", "35 A"), (2, 160.0, "5 hp", "20 A"), (3, 260.0, "3 hp", "15 A")].into_iter().take(count).map(|(n, x, hp, breaker)| branch(&mut k, n, x, 60.0, hp, breaker)).collect();
    // A trunk to three bars, and a wire from each bar to each branch.
    for (i, (line, load)) in POLES.into_iter().enumerate() {
        let (from, y) = (point(&k, q0, load), 36.0 + 4.0 * i as f32);
        let to: Vec<_> = branches.iter().map(|q| point(&k, *q, line)).collect();
        draw(&mut k, from, p(from.x, y));
        draw(&mut k, p(from.x, y), p(to[to.len() - 1].x, y));
        to.into_iter().for_each(|q| draw(&mut k, p(q.x, y), q));
    }
    k
}

/// 10 hp at 460 V: 14 A (table 430.250). Conductors 1.25 × 14 = 17.5 A: 14 AWG carries 15 A, 12 AWG
/// 20 A. Inverse time breaker 2.5 × 14 = 35 A; up to 4 × 14 = 56 A if the motor does not start.
#[test]
fn a_motor_branch_at_480_v() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [], "35 A in front of 20 A conductors is right for a motor");
    size_all(&mut k, "14 AWG");
    let thin = found(&k);
    assert!(!thin.is_empty() && thin.iter().all(|i| i.0 == Severity::Error && i.1.starts_with("Cross-section 14 AWG carries 15 A, -M1 behind -Q1 needs 17.5 A (NFPA 79 12.5.3; ")), "{thin:?}");
    assert!(thin[0].1.contains("table 12.5.1: 14 AWG at 75 °C") && thin[0].1.contains("NFPA 70:2026, table 430.250"), "{thin:?}");
    // Sized to the next conductor that fits, in AWG.
    assert_eq!(size_wires(&mut k.prj), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "12 AWG"));
    assert_eq!((found(&k), size_wires(&mut k.prj)), (vec![], 0));
    // 2.5 mm² counts as 14 AWG, 4 mm² as 12 AWG.
    size_all(&mut k, "2.5 mm²");
    assert!(!found(&k).is_empty());
    size_all(&mut k, "4 mm²");
    assert_eq!(found(&k), []);

    set_current(&mut k, "-Q1", "50 A");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, 50 A for -M1: above 35 A only if the motor does not start otherwise (NFPA 79:2024, 7.2.10.1.5 to 7.2.10.1.8)".into())]);
    set_tech(&mut k, "-Q1", "Trip type: inverse time");
    set_current(&mut k, "-Q1", "60 A");
    assert_eq!(found(&k), [(Severity::Error, "-Q1: 60 A is above the 56 A allowed for -M1 (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)".into())]);
}

/// 14 AWG for 17.5 A: too thin at 60 °C (15 A), enough at 75 °C (20 A). What decides is told once,
/// not at every wire.
#[test]
fn a_missing_temperature_that_decides_is_told_once() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    size_all(&mut k, "14 AWG");
    k.prj.electrical.conditions.nfpa.terminals = None;
    assert_eq!(found(&k), [(Severity::Warning, "Not verified, temperature rating of the terminals missing (Electrical calculations, installation conditions): it decides about -Q1".into())]);
    k.prj.electrical.conditions.nfpa.insulation = None;
    assert_eq!(found(&k), [(Severity::Warning, "Not verified, insulation temperature of the wires missing (Electrical calculations, installation conditions): it decides about -Q1".into())]);
    // 18 AWG is too thin with every insulation, 12 AWG enough with every one.
    size_all(&mut k, "18 AWG");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error));
    size_all(&mut k, "14 AWG");
    assert_eq!(size_wires(&mut k.prj), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "12 AWG"));
    assert_eq!(found(&k), []);
    // Both kinds of rule sets: NFPA decides and the user is told.
    k.prj.electrical.standards.push("iec60204-1".into());
    assert_eq!(found(&k), [(Severity::Info, "Rule sets of IEC and NFPA are both active: the conductors are sized with NFPA 79:2024".into())]);
}

/// A motor circuit protector trips at once and may be larger: 8 × 14 = 112 A, 11 × 14 = 154 A for some
/// motor designs, but only in a listed combination controller.
#[test]
fn an_instantaneous_trip_breaker_is_no_error() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "100 A");
    size_all(&mut k, "12 AWG");
    let only = "only allowed as an instantaneous trip breaker in a listed combination controller";
    let one = |k: &Kit| {
        let mut all = found(k);
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    };
    let (severity, text) = one(&k);
    assert!(severity == Severity::Warning && text.contains(only) && text.contains("up to 112 A ("), "{text}");
    set_current(&mut k, "-Q1", "125 A");
    assert!(one(&k).1.contains("up to 154 A for some motor designs"));
    set_current(&mut k, "-Q1", "160 A");
    assert_eq!(one(&k).0, Severity::Error);
    // Its part says how it trips: one that trips at once never passes as an ordinary breaker.
    set_current(&mut k, "-Q1", "30 A");
    assert_eq!(found(&k), []);
    set_tech(&mut k, "-Q1", "Trip type: instantaneous");
    assert!(one(&k).1.contains(only));
}

/// Motors of 14, 7.6 and 4.8 A behind 45 A: 47.4 A are allowed if they run together, 35 A if not.
#[test]
fn whether_motors_run_together_is_stated_at_the_device_or_the_project() {
    use openecraft_core::properties::{set, Object};
    let mut k = feeder(3);
    let q0 = Object::Device("-Q0".into());
    size_all(&mut k, "10 AWG");
    assert!(but_taps(&k)[0].1.contains("35 A are allowed if they are interlocked"));
    assert!(rests(&k).is_empty());
    // One answer for the project settles it, and stands beside every result that rests on it.
    set(&mut k.prj, &Object::Project, "project.motors_together", "yes").unwrap();
    assert_eq!(but_taps(&k), []);
    assert_eq!(rests(&k), ["-Q0: the result rests on the statement for the project that the motors behind a protective device run together"]);
    // 12 AWG is too thin for the sum, and that is known now.
    size_all(&mut k, "12 AWG");
    let thin = but_taps(&k);
    assert!(!thin.is_empty() && thin.iter().all(|i| i.0 == Severity::Error && i.1.ends_with("; the motors run together, stated for the project)")), "{thin:?}");
    // The device wins. Which of three motors run together is still open for the wires; the limit is 35 A.
    set(&mut k.prj, &q0, "device.motors_together", "no").unwrap();
    let messages = but_taps(&k);
    assert!(messages.iter().all(|i| i.0 == Severity::Warning) && messages.iter().any(|i| i.1.contains("need 29.9 A if they run together")), "{messages:?}");
    assert!(messages.iter().any(|i| i.1.contains("above 35 A only if") && i.1.ends_with("; the motors do not all run together, stated at -Q0)")), "{messages:?}");
    // Of two motors that never run together the larger decides: 17.5 A, 35 A.
    let mut k = feeder(2);
    size_all(&mut k, "12 AWG");
    set_current(&mut k, "-Q0", "35 A");
    assert!(!found(&k).is_empty());
    set(&mut k.prj, &q0, "device.motors_together", "no").unwrap();
    assert_eq!(but_taps(&k), []);
}

/// One motor behind two contactors is one motor, never two: reversing, with two phases crossed.
#[test]
fn a_reversing_motor_counts_once() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
    let (k1, k2) = (k.sym("main3", 100.0, 60.0, "-K1", ""), k.sym("main3", 160.0, 63.0, "-K2", ""));
    let f = k.sym("ol3", 100.0, 110.0, "-F1", "");
    let m = k.sym("motor3", 100.0, 150.0, "-M1", "");
    for (((line, load), u), crossed) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["5", "3", "1"]) {
        k.wire((q, load), (k1, line));
        k.wire((q, load), (k2, line));
        k.wire((k1, load), (f, line));
        k.wire((k2, load), (f, crossed));
        k.wire((f, load), (m, u));
    }
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
    k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "11 - 17 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = ("10 hp".into(), "460 V".into()));
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [], "17.5 A, not twice the motor");
}

/// The device may only be larger where something else protects the motor against overload and its
/// current is known.
#[test]
fn a_motor_branch_without_its_data_is_not_verified() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "", "35 A");
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, current of -M1 missing".into())]);
    // Neither where the wires carry the device.
    size_all(&mut k, "6 AWG");
    assert_eq!(found(&k).len(), 1);
    size_all(&mut k, "12 AWG");
    // Without horsepower the current of the part counts: 13 A.
    set_current(&mut k, "-M1", "13 A");
    assert_eq!(found(&k), []);

    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (m, u));
    }
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| p.current = "14 A".into());
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, no overload protection found between it and -M1".into())]);
}

/// 14 A with fuses: 1.75 × 14 = 24.5 A, the next standard size is 25 A; class CC time-delay and
/// the fast classes 3 × 14 = 42 A, 45 A.
#[test]
fn the_class_of_the_fuses_decides() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "25 A");
    size_all(&mut k, "12 AWG");
    let part = k.prj.devices["-Q1"].parts[0].number.clone();
    let fuse = |k: &mut Kit, current: &str, class: &str| {
        let p = k.prj.parts.iter_mut().find(|p| p.number == part).unwrap();
        p.functions[0].kind = FnKind::Fuse3;
        (p.current, p.tech_data) = (current.into(), if class.is_empty() { String::new() } else { format!("Fuse class: {class}") });
    };
    let messages = |k: &Kit| found(k).into_iter().map(|i| i.1).collect::<Vec<_>>();
    fuse(&mut k, "25 A", "");
    assert_eq!(messages(&k), [""; 0], "allowed for every class");
    fuse(&mut k, "45 A", "");
    assert_eq!(messages(&k), ["-Q1: not verified, 45 A for -M1: the fuse class is missing, 25 A are allowed for every class (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)"]);
    fuse(&mut k, "45 A", "CC time-delay");
    assert_eq!(messages(&k), [""; 0]);
    fuse(&mut k, "45 A", "J non-time-delay");
    assert_eq!(messages(&k), [""; 0]);
    fuse(&mut k, "45 A", "J time-delay");
    assert_eq!(messages(&k), ["-Q1: 45 A is above the 31.5 A allowed for -M1 (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)"]);
}

/// A 120 V control circuit: 14 AWG behind 15 A, 16 AWG behind 10 A, 18 AWG behind 7 A (240.4(D)).
#[test]
fn a_control_circuit_at_120_v() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let p = k.sym("lamp", 100.0, 80.0, "-P1", "");
    k.wire((f, "2"), (p, "X1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    size_all(&mut k, "14 AWG");
    assert_eq!(found(&k), []);
    size_all(&mut k, "18 AWG");
    let small = |rated: &str, size: &str, amps: &str| [(Severity::Warning, format!("-F1: not verified, {rated} A in front of conductors below 14 AWG, {size} carries {amps} A: only right if its output is limited to that (electronic circuit breaker, part data: Trip type and Current limit) or as a tapped control circuit"))];
    assert_eq!(found(&k), small("15", "18 AWG", "7"));
    // The output of an electronic circuit breaker is limited, and its part says so.
    set_tech(&mut k, "-F1", "Trip type: electronic\nCurrent limit: 4 A");
    assert_eq!(found(&k), []);
    assert_eq!(rests(&k), ["-F1: the result for its wires rests on the output limit of 4 A its part states"]);
    // Not of an ordinary one.
    set_tech(&mut k, "-F1", "Current limit: 4 A");
    assert_eq!(found(&k), small("15", "18 AWG", "7"));
    set_tech(&mut k, "-F1", "");
    // With 90 °C insulation and terminals 18 AWG carries 14 A: the limit of small conductors stays.
    k.prj.electrical.conditions.nfpa.insulation = Some(90);
    k.prj.electrical.conditions.nfpa.terminals = Some(90);
    set_current(&mut k, "-F1", "10 A");
    assert_eq!(found(&k), small("10", "18 AWG", "7"));
    size_all(&mut k, "16 AWG");
    assert_eq!(found(&k), []);
    // No rounding up: 24 AWG carries 2 A, not the 10 A of the next standard rating.
    k.prj.electrical.conditions.nfpa.terminals = Some(60);
    size_all(&mut k, "24 AWG");
    assert_eq!(found(&k), small("10", "24 AWG", "2"));
    // A size, an insulation or a table that is not there is said, never taken from IEC.
    size_all(&mut k, "13 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-F1: not verified, cross-section 13 AWG behind it: the sizing table has no value for this size, material, installation or temperature".into())]);
    size_all(&mut k, "14 AWG");
    // NFPA 70 has the same limit in 240.4(D), and no value for 18 AWG in a raceway.
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    set_current(&mut k, "-F1", "20 A");
    assert_eq!(found(&k), [(Severity::Error, "Cross-section 14 AWG may be protected with 15 A at most, -F1 has 20 A (NFPA 70:2026 240.4(D))".into())]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2099".into();
    assert!(found(&k)[0].1.contains("not in this version"));
}

/// Motors of 10, 5 and 3 hp at 460 V: 14, 7.6 and 4.8 A. Feeder conductors 1.25 × 14 + 7.6 + 4.8 =
/// 29.9 A: 12 AWG (20 A) is too thin, 10 AWG carries 30 A. Feeder device: the largest branch device allowed, 35 A,
/// and 12.4 A = 47.4 A (430.62(A)); 56 + 12.4 = 68.4 A where the motor does not start otherwise.
#[test]
fn a_feeder_with_several_motors() {
    let mut k = feeder(3);
    size_all(&mut k, "10 AWG");
    // 45 A: allowed if they run together, not if they are interlocked. Told once.
    assert_eq!(but_taps(&k), [(Severity::Warning, "-Q0: not verified, 45 A for -M1, -M2, -M3: 35 A are allowed if they are interlocked, 47.4 A if they run together (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)".into())]);
    set_current(&mut k, "-Q0", "35 A");
    assert_eq!(but_taps(&k), []);
    set_current(&mut k, "-Q0", "60 A");
    let messages: Vec<String> = but_taps(&k).into_iter().map(|i| i.1).collect();
    assert_eq!(messages, ["-Q0: not verified, 60 A for -M1, -M2, -M3: above 47.4 A only if the motor does not start otherwise (NFPA 79:2024, 7.2.10.1.5 to 7.2.10.1.8)"]);
    set_tech(&mut k, "-Q1", "Trip type: inverse time");
    set_current(&mut k, "-Q0", "70 A");
    assert!(but_taps(&k)[0].1.starts_with("-Q0: 70 A is above the 68.4 A allowed for -M1, -M2, -M3"));
    // Conductors that carry the device may have it (430.62(B)): 4 AWG, 70 A.
    size_all(&mut k, "4 AWG");
    assert_eq!(found(&k), []);
    // 20 A do for the largest motor alone (17.5 A), if the others never run with it.
    size_all(&mut k, "12 AWG");
    set_current(&mut k, "-Q0", "45 A");
    let messages: Vec<(Severity, String)> = but_taps(&k);
    assert_eq!(messages.len(), 2, "the wires and the device: {messages:?}");
    assert!(messages[0].0 == Severity::Warning && messages[0].1.starts_with("-Q0: not verified, cross-section 12 AWG carries 20 A: -M1, -M2, -M3 need 29.9 A if they run together"));
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    let wrong = |text: &str| all.iter().any(|i| i.0 == Severity::Error && i.1.contains(text));
    assert!(wrong("carries 15 A, -M1, -M2, -M3 behind -Q0 needs 29.9 A (NFPA 79 12.5.4; "), "{all:?}");
    // The branch to the largest motor too, those to the others not.
    assert!(wrong("carries 15 A, -M1 behind -Q0 needs 17.5 A (NFPA 79 12.5.3; ") && !wrong("15 A, -M2 behind"), "{all:?}");
}

/// 14 A over 300 m of 12 AWG: Z = |6.6 + j0.223| = 6.604 Ω/km (table 9), √3 × 14 × 0.3 × 6.604 = 48 V, 10.4 % of 460 V.
/// Over 60 m 2.1 %.
#[test]
fn the_voltage_drop_recommended_is_no_requirement() {
    let mut k = us();
    let x = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for (((_, load), u), core) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["1", "2", "3"]) {
        k.core((x, load), (m, u), "-W1", core);
    }
    k.cable("-W1", "1 2 3 GNYE", "12 AWG", 300.0);
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = ("10 hp".into(), "460 V".into()));
    let drops = |k: &Kit| {
        let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
        cable_drops(&k.prj, &connections(&k.prj, &nl, &open)).remove(0)
    };
    let d = drops(&k);
    let (v, pct) = d.drop.unwrap();
    assert!((v - 48.04).abs() < 0.05 && (pct - 10.44).abs() < 0.02, "{v} {pct}");
    assert_eq!((d.current, d.need, d.ampacity, d.carries), (Some(14.0), Some(17.5), Some(20.0), Some(true)));
    assert!(d.basis.contains("table 12.5.1") && d.basis.contains("chapter 9, table 9") && d.basis.contains("table 430.250"), "{}", d.basis);
    let about = |k: &Kit| found(k).into_iter().filter(|i| i.1.starts_with("-W1")).collect::<Vec<_>>();
    assert_eq!(about(&k), [(Severity::Warning, "-W1: voltage drop 48.0 V (10.4 %) above the 3 % NFPA 70 recommends (a recommendation, not a requirement)".into())]);
    assert_eq!(d.verdict(openecraft_core::sizing::drop_limits(&k.prj).0), Some(Verdict::Pass));
    k.prj.cables[0].length = 60.0;
    assert_eq!(about(&k), []);
    // A limit of the customer is one.
    k.prj.electrical.rule_sets.push(openecraft_core::rules::RuleSet { name: "ACME".into(), active: true, limits: openecraft_core::rules::LimitOverrides { voltage_drop: Some(2.0), ..Default::default() }, ..Default::default() });
    assert!(about(&k)[0].1.ends_with("above 2 %"));
    k.prj.cables[0].cross_section = "14 AWG".into();
    assert!(about(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-W1: 14 AWG carries 15 A, the load -M1 of 14 A needs 17.5 A")));
}

/// Motors of 10 and 5 hp at 460 V behind one cable: 14 + 7.6 = 21.6 A, the conductors for 1.25 × 14 + 7.6 = 25.1 A
/// (430.24): 12 AWG (20 A) are too thin, 10 AWG carry 30 A.
#[test]
fn the_motors_behind_one_cable_are_added() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let motors = [("-M1", "10 hp", 100.0), ("-M2", "5 hp", 180.0)].map(|(tag, hp, x)| {
        let id = k.sym("motor3", x, 140.0, tag, "");
        k.part(tag, FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = (hp.into(), "460 V".into()));
        id
    });
    for (i, ((_, load), u)) in POLES.into_iter().zip(["U1", "V1", "W1"]).enumerate() {
        let x = k.sym("term", 100.0 + 8.0 * i as f32, 90.0, "-X1", &(i + 1).to_string());
        k.prj.pages[0].symbols.last_mut().unwrap().pins = vec!["a".into(), "b".into()];
        k.core((q, load), (x, "a"), "-W1", &(i + 1).to_string());
        motors.iter().for_each(|m| _ = k.wire((x, "b"), (*m, u)));
    }
    k.cable("-W1", "1 2 3 GNYE", "12 AWG", 10.0);
    let drops = |k: &Kit| cable_drops(&k.prj, &connections(&k.prj, &Netlist::build(&k.prj, true), &Netlist::build(&k.prj, false))).remove(0);
    let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 0.01);
    let d = drops(&k);
    assert!(near(d.current, 21.6) && near(d.need, 25.1) && d.carries == Some(false), "{:?} {:?} {:?}", d.current, d.need, d.missing());
    k.prj.cables[0].cross_section = "10 AWG".into();
    assert_eq!((drops(&k).ampacity, drops(&k).carries), (Some(30.0), Some(true)));
}

/// What the next steps bring is said, once for each drive and transformer, however large the wires are.
#[test]
fn drives_and_transformers_never_pass_silently() {
    for (symbol, kind, text) in [
        ("vfd", FnKind::FrequencyConverter, "-T1: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)"),
        ("trafo", FnKind::Transformer, "-T1: not verified, the primary and secondary protection of transformers is not checked yet (NFPA 70, 450.5)"),
    ] {
        let mut k = us();
        let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
        let t = k.sym(symbol, 100.0, 100.0, "-T1", "");
        let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
        k.wire((f, "2"), (t, &pin));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
        k.part("-T1", kind, &pin, |p| p.current = "8 A".into());
        for size in ["6 AWG", "14 AWG"] {
            size_all(&mut k, size);
            assert_eq!(found(&k), [(Severity::Warning, text.into())], "{size}");
        }
    }
}

/// The same circuit after IEC 60204-1: 1.5 mm² carry 13.5 A at 40 °C behind 16 A, 2.5 mm² 18.3 A.
#[test]
fn an_iec_circuit_does_not_change() {
    let mut k = Kit::new();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "16 A");
    // Without the tables of NFPA the horsepower gives no current.
    set_current(&mut k, "-M1", "14 A");
    size_all(&mut k, "1.5 mm²");
    // The preset conditions the capacities rest on are told beside every IEC result.
    let found = |k: &Kit| {
        let (assumed, rest): (Vec<_>, Vec<_>) = found(k).into_iter().partition(|i| i.0 == Severity::Info && i.1.ends_with("are assumed"));
        assert_eq!(assumed.len(), 1);
        rest
    };
    assert!(found(&k).iter().all(|i| *i == (Severity::Error, "Cross-section 1.5 mm² carries 13.5 A, less than the 16 A of -Q1".into())), "{:?}", found(&k));
    assert_eq!(size_wires(&mut k.prj), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "2.5 mm²"));
    assert_eq!(found(&k), []);
}

/// Gives the wires at symbol pin (`tag`, any of its pins) on the line (`true`) or load side a size.
fn size_at(k: &mut Kit, tag: &str, line: bool, size: &str) {
    let prj = &k.prj;
    let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap();
    let def = prj.symbol(&s.sym).unwrap();
    let odd = |x: &str| x.parse::<u32>().is_ok_and(|n| (n % 2 == 1) == line);
    let points: Vec<_> = (0..s.pins.len()).filter(|&i| odd(&s.pins[i])).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect();
    k.prj.pages[0].wires.iter_mut().filter(|w| points.iter().any(|q| w.a.same(*q) || w.b.same(*q))).for_each(|w| w.cross_section = size.into());
}

/// A breaker with an overload relay and a motor for each (hp, relay setting) directly behind it.
fn group(breaker: &str, motors: &[(&str, &str)]) -> Kit {
    let mut k = us();
    let q = k.sym("cb3", 60.0, 20.0, "-Q1", "");
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
    for (i, (hp, setting)) in motors.iter().enumerate() {
        let (n, x) = (i + 1, 60.0 + 100.0 * i as f32);
        let f = k.sym("ol3", x, 67.0 + 7.0 * i as f32, &format!("-F{n}"), "");
        let m = k.sym("motor3", x, 120.0, &format!("-M{n}"), "");
        for ((line, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
            k.wire((q, load), (f, line));
            k.wire((f, load), (m, u));
        }
        k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", |p| p.current = setting.to_string());
        k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = (hp.to_string(), "460 V".into()));
    }
    k
}

/// 100 hp (124 A) and 3 hp (4.8 A) behind 350 A: right for the large motor, far too large for the
/// 14 AWG to the small one (table 7.2.10.4: 60 A).
#[test]
fn a_thin_branch_to_a_small_motor_behind_a_large_breaker_is_found() {
    let mut k = group("350 A", &[("100 hp", "90 - 130 A"), ("3 hp", "4 - 6 A")]);
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Project, "project.motors_together", "yes").unwrap();
    size_all(&mut k, "3/0 AWG");
    // 3/0 AWG for the small motor too: within the table, whose conditions are not checked.
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, 350 A for the motor group -M1, -M2: the conditions of NFPA 79:2024, table 7.2.10.4 are not checked".into())]);
    size_at(&mut k, "-F2", true, "14 AWG");
    size_at(&mut k, "-F2", false, "14 AWG");
    let text = "Cross-section 14 AWG may be protected with 60 A at most, -Q1 has 350 A (NFPA 79:2024 table 7.2.10.4)";
    let all = found(&k);
    assert!(!all.is_empty() && all.iter().all(|i| *i == (Severity::Error, text.into())), "{all:?}");
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("the thinnest 14 AWG: a person has to check the rules for taps"), "{all:?}");
}

/// The overload protection is set by the nameplate current: 125 % at most, 115 % for every motor.
#[test]
fn an_overload_relay_set_too_high_protects_nothing() {
    let about = |setting: &str| {
        let mut k = group("15 A", &[("3 hp", setting)]);
        size_all(&mut k, "14 AWG");
        found(&k)
    };
    assert_eq!(about("4 - 6 A"), []);
    // 1.15 × 4.8 = 5.52 A, 1.25 × 4.8 = 6 A.
    assert!(about("5.8 - 8 A")[0].1.contains("with a service factor of 1.15"));
    assert_eq!(about("25 - 40 A"), [(Severity::Error, "-F1: set to 25 A or more, above the 6.7 A for the overload protection of -M1 with 4.8 A (NFPA 70:2026, 430.32)".into())]);
    assert_eq!(about(""), [(Severity::Warning, "-F1: not verified, setting range or current setting missing: the overload protection of -M1".into())]);
}

/// The rules of NFPA are read from the protective device: a relay without one in front of it is told all the same.
#[test]
fn an_overload_relay_without_a_protective_device_is_told() {
    let mut k = us();
    let f = k.sym("ol3", 100.0, 40.0, "-F1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((f, load), (m, u));
    }
    k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "25 - 40 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| p.power = "10 hp".into());
    assert!(found(&k).iter().any(|i| i.1.starts_with("-F1: not verified")), "{:?}", found(&k));
}

/// A motor protection switch alone: its setting counts, and it needs a listing of its own.
#[test]
fn a_motor_protection_switch_as_the_only_device() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (m, u));
    }
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "4 - 6 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = ("3 hp".into(), "460 V".into()));
    size_all(&mut k, "14 AWG");
    let listed = (Severity::Warning, "-Q1: not verified, a motor protection switch as the only device has to be listed as a combination motor controller (type E or F)".to_string());
    assert_eq!(found(&k), std::slice::from_ref(&listed));
    set_current(&mut k, "-Q1", "25 - 40 A");
    let all = found(&k);
    assert!(all.contains(&listed) && all.iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-Q1: set to 25 A or more")), "{all:?}");
}

/// A heater of 40 A on 14 AWG: too thin whatever protects it.
#[test]
fn a_wire_carries_at_least_each_load_beyond_it() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let e = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((f, "2"), (e, "1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "40 A".into());
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    // 125 % of a heater: 50 A.
    assert!(all.len() == 1 && all[0].0 == Severity::Error && all[0].1.starts_with("Cross-section 14 AWG carries 15 A, -E1 behind -F1 needs 50 A"), "{all:?}");
    assert_eq!(size_wires(&mut k.prj), 1);
    assert_eq!(k.prj.pages[0].wires[0].cross_section, "6 AWG");
    assert_eq!(found(&k), []);
}

/// 16 AWG for a heater of 6 A behind 10 A: the device has to be made for the size, or a fuse of a
/// fast class.
#[test]
fn power_conductors_below_14_awg_have_conditions() {
    for tables in ["nfpa79-2024", "nfpa70-2026"] {
        let mut k = us();
        k.prj.electrical.conditions.nfpa.tables = tables.into();
        let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
        let e = k.sym("heater", 100.0, 80.0, "-E1", "");
        k.wire((f, "2"), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "10 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "6 A".into());
        size_all(&mut k, "16 AWG");
        let all = found(&k);
        assert!(all.len() == 1 && all[0].1.contains("has to be marked for that size or be a fuse of class CC, J, CF or T"), "{tables}: {all:?}");
        set_tech(&mut k, "-F1", "Marked for: 18 AWG, 16 AWG");
        assert_eq!(found(&k), [], "{tables}");
        set_current(&mut k, "-E1", "9 A");
        assert!(found(&k).iter().any(|i| i.0 == Severity::Error), "{tables}: 9 A");
        set_current(&mut k, "-E1", "6 A");
        set_current(&mut k, "-F1", "15 A");
        assert!(found(&k)[0].1.contains("in front of conductors below 14 AWG"), "{tables}");
    }
}

/// The branches of a feeder carry their own motor: 14 AWG to 3 hp behind 45 A is no error, and
/// enlarging the wires leaves it alone.
#[test]
fn a_branch_of_a_feeder_is_not_charged_with_all_motors() {
    let mut k = feeder(3);
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Project, "project.motors_together", "yes").unwrap();
    size_all(&mut k, "10 AWG");
    for (tag, line) in [("-Q3", true), ("-Q3", false), ("-F3", false)] {
        size_at(&mut k, tag, line, "14 AWG");
    }
    assert_eq!(but_taps(&k), []);
    assert_eq!(size_wires(&mut k.prj), 0);
    // A coil beside a motor is not charged with it: 18 AWG is a matter of the control circuit.
    let mut k = us();
    let q = branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    let c = k.sym("coil", 200.0, 60.0, "-K9", "");
    size_all(&mut k, "12 AWG");
    let w = k.wire((q, "2"), (c, "A1"));
    k.prj.pages[0].wires.iter_mut().filter(|x| x.id == w).for_each(|x| x.cross_section = "18 AWG".into());
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("tapped control circuit"), "{all:?}");
}

/// A main breaker of 100 A with taps to two breakers of 20 A: no error of the main; a trunk that is
/// too thin is one.
#[test]
fn a_main_is_judged_by_its_trunk() {
    let mut k = us();
    let q = k.sym("cb1", 100.0, 20.0, "-Q0", "");
    let x = k.sym("term", 100.0, 50.0, "-X1", "1");
    let trunk = k.wire((q, "2"), (x, &k_pin(&k, x, 0)));
    for (n, at) in [(1, 60.0), (2, 160.0)] {
        let f = k.sym("cb1", at, 90.0 + n as f32, &format!("-F{n}"), "");
        let e = k.sym("heater", at, 130.0, &format!("-E{n}"), "");
        k.wire((x, &k_pin(&k, x, 1)), (f, "1"));
        k.wire((f, "2"), (e, "1"));
        k.part(&format!("-F{n}"), FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
        k.part(&format!("-E{n}"), FnKind::Heater, "1 2", |p| p.current = "12 A".into());
    }
    k.part("-Q0", FnKind::Breaker1, "1 2", |p| p.current = "100 A".into());
    size_all(&mut k, "12 AWG");
    let set = |k: &mut Kit, size: &str| k.prj.pages[0].wires.iter_mut().filter(|w| w.id == trunk).for_each(|w| w.cross_section = size.into());
    // 1 AWG: 110 A at 60 °C.
    set(&mut k, "1 AWG");
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("than its 100 A branch off to protective devices or motors, the thinnest 12 AWG"), "{all:?}");
    set(&mut k, "6 AWG");
    let all = found(&k);
    assert!(all.iter().any(|i| i.0 == Severity::Error && i.1.starts_with("Cross-section 6 AWG carries 55 A, less than the 100 A of -Q0")), "{all:?}");
}

fn k_pin(k: &Kit, id: u64, i: usize) -> String {
    k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins[i].clone()
}

/// NFPA 70, 430.53(A): motors up to 1 hp and 6 A may share 15 A. For a single one it is no error.
#[test]
fn small_motors_may_share_a_device() {
    let mut k = group("15 A", &[("1/2 hp", "0.8 - 1.2 A"), ("1/2 hp", "0.8 - 1.2 A")]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    size_all(&mut k, "14 AWG");
    assert_eq!(found(&k), []);
    let mut k = group("15 A", &[("1/2 hp", "0.8 - 1.2 A")]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    size_all(&mut k, "14 AWG");
    assert!(found(&k).iter().all(|i| i.0 == Severity::Warning), "{:?}", found(&k));
}

/// A drive with 28 A input on 10 AWG behind 30 A.
#[test]
fn a_drive_that_looks_right_is_not_verified() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 20.0, "-F1", "");
    let t = k.sym("vfd", 100.0, 80.0, "-T1", "");
    k.wire((f, "2"), (t, &k_pin(&k, t, 0)));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "30 A".into());
    k.part("-T1", FnKind::FrequencyConverter, &k_pin(&k, t, 0), |p| p.current = "28 A".into());
    size_all(&mut k, "10 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-T1: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)".into())]);
}

/// A cable of 24 cores and a protective one is not one of three conductors: 24 cores × 0.45.
#[test]
fn the_cores_of_a_cable_count() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 20.0, "-F1", "");
    let p = k.sym("lamp", 100.0, 80.0, "-P1", "");
    k.core((f, "2"), (p, "X1"), "-W1", "1");
    let cores = (1..=24).map(|i| i.to_string()).chain(["GNYE".to_string()]).collect::<Vec<_>>().join(" ");
    k.cable("-W1", &cores, "14 AWG", 10.0);
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    k.part("-P1", FnKind::Signal, "X1 X2", |p| (p.current, p.voltage) = ("0.02 A".into(), "120 V".into()));
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    assert!(all.len() == 1 && all[0].1.contains("number of current-carrying conductors together missing"), "{all:?}");
    k.prj.electrical.conditions.nfpa.conductors = Some(3);
    assert_eq!(found(&k), []);
}

/// 200 heaters along one wire: the loads beyond each piece in one pass of the net.
#[test]
fn many_branches_are_sized_fast() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
    let start = point(&k, f, "2");
    let y = start.y + 6.0;
    draw(&mut k, start, p(start.x, y));
    for i in 0..200 {
        let x = 120.0 + 12.0 * i as f32;
        let e = k.sym("heater", x, 90.0, &format!("-E{i}"), "");
        k.part(&format!("-E{i}"), FnKind::Heater, "1 2", |p| p.current = "2 A".into());
        let to = point(&k, e, "1");
        draw(&mut k, p(if i == 0 { start.x } else { to.x - 12.0 }, y), p(to.x, y));
        draw(&mut k, p(to.x, y), to);
    }
    size_all(&mut k, "12 AWG");
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let start = std::time::Instant::now();
    let found = openecraft_core::sizing::wires(&k.prj, &nl, &open);
    let time = start.elapsed();
    assert_eq!(found.thin.iter().map(|o| o.wires.len()).sum::<usize>(), 401);
    assert!(time < openecraft_base::timing::limit(std::time::Duration::from_secs(2)), "{time:?}");
}

/// The motor -M`n` of `hp` with its relay -F`n` at `x`, returns the relay.
fn motor(k: &mut Kit, n: usize, x: f32, y: f32, hp: &str) -> u64 {
    let f = k.sym("ol3", x, y, &format!("-F{n}"), "");
    let m = k.sym("motor3", x, y + 40.0, &format!("-M{n}"), "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((f, load), (m, u));
    }
    k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "1 - 25 A".into());
    k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage) = (hp.into(), "460 V".into()));
    f
}

fn poles(k: &mut Kit, a: u64, a_side: bool, b: u64) {
    for (line, load) in POLES {
        k.wire((a, if a_side { load } else { line }), (b, line));
    }
}

/// -Q1 -> -K1 -> -K2 -> -F1 -> -M1, and -M2 before -K2. A bypass -K3 past both contactors must not
/// make the load of the long way disappear.
#[test]
fn a_bypass_never_hides_a_load() {
    let build = |bypass: bool, breaker: &str, size: &str| {
        let mut k = us();
        let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
        let (k1, k2) = (k.sym("main3", 100.0, 60.0, "-K1", ""), k.sym("main3", 100.0, 100.0, "-K2", ""));
        k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
        let (f1, f2) = (motor(&mut k, 1, 100.0, 150.0, "10 hp"), motor(&mut k, 2, 300.0, 101.0, "1 hp"));
        poles(&mut k, q, true, k1);
        poles(&mut k, k1, true, k2);
        poles(&mut k, k1, true, f2);
        poles(&mut k, k2, true, f1);
        if bypass {
            let k3 = k.sym("main3", 200.0, 63.0, "-K3", "");
            poles(&mut k, q, true, k3);
            poles(&mut k, k3, true, f1);
        }
        size_all(&mut k, size);
        found(&k)
    };
    // 1.25 × 14 + 2.1 = 19.6 A on 14 AWG, 15 A.
    assert!(build(false, "30 A", "14 AWG").iter().any(|i| i.0 == Severity::Error));
    let with = build(true, "30 A", "14 AWG");
    assert!(with.iter().any(|i| i.1.contains("feed is not known") || i.0 == Severity::Error), "{with:?}");
    assert!(build(true, "35 A", "10 AWG").iter().all(|i| i.0 == Severity::Warning));
}

/// Two motors behind one contactor always run together, whatever is stated.
#[test]
fn motors_nothing_separates_run_together() {
    use openecraft_core::properties::{set, Object};
    let mut k = us();
    let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
    let k1 = k.sym("main3", 100.0, 60.0, "-K1", "");
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "20 A".into());
    let (f1, f2) = (motor(&mut k, 1, 100.0, 110.0, "5 hp"), motor(&mut k, 2, 300.0, 111.0, "5 hp"));
    poles(&mut k, q, true, k1);
    poles(&mut k, k1, true, f1);
    poles(&mut k, k1, true, f2);
    size_all(&mut k, "14 AWG");
    let before = found(&k);
    assert!(!before.is_empty());
    // For the project "no" says nothing.
    set(&mut k.prj, &Object::Project, "project.motors_together", "no").unwrap();
    assert_eq!((found(&k), rests(&k).len()), (before, 0));
    set(&mut k.prj, &Object::Device("-Q1".into()), "device.motors_together", "no").unwrap();
    let after = found(&k);
    assert!(after.iter().any(|i| i.1.contains("no contactor or switch separates them")) && after.iter().any(|i| i.0 == Severity::Error && i.1.contains("needs 17.1 A")), "{after:?}");
}

/// A limit in the part data never settles a motor circuit.
#[test]
fn an_output_limit_does_not_change_the_rules_for_motors() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "3 hp", "250 A");
    size_all(&mut k, "14 AWG");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error));
    for data in ["Current limit: 10 A", "Trip type: electronic\nCurrent limit: 10 A"] {
        set_tech(&mut k, "-Q1", data);
        assert!(found(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-Q1: 250 A is above")), "{data}: {:?}", found(&k));
    }
}

/// A setting outside the range of the relay is no setting.
#[test]
fn the_setting_lies_in_the_range_of_the_relay() {
    use openecraft_core::properties::{set, Object};
    let mut k = group("15 A", &[("3 hp", "25 - 40 A")]);
    size_all(&mut k, "14 AWG");
    set(&mut k.prj, &Object::Device("-F1".into()), "device.current_setting", "5").unwrap();
    assert_eq!(found(&k), [(Severity::Error, "-F1: current setting 5 A is outside the setting range 25 to 40 A of its part".into())]);
    // 130 to 140 % is only for a motor that does not start: 6.5 A of 4.8 A.
    let mut k = group("15 A", &[("3 hp", "6.5 - 9 A")]);
    size_all(&mut k, "14 AWG");
    assert!(matches!(&found(&k)[..], [(Severity::Warning, t)] if t.contains("only if -M1 does not start otherwise")), "{:?}", found(&k));
}

/// Two breakers on one net, and one fed from its load side: what the wires feed is not known.
#[test]
fn another_feed_is_never_no_load() {
    let mut k = us();
    let (f1, f2) = (k.sym("cb1", 100.0, 40.0, "-F1", ""), k.sym("cb1", 160.0, 40.0, "-F2", ""));
    let e = k.sym("heater", 100.0, 90.0, "-E1", "");
    k.wire((f1, "2"), (e, "1"));
    k.wire((f2, "2"), (e, "1"));
    for f in ["-F1", "-F2"] {
        k.part(f, FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    }
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    assert!(["-F1", "-F2"].iter().all(|f| all.iter().any(|i| i.1.starts_with(&format!("{f}: not verified, what wires 14 AWG behind it feed is not known")))), "{all:?}");
}

/// A supply with its load straight on the output.
#[test]
fn the_output_of_a_supply_needs_a_protective_device() {
    let mut k = us();
    let t = k.sym("psu", 100.0, 40.0, "-T1", "");
    let p = k.sym("lamp", 100.0, 100.0, "-P1", "");
    k.wire((t, "L+"), (p, "X1"));
    size_all(&mut k, "22 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-T1: not verified, wires on its output without a protective device are not checked".into())]);
}

/// Motors on 16 AWG: up to 5.5 A a relay of class 20 at most, above it class 10; class 30 or none stated
/// is never enough.
#[test]
fn small_motor_conductors_need_a_fast_relay() {
    for tables in ["nfpa79-2024", "nfpa70-2026"] {
        for (hp, class, needed) in [("3 hp", "20", None), ("3 hp", "10A", None), ("3 hp", "30", Some(20)), ("3 hp", "", Some(20)), ("5 hp", "10", None), ("5 hp", "20", Some(10))] {
            let mut k = group("10 A", &[(hp, "4 - 8 A")]);
            k.prj.electrical.conditions.nfpa.tables = tables.into();
            set_tech(&mut k, "-Q1", "Marked for: 16 AWG");
            set_tech(&mut k, "-F1", &if class.is_empty() { String::new() } else { format!("Trip class: {class}") });
            size_all(&mut k, "16 AWG");
            let about: Vec<String> = found(&k).into_iter().map(|i| i.1).filter(|m| m.contains("overload relay of class")).collect();
            match needed {
                None => assert!(about.is_empty(), "{tables} {hp} {class}: {about:?}"),
                Some(n) => assert!(about.len() == 1 && about[0].contains(&format!("of class {n} at most")), "{tables} {hp} {class}: {about:?}"),
            }
        }
    }
}
