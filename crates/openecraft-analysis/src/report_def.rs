//! Reports built from formats (roadmap 3.20, `docs/roadmap/plans/3-20-report-definitions.md`):
//! a [`ReportDef`] gives the same [`Table`] as a report function.

use openecraft_core::block_format::{check_def_with, describe, evaluate_text, SetSizes};
use openecraft_core::format_lang::Value;
use openecraft_core::forms::{ReportDef, ReportRoot};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::properties::{keep_device_symbols, Object, ObjectClass, PropDef};
use openecraft_core::table::Table;
use openecraft_core::units::UnitGroup;
use std::cmp::Ordering;

/// The table of a report definition; a format that does not parse or names a property that the objects of the
/// root do not have is refused.
pub fn run(prj: &Project, def: &ReportDef) -> Result<Table, String> {
    let formats = std::iter::once(&def.filter).chain(def.sorts.iter().map(|s| &s.format)).chain(def.columns.iter().map(|c| &c.format));
    for f in formats.filter(|f| !f.trim().is_empty()) {
        let of_root = PropDef { class: class(def.root), ..PropDef::default() };
        if let Some(error) = check_def_with(prj, &of_root, f, &SetSizes::default()).errors.into_iter().next() {
            return Err(error);
        }
    }
    let _kept = keep_device_symbols(prj);
    let eval = |obj: &Object, text: &str| -> Value {
        match evaluate_text(prj, obj, text) {
            Ok(c) => c.value,
            Err(e) => Value::Error(describe(text, &e)),
        }
    };
    let mut rows = objects(prj, def.root)
        .into_iter()
        .filter(|(obj, _)| def.filter.trim().is_empty() || eval(obj, &def.filter).truth())
        .map(|(obj, target)| {
            let keys = def.sorts.iter().map(|s| eval(&obj, &s.format)).collect();
            (obj, target, keys)
        })
        .collect::<Vec<(Object, Option<(usize, u64)>, Vec<Value>)>>();
    let by_value: Vec<bool> = (0..def.sorts.len()).map(|i| all_amounts(rows.iter().map(|r| &r.2[i]))).collect();
    rows.sort_by(|a, b| {
        let keys = def.sorts.iter().zip(&by_value).zip(a.2.iter().zip(&b.2));
        keys.map(|((s, by), (x, y))| if s.descending { compare(y, x, *by) } else { compare(x, y, *by) }).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    });
    let cells: Vec<Vec<String>> = rows.iter().map(|(obj, _, _)| def.columns.iter().map(|c| if c.format.trim().is_empty() { String::new() } else { eval(obj, &c.format).text() }).collect()).collect();
    let shown: Vec<usize> = (0..def.columns.len()).filter(|&i| !def.columns[i].optional || cells.iter().any(|r| !r[i].is_empty())).collect();
    let mut t = Table::new(shown.iter().map(|&i| def.columns[i].header.clone()));
    t.widths = shown.iter().map(|&i| if def.columns[i].width > 0.0 { def.columns[i].width } else { 1.0 }).collect();
    for ((_, target, _), row) in rows.iter().zip(cells) {
        t.push(shown.iter().map(|&i| row[i].clone()).collect(), *target);
    }
    Ok(t)
}

/// The objects of a kind in the order of the project, each with the place a row jumps to.
fn objects(prj: &Project, root: ReportRoot) -> Vec<(Object, Option<(usize, u64)>)> {
    match root {
        ReportRoot::Page => prj.pages.iter().enumerate().map(|(i, p)| (Object::Page(p.id), Some((i, 0)))).collect(),
        ReportRoot::Function => prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (Object::Function(s.id), Some((i, s.id))))).collect(),
        ReportRoot::Device => prj.all_tags().into_iter().map(|t| (Object::Device(t), None)).collect(),
        ReportRoot::Cable => prj.cables.iter().map(|c| (Object::Cable(c.tag.clone()), None)).collect(),
        ReportRoot::Part => prj.parts.iter().map(|p| (Object::Part(p.number.clone()), None)).collect(),
    }
}

/// The kind of object whose properties the formats of a root read.
fn class(root: ReportRoot) -> ObjectClass {
    match root {
        ReportRoot::Page => ObjectClass::Page,
        ReportRoot::Device => ObjectClass::Device,
        ReportRoot::Function => ObjectClass::Function,
        ReportRoot::Cable => ObjectClass::Cable,
        ReportRoot::Part => ObjectClass::Part,
    }
}

/// The number of a value that is sorted by value, with the kind of a quantity (in SI).
fn amount(v: &Value) -> Option<(Option<UnitGroup>, f64)> {
    match v {
        Value::Num(x) => Some((None, *x)),
        Value::Bool(b) => Some((None, f64::from(u8::from(*b)))),
        Value::Quantity { si, group, .. } => Some((Some(*group), *si)),
        _ => None,
    }
}

/// Whether the values of a sort are all numbers or all quantities of one kind, the empty ones apart. One answer
/// for all rows: a mix of both ways to compare would be no order.
fn all_amounts<'a>(values: impl Iterator<Item = &'a Value>) -> bool {
    let mut kinds = values.filter(|v| !v.is_empty()).map(|v| amount(v).map(|(kind, _)| kind));
    let Some(Some(first)) = kinds.next() else { return false };
    kinds.all(|k| k == Some(first))
}

/// Two values of a sort by value, the empty ones first, or by their text in natural order.
fn compare(a: &Value, b: &Value, by_value: bool) -> Ordering {
    if !by_value {
        return natural_cmp(&a.text(), &b.text());
    }
    match (amount(a), amount(b)) {
        (Some((_, x)), Some((_, y))) => x.total_cmp(&y),
        (x, y) => x.is_some().cmp(&y.is_some()),
    }
}

#[cfg(test)]
mod tests;
