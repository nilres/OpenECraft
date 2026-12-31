//! Schemes of the tables: which columns a file of a table has, in which order and under which headings, and
//! which of them only inform. A scheme is an export profile of the exporter [`XLSX`] or [`CSV`]; the file it
//! writes is read back with it.

use super::{column_count, column_index, creates, exported, filter_rows, property_columns, rows_in, Row, TableKind, ViewUnits};
use crate::model::integration::ExportProfile;
use crate::model::Project;
use crate::netlist::Netlist;
use crate::params::Args;
use crate::properties::{self, Object};
use crate::tag_form::{self, Part};
use crate::translation;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashMap;

/// The exporters whose profiles are schemes of a table.
pub const XLSX: &str = "table";
pub const CSV: &str = "table_csv";

/// A column of a scheme.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemeColumn {
    /// Index of the column in the table, its property columns after the built-in ones.
    pub index: usize,
    /// A heading of its own (none: the name of the column in the language of the file).
    pub heading: Option<String>,
    /// Only for reading: what a file has in it is not applied.
    pub information: bool,
}

/// The columns of a file of the table `kind`.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub kind: TableKind,
    pub columns: Vec<SchemeColumn>,
    /// The rows of the file ([`filter_rows`]); empty: all.
    pub filter: String,
    /// The language of the headings and texts; empty: the source language of the project.
    pub language: String,
}

fn names(list: &str) -> impl Iterator<Item = &str> {
    list.split(';').map(str::trim).filter(|n| !n.is_empty())
}

impl Scheme {
    /// `columns`: names or property keys separated by `;`, each with a heading of its own after `=` (empty: all
    /// columns); `information`: those that only inform.
    pub fn new(prj: &Project, table: &str, columns: &str, information: &str, filter: &str) -> Result<Scheme, String> {
        let kind = TableKind::from_key(table).ok_or_else(|| tr_fmt!("Unknown table: {}", table))?;
        let index = |name: &str| column_index(prj, kind, name).ok_or_else(|| tr_fmt!("Unknown column: {}", name));
        let information = names(information).map(index).collect::<Result<Vec<_>, _>>()?;
        let mut out: Vec<SchemeColumn> = Vec::new();
        for entry in names(columns) {
            let (name, heading) = entry.split_once('=').map_or((entry, ""), |(n, h)| (n.trim(), h.trim()));
            let index = index(name)?;
            if out.iter().any(|c| c.index == index) {
                return Err(tr_fmt!("The scheme has the column {} twice", name));
            }
            out.push(SchemeColumn { index, heading: Some(heading.to_string()).filter(|h| !h.is_empty()), information: information.contains(&index) });
        }
        if out.is_empty() {
            out = (0..column_count(prj, kind)).map(|index| SchemeColumn { index, heading: None, information: information.contains(&index) }).collect();
        }
        Ok(Scheme { kind, columns: out, filter: filter.trim().to_string(), language: String::new() })
    }

    /// The scheme the arguments of the exporters describe.
    pub fn of_args(prj: &Project, a: &Args) -> Result<Scheme, String> {
        let text = |n: &str| a.str(n).unwrap_or_default();
        let table = a.str("table").filter(|t| !t.trim().is_empty()).unwrap_or(TableKind::Devices.key());
        Scheme::new(prj, table, text("columns"), text("information"), text("filter"))
    }

    /// The scheme an export profile describes.
    pub fn of_profile(prj: &Project, p: &ExportProfile) -> Result<Scheme, String> {
        if !is_scheme(p) {
            return Err(tr_fmt!("The export profile {} is no scheme of a table", p.name));
        }
        let text = |n: &str| p.options.get(n).map(String::as_str).unwrap_or_default();
        let scheme = Scheme::new(prj, text("table"), text("columns"), text("information"), text("filter"))?;
        Ok(Scheme { language: p.language.clone(), ..scheme })
    }

    /// The headings in the language of the interface, without that of the key. Two alike are an error: the file
    /// could not be read back.
    pub fn headings(&self, prj: &Project) -> Result<Vec<String>, String> {
        let properties = property_columns(prj, self.kind, &ViewUnits::new());
        let built_in = self.kind.columns();
        let name = |i: usize| built_in.get(i).map_or_else(|| properties.get(i - built_in.len()).map(|c| c.name.clone()).unwrap_or_default(), |c| tr(c.name).to_string());
        let mut out: Vec<String> = Vec::new();
        for c in &self.columns {
            let heading = c.heading.clone().unwrap_or_else(|| name(c.index));
            if out.iter().any(|h| h.eq_ignore_ascii_case(&heading)) || heading.eq_ignore_ascii_case("Key") {
                return Err(tr_fmt!("Two columns of the scheme have the heading {}", heading));
            }
            out.push(heading);
        }
        Ok(out)
    }

    /// The file as rows of cells: the headings, then the rows the filter keeps, each after its key.
    pub fn export(&self, prj: &Project, nl: &Netlist, open: &Netlist) -> Result<Vec<Vec<String>>, String> {
        let all = rows_in(prj, nl, open, self.kind, &ViewUnits::new());
        let mut out = vec![std::iter::once("Key".to_string()).chain(self.headings(prj)?).collect::<Vec<_>>()];
        for r in filter_rows(prj, self.kind, &all, &self.filter)? {
            let cells = self.columns.iter().map(|c| r.cells.get(c.index).map(|c| exported(c)).unwrap_or_default());
            out.push(std::iter::once(exported(&r.key)).chain(cells).collect());
        }
        Ok(out)
    }

    /// What a file written with the scheme is read by.
    pub(super) fn reading(&self, prj: &Project, nl: &Netlist, open: &Netlist) -> Result<Reading, String> {
        let source = &prj.languages.source;
        let language = if self.language.is_empty() { source } else { &self.language };
        let (headings, rows) = translation::with_language(prj, language, |p| {
            let rows = (language != source).then(|| rows_in(p, nl, open, self.kind, &ViewUnits::new()));
            (self.headings(p), rows.unwrap_or_default())
        });
        Ok(Reading { headings: headings?, columns: self.columns.clone(), written: rows.into_iter().map(|r: Row| (r.key, r.cells)).collect() })
    }

    /// Whether a new row of a file of the scheme can make a new object: it needs the designation.
    pub fn creates(&self) -> bool {
        creates(self.kind) && self.columns.iter().any(|c| c.index == 0 && !c.information)
    }
}

/// Whether an export profile is a scheme of a table.
pub fn is_scheme(p: &ExportProfile) -> bool {
    p.exporter == XLSX || p.exporter == CSV
}

/// The schemes of the table `kind` among the export profiles of the project.
pub fn schemes(prj: &Project, kind: TableKind) -> Vec<&ExportProfile> {
    crate::interchange::profiles(prj).into_iter().filter(|p| is_scheme(p) && p.options.get("table").is_some_and(|t| TableKind::from_key(t) == Some(kind))).collect()
}

/// The `table` of the schemes of the table of objects (roadmap F11.3): its columns are property keys and parts of the
/// tag ([`Part::column`]), its rows are chosen by the user.
pub const OBJECTS: &str = "objects";

fn is_of_objects(table: Option<&str>) -> bool {
    table.is_some_and(|t| t.trim().eq_ignore_ascii_case(OBJECTS))
}

/// The keys of the columns of such a scheme, each with its own heading (empty: its title).
fn read_object_columns(prj: &Project, columns: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for entry in names(columns) {
        let (key, heading) = entry.split_once('=').map_or((entry, ""), |(k, h)| (k.trim(), h.trim()));
        if Part::of_column(key).is_none() && properties::valid_key(prj, key).is_none() {
            return Err(tr_fmt!("Unknown column: {}", key));
        }
        if out.iter().any(|c| c.0 == key) {
            return Err(tr_fmt!("The scheme has the column {} twice", key));
        }
        out.push((key.to_string(), heading.to_string()));
    }
    if out.is_empty() {
        return Err(tr("The scheme needs a column").to_string());
    }
    Ok(out)
}

/// The schemes of the table of objects among the export profiles of the project.
pub fn object_schemes(prj: &Project) -> Vec<&ExportProfile> {
    crate::interchange::profiles(prj).into_iter().filter(|p| is_scheme(p) && is_of_objects(p.options.get("table").map(String::as_str))).collect()
}

/// The columns of a scheme of the table of objects.
pub fn object_columns(prj: &Project, p: &ExportProfile) -> Result<Vec<(String, String)>, String> {
    read_object_columns(prj, p.options.get("columns").map(String::as_str).unwrap_or_default())
}

/// The export profile that keeps `columns` (key and heading) of the table of objects as the scheme `name`; what else a
/// scheme of this name states stays.
pub fn object_profile(prj: &Project, name: &str, columns: &[(String, String)]) -> Result<ExportProfile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("An export profile needs a name").to_string());
    }
    let old = crate::interchange::profile(prj, name).ok();
    if old.is_some_and(|p| !object_schemes(prj).iter().any(|s| s.name == p.name)) {
        return Err(tr_fmt!("The export profile {} is no scheme of this table", name));
    }
    if let Some((_, h)) = columns.iter().find(|c| c.1.contains(';')) {
        return Err(tr_fmt!("A heading cannot contain {}: {}", ";", h));
    }
    let entry = |(key, heading): &(String, String)| if heading.trim().is_empty() { key.clone() } else { format!("{key}={}", heading.trim()) };
    let list = columns.iter().map(entry).collect::<Vec<_>>().join(";");
    read_object_columns(prj, &list)?;
    let mut p = old.cloned().unwrap_or_else(|| ExportProfile { name: name.to_string(), exporter: XLSX.into(), ..Default::default() });
    p.options.insert("table".into(), OBJECTS.into());
    p.options.insert("columns".into(), list);
    Ok(p)
}

/// The title of a column of the table of objects without a heading of its own.
pub fn object_title(prj: &Project, key: &str) -> String {
    match Part::of_column(key) {
        Some(part) => tr_fmt!("Tag: {}", part.title()),
        None => properties::valid_key(prj, key).map_or_else(|| key.to_string(), |d| d.title_of(key)),
    }
}

/// The table of objects as rows of cells: every device, cable and placed function that has one of the columns.
fn export_objects(prj: &Project, columns: &[(String, String)]) -> Vec<Vec<String>> {
    let cables = prj.cables.iter().map(|c| (format!("cable:{}", c.tag), Object::Cable(c.tag.clone())));
    let functions = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| !s.tag.is_empty() && !s.is_placement() && !s.is_cable_symbol());
    let functions: Vec<&crate::model::SymbolInst> = functions.collect();
    let tags: std::collections::BTreeSet<&String> = prj.devices.keys().chain(functions.iter().map(|s| &s.tag)).filter(|t| prj.cable(t).is_none()).collect();
    let devices = tags.into_iter().map(|t| (format!("device:{t}"), Object::Device(t.clone())));
    let functions = functions.iter().map(|s| (format!("function:{}", s.id), Object::Function(s.id)));
    let (names, objects): (Vec<String>, Vec<Object>) = devices.chain(cables).chain(functions).unzip();
    let keys: Vec<String> = columns.iter().map(|c| c.0.clone()).collect();
    let heading = |(key, h): &(String, String)| if h.is_empty() { object_title(prj, key) } else { h.clone() };
    let mut out = vec![std::iter::once("Key".to_string()).chain(columns.iter().map(heading)).collect::<Vec<_>>()];
    for (name, cells) in names.iter().zip(tag_form::table(prj, &objects, &keys)).filter(|(_, c)| c.iter().any(Option::is_some)) {
        out.push(std::iter::once(exported(name)).chain(cells.into_iter().map(|c| c.map(|c| exported(&c.value)).unwrap_or_default())).collect());
    }
    out
}

/// The title and the rows of cells of the file the arguments of the exporters describe.
pub fn file(prj: &Project, nl: &Netlist, open: &Netlist, a: &Args) -> Result<(String, Vec<Vec<String>>), String> {
    if is_of_objects(a.str("table")) {
        let columns = read_object_columns(prj, a.str("columns").unwrap_or_default())?;
        return Ok((tr("Table of objects").to_string(), export_objects(prj, &columns)));
    }
    let scheme = Scheme::of_args(prj, a)?;
    Ok((scheme.kind.title().to_string(), scheme.export(prj, nl, open)?))
}

/// How the columns of a file are found that a scheme has written.
pub(super) struct Reading {
    headings: Vec<String>,
    columns: Vec<SchemeColumn>,
    /// By key, the cells as the scheme writes them in another language than that of the project.
    written: HashMap<String, Vec<String>>,
}

impl Reading {
    /// The column under a heading: that of the scheme, else its name or key in the table.
    pub(super) fn column(&self, prj: &Project, kind: TableKind, heading: &str) -> Option<usize> {
        let heading = heading.trim();
        let of_scheme = self.headings.iter().position(|h| h.trim().eq_ignore_ascii_case(heading)).map(|i| self.columns[i].index);
        of_scheme.or_else(|| column_index(prj, kind, heading).filter(|i| self.columns.iter().any(|c| c.index == *i)))
    }

    pub(super) fn informs(&self, column: usize) -> bool {
        self.columns.iter().any(|c| c.index == column && c.information)
    }

    /// The cell as the file got it, when that is a translation of the project's.
    pub(super) fn translated(&self, row: &Row, column: usize) -> Option<&str> {
        let cell = self.written.get(&row.key)?.get(column)?;
        (row.cells.get(column) != Some(cell)).then_some(cell)
    }
}

#[cfg(test)]
mod tests;
