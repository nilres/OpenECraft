//! The output of report pages into other projects (the report blocks and schemes are
//! commands of the built-in plugin `report_blocks`).

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::report_blocks;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "output_reports",
        help: tr_const!("Outputs report pages as fixed pages into another project file; pages output from this project before are replaced"),
        params: &[
            param("target", Kind::Str, tr_const!("Project file that gets the pages")),
            optional("block", Kind::Str, tr_const!("Only the pages of this report block; default all report pages")),
        ],
        needs_project: true,
        run: output_reports,
    },
];

fn output_reports(s: &mut Session, a: &Args) -> Result<Value, String> {
    let an = s.analysis()?;
    let prj = s.project()?;
    let target = a.req("target");
    let block = a.str("block");
    if let Some(b) = block.filter(|b| !prj.report_blocks.iter().any(|x| x.name == *b)) {
        return Err(tr_fmt!("No report block named {}", b));
    }
    let pages = report_blocks::report_pages(prj, block);
    let text = std::fs::read_to_string(target).map_err(|e| tr_fmt!("Cannot read {}: {}", target, openecraft_i18n::io_error(&e)))?;
    // Not `Project::from_json`: that registers the symbols of the other project.
    let mut other = openecraft_core::model::Project::read_json(&text)?;
    let before = other.clone();
    let n = report_blocks::output_to_project(prj, &an, &pages, &mut other)?;
    openecraft_core::signoff::settle_file(&before, &mut other, &s.program_name(), "")?;
    std::fs::write(target, other.checked_json()?).map_err(|e| tr_fmt!("Cannot write {}: {}", target, openecraft_i18n::io_error(&e)))?;
    Ok(json!({ "target": target, "pages": n }))
}

#[cfg(test)]
mod tests;
