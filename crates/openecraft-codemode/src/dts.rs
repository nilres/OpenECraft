//! Pure TypeScript declaration generator from `CommandSpec` and `openecraft_base::params::Param`.

use crate::CommandSpec;
use openecraft_base::params::{Kind, Param};

/// Renders a single command's TypeScript signature on `oec`, with JSDoc for help, ranges and defaults.
pub fn render_command_ts(cmd: &CommandSpec) -> String {
    let mut out = String::new();
    if !cmd.help.is_empty() {
        out.push_str("/** ");
        out.push_str(&escape_jsdoc(&cmd.help));
        out.push_str(" */\n");
    }
    if cmd.params.is_empty() {
        out.push_str(&format!("{}(args?: {{}}): unknown;", cmd.name));
        return out;
    }
    let all_optional = cmd.params.iter().all(|p| !p.required);
    out.push_str(&format!("{}(args{}: {{\n", cmd.name, if all_optional { "?" } else { "" }));
    for p in &cmd.params {
        let doc = param_doc(p);
        if !doc.is_empty() {
            out.push_str("  /** ");
            out.push_str(&escape_jsdoc(&doc));
            out.push_str(" */\n");
        }
        let opt = if p.required { "" } else { "?" };
        out.push_str(&format!("  {}{}: {};\n", ts_prop(&p.name), opt, param_ts_type(p)));
    }
    out.push_str("}): unknown;");
    out
}

/// Renders the full `declare const oec: Readonly<{ ... }>;` module for a set of visible commands.
pub fn render_api_dts(commands: &[CommandSpec]) -> String {
    let mut out = String::from("declare const oec: Readonly<{\n");
    for cmd in commands {
        for line in render_command_ts(cmd).lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str("}>;\n");
    out
}

fn param_ts_type(p: &Param) -> String {
    if let Some(values) = &p.values {
        let list = values.list();
        if !list.is_empty() {
            return list
                .iter()
                .map(|v| serde_json::to_string(v).unwrap_or_else(|_| format!("\"{v}\"")))
                .collect::<Vec<_>>()
                .join(" | ");
        }
    }
    match p.kind {
        Kind::Str => "string".to_string(),
        Kind::Int | Kind::Num => "number".to_string(),
        Kind::Bool => "boolean".to_string(),
        Kind::Ids => "number[]".to_string(),
        Kind::Points => "[number, number][]".to_string(),
        Kind::Object => "Record<string, unknown>".to_string(),
        Kind::List => "unknown[]".to_string(),
    }
}

fn param_doc(p: &Param) -> String {
    let mut parts: Vec<String> = Vec::new();
    let help = p.help.trim();
    if !help.is_empty() {
        parts.push(help.to_string());
    }
    match (p.minimum, p.maximum) {
        (Some(lo), Some(hi)) => parts.push(format!("range: {lo}..{hi}")),
        (Some(lo), None) => parts.push(format!("min: {lo}")),
        (None, Some(hi)) => parts.push(format!("max: {hi}")),
        (None, None) => {}
    }
    if let Some(default) = &p.default {
        parts.push(format!("default: {default}"));
    }
    parts.join(" | ")
}

fn ts_prop(name: &str) -> String {
    let valid_ident = !name.is_empty()
        && name.chars().enumerate().all(|(i, c)| {
            if i == 0 {
                c.is_ascii_alphabetic() || c == '_' || c == '$'
            } else {
                c.is_ascii_alphanumeric() || c == '_' || c == '$'
            }
        });
    if valid_ident {
        name.to_string()
    } else {
        serde_json::to_string(name).unwrap_or_else(|_| format!("\"{name}\""))
    }
}

fn escape_jsdoc(text: &str) -> String {
    text.replace("*/", "*\\/")
}
