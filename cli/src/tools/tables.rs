//! Table tools: devices, connections and terminals as rows to read and change in bulk,
//! and the CSV round trip.

use super::{edit_copy, optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::netlist::Netlist;
use openecraft_core::tables::{self};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Map, Value};
use openecraft_api::builtin::tables::{KIND, kind};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "table_get",
        help: tr_const!("Shows a table (devices, connections, terminals, cables, plugs, PLC, pages or parts) with its rows; the key of a row is used to change it"),
        params: &[KIND, optional("filter", Kind::Str, tr_const!("Only rows containing this text, or rows whose property satisfies a comparison such as power > 2 kW")), optional("path", Kind::Str, tr_const!("Write the table as CSV to this file")),
            optional("units", Kind::Object, tr_const!("Units of the quantity columns of defined properties, e.g. {\"user.drive_power\": \"W\"}")),
        ],
        needs_project: true,
        run: table_get,
    },
    Tool {
        name: "table_import",
        help: tr_const!("Applies a CSV exported with table_get (and changed in a spreadsheet): the changed cells are set"),
        params: &[KIND, param("path", Kind::Str, tr_const!("CSV file"))],
        needs_project: true,
        run: table_import,
    },
];

fn table_get(s: &mut Session, a: &Args) -> Result<Value, String> {
    let prj = s.project()?;
    let kind = kind(a)?;
    let units: tables::ViewUnits = a.value("units").and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
    let all = tables::rows_in(prj, &Netlist::build(prj, true), &Netlist::build(prj, false), kind, &units);
    let rows: Vec<tables::Row> = tables::filter_rows(prj, kind, &all, a.str("filter").unwrap_or(""))?.into_iter().cloned().collect();
    if let Some(path) = a.str("path") {
        let csv = tables::to_csv(prj, kind, &rows);
        std::fs::write(path, &csv).map_err(|e| tr_fmt!("Cannot write {}: {}", path, openecraft_i18n::io_error(&e)))?;
        return Ok(json!({ "path": path, "rows": rows.len() }));
    }
    let columns = kind.columns();
    let extra = tables::property_columns(prj, kind, &units);
    let names: Vec<&str> = columns.iter().map(|c| c.name).chain(extra.iter().map(|c| c.name.as_str())).collect();
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut m = Map::new();
            m.insert("key".into(), json!(r.key));
            for (name, cell) in names.iter().zip(&r.cells) {
                m.insert((*name).into(), json!(cell));
            }
            if r.locked {
                m.insert("locked".into(), json!(true));
            }
            Value::Object(m)
        })
        .collect();
    Ok(json!({ "columns": columns.iter().map(|c| json!({ "name": c.name, "editable": c.editable })).chain(extra.iter().map(|c| json!({ "name": c.name, "editable": true, "property": c.key, "unit": c.unit }))).collect::<Vec<_>>(), "rows": rows }))
}

fn table_import(s: &mut Session, a: &Args) -> Result<Value, String> {
    let kind = kind(a)?;
    let path = a.req("path");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    edit_copy(s, "table_import", |prj| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let (n, problems) = tables::apply_csv(prj, &nl, &open, kind, &text)?;
        Ok(json!({ "changed": n, "problems": problems }))
    })
}

#[cfg(test)]
mod tests;
