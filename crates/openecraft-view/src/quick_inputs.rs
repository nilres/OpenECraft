//! The quick inputs of a view (F23.5): lines of its filter whose value the user types in the pane. The
//! filter marks them (`quick_input(…)`) and holds the value each starts with; what is typed goes into a
//! copy of the filter, not into the view.

use crate::criteria::{Criteria, Criterion, Line};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickInput {
    /// What the line asks for (`device.location`), with a number behind it from the second line of the same on.
    pub name: String,
    /// The line, with the value it starts with.
    pub line: Criterion,
}

/// The quick inputs of a filter, those of brackets included; none of what is switched off.
pub fn quick_inputs(filter: &str) -> Vec<QuickInput> {
    let mut out: Vec<QuickInput> = Vec::new();
    if let Some(mut lines) = read(filter) {
        each(&mut lines, &mut |name, line| out.push(QuickInput { name, line: line.clone() }));
    }
    out
}

/// The filter with the values `typed` by the names of its quick inputs; an empty one lists what the
/// other lines keep. Names it does not have are left out.
pub fn with_typed(filter: &str, typed: &BTreeMap<String, String>) -> String {
    let Some(mut lines) = read(filter).filter(|_| !typed.is_empty()) else { return filter.to_string() };
    each(&mut lines, &mut |name, line| {
        if let Some(value) = typed.get(&name) {
            line.value.clone_from(value);
        }
    });
    lines.expression()
}

fn read(filter: &str) -> Option<Criteria> {
    // Most views have none: their filter is not parsed.
    filter.contains("quick_input").then(|| Criteria::read(filter)).flatten()
}

fn each(lines: &mut Criteria, f: &mut dyn FnMut(String, &mut Criterion)) {
    fn walk(lines: &mut Criteria, seen: &mut BTreeMap<String, usize>, f: &mut dyn FnMut(String, &mut Criterion)) {
        for l in &mut lines.lines {
            match l {
                Line::One(c) if c.is_quick() && !c.off => {
                    let asked = c.asked();
                    let n = seen.entry(asked.clone()).or_insert(0);
                    *n += 1;
                    f(if *n == 1 { asked } else { format!("{asked} {n}") }, c);
                }
                Line::Bracket(c) if !c.off => walk(c, seen, f),
                _ => {}
            }
        }
    }
    walk(lines, &mut BTreeMap::new(), f);
}

#[cfg(test)]
mod tests;
