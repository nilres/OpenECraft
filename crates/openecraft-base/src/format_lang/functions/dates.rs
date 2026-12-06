//! Dates: construction, parts, differences, adding days, months and years, and the text of
//! a date by a pattern. A date is a whole number of days of the proleptic Gregorian calendar
//! (`Value::Date`); there is no clock and no time zone, so the functions only know the dates
//! they are given (from the project and its revisions), and the results stay cached and the
//! same everywhere. The calendar arithmetic is `value::days_from_civil` and `civil_from_days`.

use super::{cheap, function, whole, Function};
use crate::format_lang::value::{civil_from_days, days_from_civil, Value};
use openecraft_i18n::tr_fmt;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("date", 1, Some(3), cheap, date),
    function("year", 1, Some(1), cheap, |a| part(&a[0], |y, _, _| y)),
    function("month", 1, Some(1), cheap, |a| part(&a[0], |_, m, _| m)),
    function("day", 1, Some(1), cheap, |a| part(&a[0], |_, _, d| d)),
    function("weekday", 1, Some(1), cheap, |a| Ok(Value::Num(weekday(as_date(&a[0])?) as f64))),
    function("day_of_year", 1, Some(1), cheap, |a| {
        let days = i64::from(as_date(&a[0])?);
        let (y, _, _) = civil_from_days(days);
        Ok(Value::Num((days - days_from_civil(y, 1, 1) + 1) as f64))
    }),
    function("days_between", 2, Some(2), cheap, |a| Ok(Value::Num(f64::from(as_date(&a[1])?) - f64::from(as_date(&a[0])?)))),
    function("add_days", 2, Some(2), cheap, |a| from_days(i64::from(as_date(&a[0])?) + whole(&a[1])?)),
    function("add_months", 2, Some(2), cheap, |a| add_months(as_date(&a[0])?, whole(&a[1])?)),
    function("add_years", 2, Some(2), cheap, |a| add_months(as_date(&a[0])?, whole(&a[1])?.saturating_mul(12))),
];

/// The first and the last year a date may have.
const YEARS: std::ops::RangeInclusive<i64> = 1..=9999;

fn not_a_date(v: &Value) -> String {
    tr_fmt!("{} is not a date", v.text())
}

/// The days of a date value, or of a text `2026-12-02` (a time after `T` or a space is ignored).
pub(super) fn as_date(v: &Value) -> Result<i32, String> {
    match v {
        Value::Date(d) => Ok(*d),
        Value::Text(t) => parse(t).ok_or_else(|| not_a_date(v)),
        other => Err(not_a_date(other)),
    }
}

fn parse(text: &str) -> Option<i32> {
    let day = text.trim().split(['T', ' ']).next()?;
    let mut parts = day.splitn(3, '-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if y.len() != 4 || m.len() != 2 || d.len() != 2 || !(y.bytes().chain(m.bytes()).chain(d.bytes())).all(|b| b.is_ascii_digit()) {
        return None;
    }
    civil(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days of a calendar date, if there is such a date.
fn civil(y: i64, m: i64, d: i64) -> Option<i32> {
    if !YEARS.contains(&y) || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
        return None;
    }
    i32::try_from(days_from_civil(y, m, d)).ok()
}

fn from_days(days: i64) -> Result<Value, String> {
    let (y, ..) = civil_from_days(days);
    if !YEARS.contains(&y) {
        return Err(tr_fmt!("The date is outside the years 1 to 9999"));
    }
    Ok(Value::Date(days as i32))
}

/// `date("2026-12-02")`, `date(2026, 12, 2)` or a date given: the date value.
fn date(a: &[Value]) -> Result<Value, String> {
    match a {
        [one] if one.is_empty() => Ok(Value::Empty),
        [one] => Ok(Value::Date(as_date(one)?)),
        [y, m, d] => {
            let (y, m, d) = (whole(y)?, whole(m)?, whole(d)?);
            civil(y, m, d).map(Value::Date).ok_or_else(|| tr_fmt!("{} is not a date", format!("{y}-{m}-{d}")))
        }
        _ => Err(tr_fmt!("Wrong number of values for {}", "date")),
    }
}

fn part(v: &Value, pick: fn(i64, i64, i64) -> i64) -> Result<Value, String> {
    let (y, m, d) = civil_from_days(i64::from(as_date(v)?));
    Ok(Value::Num(pick(y, m, d) as f64))
}

/// 1 for Monday to 7 for Sunday (the first day of the epoch was a Thursday).
fn weekday(days: i32) -> i64 {
    (i64::from(days) + 3).rem_euclid(7) + 1
}

/// Adds months to a date; a day that the new month lacks becomes its last (31 January and
/// one month is the 28th or 29th of February).
fn add_months(days: i32, months: i64) -> Result<Value, String> {
    let (y, m, d) = civil_from_days(i64::from(days));
    let total = y.saturating_mul(12).saturating_add(m - 1).saturating_add(months);
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    match civil(y, m, d.min(days_in_month(y, m))) {
        Some(days) => Ok(Value::Date(days)),
        None => Err(tr_fmt!("The date is outside the years 1 to 9999")),
    }
}

/// The text of a date by a pattern: `yyyy` (`yy`, `y`) the year, `MM` (`M`) the month, `dd`
/// (`d`) the day, `DDD` the day of the year, `E` the weekday as 1 (Monday) to 7; `'…'` is
/// text as it stands (`''` an apostrophe), any other sign stands for itself. Month and day
/// names are text of a language, not of a format: use `lang` or `replace` for those.
pub(in crate::format_lang) fn format_date(days: i32, pattern: &str) -> Result<String, String> {
    let (y, m, d) = civil_from_days(i64::from(days));
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let run = chars[at..].iter().take_while(|x| **x == c).count();
        match c {
            'y' => match run {
                1 => out.push_str(&y.to_string()),
                2 => out.push_str(&format!("{:02}", y.rem_euclid(100))),
                _ => out.push_str(&format!("{y:04}")),
            },
            'M' if run <= 2 => out.push_str(&format!("{m:0w$}", w = run)),
            'd' if run <= 2 => out.push_str(&format!("{d:0w$}", w = run)),
            'D' if run == 3 => out.push_str(&format!("{:03}", i64::from(days) - days_from_civil(y, 1, 1) + 1)),
            'E' if run == 1 => out.push_str(&weekday(days).to_string()),
            'M' | 'd' | 'D' | 'E' => return Err(tr_fmt!("{} is not part of a date pattern", c.to_string().repeat(run))),
            '\'' if chars.get(at + 1) == Some(&'\'') => {
                out.push('\'');
                at += 2;
                continue;
            }
            '\'' => {
                // Text as it stands up to the next quote; two quotes in it are one apostrophe.
                let mut end = at + 1;
                loop {
                    match chars.get(end) {
                        None => return Err(tr_fmt!("The quote in the pattern {} is not closed", pattern)),
                        Some('\'') if chars.get(end + 1) == Some(&'\'') => {
                            out.push('\'');
                            end += 2;
                        }
                        Some('\'') => break,
                        Some(c) => {
                            out.push(*c);
                            end += 1;
                        }
                    }
                }
                at = end + 1;
                continue;
            }
            c if c.is_ascii_alphabetic() => return Err(tr_fmt!("{} is not part of a date pattern", c.to_string())),
            other => out.extend(std::iter::repeat_n(other, run)),
        }
        at += run;
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
