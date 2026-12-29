use super::*;
use crate::parts::FnKind;
use crate::testkit::Kit;

#[test]
fn levels_and_their_combination() {
    assert_eq!(Pl::parse("PL e"), Some(Pl::E));
    assert_eq!(Pl::parse("d"), Some(Pl::D));
    assert_eq!(Pl::parse("x"), None);
    assert_eq!((Pl::parse("EN ISO 13849-1 PL c"), Pl::parse("e (SIL 3)"), Pl::parse("PL e, Cat. 4")), (Some(Pl::C), Some(Pl::E), Some(Pl::E)));
    assert_eq!((Pl::parse("EN ISO 13849-1"), Pl::parse("d / e"), Pl::parse("depends")), (None, None, None));
    assert_eq!(Pl::of_pfh(2.5e-9), Some(Pl::E));
    assert_eq!(Pl::of_pfh(5e-7), Some(Pl::D));
    assert_eq!(Pl::of_pfh(2e-6), Some(Pl::C));
    assert_eq!(Pl::of_pfh(1e-3), None);
    assert_eq!([Pl::B, Pl::C, Pl::D, Pl::E].map(Pl::sil), [Some(1), Some(1), Some(2), Some(3)]);
    // Table 11: more than N subsystems of the lowest PL lower it by one.
    assert_eq!(combine(&[Pl::E, Pl::E, Pl::E]), Some(Pl::E));
    assert_eq!(combine(&[Pl::D, Pl::D, Pl::D, Pl::D]), Some(Pl::C));
    assert_eq!(combine(&[Pl::C, Pl::C, Pl::C]), Some(Pl::B));
    assert_eq!(combine(&[Pl::E, Pl::D]), Some(Pl::D));
    assert_eq!(combine(&[]), None);
    assert_eq!(parse_number("1 300 000"), Some(1.3e6));
    assert_eq!(parse_number("2.5E-9 1/h"), Some(2.5e-9));
    assert_eq!(parse_number("150 a"), Some(150.0));
}

#[test]
fn simplified_procedure() {
    assert_eq!(figure5(Category::B, 0, 2), Some(Pl::B));
    assert_eq!(figure5(Category::One, 0, 3), Some(Pl::C));
    assert_eq!(figure5(Category::Two, 1, 1), Some(Pl::A));
    assert_eq!(figure5(Category::Three, 2, 3), Some(Pl::D));
    assert_eq!(figure5(Category::Three, 1, 3), Some(Pl::D));
    assert_eq!(figure5(Category::Four, 3, 3), Some(Pl::E));
    assert_eq!(figure5(Category::Four, 3, 2), None);
    assert_eq!(band(95.0, [60.0, 90.0, 99.0]), 2);
    assert_eq!(band(2.0, [3.0, 10.0, 30.0]), 0);
}

fn texts(list: &[IssueText]) -> Vec<String> {
    list.iter().map(IssueText::text).collect()
}

/// Emergency stop -S1 → safety relay -A1 → contactors -K1, -K2.
fn machine() -> Kit {
    let mut k = Kit::new();
    k.sym("estop", 100.0, 40.0, "-S1", "");
    k.sym("coil", 140.0, 40.0, "-A1", "");
    k.sym("coil", 180.0, 40.0, "-K1", "");
    k.sym("coil", 220.0, 40.0, "-K2", "");
    k.part("-S1", FnKind::PushbuttonNc, "11 12", |p| p.tech_data = "B10d: 100000".into());
    k.part("-A1", FnKind::Coil, "A1 A2", |p| p.tech_data = "PL: e\nPFHd: 2.5E-9".into());
    for t in ["-K1", "-K2"] {
        k.part(t, FnKind::Coil, "A1 A2", |p| p.tech_data = "B10d: 1300000".into());
    }
    let sub = |name: &str, devices: &[&str], operations: f32| Subsystem {
        name: name.into(),
        devices: devices.iter().map(|d| (*d).into()).collect(),
        channel2: Vec::new(),
        identical: true,
        category: Some(Category::Three),
        dc: 90.0,
        operations,
        mttfd: 0.0,
        ccf: true,
    };
    k.prj.electrical.safety.push(SafetyFunction {
        name: "SF1 Emergency stop".into(),
        description: String::new(),
        required: Pl::D,
        subsystems: vec![sub("Input", &["-S1"], 1000.0), sub("Logic", &["-A1"], 0.0), sub("Output", &["-K1", "-K2"], 50000.0)],
    });
    k
}

#[test]
fn performance_level_of_a_safety_function() {
    let mut k = machine();
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    // Input: B10d 100000 at 1000 operations per year → MTTFd 1000 a, capped at 100.
    assert_eq!(e.subsystems[0].mttfd, Some(100.0));
    assert_eq!(e.subsystems[0].pl, Some(Pl::D));
    assert_eq!((e.subsystems[1].mttfd, e.subsystems[1].pl), (None, Some(Pl::E)));
    // Output: 2 × 1300000 / (0.1 × 50000) → 130 a.
    assert_eq!(e.subsystems[2].mttfd, Some(100.0));
    assert_eq!(e.achieved, Some(Pl::D));
    assert!(e.is_met() && problems(&k.prj).is_empty());

    // Many operations: the output channel drops to a medium MTTFd.
    k.prj.electrical.safety[0].subsystems[2].operations = 1_000_000.0;
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert!((e.subsystems[2].mttfd.unwrap() - 6.5).abs() < 0.01);
    assert_eq!(e.subsystems[2].pl, Some(Pl::C));
    assert_eq!(e.achieved, Some(Pl::C));
    // The contactors reach their T10d (1.3 years) long before the mission time.
    assert_eq!(texts(&e.subsystems[2].notes), ["Output: replace -K1 after 1.3 years (T10d)", "Output: replace -K2 after 1.3 years (T10d)"]);
    let (p, notes): (Vec<Issue>, Vec<Issue>) = problems(&k.prj).into_iter().partition(|i| i.severity != Severity::Info);
    assert_eq!(p.len(), 1);
    assert_eq!((p[0].severity, p[0].message().as_str()), (Severity::Error, "Safety function SF1 Emergency stop reaches PL c, PL d is required"));
    assert_eq!(notes.len(), 2);
}

#[test]
fn two_channels_and_the_diagnostic_coverage_of_the_devices() {
    assert!((symmetrise(100.0, 20.0) - 2.0 / 3.0 * (120.0 - 1.0 / 0.06)).abs() < 1e-3);
    assert!((symmetrise(50.0, 50.0) - 50.0).abs() < 1e-3);
    let mut k = machine();
    k.prj.parts[2].tech_data = "B10d: 1300000\nDC: 99".into();
    k.prj.parts[3].tech_data = "MTTFd: 20\nDC: 60".into();
    let output = &mut k.prj.electrical.safety[0].subsystems[2];
    output.devices = vec!["-K1".into()];
    output.channel2 = vec!["-K2".into()];
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    // Channel 1: 260 years capped at 100, channel 2: 20 years.
    assert!((e.subsystems[2].mttfd.unwrap() - symmetrise(100.0, 20.0)).abs() < 1e-3);
    assert_eq!(e.subsystems[2].dc, 90.0);
    // Without a DCavg of the subsystem: weighted by 1 / MTTFd (annex E).
    k.prj.electrical.safety[0].subsystems[2].dc = 0.0;
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    let dc = (99.0 / 260.0 + 60.0 / 20.0) / (1.0 / 260.0 + 1.0 / 20.0);
    assert!((e.subsystems[2].dc - dc).abs() < 0.01, "{}", e.subsystems[2].dc);
    assert_eq!(e.subsystems[2].pl, Some(Pl::D));
}

#[test]
fn the_pfhd_of_the_subsystems_add_up() {
    let mut k = machine();
    k.prj.parts[0].tech_data = "PFHd: 5E-8".into();
    k.prj.parts[2].tech_data = "PFHd: 6E-8".into();
    k.prj.parts[3].tech_data = "PFHd: 6E-8".into();
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    // Two devices of 6E-8 in series are no e any more.
    assert_eq!(e.subsystems.iter().map(|s| s.pl).collect::<Vec<_>>(), [Some(Pl::E), Some(Pl::E), Some(Pl::D)]);
    assert!((e.subsystems[2].pfh.unwrap() - 1.2e-7).abs() < 1e-12);
    // Table 11 would give e, the sum 1.725E-7 gives d.
    assert!((e.pfh.unwrap() - 1.725e-7).abs() < 1e-12);
    assert_eq!(e.achieved, Some(Pl::D));
    // A device without a PFHd leaves table 11.
    k.prj.parts[0].tech_data = "PL: e".into();
    // Table 11 would give e; the PFHd known add up to 1.225E-7 already.
    assert_eq!(evaluate(&k.prj, &k.prj.electrical.safety[0]).achieved, Some(Pl::D));
}

#[test]
fn missing_data_and_category_requirements() {
    let mut k = machine();
    let f = &mut k.prj.electrical.safety[0];
    f.subsystems[0].operations = 0.0;
    f.subsystems[2].ccf = false;
    f.subsystems[2].devices.push("-K9".into());
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!(e.achieved, None);
    assert_eq!(texts(&e.subsystems[0].missing), ["Input: operations per year needed for the B10d of -S1"]);
    assert_eq!(texts(&e.subsystems[2].missing), ["Device -K9 does not exist", "Output: category 3 needs measures against common cause failure"]);
    k.prj.electrical.safety[0].subsystems[2].devices.pop();
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!(texts(&e.subsystems[2].missing), ["Output: category 3 needs measures against common cause failure"]);
    let messages: Vec<String> = problems(&k.prj).into_iter().map(|i| i.message()).collect();
    assert!(messages.contains(&"Safety function SF1 Emergency stop not verified: Output: category 3 needs measures against common cause failure".to_string()));
    assert_eq!(pl_text(Some(Pl::D)), "d (SIL 2)");
    assert_eq!(pl_text(None), "not reached");
}

#[test]
fn a_decimal_comma_and_grouped_thousands_are_read() {
    // Read as 2.0 before: no longer a PFHd at all, and "2,5E-9 1/h" fell back to it.
    assert_eq!(parse_number("2,5E-9"), Some(2.5e-9));
    assert_eq!(parse_number("2,5E-9 1/h"), Some(2.5e-9));
    assert_eq!(parse_number("1.300.000"), Some(1.3e6));
    assert_eq!(parse_number("1,300,000 cycles"), Some(1.3e6));
    assert_eq!(parse_number("1.2.3"), None);
    let mut k = machine();
    k.prj.parts[1].tech_data = "PFHd: 2,5E-9".into();
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!((e.subsystems[1].pfh, e.subsystems[1].pl), (Some(2.5e-9), Some(Pl::E)));
}

#[test]
fn a_second_channel_nobody_named_is_not_verified() {
    let mut k = machine();
    k.prj.electrical.safety[0].subsystems[2].identical = false;
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!((e.achieved, e.verdict(), e.is_met()), (None, Verdict::NotVerified, false));
    assert_eq!((e.subsystems[2].pl, e.pl_text().as_str()), (None, "Not verified"));
    let p = problems(&k.prj);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].severity, Severity::Error);
    assert_eq!(p[0].message(), "Safety function SF1 Emergency stop not verified: Output: second channel missing: name its devices or state that it is identical (devices installed twice)");
    // A second channel of its own, or a category of one channel, needs no statement.
    let output = &mut k.prj.electrical.safety[0].subsystems[2];
    (output.devices, output.channel2) = (vec!["-K1".into()], vec!["-K2".into()]);
    assert!(evaluate(&k.prj, &k.prj.electrical.safety[0]).is_met());
    let output = &mut k.prj.electrical.safety[0].subsystems[2];
    (output.channel2, output.category) = (Vec::new(), Some(Category::Two));
    assert!(evaluate(&k.prj, &k.prj.electrical.safety[0]).subsystems[2].missing.is_empty());
}

#[test]
fn a_blank_subsystem_is_not_verified_and_names_what_is_missing() {
    let mut k = machine();
    let devices = k.prj.electrical.safety[0].subsystems[2].devices.clone();
    k.prj.electrical.safety[0].subsystems[2] = Subsystem { name: "Output".into(), devices, operations: 50000.0, ..Default::default() };
    let missing = |k: &Kit| texts(&evaluate(&k.prj, &k.prj.electrical.safety[0]).subsystems[2].missing);
    assert_eq!(missing(&k), ["Output: category missing"]);
    k.prj.electrical.safety[0].subsystems[2].category = Some(Category::Three);
    let expected = [
        "Output: second channel missing: name its devices or state that it is identical (devices installed twice)",
        "Output: diagnostic coverage (DC) missing",
        "Output: category 3 needs measures against common cause failure",
    ];
    assert_eq!(missing(&k), expected);
    assert!(problems(&k.prj).iter().filter(|i| i.message().contains("not verified")).all(|i| i.severity == Severity::Error));
    // A file from before the statement: read as blank, the category kept.
    let old: Subsystem = serde_json::from_str(r#"{"name":"Output","devices":["-K1"],"category":"Three","dc":90.0,"ccf":true}"#).unwrap();
    assert_eq!((old.category, old.identical), (Some(Category::Three), false));
}

#[test]
fn a_function_without_a_level_is_reported_though_no_subsystem_has_a_problem() {
    let mut k = machine();
    k.prj.parts[1].tech_data = "PL: a".into();
    let logic = k.prj.electrical.safety[0].subsystems[1].clone();
    k.prj.electrical.safety[0].subsystems = vec![logic; 4];
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert!(e.achieved.is_none() && e.subsystems.iter().all(|s| s.verdict() == Verdict::Pass));
    assert_eq!(e.verdict(), Verdict::Fail);
    let p = problems(&k.prj);
    assert_eq!(p.iter().map(|i| (i.severity, i.message())).collect::<Vec<_>>(), [(Severity::Error, "Safety function SF1 Emergency stop reaches no performance level, PL d is required".to_string())]);
}

#[test]
fn a_level_too_low_fails_whatever_else_is_missing() {
    let mut k = machine();
    k.prj.parts[1].tech_data = "PL: b".into();
    k.prj.electrical.safety[0].subsystems[0].category = None;
    assert_eq!(evaluate(&k.prj, &k.prj.electrical.safety[0]).verdict(), Verdict::Fail);
    assert!(problems(&k.prj).iter().any(|i| i.message() == "Safety function SF1 Emergency stop reaches PL b at most, PL d is required"));
}

#[test]
fn an_accepted_safety_finding_keeps_its_key_in_every_language() {
    let mut k = machine();
    k.prj.electrical.safety[0].subsystems[2].identical = false;
    let key = |lang| openecraft_i18n::with_lang(lang, || problems(&k.prj)[0].finding_key());
    assert_eq!(key(openecraft_i18n::Lang::En), key(openecraft_i18n::Lang::De));
}

#[test]
fn certified_devices_in_one_subsystem_count_as_those_of_several() {
    let mut k = machine();
    for p in &mut k.prj.parts {
        p.tech_data = "PL: d".into();
    }
    let f = &mut k.prj.electrical.safety[0];
    f.subsystems = vec![Subsystem { name: "All".into(), devices: ["-S1", "-A1", "-K1", "-K2"].map(Into::into).to_vec(), ..Default::default() }];
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!((e.subsystems[0].pl, e.achieved, e.verdict()), (Some(Pl::C), Some(Pl::C), Verdict::Fail));
    // Two and two in two subsystems are four as well.
    let f = &mut k.prj.electrical.safety[0];
    let mut second = f.subsystems[0].clone();
    f.subsystems[0].devices.truncate(2);
    second.devices.drain(..2);
    f.subsystems.push(second);
    let e = evaluate(&k.prj, &k.prj.electrical.safety[0]);
    assert_eq!((e.subsystems[0].pl, e.subsystems[1].pl, e.achieved), (Some(Pl::D), Some(Pl::D), Some(Pl::C)));
}

#[test]
fn a_second_channel_that_contradicts_the_subsystem_is_not_verified() {
    let mut k = machine();
    let output = &mut k.prj.electrical.safety[0].subsystems[2];
    (output.devices, output.channel2, output.identical) = (vec!["-K1".into()], vec!["-K2".into()], false);
    let missing = |k: &Kit| texts(&evaluate(&k.prj, &k.prj.electrical.safety[0]).subsystems[2].missing);
    assert!(missing(&k).is_empty());
    k.prj.electrical.safety[0].subsystems[2].category = Some(Category::One);
    assert_eq!(missing(&k), ["Output: category 1 has one channel, but a second channel is given"]);
    let output = &mut k.prj.electrical.safety[0].subsystems[2];
    (output.category, output.channel2) = (Some(Category::Three), vec!["-K1".into()]);
    assert_eq!(missing(&k), ["Output: -K1 is in both channels: a device installed twice is stated with Identical"]);
}

#[test]
fn values_with_an_unknown_unit_are_refused_and_a_coverage_of_99_is_high() {
    assert_eq!((quantity("150 a", YEARS), quantity("> 100 years", YEARS), quantity("50000 h", YEARS)), (Some(150.0), Some(100.0), None));
    assert_eq!((quantity("2,5E-9 1/h", PER_HOUR), quantity("2.5E-9", PER_HOUR), quantity("2.5E-9 FIT", PER_HOUR)), (Some(2.5e-9), Some(2.5e-9), None));
    assert_eq!((quantity("1 300 000 cycles", CYCLES), quantity("1.3 million", CYCLES), quantity("about 5", CYCLES)), (Some(1.3e6), None, None));
    assert_eq!((band(98.99999, [60.0, 90.0, 99.0]), band(98.9, [60.0, 90.0, 99.0])), (3, 2));
}

#[test]
fn category_3_reaches_d_and_says_that_a_calculated_pfhd_may_show_e() {
    let mut k = machine();
    k.prj.electrical.safety[0].required = Pl::E;
    assert_eq!(evaluate(&k.prj, &k.prj.electrical.safety[0]).verdict(), Verdict::Fail);
    let said = "Safety function SF1 Emergency stop reaches PL d by the simplified procedure, PL e is required; a PFHd calculated in detail (annex K, SISTEMA) may show e for Input, Output: enter it at the parts of the devices";
    assert_eq!(problems(&k.prj).iter().map(|i| i.message()).collect::<Vec<_>>(), [said]);
    // Entered, it counts.
    k.prj.parts[0].tech_data = "PFHd: 1E-8".into();
    k.prj.parts[2].tech_data = "PFHd: 1E-8".into();
    k.prj.parts[3].tech_data = "PFHd: 1E-8".into();
    assert_eq!(evaluate(&k.prj, &k.prj.electrical.safety[0]).verdict(), Verdict::Pass);
}
