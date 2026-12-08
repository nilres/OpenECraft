//! PLC hardware tools: stations with racks and modules, bus systems and their port
//! connections, device descriptions, automatic configuration and AutomationML import.

use super::{edit_copy, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::devdesc;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use openecraft_api::builtin::plc::description_json;

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "import_device_descriptions",
        help: tr_const!("Imports device descriptions from a GSDML (PROFINET) or ESI (EtherCAT) file into the project"),
        params: &[param("path", Kind::Str, tr_const!("GSDML or ESI file"))],
        needs_project: true,
        run: import_device_descriptions,
    },
    Tool {
        name: "import_aml",
        help: tr_const!("Imports a PLC hardware configuration from AutomationML (e.g. exported from TIA Portal): stations, modules, addresses, subnets, port connections and tag comments"),
        params: &[param("path", Kind::Str, tr_const!("AutomationML file"))],
        needs_project: true,
        run: import_aml,
    },
];

fn import_device_descriptions(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let list = devdesc::import(&text, file)?;
    let out: Vec<Value> = list.iter().map(description_json).collect();
    let added = edit_copy(s, "import_device_descriptions", |prj| Ok(prj.plc.add_descriptions(list)))?;
    Ok(json!({ "added": added, "descriptions": out }))
}

/// Reads the file and runs the command `import_automationml` of the plugin `plc` on its text.
fn import_aml(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let command = s.plugins.command("import_automationml").cloned().ok_or_else(|| tr("The PLC plugin is switched off").to_string())?;
    let args = json!({ "text": text }).as_object().cloned().unwrap_or_default();
    s.run_command(&command, &args)
}

#[cfg(test)]
mod tests;
