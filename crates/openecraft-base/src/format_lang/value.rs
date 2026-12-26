//! Values of the format language and their text.

use super::rich::Rich;
use crate::units::{Unit, UnitGroup};
use openecraft_i18n::tr_fmt;

/// What a format computes. A calculation runs in SI; a quantity keeps the unit it was
/// written or read in for its text.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    Bool(bool),
    Num(f64),
    Text(String),
    /// A text with parts in a look, with a link or in a column of their own.
    Rich(Rich),
    Quantity { si: f64, group: UnitGroup, unit: &'static Unit },
    /// Days since 1970-01-01 of the proleptic Gregorian calendar; never read from a clock.
    Date(i32),
    List(Vec<Value>),
    /// A failed calculation, with its translated message.
    Error(String),
}

impl Value {
    /// A value as given in a template or a stored text: a number if it reads as one.
    pub fn parse(text: &str) -> Value {
        match text.trim().parse::<f64>() {
            Ok(x) if x.is_finite() => Value::Num(x),
            _ => Value::Text(text.to_string()),
        }
    }

    /// A quantity of `value` in `unit`.
    pub fn quantity(value: f64, unit: &'static Unit) -> Value {
        Value::Quantity { si: unit.to_si(value), group: unit.group, unit }
    }

    /// The name of the kind of value, for tests and messages that are not shown to users.
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Empty => "empty",
            Value::Bool(_) => "bool",
            Value::Num(_) => "number",
            Value::Text(_) | Value::Rich(_) => "text",
            Value::Quantity { .. } => "quantity",
            Value::Date(_) => "date",
            Value::List(_) => "list",
            Value::Error(_) => "error",
        }
    }

    /// The text of a value as `&`, `text` and `join` use it: numbers without trailing
    /// zeros, a quantity with its unit, a date as `2026-12-02`, a list with `, `.
    pub fn text(&self) -> String {
        match self {
            Value::Empty => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(x) => number_text(*x),
            Value::Text(t) => t.clone(),
            Value::Rich(r) => r.text(),
            Value::Quantity { si, unit, .. } => format!("{} {}", number_text(unit.from_si(*si)), unit.symbol),
            Value::Date(d) => date_text(*d),
            Value::List(_) => {
                let mut out = String::new();
                self.write_list(&mut out);
                out
            }
            Value::Error(e) => e.clone(),
        }
    }

    /// The text of a list, appended to `out` (one buffer for lists in lists).
    fn write_list(&self, out: &mut String) {
        let Value::List(items) = self else { return };
        for (i, v) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            match v {
                Value::List(_) => v.write_list(out),
                other => out.push_str(&other.text()),
            }
        }
    }

    /// Whether a condition holds: not zero, not empty.
    pub fn truth(&self) -> bool {
        match self {
            Value::Empty | Value::Error(_) => false,
            Value::Bool(b) => *b,
            Value::Num(x) => *x != 0.0,
            Value::Text(t) => !t.is_empty(),
            Value::Rich(r) => !r.is_empty(),
            Value::Quantity { si, .. } => *si != 0.0,
            Value::Date(_) => true,
            Value::List(v) => !v.is_empty(),
        }
    }

    /// Nothing to show: empty, a text without characters, an empty list.
    pub fn is_empty(&self) -> bool {
        match self {
            Value::Empty => true,
            Value::Text(t) => t.is_empty(),
            Value::Rich(r) => r.is_empty(),
            Value::List(v) => v.is_empty(),
            _ => false,
        }
    }

    /// The number of a value that is calculated with: numbers, true and false, texts that
    /// read as numbers.
    pub fn num(&self) -> Result<f64, String> {
        match self {
            Value::Num(x) => Ok(*x),
            Value::Bool(b) => Ok(f64::from(u8::from(*b))),
            Value::Text(t) => match Value::parse(t) {
                Value::Num(x) => Ok(x),
                _ => Err(tr_fmt!("{} is not a number", t)),
            },
            Value::Rich(r) => Value::Text(r.text()).num(),
            Value::Empty => Err(tr_fmt!("{} is not a number", "empty")),
            other => Err(tr_fmt!("{} is not a number", other.text())),
        }
    }
}

/// Numbers without trailing zeros, at most six decimals.
pub fn number_text(x: f64) -> String {
    let s = format!("{:.6}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// `2026-12-02` from days since 1970-01-01 (civil calendar arithmetic, no clock).
pub fn date_text(days: i32) -> String {
    let (y, m, d) = civil_from_days(i64::from(days));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 of a calendar date.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date of days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests;
