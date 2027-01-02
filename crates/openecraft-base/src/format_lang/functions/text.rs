//! Text: case, parts, padding, searching, splitting, wildcards, the text of numbers, dates
//! and quantities by a pattern (`format`), and one language of a multilingual text (`lang`).
//! Positions count characters, from 1; a text is never longer than `MAX_SIZE`, which a
//! function that makes one longer than its values checks before it allocates.

use super::{cheap, count, dates, function, product, scan, too_long, whole, Function};
use crate::format_lang::eval::MAX_SIZE;
use crate::format_lang::value::Value;
use openecraft_i18n::tr_fmt;

pub(in crate::format_lang) const FUNCTIONS: &[Function] = &[
    function("upper", 1, Some(1), scan, |a| Ok(Value::Text(a[0].text().to_uppercase()))),
    function("lower", 1, Some(1), scan, |a| Ok(Value::Text(a[0].text().to_lowercase()))),
    function("title", 1, Some(1), scan, |a| Ok(Value::Text(title(&a[0].text())))),
    function("trim", 1, Some(1), scan, |a| Ok(Value::Text(a[0].text().trim().to_string()))),
    function("length", 1, Some(1), scan, |a| Ok(Value::Num(a[0].text().chars().count() as f64))),
    function("part", 2, Some(3), scan, part),
    function("left", 2, Some(2), scan, |a| Ok(Value::Text(a[0].text().chars().take(count(&a[1])?).collect()))),
    function("right", 2, Some(2), scan, right),
    function("pad", 2, Some(3), scan, |a| pad(a, '0', true)),
    function("pad_left", 2, Some(3), scan, |a| pad(a, ' ', true)),
    function("pad_right", 2, Some(3), scan, |a| pad(a, ' ', false)),
    function("pad_digits", 2, Some(2), scan, pad_digits),
    function("repeat", 2, Some(2), scan, repeat),
    function("starts_with", 2, Some(2), scan, |a| Ok(Value::Bool(a[0].text().starts_with(&a[1].text())))),
    function("ends_with", 2, Some(2), scan, |a| Ok(Value::Bool(a[0].text().ends_with(&a[1].text())))),
    function("contains", 2, Some(2), scan, |a| Ok(Value::Bool(a[0].text().contains(&a[1].text())))),
    function("index_of", 2, Some(3), scan, index_of),
    function("count_of", 2, Some(2), scan, count_of),
    function("split", 2, Some(3), scan, split),
    function("like", 2, Some(2), product, |a| Ok(Value::Bool(wildcard(&a[0].text(), &a[1].text())))),
    function("ilike", 2, Some(2), product, |a| Ok(Value::Bool(wildcard(&a[0].text().to_lowercase(), &a[1].text().to_lowercase())))),
    function("format", 2, Some(2), scan, format),
    function("digits", 2, Some(2), cheap, digits),
    function("lang", 2, Some(2), scan, lang),
];

/// Every word with a capital first letter and the rest small.
fn title(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if word {
                out.extend(c.to_lowercase());
            } else {
                out.extend(c.to_uppercase());
            }
            word = true;
        } else {
            out.push(c);
            word = false;
        }
    }
    out
}

/// `part(text, start)` or `part(text, start, length)`: from the character `start` (the first is 1).
fn part(a: &[Value]) -> Result<Value, String> {
    let start = whole(&a[1])?;
    if start < 1 {
        return Err(tr_fmt!("{} must be at least 1", start));
    }
    let length = match a.get(2) {
        Some(n) => count(n)?,
        None => usize::MAX,
    };
    Ok(Value::Text(a[0].text().chars().skip(start as usize - 1).take(length).collect()))
}

fn right(a: &[Value]) -> Result<Value, String> {
    let text = a[0].text();
    let n = count(&a[1])?;
    let skip = text.chars().count().saturating_sub(n);
    Ok(Value::Text(text.chars().skip(skip).collect()))
}

/// `pad(value, width, fill)`: at least `width` characters, filled on the left or the right.
fn pad(a: &[Value], default: char, left: bool) -> Result<Value, String> {
    let text = a[0].text();
    let width = count(&a[1])?;
    let fill = match a.get(2) {
        Some(f) => {
            let t = f.text();
            let mut chars = t.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => c,
                _ => return Err(tr_fmt!("The fill {} must be one character", t)),
            }
        }
        None => default,
    };
    let missing = width.saturating_sub(text.chars().count());
    if text.len().saturating_add(missing.saturating_mul(fill.len_utf8())) > MAX_SIZE {
        return Err(too_long());
    }
    let filler: String = std::iter::repeat_n(fill, missing).collect();
    if left && fill == '0' && matches!(a[0], Value::Num(_)) {
        // The width counts the digits of a number, not its sign.
        if let Some(digits) = text.strip_prefix('-') {
            let missing = width.saturating_sub(digits.chars().count());
            return Ok(Value::Text(format!("-{}{digits}", "0".repeat(missing))));
        }
    }
    Ok(Value::Text(if left { filler + &text } else { text + &filler }))
}

/// `pad_digits(value, width)`: the digits a text starts with filled with zeros up to `width` (`3.a` → `03.a`); a
/// text that starts with no digit stays as it is.
fn pad_digits(a: &[Value]) -> Result<Value, String> {
    let text = a[0].text();
    let width = count(&a[1])?;
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits >= width {
        return Ok(Value::Text(text));
    }
    if text.len().saturating_add(width - digits) > MAX_SIZE {
        return Err(too_long());
    }
    Ok(Value::Text(format!("{}{text}", "0".repeat(width - digits))))
}

fn repeat(a: &[Value]) -> Result<Value, String> {
    let text = a[0].text();
    let n = count(&a[1])?;
    if text.len().saturating_mul(n) > MAX_SIZE {
        return Err(too_long());
    }
    Ok(Value::Text(text.repeat(n)))
}

/// `index_of(text, search)` or `index_of(text, search, from)`: the position of the first
/// place at or after `from` where `search` stands, 0 when it does not (or is empty).
fn index_of(a: &[Value]) -> Result<Value, String> {
    let (text, needle) = (a[0].text(), a[1].text());
    let from = match a.get(2) {
        Some(f) => whole(f)?.max(1) as usize,
        None => 1,
    };
    let byte = text.char_indices().nth(from - 1).map_or(text.len(), |(b, _)| b);
    let found = if needle.is_empty() { None } else { text[byte..].find(&needle) };
    Ok(Value::Num(found.map_or(0.0, |at| (text[..byte + at].chars().count() + 1) as f64)))
}

/// `count_of(text, search)`: how often `search` stands in the text without overlapping.
fn count_of(a: &[Value]) -> Result<Value, String> {
    let (text, needle) = (a[0].text(), a[1].text());
    Ok(Value::Num(if needle.is_empty() { 0.0 } else { text.matches(&needle).count() as f64 }))
}

/// `split(text, separator)`: the list of the parts; `split(text, separator, n)`: the
/// n-th part (the first is 1), empty when there is none. An empty separator splits into characters.
fn split(a: &[Value]) -> Result<Value, String> {
    let (text, separator) = (a[0].text(), a[1].text());
    let parts: Vec<Value> = if separator.is_empty() {
        text.chars().map(|c| Value::Text(c.to_string())).collect()
    } else {
        text.split(&separator).map(|p| Value::Text(p.to_string())).collect()
    };
    match a.get(2) {
        None => Ok(Value::List(parts)),
        Some(n) => {
            let n = whole(n)?;
            Ok(usize::try_from(n - 1).ok().and_then(|i| parts.get(i)).cloned().unwrap_or(Value::Empty))
        }
    }
}

/// Whether the text matches the pattern, in which `*` stands for any characters (also none)
/// and `?` for one character. It walks the text once, going back only to the last `*`.
pub fn wildcard(text: &str, pattern: &str) -> bool {
    let (t, p): (Vec<char>, Vec<char>) = (text.chars().collect(), pattern.chars().collect());
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while i < t.len() {
        if j < p.len() && (p[j] == '?' || p[j] == t[i]) && p[j] != '*' {
            i += 1;
            j += 1;
        } else if j < p.len() && p[j] == '*' {
            star = Some(j);
            mark = i;
            j += 1;
        } else if let Some(s) = star {
            j = s + 1;
            mark += 1;
            i = mark;
        } else {
            return false;
        }
    }
    p[j..].iter().all(|c| *c == '*')
}

// ----------------------------------------------------------------------------- format

/// A number pattern: `0.00`, `#,##0.##`, `0000`, `0.0 %`, `No. 000`. A `0` is a place that
/// is always shown, a `#` one that is shown when it is needed, `,` groups thousands, `.`
/// starts the decimals; a `%` makes the value per cent; the text around the places stays.
struct Pattern {
    prefix: String,
    suffix: String,
    min_int: usize,
    group: bool,
    min_frac: usize,
    max_frac: usize,
    percent: bool,
}

fn parse_pattern(pattern: &str) -> Result<Pattern, String> {
    let bad = || tr_fmt!("The pattern {} is not valid", pattern);
    let start = pattern.find(['0', '#']).ok_or_else(bad)?;
    let rest = &pattern[start..];
    let end = rest.find(|c| !matches!(c, '0' | '#' | ',' | '.')).unwrap_or(rest.len());
    let (core, suffix) = rest.split_at(end);
    let (int, frac) = core.split_once('.').unwrap_or((core, ""));
    let zeros = frac.trim_end_matches('#');
    if frac.contains(['.', ',']) || zeros.contains('#') || frac.len() > 15 {
        return Err(bad());
    }
    let prefix = &pattern[..start];
    Ok(Pattern {
        prefix: prefix.to_string(),
        suffix: suffix.to_string(),
        min_int: int.matches('0').count(),
        group: int.contains(','),
        min_frac: zeros.len(),
        max_frac: frac.len(),
        percent: prefix.contains('%') || suffix.contains('%'),
    })
}

impl Pattern {
    fn render(&self, x: f64) -> Result<String, String> {
        let x = if self.percent { x * 100.0 } else { x };
        let f = libm::pow(10.0, self.max_frac as f64);
        // A number this large has no decimals to round.
        let rounded = if x.abs() >= 4.0e15 { x.abs() } else { libm::round(x.abs() * f) / f };
        if !rounded.is_finite() {
            return Err(tr_fmt!("The calculation has no finite result"));
        }
        let shown = format!("{:.*}", self.max_frac, rounded);
        let (int, frac) = shown.split_once('.').unwrap_or((&shown, ""));
        let mut frac = frac.to_string();
        while frac.len() > self.min_frac && frac.ends_with('0') {
            frac.pop();
        }
        let mut int = if int == "0" && self.min_int == 0 && !frac.is_empty() { String::new() } else { format!("{int:0>w$}", w = self.min_int) };
        if self.group {
            let digits: Vec<char> = int.chars().collect();
            int = digits.iter().enumerate().fold(String::new(), |mut out, (i, c)| {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    out.push(',');
                }
                out.push(*c);
                out
            });
        }
        let sign = if x < 0.0 && rounded != 0.0 { "-" } else { "" };
        let point = if frac.is_empty() { "" } else { "." };
        Ok(format!("{sign}{}{int}{point}{frac}{}", self.prefix, self.suffix))
    }
}

/// `format(value, pattern)`: a number by a number pattern (`0.00`, `#,##0`), a date by a
/// date pattern (`dd.MM.yyyy`), a quantity by a number pattern whose text after the places
/// is a unit to show it in (`0.0 mA`), or in its own unit when there is none.
fn format(a: &[Value]) -> Result<Value, String> {
    let pattern = a[1].text();
    match &a[0] {
        v if v.is_empty() => Ok(Value::Empty),
        Value::Date(d) => Ok(Value::Text(dates::format_date(*d, &pattern)?)),
        // Core hands a date property over as its text (`2026-12-01`, `2026-12-01T10:30`).
        Value::Text(_) if dates::as_date(&a[0]).is_ok() => Ok(Value::Text(dates::format_date(dates::as_date(&a[0])?, &pattern)?)),
        Value::Quantity { si, group, unit } => {
            let mut p = parse_pattern(&pattern)?;
            let named = p.suffix.trim().to_string();
            let shown = if named.is_empty() {
                p.suffix = format!(" {}", unit.symbol);
                unit
            } else {
                group.unit(&named).ok_or_else(|| tr_fmt!("{} is not a unit of {}", named, group.name()))?
            };
            Ok(Value::Text(p.render(shown.from_si(*si))?))
        }
        other => Ok(Value::Text(parse_pattern(&pattern)?.render(other.num()?)?)),
    }
}

/// `digits(value, n)`: the number with at most `n` decimals, without padding, as text.
fn digits(a: &[Value]) -> Result<Value, String> {
    let n = count(&a[1])?;
    if n > 15 {
        return Err(tr_fmt!("{} is more decimals than a number has", n));
    }
    let places = format!("0{}{}", if n > 0 { "." } else { "" }, "#".repeat(n));
    let mut pattern = parse_pattern(&places)?;
    if let Value::Quantity { si, unit, .. } = &a[0] {
        pattern.suffix = format!(" {}", unit.symbol);
        return Ok(Value::Text(pattern.render(unit.from_si(*si))?));
    }
    Ok(Value::Text(pattern.render(a[0].num()?)?))
}

// ------------------------------------------------------------------------------- lang

/// `lang(value, language)`: the text in one language (`de`, `de_DE`, `en-US`; the same
/// language of another country when its own country has none), `"neutral"` for the
/// language-neutral text, `"all"` for the list of the texts of every language. A text that is
/// not multilingual is the same in every language.
fn lang(a: &[Value]) -> Result<Value, String> {
    let text = a[0].text();
    let found = openecraft_parts::language_entries(&text);
    if found.is_empty() {
        return Ok(Value::Text(text));
    }
    let want = a[1].text().trim().replace('-', "_").to_lowercase();
    let texts = |keep: &dyn Fn(&str) -> bool| found.iter().filter(|(c, _)| keep(&c.to_lowercase())).map(|(_, t)| t.clone()).find(|t| !t.is_empty());
    let value = match want.as_str() {
        "all" => return Ok(Value::List(found.iter().filter(|(_, t)| !t.is_empty()).map(|(_, t)| Value::Text(t.clone())).collect())),
        "neutral" => texts(&|c| c == "??_??"),
        _ => {
            let primary: String = want.chars().take(2).collect();
            texts(&|c| c == want).or_else(|| texts(&|c| c[..2] == primary && !c.starts_with('?')))
        }
    };
    Ok(value.map_or(Value::Empty, Value::Text))
}

#[cfg(test)]
mod tests;
