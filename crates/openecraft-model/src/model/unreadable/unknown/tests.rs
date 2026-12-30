use super::*;
use crate::model::Part;

/// The value is found again when the lists change, and is known once it is another one or its object is gone.
#[test]
fn a_value_is_unknown_until_it_is_entered() {
    let part = |number: &str| Part { number: number.into(), ..Default::default() };
    let mut prj = Project::default();
    prj.parts.extend([part("A"), part("B")]);
    let pair = |up: &str| crate::model::electrical::Coordination { upstream: up.into(), downstream: "Motor".into(), selectivity: 1.0, backup: 0.0 };
    prj.electrical.coordination.extend([pair("Main"), pair("Feeder"), pair("Last")]);
    let json = serde_json::to_value(&prj).unwrap();
    let value = |path: &str| UnknownValue { at: steps_to(&json, path), place: path.into(), ..Default::default() };
    prj.check_settings.unknown_values = vec![value("parts[1].mounting_data.power_loss"), value("electrical.supply.ik_min"), value("electrical.coordination[1].backup")];
    assert_eq!(prj.check_settings.unknown_values[0].at, ["parts", "number=B", "mounting_data", "power_loss"]);
    assert_eq!(unknown(&prj).count(), 3);
    prj.parts.remove(0);
    prj.parts.insert(0, part("C"));
    prj.parts[0].mounting_data.power_loss = 5.0;
    assert_eq!(unknown(&prj).count(), 3, "another part");
    prj.parts[1].mounting_data.power_loss = 5.0;
    prj.electrical.supply.ik_min = 900.0;
    assert_eq!(unknown(&prj).map(|v| v.place.as_str()).collect::<Vec<_>>(), ["electrical.coordination[1].backup"]);
    prj.electrical.coordination.remove(0);
    prj.electrical.coordination[1].backup = 5.0;
    assert_eq!(unknown(&prj).count(), 1, "found again at another place");
    prj.electrical.coordination[0].backup = 5.0;
    assert_eq!(unknown(&prj).count(), 0, "entered");
    prj.electrical.coordination[0].backup = 0.0;
    prj.electrical.coordination.clear();
    assert_eq!(unknown(&prj).count(), 0, "nothing needs it any more");
}

/// A part copied, renamed or saved under a new number keeps what is unknown of it.
#[test]
fn what_is_unknown_of_a_part_is_unknown_of_its_copy() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "A".into(), description: "Drive".into(), width: 90.0, ..Default::default() });
    prj.check_settings.unknown_values = vec![UnknownValue { at: ["parts", "number=A", "mounting_data", "power_loss"].map(String::from).into(), ..Default::default() }];
    let places = |prj: &Project| unknown(prj).map(|v| v.place.clone()).collect::<Vec<_>>();
    let copy = |number: &str| Part { number: number.into(), ..prj.parts[0].clone() };
    let (b, c) = (copy("B"), Part { width: 45.0, ..copy("C") });
    prj.parts.push(b);
    carry(&mut prj, "A", "B");
    carry(&mut prj, "A", "B");
    assert_eq!(places(&prj), ["", "parts.mounting_data.power_loss (B)"], "once");
    prj.parts.push(c);
    carry_to_copy(&mut prj, "C");
    assert_eq!(unknown(&prj).count(), 3, "a copy with another width");
    prj.parts.push(Part { number: "D".into(), description: "Terminal".into(), width: 5.0, ..Default::default() });
    carry_to_copy(&mut prj, "D");
    assert_eq!(unknown(&prj).count(), 3, "another part");
    // One of the same series, entered in full, is a copy by what it states and has a value of its own.
    let mut series = Part { number: "F".into(), ..prj.parts[0].clone() };
    series.mounting_data.power_loss = 12.0;
    prj.parts.push(series);
    carry_to_copy(&mut prj, "F");
    carry(&mut prj, "A", "F");
    assert_eq!((unknown(&prj).count(), prj.check_settings.unknown_values.len()), (3, 3), "entered in full");
    prj.parts[0].number = "E".into();
    carry(&mut prj, "A", "E");
    assert_eq!((unknown(&prj).count(), prj.check_settings.unknown_values.len()), (3, 3), "renamed");
    prj.parts[0].mounting_data.power_loss = 5.0;
    assert_eq!(places(&prj), ["parts.mounting_data.power_loss (B)", "parts.mounting_data.power_loss (C)"]);
}
