//! Stored scripts of a project (roadmap 2.44): the commands that keep them. Each script is a command of its own,
//! `script_<name>` ([`crate::Plugins::script_commands`]), which [`crate::scripts`] runs.

use super::info;
use crate::params::{param, Args, Kind, Param};
use crate::{coded, Ctx, ErrorKind, Info, Plugin, Registry};
use openecraft_core::model::scripts::Script;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

/// The id of the plugin; switched off, the scripts of a project are no commands.
pub const ID: &str = "scripts";

/// The commands of the enabled plugins with their parameters, by which a script is checked before it is kept.
pub type Commands = Arc<RwLock<Vec<(String, Vec<Param>)>>>;

#[derive(Default)]
pub struct Scripts {
    commands: Commands,
}

impl Scripts {
    pub fn new(commands: Commands) -> Scripts {
        Scripts { commands }
    }
}

impl Plugin for Scripts {
    fn info(&self) -> Info {
        info(ID, tr_const!("Stored scripts"), tr_const!("Sequences of commands kept in the project, each a command of its own"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command_ctx("list_scripts", tr_const!("Lists the stored scripts of the project with their definitions; each runs as the command script_<name>"), Vec::new(), list_scripts);
        let commands = self.commands.clone();
        reg.command_ctx(
            "define_script",
            tr_const!("Stores a script in the project, which adds the command script_<name>: its steps run as one change with one undo step; a script of the same name is replaced"),
            vec![param(
                "definition",
                Kind::Object,
                tr_const!("The script: name (snake_case), help, params ([{\"name\", \"kind\": \"str\" | \"int\" | \"num\" | \"bool\" | \"ids\" | \"points\" | \"object\" | \"list\", \"required\", \"help\", \"default\"}]) on ({\"areas\", \"kinds\", \"objects\"}, only for a script that runs by itself after such changes, whose parameters created, changed, moved, deleted, objects, pages and enclosures get their ids) and steps ([{\"command\", \"args\", \"if\", \"for_each\", \"as\", \"result\"}]). An argument is a literal or an expression {\"=\": \"tag & \\\"-1\\\"\"} over the parameters and the results of earlier steps; for_each names a list, whose elements are called item or as the step says"),
            )],
            move |ctx, a| define_script(ctx, a, &commands),
        );
        reg.command_ctx("delete_script", tr_const!("Deletes a stored script of the project"), vec![param("name", Kind::Str, tr_const!("Name of the script"))], delete_script);
        Ok(())
    }
}

fn list_scripts(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    let of = |s: &Script| json!({ "command": s.command(), "definition": s });
    Ok(json!({ "scripts": ctx.project().scripts.iter().map(of).collect::<Vec<_>>() }))
}

fn define_script(ctx: &mut Ctx, a: &Args, commands: &Commands) -> Result<Value, String> {
    let script: Script = serde_json::from_value(a.value("definition").cloned().unwrap_or_default()).map_err(|e| tr_fmt!("Invalid script: {}", e))?;
    {
        let commands = commands.read().map_err(|e| e.to_string())?;
        let find = |name: &str| commands.iter().find(|(n, _)| n == name).map(|(_, params)| params.clone());
        crate::scripts::validate(&script, &find)?;
        if find(&script.command()).is_some() {
            return Err(tr_fmt!("{} is a command of a plugin", script.command()));
        }
    }
    ctx.edit(|prj| {
        let command = script.command();
        let replaced = match prj.scripts.iter_mut().find(|s| s.name == script.name) {
            Some(s) => {
                *s = script;
                true
            }
            None => {
                prj.scripts.push(script);
                false
            }
        };
        Ok(json!({ "command": command, "replaced": replaced }))
    })
}

fn delete_script(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name");
        let i = prj.scripts.iter().position(|s| s.name == name).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("No script named {}", name)))?;
        prj.scripts.remove(i);
        Ok(json!({ "removed": name }))
    })
}

#[cfg(test)]
mod tests;
