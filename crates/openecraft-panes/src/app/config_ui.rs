//! Configurator window: options with their choices, rules that insert page macros
//! (variant, placeholder values, condition) and generating the pages.

use super::edit_copy;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::config::{self, ConfigOption, Configuration, Generated, Rule};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::macros::MacroLibrary;
use openecraft_i18n::tr_fmt;
use serde_json::json;

#[derive(Default)]
pub struct ConfigUi {
    pub open: bool,
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// A new option with a name not taken.
    AddOption,
    /// Removes the option of the row, which must still have the name.
    RemoveOption(usize, String),
    /// A new rule that inserts the page macro.
    AddRule(String),
    /// Removes the rule of the row, which must still be the one shown.
    RemoveRule(usize, Rule),
}

/// The configuration `after` instead of the project's, as an edit that stays open while the user types: one undo step
/// at the commit after the gesture.
pub fn open_configuration(session: &mut Session, after: Configuration) -> Result<(), String> {
    if after == session.prj.configuration {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::configuration(session.prj.configuration.clone()), FieldValue::configuration(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step, after an edit still open; a row that changed since it was drawn is
/// refused. Rules are added and removed by the commands `add_rule` and `delete_rule` of the configurator plugin
/// (with it switched off they are refused), options by steps of the pane: the command names an option, not its row.
pub fn config_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<(), String> {
    match step {
        Step::AddOption => edit_copy(session, "add_config_option", |prj| {
            let options = &mut prj.configuration.options;
            let name = (options.len() + 1..).map(|n| format!("OPTION{n}")).find(|name| options.iter().all(|o| &o.name != name)).unwrap_or_default();
            options.push(ConfigOption { name, ..Default::default() });
            Ok(())
        }),
        Step::RemoveOption(i, name) => edit_copy(session, "remove_config_option", |prj| {
            if prj.configuration.options.get(i).is_none_or(|o| o.name != name) {
                return Err(tr_fmt!("Unknown option {}", name));
            }
            prj.configuration.options.remove(i);
            Ok(())
        }),
        Step::AddRule(macro_name) => super::plugins_ui::run_named(session, plugins, "add_rule", json!({ "macro": macro_name })).map(|_| ()),
        Step::RemoveRule(i, rule) => {
            if session.prj.configuration.rules.get(i) != Some(&rule) {
                return Err(tr_fmt!("No rule {}", i + 1));
            }
            super::plugins_ui::run_named(session, plugins, "delete_rule", json!({ "number": i + 1 })).map(|_| ())
        }
    }
}

/// Generates the pages of the rules (`config::generate`) as one undo step named `generate_pages`, after an edit still
/// open. With a rule that has a problem, or a generated page released, nothing changes and the reason is given.
pub fn generate_pages(session: &mut Session, lib: &MacroLibrary) -> Result<Generated, String> {
    let mut out = Generated::default();
    edit_copy(session, "generate_pages", |prj| {
        out = config::generate(prj, lib)?;
        Ok(())
    })?;
    Ok(out)
}
