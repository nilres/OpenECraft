//! Units: a value that carries one (`10 A`, `2.5 mm²`) is calculated in SI and keeps the
//! unit it was written in for its text. `convert` changes the unit it is shown in,
//! `unit_of` and `value_of` take it apart. The units are those of `crate::units` (decision 4
//! of the plan), found by symbol or alias inside the group of the value.

use super::{cheap, function, Function};
use crate::format_lang::value::Value;
use openecraft_i18n::tr_fmt;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("convert", 2, Some(2), cheap, convert),
    function("unit_of", 1, Some(1), cheap, unit_of),
    function("value_of", 1, Some(1), cheap, value_of),
];

/// `convert(10 A, "mA")`: the same quantity in another unit of its group.
fn convert(a: &[Value]) -> Result<Value, String> {
    let Value::Quantity { si, group, .. } = &a[0] else {
        return Err(tr_fmt!("{} has no unit", a[0].text()));
    };
    let symbol = a[1].text();
    match group.unit(symbol.trim()) {
        Some(unit) => Ok(Value::Quantity { si: *si, group: *group, unit }),
        None => Err(tr_fmt!("{} is not a unit of {}", symbol, group.name())),
    }
}

/// `unit_of(10 mA)`: the symbol of the unit of a quantity, empty for a value without one.
fn unit_of(a: &[Value]) -> Result<Value, String> {
    Ok(match &a[0] {
        Value::Quantity { unit, .. } => Value::Text(unit.symbol.to_string()),
        _ => Value::Empty,
    })
}

/// `value_of(10 mA)`: the number of a quantity in its own unit (10), of a number the number.
fn value_of(a: &[Value]) -> Result<Value, String> {
    match &a[0] {
        Value::Quantity { si, unit, .. } => Ok(Value::Num(unit.from_si(*si))),
        other => Ok(Value::Num(other.num()?)),
    }
}

#[cfg(test)]
mod tests;
