//! A machine as a file (JSON), to take its tools, exceptions and program format to another project.

use super::machines::{Exception, Machine, MachineKind, Tool, ToolKind};
use super::{machines, program_names, template};
use openecraft_i18n::{tr, tr_fmt};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const FORMAT: &str = "openecraft-cnc-machine/1";

/// A file may come from anywhere: none of a machine is longer, in bytes.
const LONGEST: usize = 200_000;

/// The file of a machine; an error where [`read`] would refuse it.
pub fn write(m: &Machine) -> Result<String, String> {
    check(m)?;
    let text = serde_json::to_string_pretty(&json!({ "format": FORMAT, "machine": m })).map_err(|e| e.to_string())? + "\n";
    fits(&text)?;
    Ok(text)
}

fn fits(text: &str) -> Result<(), String> {
    if text.len() > LONGEST { Err(tr("The file of the machine is too large").into()) } else { Ok(()) }
}

/// A machine read from its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub machine: Machine,
    /// Settings of the file this version of the program does not know, which are not taken over.
    pub unknown: Vec<String>,
}

/// Reads the file of a machine; a file with wrong data is refused as a whole. Whether the id is a good one is left to
/// the caller, who may give another.
pub fn read(text: &str) -> Result<Read, String> {
    fits(text)?;
    let not = || tr("This is no file of a CNC machine").to_string();
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| not())?;
    let data = v.get("machine").filter(|m| m.is_object() && v["format"] == FORMAT).ok_or_else(not)?;
    let machine: Machine = serde_json::from_value(data.clone()).map_err(|e| tr_fmt!("The machine cannot be read: {}", e))?;
    complete(data)?;
    check(&machine)?;
    // A machine that writes every setting there is.
    let all = Machine { tools: vec![Tool::default()], exceptions: vec![Exception::default()], template: "-".into(), program_name: "-".into(), ..Default::default() };
    let mut unknown = BTreeSet::new();
    collect_unknown(&v, &json!({ "format": FORMAT, "machine": all }), "", &mut unknown);
    Ok(Read { machine, unknown: unknown.into_iter().collect() })
}

/// Refuses a file without a setting every file has: the default of this version would be a guess.
fn complete(data: &Value) -> Result<(), String> {
    let has_all = |v: &Value, all: Value| match all.as_object().and_then(|all| all.keys().find(|k| v.get(k.as_str()).is_none())) {
        Some(key) => Err(tr_fmt!("The file of the machine lacks the setting {}", key)),
        None => Ok(()),
    };
    fn settings(x: impl Serialize) -> Value {
        serde_json::to_value(x).unwrap_or_default()
    }
    let list = |key: &str| data.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    has_all(data, settings(Machine::default()))?;
    list("tools").iter().try_for_each(|t| has_all(t, settings(Tool::default())))?;
    list("exceptions").iter().try_for_each(|x| has_all(x, settings(Exception::default())))
}

/// Why a machine cannot be used as it is.
pub fn check(m: &Machine) -> Result<(), String> {
    if m.name.chars().any(char::is_control) {
        return Err(tr_fmt!("\"{}\" is no value of {}", template::clean(&m.name), "name"));
    }
    for (name, v) in [("area", m.area.0), ("area", m.area.1), ("max_thickness", m.max_thickness), ("rapid", m.rapid), ("feed", m.feed), ("hit_time", m.hit_time), ("tool_change", m.tool_change), ("time_factor", m.time_factor)] {
        // A mill without a feed stands still in the sheet.
        if !template::usable(v) || v < 0.0 || (name == "feed" && v == 0.0 && m.kind == MachineKind::Machining) {
            return Err(tr_fmt!("\"{}\" is no value of {}", v, name));
        }
    }
    let mut seen = BTreeSet::new();
    for t in &m.tools {
        if !seen.insert(t.number) {
            return Err(tr_fmt!("Tool number {} is used twice", t.number));
        }
        let size = |v: f32| template::usable(v) && v > 0.0;
        if !size(t.diameter) || !template::usable(t.height) || (t.kind == ToolKind::PunchRect && !size(t.height)) {
            return Err(tr_fmt!("Tool {} has no usable size", t.number));
        }
    }
    if let Some(x) = m.exceptions.iter().find(|x| !template::usable(x.diameter) || x.diameter <= 0.0) {
        return Err(tr_fmt!("\"{}\" is no value of {}", x.diameter, "exceptions"));
    }
    machines::check_exceptions(m)?;
    program_names::check(m)?;
    // A template may be kept beside another program format.
    if !m.template.trim().is_empty() {
        template::Template::parse(&m.template).map_err(|e| format!("{}: {e}", m.name))?;
    }
    template::check(m).map(|_| ())
}

/// The keys of `v` that `known` does not have; the entries of a list are compared with the first one known.
fn collect_unknown(v: &Value, known: &Value, path: &str, out: &mut BTreeSet<String>) {
    match (v, known) {
        (Value::Object(v), Value::Object(known)) => {
            for (key, value) in v {
                let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                match known.get(key) {
                    Some(k) => collect_unknown(value, k, &path, out),
                    None => {
                        out.insert(path);
                    }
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
