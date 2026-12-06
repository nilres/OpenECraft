use super::*;
use crate::format_lang::find_function;

fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    let f = find_function(name).unwrap();
    assert!(args.len() >= f.least && f.most.is_none_or(|m| args.len() <= m), "{name}");
    (f.code)(args)
}

fn num(x: f64) -> Value {
    Value::Num(x)
}

#[test]
fn the_greatest_common_divisor_and_least_common_multiple_of_whole_numbers() {
    assert_eq!(call("gcd", &[num(84.0), num(36.0)]).unwrap(), num(12.0));
    assert_eq!(call("gcd", &[num(-84.0), num(36.0), num(60.0)]).unwrap(), num(12.0));
    assert_eq!(call("lcm", &[num(21.0), num(6.0)]).unwrap(), num(42.0));
    assert_eq!(call("lcm", &[num(-4.0), num(6.0)]).unwrap(), num(12.0));
    assert!(call("lcm", &[num(4.5), num(6.0)]).is_err());
    // Beyond what a number holds exactly.
    assert!(call("lcm", &[num(4_503_599_627_370_496.0), num(3.0)]).is_err());
}

#[test]
fn half_even_and_to_a_step() {
    for (x, places, want) in [(0.5, 0.0, 0.0), (1.5, 0.0, 2.0), (2.5, 0.0, 2.0), (-0.5, 0.0, 0.0), (0.125, 2.0, 0.12), (0.375, 2.0, 0.38)] {
        assert_eq!(call("round_even", &[num(x), num(places)]).unwrap(), num(want), "{x} {places}");
    }
    assert_eq!(call("round_to", &[num(2.26), num(0.25)]).unwrap(), num(2.25));
    assert_eq!(call("round_to", &[num(0.125), num(0.25)]).unwrap(), num(0.25));
}

#[test]
fn a_relative_tolerance_is_taken_of_the_second_value() {
    let near = |a: f64, b: f64, p: f64| call("near_percent", &[num(a), num(b), num(p)]).unwrap();
    assert_eq!(near(95.0, 100.0, 5.0), Value::Bool(true));
    assert_eq!(near(94.9, 100.0, 5.0), Value::Bool(false));
    assert_eq!(near(0.0, 0.0, 0.0), Value::Bool(true));
}

#[test]
fn a_tolerance_in_a_unit_with_an_offset_is_a_difference() {
    let celsius = UnitGroup::Temperature.unit("degC").unwrap();
    let q = |x: f64| Value::quantity(x, celsius);
    assert_eq!(call("near", &[q(20.0), q(21.0), q(2.0)]).unwrap(), Value::Bool(true));
    assert_eq!(call("near", &[q(20.0), q(23.0), q(2.0)]).unwrap(), Value::Bool(false));
}

#[test]
fn the_angle_of_a_degree_quantity_is_in_radians() {
    let deg = Value::quantity(180.0, UnitGroup::Angle.unit("deg").unwrap());
    let Value::Num(x) = call("sin", std::slice::from_ref(&deg)).unwrap() else { panic!() };
    assert!(x.abs() < 1e-15);
    assert_eq!(call("deg", &[deg]).unwrap(), num(180.0));
    assert!(call("cos", &[Value::quantity(1.0, UnitGroup::Current.unit("A").unwrap())]).is_err());
}

#[test]
fn a_lookup_compares_keys_as_values_do() {
    let pair = |k: Value, v: &str| Value::List(vec![k, Value::Text(v.into())]);
    let table = Value::List(vec![pair(Value::Text("1".into()), "a"), pair(num(2.0), "b")]);
    // A text and a number are equal when their text is.
    assert_eq!(call("lookup", &[table.clone(), num(1.0)]).unwrap(), Value::Text("a".into()));
    assert_eq!(call("lookup", &[table, Value::Text("2".into())]).unwrap(), Value::Text("b".into()));
    // A list of the wrong size is no pair.
    let bad = Value::List(vec![Value::List(vec![num(1.0)])]);
    assert!(call("lookup", &[bad, num(1.0)]).is_err());
    assert_eq!(call("lookup", &[Value::List(vec![]), num(1.0), num(9.0)]).unwrap(), num(9.0));
}
