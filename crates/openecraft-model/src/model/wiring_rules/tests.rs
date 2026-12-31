use super::*;

#[test]
fn names_take_stars_and_commas() {
    for (list, name, fits) in [
        ("-X1", "-X1", true), ("-X1", "-X12", false), ("-X*", "-X12", true), ("-X1, -PE*", "-PE4", true), ("*", "", true),
        ("*24V*", "+24V_1", true), ("+*V*1", "+24V_1", true), ("+*V*1", "+24V_2", false), ("a*a", "a", false), ("", "-X1", false), (" , ", "", false),
    ] {
        assert_eq!(names(list, name), fits, "{list} / {name}");
    }
}

#[test]
fn the_first_rule_for_a_net_counts() {
    let pe = WiringRule { kind: Some(PotentialKind::Pe), shape: Shape::Star, ..Default::default() };
    let safe = WiringRule { potential: "S*".into(), shape: Shape::Drawn, ..Default::default() };
    let rules = WiringRules(vec![pe.clone(), safe.clone(), WiringRule::default()]);
    assert_eq!(rules.of("S1", PotentialKind::Pe), Some(&pe));
    assert_eq!(rules.of("S1", PotentialKind::Signal), Some(&safe));
    assert_eq!(rules.of("L1", PotentialKind::L), Some(&WiringRule::default()));
    assert_eq!(WiringRules::default().of("L1", PotentialKind::L), None);
    let text = serde_json::to_string(&rules).unwrap();
    assert_eq!(serde_json::from_str::<WiringRules>(&text).unwrap(), rules);
    assert_eq!(text, r#"[{"kind":"Pe","shape":"star"},{"potential":"S*","shape":"drawn"},{"shape":"chain"}]"#);
}
