//! The conversions of import schemes (roadmap 3.22): a dialect of the format language (`format_lang`) that reads
//! the one name `value`, the text of a column of the file, trimmed: `upper(trim(value))`, `"-" & value`,
//! `regex_replace(value, "^=A1", "")`. An empty value stays empty, the conversion is not asked.
//!
//! The conversions of 3.22 PR 4a were steps separated by `|` (`trim|upper|prefix:-`); [`Conversion::parse`] still
//! reads them and [`upgrade`] converts them into the expression that gives the same values.

use crate::format_lang::{self, Options, Program, Resolve, ResolveError, Step, Value};
use openecraft_i18n::tr_fmt;

/// The name a conversion reads.
pub const VALUE: &str = "value";

/// A conversion, read ([`Conversion::parse`]); none: the value as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Conversion(Option<Program>);

/// The value a conversion is asked for.
struct Input<'a>(&'a str);

impl Resolve for Input<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<Value, ResolveError> {
        match steps {
            [Step { name, index: None, .. }] if name == VALUE => Ok(Value::Text(self.0.to_string())),
            _ => Err(ResolveError::Unknown),
        }
    }
}

impl Conversion {
    /// Reads a conversion, an expression or steps of 3.22 PR 4a ([`upgrade`]); blank: none. The reason when it is
    /// not one.
    pub fn parse(s: &str) -> Result<Conversion, String> {
        if s.trim().is_empty() {
            return Ok(Conversion(None));
        }
        let upgraded = upgrade(s);
        let expr = format_lang::parse(upgraded.as_deref().unwrap_or(s)).map_err(|e| e.message)?;
        if let Some(unknown) = format_lang::names(&expr).into_iter().find(|n| n != VALUE) {
            return Err(tr_fmt!("Unknown field {} in the format", unknown));
        }
        Ok(Conversion(Some(format_lang::compile(&expr, &Options::default()))))
    }

    /// The value converted; the reason when the expression fails on it.
    pub fn apply(&self, value: &str) -> Result<String, String> {
        let value = value.trim();
        let Some(program) = &self.0 else { return Ok(value.to_string()) };
        if value.is_empty() {
            return Ok(String::new());
        }
        match program.run(&mut Input(value), format_lang::DEFAULT_BUDGET).value {
            Value::Error(e) => Err(e),
            Value::Text(t) => Ok(t),
            v => Ok(v.text()),
        }
    }
}

/// A text literal of the format language.
fn literal(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t"))
}

/// A pattern of `regex_replace` that matches `s` as it is.
fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The expression of conversion steps of 3.22 PR 4a, separated by `|` (`trim`, `upper`, `lower`, `prefix:<text>` and
/// `suffix:<text>`, added unless the value has it already, `strip:<text>`, removed from the start,
/// `replace:<old>=<new>`), that gives the same values (`trim|upper|prefix:-` gives
/// `let value = upper(trim(value)) if starts_with(value, "-") { value } else { "-" & value }`); none for a text that
/// is not such steps, or that reads as an expression of `value` already.
pub fn upgrade(s: &str) -> Option<String> {
    let steps: Vec<&str> = s.split('|').map(str::trim).filter(|s| !s.is_empty()).collect();
    if steps.is_empty() {
        return None;
    }
    let mut parsed = Vec::with_capacity(steps.len());
    for step in &steps {
        let (name, arg) = step.split_once(':').unwrap_or((step, ""));
        let name = name.trim();
        match name {
            "trim" | "upper" | "lower" | "prefix" | "suffix" | "strip" => {}
            "replace" if arg.split_once('=').is_some_and(|(old, _)| !old.is_empty()) => {}
            _ => return None,
        }
        parsed.push((name, arg));
    }
    if format_lang::parse(s).is_ok_and(|e| format_lang::names(&e).iter().all(|n| n == VALUE)) {
        return None;
    }
    let mut lets: Vec<String> = Vec::new();
    let mut cur = VALUE.to_string();
    // Whether `cur` is an `if`, which a following step reads through a `let`.
    let mut branched = false;
    // Whether a step may have emptied the value: the old steps left an empty value as it was.
    let mut emptied = false;
    for (name, arg) in parsed {
        if matches!(name, "prefix" | "suffix" | "strip") && arg.is_empty() {
            continue;
        }
        if branched || (cur != VALUE && matches!(name, "prefix" | "suffix" | "strip")) {
            lets.push(format!("let {VALUE} = {cur}"));
            cur = VALUE.to_string();
        }
        branched = matches!(name, "prefix" | "suffix" | "strip");
        let text = literal(arg);
        let unless_empty = if emptied { format!("is_empty({VALUE}) or ") } else { String::new() };
        cur = match name {
            "trim" | "upper" | "lower" => format!("{name}({cur})"),
            "prefix" => format!("if {unless_empty}starts_with({VALUE}, {text}) {{ {VALUE} }} else {{ {text} & {VALUE} }}"),
            "suffix" => format!("if {unless_empty}ends_with({VALUE}, {text}) {{ {VALUE} }} else {{ {VALUE} & {text} }}"),
            "strip" => {
                emptied = true;
                format!("if starts_with({VALUE}, {text}) {{ part({VALUE}, {}) }} else {{ {VALUE} }}", arg.chars().count() + 1)
            }
            _ => {
                emptied = true;
                let (old, new) = arg.split_once('=').unwrap_or_default();
                format!("regex_replace({cur}, {}, {})", literal(&regex_escape(old)), literal(&new.replace('$', "$$")))
            }
        };
    }
    lets.push(cur);
    Some(lets.join(" "))
}

#[cfg(test)]
mod tests;
