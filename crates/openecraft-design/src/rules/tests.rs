use super::*;

#[test]
fn rule_sets_tighten_the_limits() {
    let mut prj = Project::default();
    assert_eq!(limits(&prj), Limits::default());
    prj.electrical.standards = vec!["iec60204-1".into(), "ul508a".into()];
    let l = limits(&prj);
    assert_eq!((l.voltage_drop, l.min_cross_section_power, l.min_cross_section_control), (5.0, 2.08, 0.82));
    assert!(!l.shield_analog_cables);
    prj.electrical.rule_sets.push(RuleSet {
        name: "Customer".into(),
        active: true,
        limits: LimitOverrides { voltage_drop: Some(3.0), load_reserve: Some(20.0), shield_analog_cables: Some(true), ..Default::default() },
        ..Default::default()
    });
    let l = limits(&prj);
    assert_eq!((l.voltage_drop, l.load_reserve, l.usable(), l.shield_analog_cables), (3.0, 20.0, 0.8, true));
    // Inactive rule sets do not count.
    prj.electrical.rule_sets[0].active = false;
    assert_eq!(limits(&prj).voltage_drop, 5.0);
    assert!(library().iter().all(|r| !r.id.is_empty() && !r.name.is_empty()));
}

#[test]
fn conditions() {
    let mut it = Item::default();
    it.set("color", "gnye");
    it.set("cross_section", "1.5 mm²");
    let holds = |field: &str, op: Op, value: &str| Condition::new(field, op, value).holds(&it);
    assert!(holds("color", Op::OneOf, "BK, GNYE"));
    assert!(!holds("color", Op::NoneOf, "BK, GNYE"));
    assert!(holds("color", Op::Equals, "GNYE") && holds("color", Op::StartsWith, "GN") && holds("color", Op::Contains, "ny"));
    assert!(holds("cross_section", Op::AtLeast, "1.5") && !holds("cross_section", Op::AtLeast, "2.5 mm²"));
    assert!(holds("cross_section", Op::AtMost, "2.5"));
    assert!(holds("missing", Op::Empty, "") && !holds("missing", Op::NotEmpty, ""));
    assert!(!holds("missing", Op::AtLeast, "1"));
}

#[test]
fn enclosures_are_items_with_their_size_and_grid() {
    use crate::model::panel::{Enclosure, EnclosureKind};
    let mut prj = Project::default();
    prj.grid.operator = "de-avacon".into();
    prj.layout.enclosures.push(Enclosure { name: "+F1".into(), width: 800.0, height: 1100.0, depth: 210.0, ..Default::default() });
    prj.layout.enclosures.push(Enclosure { name: "Kitchen".into(), kind: EnclosureKind::Room, ..Default::default() });
    let items = items(&prj, &[], Scope::Enclosure);
    assert_eq!(items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["+F1"]);
    let it = &items[0];
    assert_eq!([it.get("height"), it.get("meter_places"), it.get("apz"), it.get("mountings"), it.get("grid_operator")], ["1100", "0", "no", "", "de-avacon"]);
    let check = Check::new(Scope::Enclosure, &[], ("height", Op::AtLeast, "1400"), Level::Warning, "Tall enough");
    assert!(!check.require.holds(it));
}
