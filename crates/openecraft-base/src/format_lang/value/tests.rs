use super::*;

fn unit(symbol: &str) -> &'static Unit {
    UnitGroup::ALL.iter().find_map(|g| g.unit(symbol)).unwrap()
}

#[test]
fn texts_of_values() {
    assert_eq!(Value::Num(14.6).text(), "14.6");
    assert_eq!(Value::Num(-0.0).text(), "0");
    assert_eq!(Value::Num(1500.5).text(), "1500.5");
    assert_eq!(Value::Bool(true).text(), "true");
    assert_eq!(Value::Empty.text(), "");
    assert_eq!(Value::quantity(10.0, unit("mA")).text(), "10 mA");
    assert_eq!(Value::quantity(2.5, unit("mm²")).text(), "2.5 mm2");
    assert_eq!(Value::List(vec![Value::Num(1.0), Value::Text("a".into())]).text(), "1, a");
}

#[test]
fn quantities_are_stored_in_si() {
    let Value::Quantity { si, group, .. } = Value::quantity(1.5, unit("kW")) else { panic!() };
    assert_eq!((si, group), (1500.0, UnitGroup::Power));
}

#[test]
fn dates_come_from_civil_arithmetic() {
    assert_eq!(date_text(0), "1970-01-01");
    assert_eq!(date_text(days_from_civil(2026, 12, 2) as i32), "2026-12-02");
    assert_eq!(days_from_civil(2000, 2, 29), 11_016);
    assert_eq!(civil_from_days(-1), (1969, 12, 31));
    for d in [-800_000i64, -1, 0, 59, 60, 11_016, 2_932_896] {
        let (y, m, day) = civil_from_days(d);
        assert_eq!(days_from_civil(y, m, day), d);
    }
}

#[test]
fn numbers_of_values() {
    assert_eq!(Value::parse("7.5"), Value::Num(7.5));
    assert_eq!(Value::parse("yes"), Value::Text("yes".into()));
    assert_eq!(Value::Text("3".into()).num(), Ok(3.0));
    assert_eq!(Value::Bool(true).num(), Ok(1.0));
    assert!(Value::Text("x".into()).num().unwrap_err().contains("x is not a number"));
    assert!(Value::Empty.num().is_err());
}

#[test]
fn emptiness_and_truth() {
    assert!(Value::Empty.is_empty() && Value::Text(String::new()).is_empty());
    assert!(!Value::Num(0.0).is_empty() && !Value::Num(0.0).truth());
    assert!(Value::Text("a".into()).truth() && !Value::List(vec![]).truth());
}
