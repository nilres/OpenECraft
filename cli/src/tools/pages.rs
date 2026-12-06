//! Page tools: list, show, add, change and delete pages.

use super::common::*;
use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_dwg::dwg;
use openecraft_pdf::pdf_comments;
use openecraft_dxf::dxf_import;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "import_dxf",
        help: tr_const!("Imports a DXF drawing as graphics (lines, arcs, texts, blocks) on a new schematic page"),
        params: &[
            param("path", Kind::Str, tr_const!("DXF file")),
            optional("after", Kind::Str, tr_const!("Insert after this page (default: at the end)")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("fit", Kind::Bool, tr_const!("Scale drawings down that do not fit on the page (default: true)")),
            optional("symbols", Kind::Bool, tr_const!("Turn blocks into symbols and their attributes into device tag and properties (default: false)")),
            optional("attributes", Kind::Str, tr_const!("Attribute mapping for symbols, e.g. NAME=tag,DESC=function_text,PN=part,RATING=device.technical (default: TAG/NAME to the tag, DESC to the function text, …)")),
        ],
        needs_project: true,
        run: import_drawing,
    },
    Tool {
        name: "import_dwg",
        help: tr_const!("Imports a DWG drawing (AutoCAD R12 … 2018) as graphics (lines, arcs, texts, blocks) on a new schematic page"),
        params: &[
            param("path", Kind::Str, tr_const!("DWG file")),
            optional("after", Kind::Str, tr_const!("Insert after this page (default: at the end)")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("fit", Kind::Bool, tr_const!("Scale drawings down that do not fit on the page (default: true)")),
            optional("symbols", Kind::Bool, tr_const!("Turn blocks into symbols and their attributes into device tag and properties (default: false)")),
            optional("attributes", Kind::Str, tr_const!("Attribute mapping for symbols, e.g. NAME=tag,DESC=function_text,PN=part,RATING=device.technical (default: TAG/NAME to the tag, DESC to the function text, …)")),
        ],
        needs_project: true,
        run: import_drawing,
    },
    Tool {
        name: "import_pdf_comments",
        help: tr_const!("Imports the comments a reviewer made in a PDF export of the project (notes, text boxes, highlights, shapes, replies) into the review layer; comments imported before are skipped"),
        params: &[
            param("path", Kind::Str, tr_const!("PDF file with comments")),
            optional("author", Kind::Str, tr_const!("Author of comments without one (default: the user name)")),
        ],
        needs_project: true,
        run: import_pdf_comments,
    },
];

fn import_pdf_comments(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let author = a.str("author").map(String::from).unwrap_or(user);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let r = pdf_comments::import(s.legacy_mut()?, &bytes, &author, &openecraft_parts::date_from_unix(secs))?;
    Ok(json!({ "comments": r.comments, "replies": r.replies, "markups": r.markups, "skipped": r.skipped, "outside": r.outside }))
}

/// `import_dxf` and `import_dwg`: the format is told apart by the content.
fn import_drawing(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let prj = s.legacy_mut()?;
    let after = match a.str("after") {
        Some(n) => page_index(prj, n)?,
        None => prj.pages.len() - 1,
    };
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let description = a.str("description").map(String::from).unwrap_or_else(|| file.rsplit_once('.').map(|x| x.0).unwrap_or(file).to_string());
    let fit = a.0.get("fit").and_then(Value::as_bool).unwrap_or(true);
    let symbols = match (a.0.get("symbols").and_then(Value::as_bool).unwrap_or(false), a.str("attributes")) {
        (_, Some(map)) => Some(dxf_import::AttMap::parse(map)?),
        (true, None) => Some(dxf_import::AttMap::default()),
        (false, None) => None,
    };
    let r = dwg::import_drawing(prj, &bytes, &description, after, dxf_import::DxfOptions { fit, symbols })?;
    let mut v = page_json(&prj.pages[r.page]);
    v["lines"] = json!(r.lines);
    v["shapes"] = json!(r.shapes);
    v["texts"] = json!(r.texts);
    v["symbols"] = json!(r.symbols);
    v["layers"] = json!(r.layers);
    v["scale"] = json!(r.scale);
    v["source_bounds"] = json!({ "min": r.source_min, "max": r.source_max });
    v["page_origin"] = json!(r.page_origin);
    v["not_imported"] = json!(r.skipped);
    Ok(v)
}

#[cfg(test)]
mod tests;
