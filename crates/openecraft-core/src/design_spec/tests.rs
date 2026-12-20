use super::*;

fn sample() -> DesignSpec {
    DesignSpec::from_json(SAMPLE).unwrap()
}

#[test]
fn the_sample_yields_a_supply_and_the_pages_of_each_load() {
    let prj = build(&sample()).unwrap();
    let functions: BTreeSet<&str> = prj.pages.iter().map(|p| p.function.as_str()).filter(|f| !f.is_empty()).collect();
    assert_eq!(functions, BTreeSet::from(["SUP", "M1", "M2", "M3"]));
    for tag in ["=SUP-F1", "=SUP-T1", "=M1-Q1", "=M1-K1", "=M2-K2", "=M3-K3"] {
        assert!(prj.devices.contains_key(tag), "{tag}");
    }
    let motors: BTreeSet<&str> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym.starts_with("motor3")).map(|s| s.tag.as_str()).collect();
    assert_eq!(motors, BTreeSet::from(["=M1-M1", "=M2-M1", "=M3-M1"]));
    // Only the supply page has the power supply and the potentials of the mains.
    assert_eq!(prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym == "psu").count(), 1);
    assert_eq!(prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym == "pot_l1").count(), 1);
    let names: BTreeSet<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names.len(), prj.pages.len(), "page names repeat");
}

#[test]
fn the_sample_passes_the_checks_of_core() {
    let prj = build(&sample()).unwrap();
    let an = crate::analysis::Analysis::build(&prj);
    let problems: Vec<String> = an.issues.iter().filter(|i| i.severity <= crate::issue::Severity::Warning).map(|i| format!("{:?}: {}", i.severity, i.message())).collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_parts_follow_the_power() {
    let prj = build(&sample()).unwrap();
    let part = |tag: &str| prj.devices[tag].parts.first().map(|p| p.number.clone()).unwrap_or_default();
    assert_eq!(part("=M1-Q1"), "GEN.MPS-4-6.3A");
    assert_eq!(part("=M2-Q1"), "GEN.MPS-2.5-4A");
    assert_eq!(part("=M3-Q1"), "GEN.MPS-20-25A");
}

#[test]
fn mistakes_are_named_and_nothing_is_built() {
    let mut s = sample();
    s.loads[1].tag = "m1".into();
    s.loads[2].power_kw = 90.0;
    s.loads.push(Load { tag: "SUP".into(), power_kw: 1.0, ..Default::default() });
    let e = build(&s).unwrap_err();
    assert!(e.contains("m1") && e.contains("90") && e.contains("SUP"), "{e}");
    assert!(build(&DesignSpec::default()).is_err());
    assert!(DesignSpec::from_json(r#"{ "loads": [{ "tag": "M1", "kw": 3 }] }"#).unwrap_err().contains("kw"));
}
