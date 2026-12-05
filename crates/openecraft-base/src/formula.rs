//! Formulas of project templates: numbers, texts in quotes, values by their name,
//! `+ - * / ^`, comparisons (`= != < <= > >=`, true is 1), `&` (joins as text) and
//! the functions `sqrt`, `abs`, `round(x, digits)`, `ceil`, `floor`, `min`, `max`,
//! `if(condition, then, else)` and `step(x, limit, value, …, otherwise)`: the value
//! of the first limit that `x` does not exceed (a table of sizes, e.g. the setting
//! range of a motor protection switch for a current).
//!
//! This is the template dialect of the format language (`format_lang`): the same
//! lexer, parser and evaluator, with the values of a template as names (texts that read
//! as numbers are numbers), comparisons that give 1 and 0, no constants (`pi` and `e` are
//! names like any other) and an `if` that evaluates all its values.

use crate::format_lang::{self, Dialect, Options, Program, Resolve, ResolveError, Step};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// Result of a formula: a number or a text.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Text(String),
}

impl Value {
    /// A value as given in a template: a number if it reads as one.
    pub fn parse(text: &str) -> Value {
        match format_lang::Value::parse(text) {
            format_lang::Value::Num(x) => Value::Num(x),
            _ => Value::Text(text.to_string()),
        }
    }

    /// The text a placeholder is replaced with: numbers without trailing zeros.
    pub fn text(&self) -> String {
        match self {
            Value::Text(t) => t.clone(),
            Value::Num(x) => format_lang::number_text(*x),
        }
    }
}

/// The values of a template by name.
struct Params<'a>(&'a BTreeMap<String, String>);

impl Resolve for Params<'_> {
    fn path(&mut self, steps: &[Step]) -> Result<format_lang::Value, ResolveError> {
        match steps {
            [Step { name, index: None, .. }] => {
                self.0.get(name).map(|v| format_lang::Value::parse(v)).ok_or(ResolveError::Unknown)
            }
            _ => Err(ResolveError::Unknown),
        }
    }
}

/// The formulas of templates compiled, by their text: a template evaluates the same few
/// formulas for every device it places.
const CACHED: usize = 128;

thread_local! {
    static PROGRAMS: RefCell<HashMap<String, Rc<Program>>> = RefCell::new(HashMap::new());
}

fn program(formula: &str) -> Result<Rc<Program>, String> {
    if let Some(p) = PROGRAMS.with(|c| c.borrow().get(formula).cloned()) {
        return Ok(p);
    }
    let expr = format_lang::parse_dialect(formula, Dialect::Template).map_err(|e| e.message)?;
    let options = Options { numeric_bool: true, constants: false, lazy_if: false, ..Options::default() };
    let program = Rc::new(format_lang::compile(&expr, &options));
    PROGRAMS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHED {
            c.clear();
        }
        c.insert(formula.to_string(), program.clone());
    });
    Ok(program)
}

/// Evaluates `formula` with the values of the names it uses (texts that read as
/// numbers are numbers).
pub fn eval(formula: &str, values: &BTreeMap<String, String>) -> Result<Value, String> {
    let program = program(formula)?;
    match program.run(&mut Params(values), format_lang::DEFAULT_BUDGET).value {
        format_lang::Value::Error(e) => Err(e),
        format_lang::Value::Num(x) => Ok(Value::Num(x)),
        format_lang::Value::Bool(b) => Ok(Value::Num(f64::from(u8::from(b)))),
        other => Ok(Value::Text(other.text())),
    }
}

/// Names a formula uses (values and functions aside).
pub fn names(formula: &str) -> Vec<String> {
    match format_lang::parse_dialect(formula, Dialect::Template) {
        Ok(expr) => format_lang::names(&expr),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
