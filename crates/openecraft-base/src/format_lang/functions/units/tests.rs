use super::*;
use crate::units::UnitGroup;

fn quantity(x: f64, group: UnitGroup, symbol: &str) -> Value {
    Value::quantity(x, group.unit(symbol).unwrap())
}

#[test]
fn converting_keeps_the_quantity_and_changes_its_unit() {
    let ampere = quantity(2.5, UnitGroup::Current, "A");
    let Value::Quantity { si, unit, .. } = convert(&[ampere, Value::Text("mA".into())]).unwrap() else { panic!() };
    assert_eq!((si, unit.symbol), (2.5, "mA"));
    // The unit is found by its alias and without the white space around it.
    let Value::Quantity { unit, .. } = convert(&[quantity(1.0, UnitGroup::Area, "m²"), Value::Text(" mm2 ".into())]).unwrap() else { panic!() };
    assert_eq!(unit.symbol, "mm2");
}

#[test]
fn a_temperature_is_converted_through_kelvin() {
    let out = convert(&[quantity(20.0, UnitGroup::Temperature, "degC"), Value::Text("K".into())]).unwrap();
    assert_eq!(value_of(&[out]).unwrap(), Value::Num(293.15));
    let fahrenheit = convert(&[quantity(100.0, UnitGroup::Temperature, "degC"), Value::Text("degF".into())]).unwrap();
    let Value::Num(f) = value_of(&[fahrenheit]).unwrap() else { panic!() };
    assert!((f - 212.0).abs() < 1e-9, "{f}");
}

#[test]
fn what_is_no_quantity_has_no_unit() {
    assert!(convert(&[Value::Num(1.0), Value::Text("A".into())]).is_err());
    assert!(convert(&[Value::Text("10 A".into()), Value::Text("mA".into())]).is_err());
    assert_eq!(unit_of(&[Value::Text("x".into())]).unwrap(), Value::Empty);
    assert_eq!(value_of(&[Value::Text("4.5".into())]).unwrap(), Value::Num(4.5));
    assert!(value_of(&[Value::Text("x".into())]).is_err());
}
