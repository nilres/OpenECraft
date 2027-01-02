//! Schemes of the tables: which columns a file of a table has, in which order and under which headings, and
//! which of them only inform. A scheme is an export profile of the exporter [`XLSX`] or [`CSV`]; the file it
//! writes is read back with it.

use super::{column_count, column_index, creates, exported, filter_rows, property_columns, rows_in, Row, TableKind, ViewUnits};
use crate::model::integration::ExportProfile;
use crate::model::Project;
use crate::netlist::Netlist;
use crate::params::Args;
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
        let scheme = Scheme::new(prj, table_of(p), text("columns"), text("information"), text("filter"))?;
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

/// The key of the table of a scheme: the devices when it names none, as its export has them.
fn table_of(p: &ExportProfile) -> &str {
    p.options.get("table").map(|t| t.trim()).filter(|t| !t.is_empty()).unwrap_or(TableKind::Devices.key())
}

/// The schemes of the table `kind` among the export profiles of the project.
pub fn schemes(prj: &Project, kind: TableKind) -> Vec<&ExportProfile> {
    crate::interchange::profiles(prj).into_iter().filter(|p| is_scheme(p) && TableKind::from_key(table_of(p)) == Some(kind)).collect()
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
