//! Reports built from formats (roadmap 3.20, `docs/roadmap/plans/3-20-report-definitions.md`):
//! a [`ReportDef`] gives the same [`Table`] as a report function.

use openecraft_core::analysis::Analysis;
use openecraft_core::block_format::{check_def_with, describe, elements, evaluate_at, evaluate_text_in, parse, Derived, SetSizes};
use openecraft_core::ext::{Report, ReportSteps};
use openecraft_core::format_lang::{find_function, Value};
use openecraft_core::forms::{Aggregate, ReportColumn, ReportDef, ReportRoot};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::netlist::Netlist;
use openecraft_core::params::Text;
use openecraft_core::properties::{device_place, find_symbol, keep_device_symbols, Object, PropDef};
use openecraft_core::schema::path::Node;
use openecraft_core::table::Table;
use openecraft_core::units::UnitGroup;
use openecraft_i18n::{tr_const, tr_fmt};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The report definitions of a project as reports named by them, for
/// [`openecraft_core::ext::Registry::report_source`]; `steps` are the code steps they may
/// name. A report looks its definition up by name in the project it runs on, so a later
/// version of the project runs the later definition. One that does not run (its formats, its
/// step that no plugin has or that failed) gives a table that says why ([`Table::failed`]):
/// an error would be shown as an empty report.
pub fn reports(prj: &Project, steps: &ReportSteps) -> Vec<Report> {
    prj.forms
        .report_defs
        .iter()
        .filter(|d| !d.name.is_empty())
        .map(|d| {
            let (name, steps) = (d.name.clone(), steps.clone());
            let title = if d.title.is_empty() { d.name.clone() } else { d.title.clone() };
            Report {
                name: d.name.clone(),
                title: Text::Owned(title),
                keywords: Vec::new(),
                run: Arc::new(move |prj: &Project, an: &Analysis| {
                    let table = match prj.forms.report_defs.iter().find(|d| d.name == name) {
                        Some(d) => run_with(prj, an, d, &steps),
                        None => Err(tr_fmt!("Unknown report: {}", name)),
                    };
                    Ok(table.unwrap_or_else(error_table))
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
    t.failed = true;
    t
}

/// The page index and item a row jumps to.
type Target = Option<(usize, u64)>;

/// What a row is evaluated at: an object, or an element of its set `ReportDef::each`.
type At = (Object, Option<Node>);

/// The table of a report definition after its code step (`ReportDef::code`), one of `steps`.
pub fn run_with(prj: &Project, an: &Analysis, def: &ReportDef, steps: &ReportSteps) -> Result<Table, String> {
    after_step(prj, an, def, run(prj, an, def)?, steps)
}

/// `table`, the rows of `def`, after its code step; without one as it is.
pub fn after_step(prj: &Project, an: &Analysis, def: &ReportDef, table: Table, steps: &ReportSteps) -> Result<Table, String> {
    if def.code.is_empty() {
        return Ok(table);
    }
    match steps.get(&def.code) {
        Some(step) => fitted(&def.code, step(prj, an, table)?, prj.pages.len()),
        None => Err(tr_fmt!("Unknown report step: {}", def.code)),
    }
}

/// The table of code step `step` as the views may read it: every row as long as the headers (one with more values is
/// refused: they would be lost), a width per column, a target per row on a page there is, and no column beyond the last.
fn fitted(step: &str, mut t: Table, pages: usize) -> Result<Table, String> {
    let n = t.headers.len();
    if let Some(row) = t.rows.iter().find(|r| r.len() > n) {
        return Err(tr_fmt!("The report step {} gave a row with {} values for {} columns", step, row.len(), n));
    }
    t.rows.iter_mut().for_each(|r| r.resize(n, String::new()));
    t.widths.resize(n, 1.0);
    t.widths.iter_mut().filter(|w| !w.is_finite() || **w <= 0.0).for_each(|w| *w = 1.0);
    t.targets.resize(t.rows.len(), None);
    t.targets.iter_mut().filter(|t| t.is_some_and(|(page, _)| page >= pages)).for_each(|t| *t = None);
    t.sum_rows = t.sum_rows.min(t.rows.len());
    for columns in [&mut t.tag_columns, &mut t.device_link_columns, &mut t.on_demand, &mut t.not_summed] {
        columns.retain(|c| *c < n);
    }
    t.units.retain(|(value, unit)| *value < n && *unit < n);
    t.tree_column = t.tree_column.filter(|c| *c < n);
    t.depth.resize(if t.tree_column.is_some() { t.rows.len() } else { 0 }, 0);
    Ok(t)
}

/// [`run`] on a project without its analysis: it is built only when the root needs it.
pub fn run_alone(prj: &Project, def: &ReportDef) -> Result<Table, String> {
    let an = if def.root.analysed() { Analysis::build(prj) } else { Analysis::default() };
    run(prj, &an, def)
}

/// The table of a report definition without its code step; a format that does not parse or names a property that
/// the objects of the root do not have is refused. `an` is the analysis of `prj`, read by roots that are
/// [`ReportRoot::analysed`].
pub fn run(prj: &Project, an: &Analysis, def: &ReportDef) -> Result<Table, String> {
    run_until(prj, an, def, &|| false)
}

/// Whether `def` can run: it names nothing this version does not know, its formats parse and name properties that the
/// objects of the root have. Reads no rows.
pub fn check(prj: &Project, def: &ReportDef) -> Result<(), String> {
    if let Some(name) = def.unknown() {
        return Err(tr_fmt!("The report definition uses {}, which this version of OpenECraft does not know: it may need a newer version", name));
    }
    for (i, f) in def.formats().enumerate().filter(|(_, f)| !f.trim().is_empty()) {
        parse(f).map_err(|e| describe(f, &e))?;
        let of_root = PropDef { class: def.root.class(), ..PropDef::default() };
        if let Some(error) = check_def_with(prj, &of_root, &def.at_object(i, f).0, &SetSizes::default()).errors.into_iter().next() {
            return Err(error);
        }
    }
    Ok(())
}

/// [`run`] for a job beside the window: ends soon once `cancelled`, with an error or a table that is no use.
pub fn run_until(prj: &Project, an: &Analysis, def: &ReportDef, cancelled: &dyn Fn() -> bool) -> Result<Table, String> {
    check(prj, def)?;
    let derived = match def.root {
        ReportRoot::Net => Some(DerivedRows::nets(prj, &an.netlist)),
        _ => None,
    };
    let _kept = keep_device_symbols(prj);
    let eval = |(obj, element): &At, text: &str| -> Value {
        if cancelled() {
            return Value::Empty;
        }
        let found = match element {
            None => evaluate_text_in(prj, derived.as_ref().map(|d| d as &dyn Derived), obj, text),
            Some(element) => evaluate_at(prj, obj, element, text),
        };
        match found {
            Ok(c) => c.value,
            Err(e) => Value::Error(describe(text, &e)),
        }
    };
    let each = def.each.trim();
    let mut rows: Vec<(At, Target, Vec<Value>)> = Vec::new();
    for (obj, target) in objects(prj, &def.root, derived.as_ref()) {
        if cancelled() {
            return Err(String::new());
        }
        let whole = (obj, None);
        if !def.filter.trim().is_empty() && !eval(&whole, &def.filter).truth() {
            continue;
        }
        let ats: Vec<(At, Target)> = if each.is_empty() {
            vec![(whole, target)]
        } else {
            let obj = whole.0;
            // A set that fails is said: without its rows the report would look complete.
            let found = elements(prj, &obj, each).map_err(|e| format!("{}: {e}", obj.title(prj)))?;
            found.into_iter().map(|n| (element_place(prj, &n).or(target), n)).map(|(target, n)| ((obj.clone(), Some(n)), target)).collect()
        };
        for (at, target) in ats {
            let keys = def.sorts.iter().map(|s| eval(&at, &s.format)).collect();
            rows.push((at, target, keys));
        }
    }
    let by_value: Vec<bool> = (0..def.sorts.len()).map(|i| all_amounts(rows.iter().map(|r| &r.2[i]))).collect();
    rows.sort_by(|a, b| {
        let keys = def.sorts.iter().zip(&by_value).zip(a.2.iter().zip(&b.2));
        keys.map(|((s, by), (x, y))| if s.descending { compare(y, x, *by) } else { compare(x, y, *by) }).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    });
    // Each row of the table: its target and the objects it stands for.
    let mut groups: Vec<(Target, Vec<&At>)> = Vec::new();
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
    let cell = |c: &ReportColumn, objs: &[&At], total: bool| -> String {
        if c.aggregate == Some(Aggregate::Count) {
            return objs.len().to_string();
        }
        if c.format.trim().is_empty() {
            return String::new();
        }
        let values = || objs.iter().map(|o| eval(o, &c.format));
        match &c.aggregate {
            None if total => String::new(),
            None => objs.first().map(|o| eval(o, &c.format).text()).unwrap_or_default(),
            Some(Aggregate::List) => {
                let mut seen: HashSet<String> = HashSet::new();
                items(values()).iter().filter(|v| seen.insert(key(v))).map(Value::text).collect::<Vec<_>>().join(", ")
            }
            Some(a) => combine(a.clone(), values().collect()).text(),
        }
    };
    let mut cells: Vec<Vec<String>> = groups.iter().map(|(_, objs)| def.columns.iter().map(|c| cell(c, objs, false)).collect()).collect();
    let mut targets: Vec<Option<(usize, u64)>> = groups.iter().map(|g| g.0).collect();
    // A report without rows has nothing to add up.
    let total = def.total && !rows.is_empty();
    if total {
        let all: Vec<&At> = rows.iter().map(|r| &r.0).collect();
        cells.push(def.columns.iter().map(|c| cell(c, &all, true)).collect());
        targets.push(None);
    }
    let shown: Vec<usize> = (0..def.columns.len()).filter(|&i| !def.columns[i].optional || cells.iter().any(|r| !r[i].is_empty())).collect();
    let mut t = Table::new(shown.iter().map(|&i| def.columns[i].header.clone()));
    t.widths = shown.iter().map(|&i| if def.columns[i].width > 0.0 { def.columns[i].width } else { 1.0 }).collect();
    for (target, row) in targets.into_iter().zip(cells) {
        t.push(shown.iter().map(|&i| row[i].clone()).collect(), target);
    }
    t.tag_columns = shown.iter().enumerate().filter(|(_, &i)| def.columns[i].tags).map(|(k, _)| k).collect();
    t.device_link_columns = shown.iter().enumerate().filter(|(_, &i)| def.columns[i].device_links).map(|(k, _)| k).collect();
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

/// The place a row about an element of a set jumps to, if it has one of its own.
fn element_place(prj: &Project, element: &Node) -> Target {
    match element {
        Node::Pin { symbol: id, .. } | Node::Object(Object::Function(id)) => find_symbol(prj, *id).map(|(page, s)| (page, s.id)),
        Node::Object(Object::Device(tag)) => device_place(prj, tag),
        Node::Object(Object::Page(id)) => prj.pages.iter().position(|p| p.id == *id).map(|i| (i, 0)),
        Node::Object(_) | Node::PartReference { .. } => None,
    }
}

/// The objects of a kind in the order of the project, each with the place a row jumps to;
/// `derived` are the rows of an analysed root.
fn objects(prj: &Project, root: &ReportRoot, derived: Option<&DerivedRows>) -> Vec<(Object, Option<(usize, u64)>)> {
    match root {
        ReportRoot::Page => prj.pages.iter().enumerate().map(|(i, p)| (Object::Page(p.id), Some((i, 0)))).collect(),
        ReportRoot::Function => prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (Object::Function(s.id), Some((i, s.id))))).collect(),
        ReportRoot::Device => prj
            .all_tags()
            .into_iter()
            .map(|t| {
                let target = device_place(prj, &t);
                (Object::Device(t), target)
            })
            .collect(),
        // A cable leads to its first definition line.
        ReportRoot::Cable => {
            let mut lines: HashMap<&str, (usize, u64)> = HashMap::new();
            for (i, d) in prj.pages.iter().enumerate().flat_map(|(i, p)| p.cable_defs.iter().map(move |d| (i, d))) {
                lines.entry(&d.cable).or_insert((i, d.id));
            }
            prj.cables.iter().map(|c| (Object::Cable(c.tag.clone()), lines.get(c.tag.as_str()).copied())).collect()
        }
        ReportRoot::Part => prj.parts.iter().map(|p| (Object::Part(p.number.clone()), None)).collect(),
        ReportRoot::Unknown(_) => Vec::new(),
        ReportRoot::Net => derived.map(|d| (0..d.rows.len()).map(|i| (Object::Derived(d.kind, i as u32), d.rows[i].1)).collect()).unwrap_or_default(),
    }
}

/// The rows of an analysed root, built once per run from the parts of the analysis it reads:
/// the properties of each by name.
pub struct DerivedRows {
    kind: DerivedKind,
    rows: Vec<(Vec<(&'static str, String)>, Target)>,
}

impl Derived for DerivedRows {
    fn value(&self, obj: &Object, names: &[String]) -> Option<Value> {
        let Object::Derived(kind, i) = obj else { return None };
        let name = match names {
            [k] => k,
            [of, k] if *of == kind.key() => k,
            _ => return None,
        };
        let (values, _) = self.rows.get(*i as usize).filter(|_| *kind == self.kind)?;
        let (_, v) = values.iter().find(|(k, _)| *k == name.as_str())?;
        Some(if v.is_empty() { Value::Empty } else { Value::Text(v.clone()) })
    }
}

impl DerivedRows {
    /// The nets of a netlist in the natural order of their names: `name`, `named` (`true` or
    /// empty), `type` (of a defined potential), `voltage`, `color`, `cross_section`,
    /// `connection_points` (the tagged pins) and `pages`.
    pub fn nets(prj: &Project, nl: &Netlist) -> Self {
        let mut nets: Vec<_> = nl.nets.iter().collect();
        nets.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        let rows = nets
            .into_iter()
            .map(|net| {
                let (pins, pages) = crate::reports::potential_cells(prj, net);
                let defined = prj.potential(&net.name);
                let def = defined.cloned().unwrap_or_default();
                let values = vec![
                    ("name", net.name.clone()),
                    ("named", if net.named { "true".into() } else { String::new() }),
                    ("type", defined.map(|_| def.kind.title().to_string()).unwrap_or_default()),
                    ("voltage", def.voltage),
                    ("color", def.color),
                    ("cross_section", def.cross_section),
                    ("connection_points", pins),
                    ("pages", pages),
                ];
                (values, None)
            })
            .collect();
        DerivedRows { kind: DerivedKind::Net, rows }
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
