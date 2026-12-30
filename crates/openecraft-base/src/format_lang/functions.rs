//! The function library of the format language: every function that takes its values
//! evaluated, in tables by area (`text`, `math`, `dates`, `units`, `address`; the functions of the
//! core are in `eval`; `regex`, `replace` and `translation` are listed for their arity and cost and run by the
//! evaluator, which has the steps left and the model they need). Each has a name (snake_case, never translated), a number of
//! values, a cost and its code. The code is a pure function of its values: no clock, no
//! files, no platform mathematics (`libm` only), so a call whose values are constants is
//! folded when the format is compiled, and the same values give the same result on every
//! computer. The cost is what a call adds to the steps of the evaluation (decision 7 of
//! the plan): a fixed share and a share for the size of the values it looks at, charged
//! the same by the tree evaluator and by a compiled program.
//!
//! The functions that take expressions and evaluate what they need (`if`, `coalesce`,
//! `default`, `join`, `sep`, `on_error`) belong to the evaluators, not to these tables.

use super::eval::{weight_of, MAX_SIZE, WEIGHT_PER_STEP};
use super::value::Value;
use openecraft_i18n::tr_fmt;

pub(super) mod address;
pub(super) mod dates;
pub(super) mod math;
pub(super) mod text;
pub(super) mod units;

pub use text::wildcard;

/// The code of a function: its values, evaluated.
pub type Builtin = fn(&[Value]) -> Result<Value, String>;

/// A function of the library.
pub struct Function {
    pub name: &'static str,
    /// The fewest values it takes.
    pub least: usize,
    /// The most values it takes (`None`: any number).
    pub most: Option<usize>,
    /// The steps one call with these values adds. Called without values it gives the part
    /// that does not depend on them (the estimate of a program).
    pub cost: fn(&[Value]) -> u64,
    pub code: Builtin,
}

pub(super) const fn function(name: &'static str, least: usize, most: Option<usize>, cost: fn(&[Value]) -> u64, code: Builtin) -> Function {
    Function { name, least, most, cost, code }
}

/// No cost beyond the node itself.
pub(super) fn free(_: &[Value]) -> u64 {
    0
}

/// A call of a few operations.
pub(super) fn cheap(_: &[Value]) -> u64 {
    1
}

/// A call of a transcendental function of libm.
pub(super) fn dear(_: &[Value]) -> u64 {
    2
}

/// A call that looks at all of its values once: a step more for every 100 characters.
pub(super) fn scan(values: &[Value]) -> u64 {
    let weight = values.iter().fold(0usize, |sum, v| sum.saturating_add(weight_of(v)));
    1 + (weight / WEIGHT_PER_STEP) as u64
}

/// A call that looks at the second value for every place of the first (a search, a
/// wildcard): the product of the two sizes, a step for every 10,000.
pub(super) fn product(values: &[Value]) -> u64 {
    match values {
        [a, b, ..] => 1 + (weight_of(a).saturating_mul(weight_of(b)) / (WEIGHT_PER_STEP * WEIGHT_PER_STEP)) as u64,
        _ => 1,
    }
}

/// All functions of the library, the functions of the core first.
pub fn functions() -> impl Iterator<Item = &'static Function> {
    super::eval::CORE.iter().chain(text::FUNCTIONS).chain(math::FUNCTIONS).chain(dates::FUNCTIONS).chain(units::FUNCTIONS).chain(address::FUNCTIONS).chain(super::sets::FUNCTIONS).chain(super::regex::FUNCTIONS).chain(super::replace::FUNCTIONS).chain(super::translation::FUNCTIONS)
}

/// The function of this name (the first of [`functions`] with it); asked on every call a
/// program runs, so it is found by a table made once.
pub fn find(name: &str) -> Option<&'static Function> {
    static BY_NAME: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static Function>> = std::sync::OnceLock::new();
    BY_NAME
        .get_or_init(|| {
            let mut by_name = std::collections::HashMap::new();
            for f in functions() {
                by_name.entry(f.name).or_insert(f);
            }
            by_name
        })
        .get(name)
        .copied()
}

/// The cost of a call of this function that does not depend on its values.
pub(super) fn base_cost(name: &str) -> u64 {
    find(name).map_or(0, |f| (f.cost)(&[]))
}

// ---------------------------------------------------------------- what the areas share

/// A whole number of a value.
pub(super) fn whole(v: &Value) -> Result<i64, String> {
    let x = v.num()?;
    if x.is_finite() && x == libm::trunc(x) && x.abs() < 9.0e15 {
        Ok(x as i64)
    } else {
        Err(tr_fmt!("{} is not a whole number", v.text()))
    }
}

/// A count of characters or items: a whole number, not negative, not above the longest value.
pub(super) fn count(v: &Value) -> Result<usize, String> {
    let n = whole(v)?;
    if n < 0 {
        return Err(tr_fmt!("{} must not be negative", n));
    }
    if n as u64 > MAX_SIZE as u64 {
        return Err(too_long());
    }
    Ok(n as usize)
}

pub(super) fn too_long() -> String {
    tr_fmt!("The value is longer than {} characters", MAX_SIZE)
}

#[cfg(test)]
mod tests;
