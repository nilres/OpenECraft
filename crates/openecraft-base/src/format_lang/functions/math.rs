//! Mathematics, logic, comparison and lookup. Every transcendental function is `libm`,
//! never the platform's, so that a result has the same bits natively, in the browser and
//! on the server. Angles are radians; a quantity of the angle group (`90 deg`) is read in
//! its SI unit, the radian.

use super::{cheap, dear, free, function, scan, whole, Function};
use crate::format_lang::eval::{close, equals, finite, map_number, mixed, order};
use crate::format_lang::value::Value;
use crate::units::UnitGroup;
use openecraft_i18n::tr_fmt;
use std::cmp::Ordering;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("trunc", 1, Some(1), cheap, |a| map_number(&a[0], libm::trunc)),
    function("round_even", 1, Some(2), cheap, round_even),
    function("round_to", 2, Some(2), cheap, round_to),
    function("clamp", 3, Some(3), cheap, clamp),
    function("gcd", 2, None, cheap, gcd),
    function("lcm", 2, None, cheap, lcm),
    function("exp", 1, Some(1), dear, |a| real(libm::exp, &a[0])),
    function("ln", 1, Some(1), dear, |a| real(libm::log, &a[0])),
    function("log", 1, Some(2), dear, log),
    function("sin", 1, Some(1), dear, |a| Ok(Value::Num(finite(libm::sin(angle(&a[0])?))?))),
    function("cos", 1, Some(1), dear, |a| Ok(Value::Num(finite(libm::cos(angle(&a[0])?))?))),
    function("tan", 1, Some(1), dear, |a| Ok(Value::Num(finite(libm::tan(angle(&a[0])?))?))),
    function("asin", 1, Some(1), dear, |a| real(libm::asin, &a[0])),
    function("acos", 1, Some(1), dear, |a| real(libm::acos, &a[0])),
    function("atan", 1, Some(1), dear, |a| real(libm::atan, &a[0])),
    function("atan2", 2, Some(2), dear, |a| Ok(Value::Num(finite(libm::atan2(a[0].num()?, a[1].num()?))?))),
    function("deg", 1, Some(1), cheap, |a| Ok(Value::Num(finite(angle(&a[0])? * (180.0 / std::f64::consts::PI))?))),
    function("rad", 1, Some(1), cheap, rad),
    function("near", 3, Some(3), cheap, near),
    function("near_percent", 3, Some(3), cheap, near_percent),
    function("nand", 2, None, free, |a| Ok(Value::Bool(!a.iter().all(Value::truth)))),
    function("nor", 2, None, free, |a| Ok(Value::Bool(!a.iter().any(Value::truth)))),
    function("xnor", 2, Some(2), free, |a| Ok(Value::Bool(a[0].truth() == a[1].truth()))),
    function("implies", 2, Some(2), free, |a| Ok(Value::Bool(!a[0].truth() || a[1].truth()))),
    function("lookup", 2, Some(3), scan, lookup),
    function("error", 1, Some(1), cheap, raise),
];

fn real(f: fn(f64) -> f64, v: &Value) -> Result<Value, String> {
    Ok(Value::Num(finite(f(v.num()?))?))
}

/// An angle in radians: a number, or a quantity of angle.
fn angle(v: &Value) -> Result<f64, String> {
    match v {
        Value::Quantity { si, group: UnitGroup::Angle, .. } => Ok(*si),
        Value::Quantity { .. } => Err(tr_fmt!("{} is not an angle", v.text())),
        other => other.num(),
    }
}

/// `rad(degrees)`: radians of a number of degrees; an angle is already one.
fn rad(a: &[Value]) -> Result<Value, String> {
    match &a[0] {
        Value::Quantity { .. } => Ok(Value::Num(angle(&a[0])?)),
        other => Ok(Value::Num(finite(other.num()? * (std::f64::consts::PI / 180.0))?)),
    }
}

/// `log(x)` to the base 10, `log(x, base)` to another base.
fn log(a: &[Value]) -> Result<Value, String> {
    let x = a[0].num()?;
    let base = if a.len() == 2 { a[1].num()? } else { 10.0 };
    let r = if base == 10.0 {
        libm::log10(x)
    } else if base == 2.0 {
        libm::log2(x)
    } else {
        libm::log(x) / libm::log(base)
    };
    Ok(Value::Num(finite(r)?))
}

/// `round_even(x, digits)`: ties go to the even digit (banker's rounding), in the unit of a quantity.
fn round_even(a: &[Value]) -> Result<Value, String> {
    let digits = if a.len() == 2 { a[1].num()? } else { 0.0 };
    let f = libm::pow(10.0, libm::trunc(digits));
    map_number(&a[0], |x| libm::rint(x * f) / f)
}

/// `round_to(x, step)`: the multiple of `step` nearest to `x` (ties away from zero), such as
/// `round_to(7.3, 0.5)` or `round_to(23 mm, 5 mm)`.
fn round_to(a: &[Value]) -> Result<Value, String> {
    let zero = || tr_fmt!("Division by zero in the formula");
    match (&a[0], &a[1]) {
        (Value::Quantity { si, group, unit }, Value::Quantity { si: s, group: g, .. }) if group == g && unit.offset == 0.0 => {
            if *s == 0.0 {
                return Err(zero());
            }
            Ok(Value::Quantity { si: finite(libm::round(si / s) * s)?, group: *group, unit })
        }
        (Value::Quantity { .. }, Value::Quantity { .. }) => Err(mixed(&a[0], &a[1])),
        (_, step) => {
            let s = step.num()?;
            if s == 0.0 {
                return Err(zero());
            }
            map_number(&a[0], |x| libm::round(x / s) * s)
        }
    }
}

/// `clamp(x, lowest, highest)`.
fn clamp(a: &[Value]) -> Result<Value, String> {
    if order(&a[1], &a[2])? == Ordering::Greater {
        return Err(tr_fmt!("The lower limit {} is above the upper limit {}", a[1].text(), a[2].text()));
    }
    let chosen = if order(&a[0], &a[1])? == Ordering::Less {
        &a[1]
    } else if order(&a[0], &a[2])? == Ordering::Greater {
        &a[2]
    } else {
        &a[0]
    };
    if matches!(chosen, Value::Quantity { .. } | Value::Date(_)) { Ok(chosen.clone()) } else { Ok(Value::Num(chosen.num()?)) }
}

fn greatest_divisor(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `gcd(a, b, …)`: the greatest common divisor of whole numbers.
fn gcd(a: &[Value]) -> Result<Value, String> {
    let mut g = 0u64;
    for v in a {
        g = greatest_divisor(g, whole(v)?.unsigned_abs());
    }
    Ok(Value::Num(g as f64))
}

/// `lcm(a, b, …)`: the least common multiple of whole numbers (0 when one is 0).
fn lcm(a: &[Value]) -> Result<Value, String> {
    let mut m = 1u64;
    for v in a {
        let n = whole(v)?.unsigned_abs();
        if n == 0 {
            return Ok(Value::Num(0.0));
        }
        m = (m / greatest_divisor(m, n)).checked_mul(n).filter(|m| *m < (1 << 53)).ok_or_else(|| tr_fmt!("The calculation has no finite result"))?;
    }
    Ok(Value::Num(m as f64))
}

/// The difference allowed between two values of one kind, as a number of the unit of the first.
fn numbers(a: &Value, b: &Value, tolerance: &Value) -> Result<(f64, f64, f64), String> {
    match (a, b, tolerance) {
        (Value::Quantity { si: x, group, .. }, Value::Quantity { si: y, group: h, .. }, Value::Quantity { si: t, group: k, unit: tu })
            if group == h && group == k =>
        {
            // A temperature in a unit with an offset: its tolerance is a difference.
            let delta = if tu.offset != 0.0 { tu.from_si(*t) * tu.factor } else { *t };
            Ok((*x, *y, delta))
        }
        (Value::Quantity { .. }, _, _) | (_, Value::Quantity { .. }, _) | (_, _, Value::Quantity { .. }) => Err(mixed(a, b)),
        _ => Ok((a.num()?, b.num()?, tolerance.num()?)),
    }
}

/// `near(a, b, tolerance)`: whether two values differ by no more than a tolerance of their kind.
fn near(a: &[Value]) -> Result<Value, String> {
    let (x, y, t) = numbers(&a[0], &a[1], &a[2])?;
    if t < 0.0 {
        return Err(tr_fmt!("{} must not be negative", a[2].text()));
    }
    Ok(Value::Bool(close(x, y) || (x - y).abs() <= t))
}

/// `near_percent(a, b, percent)`: whether `a` is within a percentage of `b`.
fn near_percent(a: &[Value]) -> Result<Value, String> {
    let percent = a[2].num()?;
    if percent < 0.0 {
        return Err(tr_fmt!("{} must not be negative", a[2].text()));
    }
    let (x, y) = match (&a[0], &a[1]) {
        (Value::Quantity { si: x, group, unit }, Value::Quantity { si: y, group: h, .. }) if group == h => (unit.from_si(*x), unit.from_si(*y)),
        (Value::Quantity { .. }, _) | (_, Value::Quantity { .. }) => return Err(mixed(&a[0], &a[1])),
        _ => (a[0].num()?, a[1].num()?),
    };
    Ok(Value::Bool(close(x, y) || (x - y).abs() <= y.abs() * percent / 100.0))
}

/// `error(text)`: ends the evaluation with an error value that carries the text (the user's own, so not translated;
/// an empty one gets a message of its own); `on_error` catches it.
fn raise(a: &[Value]) -> Result<Value, String> {
    match a[0].text() {
        t if t.trim().is_empty() => Err(tr_fmt!("The format ended with an error")),
        t => Err(t),
    }
}

/// `lookup(table, key)` or `lookup(table, key, otherwise)`: the value paired with the first
/// key of the table equal to `key`. A table is a list of pairs, `[[1, "a"], [2, "b"]]`.
fn lookup(a: &[Value]) -> Result<Value, String> {
    let Value::List(rows) = &a[0] else {
        return Err(tr_fmt!("The table must be a list of pairs"));
    };
    for row in rows {
        match row {
            Value::List(pair) if pair.len() == 2 => {
                if equals(&a[1], &pair[0]) {
                    return Ok(pair[1].clone());
                }
            }
            _ => return Err(tr_fmt!("The table must be a list of pairs")),
        }
    }
    match a.get(2) {
        Some(otherwise) => Ok(otherwise.clone()),
        None => Err(tr_fmt!("{} is not in the table", a[1].text())),
    }
}

#[cfg(test)]
mod tests;
