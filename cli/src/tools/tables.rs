//! Table tools: the round trip through a CSV or Excel file (`table_get` is a tool of `openecraft_api::output`,
//! shared with the editor).

use super::{edit_copy, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::netlist::Netlist;
use openecraft_core::tables;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use openecraft_api::builtin::tables::{KIND, kind};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "table_import",
        help: tr_const!("Applies a CSV or Excel file (.xlsx) exported with table_get (and changed in a spreadsheet): the changed cells are set"),
        params: &[KIND, param("path", Kind::Str, tr_const!("CSV or Excel file"))],
        needs_project: true,
        run: table_import,
    },
];

fn table_import(s: &mut Session, a: &Args) -> Result<Value, String> {
    let kind = kind(a)?;
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    edit_copy(s, "table_import", |prj| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let (n, problems) = tables::apply_file(prj, &nl, &open, kind, &bytes)?;
        Ok(json!({ "changed": n, "problems": problems }))
    })
}

#[cfg(test)]
mod tests;
