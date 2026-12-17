//! Reports built from formats (roadmap 3.20, `docs/roadmap/plans/3-20-report-definitions.md`):
//! a [`ReportDef`] gives the same [`Table`] as a report function.

use openecraft_core::block_format::{check_def_with, describe, evaluate_text, SetSizes};
use openecraft_core::format_lang::Value;
use openecraft_core::forms::{Aggregate, ReportColumn, ReportDef, ReportRoot};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::properties::{keep_device_symbols, Object, ObjectClass, PropDef};
use openecraft_core::table::Table;
use openecraft_core::units::UnitGroup;
use std::cmp::Ordering;
use std::collections::HashMap;

/// The page index and item a row jumps to.
type Target = Option<(usize, u64)>;

/// The table of a report definition; a format that does not parse or names a property that the objects of the
/// root do not have is refused.
pub fn run(prj: &Project, def: &ReportDef) -> Result<Table, String> {
    let formats = std::iter::once(&def.filter).chain(def.sorts.iter().map(|s| &s.format)).chain(&def.groups).chain(def.columns.iter().map(|c| &c.format));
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
    // Each row of the table: its target and the objects it stands for.
    let mut groups: Vec<(Target, Vec<&Object>)> = Vec::new();
    let mut by_key: HashMap<Vec<String>, usize> = HashMap::new();
    for (obj, target, _) in &rows {
        if def.groups.is_empty() {
            groups.push((*target, vec![obj]));
            continue;
        }
        let key = def.groups.iter().map(|g| if g.trim().is_empty() { String::new() } else { eval(obj, g).text() }).collect();
        let i = *by_key.entry(key).or_insert_with(|| {
            groups.push((*target, Vec::new()));
            groups.len() - 1
        });
        groups[i].1.push(obj);
    }
    let cell = |c: &ReportColumn, objs: &[&Object], total: bool| -> String {
        if c.format.trim().is_empty() {
            return String::new();
        }
        let values = || objs.iter().map(|o| eval(o, &c.format));
        match c.aggregate {
            None if total => String::new(),
            None => objs.first().map(|o| eval(o, &c.format).text()).unwrap_or_default(),
            Some(Aggregate::Count) => objs.len().to_string(),
            Some(Aggregate::List) => {
                let mut seen: Vec<String> = Vec::new();
                for t in values().map(|v| v.text()).filter(|t| !t.is_empty()) {
                    if !seen.contains(&t) {
                        seen.push(t);
                    }
                }
                seen.join(", ")
            }
            Some(a) => combine(a, values().filter(|v| *v != Value::Empty).collect()).text(),
        }
    };
    let mut cells: Vec<Vec<String>> = groups.iter().map(|(_, objs)| def.columns.iter().map(|c| cell(c, objs, false)).collect()).collect();
    let mut targets: Vec<Option<(usize, u64)>> = groups.iter().map(|g| g.0).collect();
    if def.total {
        let all: Vec<&Object> = rows.iter().map(|r| &r.0).collect();
        cells.push(def.columns.iter().map(|c| cell(c, &all, true)).collect());
        targets.push(None);
    }
    let shown: Vec<usize> = (0..def.columns.len()).filter(|&i| !def.columns[i].optional || cells.iter().any(|r| !r[i].is_empty())).collect();
    let mut t = Table::new(shown.iter().map(|&i| def.columns[i].header.clone()));
    t.widths = shown.iter().map(|&i| if def.columns[i].width > 0.0 { def.columns[i].width } else { 1.0 }).collect();
    for (target, row) in targets.into_iter().zip(cells) {
        t.push(shown.iter().map(|&i| row[i].clone()).collect(), target);
    }
    t.sum_rows = usize::from(def.total);
    Ok(t)
}

/// The sum, least, greatest or mean of values: quantities of one kind in the unit of the
/// first, other values as numbers; nothing for no values.
fn combine(a: Aggregate, values: Vec<Value>) -> Value {
    let Some(first) = values.first() else { return Value::Empty };
    let fold = |xs: Vec<f64>| -> f64 {
        let n = xs.len() as f64;
        match a {
            Aggregate::Min => xs.into_iter().fold(f64::INFINITY, f64::min),
            Aggregate::Max => xs.into_iter().fold(f64::NEG_INFINITY, f64::max),
            Aggregate::Avg => xs.into_iter().sum::<f64>() / n,
            _ => xs.into_iter().sum(),
        }
    };
    if let Value::Quantity { group, unit, .. } = first {
        let si: Option<Vec<f64>> = values.iter().map(|v| match v {
            Value::Quantity { si, group: g, .. } if g == group => Some(*si),
            _ => None,
        }).collect();
        if let Some(si) = si {
            return Value::Quantity { si: fold(si), group: *group, unit };
        }
    }
    match values.iter().map(Value::num).collect::<Result<Vec<f64>, String>>() {
        Ok(xs) => Value::Num(fold(xs)),
        Err(e) => Value::Error(e),
    }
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
