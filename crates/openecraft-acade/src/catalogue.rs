//! The catalogue of a project (`<project>_cat.mdb`): one table for each family of devices.

use openecraft_import::jet::{Database, Row};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const TECHNICAL: [&str; 6] = ["TYPE1", "TYPE2", "SERIES", "TYPE", "MISCELLANEOUS1", "MISCELLANEOUS2"];

/// The rows of each manufacturer and order number with their tables.
pub type Rows = HashMap<(String, String), Vec<(String, Row)>>;

fn text(row: &Row, column: &str) -> String {
    match row.get(column) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    }
}

pub fn read(data: &[u8]) -> Result<Rows, String> {
    let db = Database::open(data)?;
    let mut out = Rows::new();
    for table in db.names().filter(|n| !n.starts_with('_')) {
        for row in db.table(table)?.map(|t| t.0).unwrap_or_default() {
            let (maker, number) = (text(&row, "MANUFACTURER"), text(&row, "CATALOG"));
            if !maker.is_empty() && !number.is_empty() {
                out.entry((maker, number)).or_default().push((table.to_owned(), row));
            }
        }
    }
    Ok(out)
}

/// A file on a server or drive by its name only.
fn without_folder(value: &str) -> &str {
    let drive = value.as_bytes().get(1..3).is_some_and(|b| b[0] == b':' && matches!(b[1], b'\\' | b'/')) && value.as_bytes()[0].is_ascii_alphabetic();
    if value.starts_with("\\\\") || drive || value.to_lowercase().starts_with("file:") {
        value.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("")
    } else {
        value
    }
}

/// Fills what a part has not yet: only what all rows of its manufacturer and order number say alike.
/// `None` where the catalogue does not have it, else how many rows it has.
pub fn complete(part: &mut Value, rows: &Rows) -> Option<usize> {
    let field = |part: &Value, k: &str| part.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let found = rows.get(&(field(part, "manufacturer"), field(part, "order_number")))?;
    let columns: BTreeSet<&String> = found.iter().flat_map(|r| r.1.keys()).filter(|c| !matches!(c.as_str(), "CATALOG" | "MANUFACTURER" | "RECNUM")).collect();
    let agreed: BTreeMap<&str, String> = columns.into_iter().filter_map(|c| {
        let first = text(&found[0].1, c);
        (!first.is_empty() && found.iter().all(|r| text(&r.1, c) == first)).then(|| (c.as_str(), without_folder(&first).to_owned()))
    }).collect();
    let mut set = |key: &str, value: String| {
        if !value.is_empty() && field(part, key).is_empty() {
            part[key] = json!(value);
        }
    };
    set("description", agreed.get("DESCRIPTION").or(agreed.get("ERP DESCRIPTION")).cloned().unwrap_or_default());
    set("tech_data", TECHNICAL.iter().filter_map(|c| Some(format!("{c}: {}", agreed.get(c)?))).collect::<Vec<_>>().join("\n"));
    let tables: BTreeSet<&str> = found.iter().map(|r| r.0.as_str()).collect();
    part["source_data"]["acade.catalogue"] = json!({ "table": tables.into_iter().collect::<Vec<_>>().join(", "), "fields": agreed });
    Some(found.len())
}
