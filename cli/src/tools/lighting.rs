//! Lighting tools: the light distribution of a luminaire from the file of its
//! manufacturer. What the lighting calculation knows of rooms and luminaires is set by
//! the commands of the plugin `lighting` (`openecraft_api::builtin::lighting`).

use super::{edit_copy, Args, Tool};
use crate::session::Session;
use openecraft_api::params::{param, Kind};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::Value;

pub static TOOLS: &[Tool] = &[Tool {
    name: "import_photometry",
    help: tr_const!("Gives a part of the project the light distribution of its manufacturer from an EULUMDAT (.ldt) or IES (.ies) file; the lighting calculation uses it for every luminaire with this part"),
    params: &[param("path", Kind::Str, tr_const!("LDT or IES file")), param("part", Kind::Str, tr_const!("Part number of the luminaire"))],
    needs_project: true,
    run: import_photometry,
}];

fn import_photometry(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let name = std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
    let light = openecraft_core::parts::parse_photometry(&name, &bytes)?;
    edit_copy(s, "import_photometry", |prj| {
        let number = a.req("part");
        openecraft_core::lighting::set_part_light(prj, number, Some(light))?;
        Ok(openecraft_api::builtin::lighting::part_json(prj, number))
    })
}

#[cfg(test)]
mod tests;
