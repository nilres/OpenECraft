//! A machine as a file (JSON), to take its tools, exceptions and program format to another project.

use super::machines::{Exception, Machine, Tool, ToolKind};
use super::{machines, program_names, template};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};

pub const FORMAT: &str = "openecraft-cnc-machine/1";

/// The file of a machine.
pub fn write(m: &Machine) -> Result<String, String> {
    let text = serde_json::to_string_pretty(&json!({ "format": FORMAT, "machine": m })).map_err(|e| e.to_string())?;
    Ok(text + "\n")
}

/// The name of the file of a machine, without its extension.
pub fn file_name(m: &Machine) -> String {
    super::file_stem(&m.id)
}

/// A machine read from its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub machine: Machine,
    /// Settings of the file this version of the program does not know, which are not taken over.
    pub unknown: Vec<String>,
}

/// Reads the file of a machine; a file with wrong data is refused as a whole.
pub fn read(text: &str) -> Result<Read, String> {
    let not = || tr("This is no file of a CNC machine").to_string();
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| not())?;
    let data = v.get("machine").filter(|m| m.is_object() && v["format"] == FORMAT).ok_or_else(not)?;
    let machine: Machine = serde_json::from_value(data.clone()).map_err(|e| tr_fmt!("The machine cannot be read: {}", e))?;
    if machine.id.trim().is_empty() {
        return Err(tr("The machine of the file has no id").to_string());
    }
    check(&machine)?;
    let mut unknown = Vec::new();
    let known = serde_json::to_value(complete()).map_err(|e| e.to_string())?;
    collect_unknown(data, &known, "", &mut unknown);
    Ok(Read { machine, unknown })
}

/// Why a machine cannot be used as it is.
pub fn check(m: &Machine) -> Result<(), String> {
    let numbers = [m.area.0, m.area.1, m.max_thickness, m.rapid, m.feed, m.hit_time, m.tool_change, m.time_factor];
    if numbers.into_iter().chain(m.tools.iter().flat_map(|t| [t.diameter, t.height])).any(|n| !n.is_finite() || n < 0.0) {
        return Err(tr("A number of the machine is negative or too large").to_string());
    }
    let mut seen = std::collections::BTreeSet::new();
    for t in &m.tools {
        if !seen.insert(t.number) {
            return Err(tr_fmt!("Tool number {} is used twice", t.number));
        }
        if t.diameter <= 0.0 || (t.kind == ToolKind::PunchRect && t.height <= 0.0) {
            return Err(tr_fmt!("Tool {} has no size", t.number));
        }
    }
    machines::check_exceptions(m)?;
    program_names::check(m)?;
    template::check(m)
}

/// A machine that writes every setting there is.
fn complete() -> Machine {
    Machine { tools: vec![Tool::default()], exceptions: vec![Exception::default()], template: "-".into(), program_name: "-".into(), ..Default::default() }
}

/// The keys of `v` that `known` does not have, each once; the entries of a list are compared with the first one known.
fn collect_unknown(v: &Value, known: &Value, path: &str, out: &mut Vec<String>) {
    match (v, known) {
        (Value::Object(v), Value::Object(known)) => {
            for (key, value) in v {
                let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                match known.get(key) {
                    Some(k) => collect_unknown(value, k, &path, out),
                    None if !out.contains(&path) => out.push(path),
                    None => {}
                }
            }
        }
        (Value::Array(v), Value::Array(known)) => {
            if let Some(k) = known.first() {
                v.iter().for_each(|x| collect_unknown(x, k, path, out));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
