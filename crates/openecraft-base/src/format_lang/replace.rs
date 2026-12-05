//! `replace(value, table)` and `replace(value, table, fallback)`: a value mapped to another
//! text by a replacement table (decision 11 of plan 2-7). A table is looked up at three
//! levels, the most specific first:
//!
//! - **local:** a list of pairs written in the format, `[["PE", "green-yellow"], ["N", "blue"]]`,
//!   the form `lookup` takes; the optional third value names the table of a stored level
//!   that the values the list does not have fall back to;
//! - **project** and **global:** a table of the project or of the property library, by name
//!   (`replace(colour, "colours")`); the model asks them through [`Resolve::replacement`]
//!   and a table of the project may fall back to the global one of the same name.
//!
//! A value no table has passes through unchanged; a blank value gives a blank, and a blank
//! table acts as a list without pairs (its fallback is asked, otherwise the value passes). A table that
//! is no table at any level is an error.

use super::eval::{weight_of, Eval, Fail, ResolveError, Res, WEIGHT_PER_STEP};
use super::functions::{function, Function};
use super::parse::{children, Expr, Kind};
use super::regex::never;
use super::value::Value;
use openecraft_i18n::tr_fmt;

pub(super) const FUNCTIONS: &[Function] = &[function("replace", 2, Some(3), cost, never)];

/// The steps a call pays: one for the lookup and one for every 100 characters of the
/// value and of a table written in the format.
fn cost(values: &[Value]) -> u64 {
    let weight = values.iter().fold(0usize, |sum, v| sum.saturating_add(weight_of(v)));
    1 + (weight / WEIGHT_PER_STEP) as u64
}

/// Runs `replace`; `None` when the name is another one.
pub(super) fn call(ev: &mut Eval, name: &str, a: &[Value]) -> Option<Res> {
    (name == "replace").then(|| run(ev, a))
}

fn run(ev: &mut Eval, a: &[Value]) -> Res {
    if a[0].is_empty() {
        return Ok(Value::Empty);
    }
    let key = a[0].text();
    let named = |ev: &mut Eval, table: &str| -> Res {
        ev.resolve.progress(ev.steps);
        let found = ev.resolve.replacement(table, &key);
        let extra = ev.resolve.spent();
        ev.charge_steps(extra)?;
        match found {
            Ok(Some(text)) => Ok(Value::Text(text)),
            Ok(None) => Ok(a[0].clone()),
            Err(ResolveError::Message(m)) => Err(Fail::Error(m)),
            Err(ResolveError::Unknown) => Err(Fail::Error(tr_fmt!("No replacement table {}", table))),
        }
    };
    // A blank table is a local list without pairs: the fallback, if there is one, is asked.
    let fall_back = |ev: &mut Eval| match a.get(2) {
        Some(next) if !next.is_empty() => named(ev, &next.text()),
        _ => Ok(a[0].clone()),
    };
    match &a[1] {
        Value::Empty => fall_back(ev),
        Value::Text(name) if name.trim().is_empty() => fall_back(ev),
        Value::List(pairs) => {
            for pair in pairs {
                match pair {
                    Value::List(p) if p.len() == 2 => {
                        if p[0].text() == key {
                            return Ok(Value::Text(p[1].text()));
                        }
                    }
                    _ => return Err(Fail::Error(tr_fmt!("The table must be a list of pairs"))),
                }
            }
            fall_back(ev)
        }
        Value::Text(name) if a.len() == 2 => named(ev, name),
        _ => Err(Fail::Error(tr_fmt!("The table must be the name of a table or a list of pairs"))),
    }
}

/// The names of the tables a format asks for as text literals (`replace(x, "colours")`, the
/// third value of `replace(x, [[…]], "colours")`), each once, in the order of the text. A
/// name that is computed is not here.
pub fn replacement_tables(root: &Expr) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut stack = vec![root];
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if let Kind::Call(name, args) = &e.kind {
            if name == "replace" {
                let named = match args.get(1).map(|a| &a.value.kind) {
                    Some(Kind::Text(t)) if args.len() == 2 => Some(t),
                    _ => args.get(2).and_then(|a| if let Kind::Text(t) = &a.value.kind { Some(t) } else { None }),
                };
                if let Some(t) = named.filter(|t| !t.is_empty()) {
                    if !out.contains(t) {
                        out.push(t.clone());
                    }
                }
            }
        }
        kids.clear();
        children(e, &mut kids);
        // The stack reverses the order of the text; children are pushed last first.
        stack.extend(kids.iter().rev().copied());
    }
    out
}

#[cfg(test)]
mod tests;
