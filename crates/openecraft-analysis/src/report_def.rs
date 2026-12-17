//! Reports built from formats (roadmap 3.20, `docs/roadmap/plans/3-20-report-definitions.md`):
//! a [`ReportDef`] gives the same [`Table`] as a report function.

use openecraft_core::analysis::Analysis;
use openecraft_core::block_format::{check_def_with, describe, evaluate_text, SetSizes};
use openecraft_core::ext::{Report, ReportSteps};
use openecraft_core::format_lang::{find_function, Value};
use openecraft_core::forms::{Aggregate, ReportColumn, ReportDef, ReportRoot};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::params::Text;
use openecraft_core::properties::{keep_device_symbols, Object, PropDef};
use openecraft_core::table::Table;
use openecraft_core::units::UnitGroup;
use openecraft_i18n::{tr_const, tr_fmt};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The report definitions of a project as reports named by them, for
/// [`openecraft_core::ext::Registry::report_source`]; `steps` are the code steps they may
/// name; one that names a step none of them is is left out, as a report not available. A
/// report looks its definition up by name in the project it runs on, so a later version of
/// the project runs the later definition. One that does not run any more gives a table that
/// says why: an error would be shown as an empty report.
pub fn reports(prj: &Project, steps: &ReportSteps) -> Vec<Report> {
    prj.forms
        .report_defs
        .iter()
        .filter(|d| !d.name.is_empty() && (d.code.is_empty() || steps.contains_key(&d.code)))
        .map(|d| {
            let (name, steps) = (d.name.clone(), steps.clone());
            let title = if d.title.is_empty() { d.name.clone() } else { d.title.clone() };
            Report {
                name: d.name.clone(),
                title: Text::Owned(title),
                keywords: Vec::new(),
                run: Arc::new(move |prj: &Project, an: &Analysis| match prj.forms.report_defs.iter().find(|d| d.name == name) {
                    Some(d) => Ok(run_with(prj, an, d, &steps).unwrap_or_else(error_table)),
                    None => Err(tr_fmt!("Unknown report: {}", name)),
                }),
                reads: None,
                areas: Vec::new(),
                stamp: None,
            }
        })
        .collect()
}

/// The table of a definition that does not run.
fn error_table(error: String) -> Table {
    let mut t = Table::new([tr_const!("Error")]);
    t.push(vec![error], None);
    t
}

/// The page index and item a row jumps to.
type Target = Option<(usize, u64)>;

/// The table of a report definition after its code step (`ReportDef::code`), one of `steps`.
pub fn run_with(prj: &Project, an: &Analysis, def: &ReportDef, steps: &ReportSteps) -> Result<Table, String> {
    let table = run(prj, def)?;
    if def.code.is_empty() {
        return Ok(table);
    }
    match steps.get(&def.code) {
        Some(step) => step(prj, an, table),
        None => Err(tr_fmt!("Unknown report step: {}", def.code)),
    }
}

/// The table of a report definition without its code step; a format that does not parse or names a property that
/// the objects of the root do not have is refused.
pub fn run(prj: &Project, def: &ReportDef) -> Result<Table, String> {
    for f in def.formats().filter(|f| !f.trim().is_empty()) {
        let of_root = PropDef { class: def.root.class(), ..PropDef::default() };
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
    let levels: Vec<&String> = def.groups.iter().filter(|g| !g.trim().is_empty()).collect();
    for (obj, target, _) in &rows {
        if levels.is_empty() {
            groups.push((*target, vec![obj]));
            continue;
        }
        let key = levels.iter().map(|g| key(&eval(obj, g))).collect();
        let i = *by_key.entry(key).or_insert_with(|| {
            groups.push((*target, Vec::new()));
            groups.len() - 1
        });
        groups[i].1.push(obj);
    }
    let cell = |c: &ReportColumn, objs: &[&Object], total: bool| -> String {
        if c.aggregate == Some(Aggregate::Count) {
            return objs.len().to_string();
        }
        if c.format.trim().is_empty() {
            return String::new();
        }
        let values = || objs.iter().map(|o| eval(o, &c.format));
        match c.aggregate {
            None if total => String::new(),
            None => objs.first().map(|o| eval(o, &c.format).text()).unwrap_or_default(),
            Some(Aggregate::List) => {
                let mut seen: HashSet<String> = HashSet::new();
                items(values()).iter().filter(|v| seen.insert(key(v))).map(Value::text).collect::<Vec<_>>().join(", ")
            }
            Some(a) => combine(a, values().collect()).text(),
        }
    };
    let mut cells: Vec<Vec<String>> = groups.iter().map(|(_, objs)| def.columns.iter().map(|c| cell(c, objs, false)).collect()).collect();
    let mut targets: Vec<Option<(usize, u64)>> = groups.iter().map(|g| g.0).collect();
    // A report without rows has nothing to add up.
    let total = def.total && !rows.is_empty();
    if total {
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
    t.sum_rows = usize::from(total);
    let no_sum = |c: &ReportColumn| matches!(c.aggregate, Some(Aggregate::Min | Aggregate::Max | Aggregate::Avg | Aggregate::List));
    t.not_summed = shown.iter().enumerate().filter(|(_, &i)| no_sum(&def.columns[i])).map(|(k, _)| k).collect();
    Ok(t)
}

/// The sum, least, greatest or mean of values, as the functions of the format language give it
/// for a set; nothing for no values, the first error of a value as it is.
fn combine(a: Aggregate, values: Vec<Value>) -> Value {
    let mut values = items(values);
    if let Some(i) = values.iter().position(|v| matches!(v, Value::Error(_))) {
        return values.swap_remove(i);
    }
    if values.is_empty() {
        return Value::Empty;
    }
    let name = match a {
        Aggregate::Min => "min",
        Aggregate::Max => "max",
        Aggregate::Avg => "avg",
        _ => "sum",
    };
    find_function(name).map_or(Value::Empty, |f| (f.code)(&[Value::List(values)]).unwrap_or_else(Value::Error))
}

/// The values that show something, with the items of the lists among them.
fn items(values: impl IntoIterator<Item = Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for v in values {
        match v {
            Value::List(list) => out.extend(items(list)),
            v if v.is_empty() => {}
            v => out.push(v),
        }
    }
    out
}

/// What equal values have in common: a quantity is the same in every unit (`1 kW`, `1000 W`; nine
/// decimals leave out the rounding of converting it), other values by their text.
fn key(v: &Value) -> String {
    match v {
        Value::Quantity { si, group, .. } => format!("{group:?} {:.9e}", si + 0.0),
        Value::List(list) => list.iter().map(key).collect::<Vec<_>>().join(", "),
        other => other.text(),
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
