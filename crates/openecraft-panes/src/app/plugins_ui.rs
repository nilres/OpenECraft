//! Plugins menu and windows: commands of the plugins with a form for their parameters,
//! plugin reports and exports, and the plugin manager (enable / disable, load errors).

use openecraft_api::params::Param;
use openecraft_api::{Command, Table};
use openecraft_i18n::tr_fmt;
use serde_json::{Map, Value};

/// Storage key of the disabled plugin ids.
pub const STORAGE_KEY: &str = "disabled_plugins";
pub const FOLDERS_KEY: &str = "plugin_folders";

#[derive(Default)]
pub struct PluginsUi {
    /// Plugin manager window.
    pub open: bool,
    pub folder: String,
    pub folders: Vec<String>,
    /// Command whose parameters are entered, with the text typed per parameter.
    pub command: Option<(Command, Vec<String>)>,
    /// Answer of the last command run.
    pub result: Option<Result<String, String>>,
    /// Report shown: its title and table.
    pub report: Option<(String, String, Result<Table, String>)>,
}

impl PluginsUi {
    pub fn with_folders(folders: Vec<String>) -> Self {
        Self { folders, ..Default::default() }
    }

    pub fn folders(&self) -> &[String] {
        &self.folders
    }

    pub fn load_folder(&mut self, plugins: &mut openecraft_api::Plugins) -> bool {
        let folder = self.folder.trim();
        if folder.is_empty() || self.folders.iter().any(|p| p == folder) {
            return false;
        }
        let errors = plugins.errors.len();
        let loaded = plugins.list().len();
        plugins.load_dir(std::path::Path::new(folder));
        if plugins.errors.len() != errors && plugins.list().len() == loaded {
            return false;
        }
        self.folders.push(folder.to_string());
        true
    }
}

/// Arguments from the texts of the form; empty fields are left out.
pub fn form_args(params: &[Param], texts: &[String]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (p, t) in params.iter().zip(texts) {
        if t.trim().is_empty() {
            continue;
        }
        let v = p.kind.parse(t).ok_or_else(|| tr_fmt!("Parameter {} has the wrong type", p.name))?;
        out.insert(p.name.to_string(), v);
    }
    Ok(out)
}

/// One parameter of an import as it is filled in (the project import and the import into
/// the open project): a checkbox for a yes or no, else a text field with its name. Gives
/// whether the value was committed: ticked, or its field left.
pub fn param_row(ui: &mut egui::Ui, p: &Param, t: &mut String) -> bool {
    use openecraft_api::params::{text, Kind};
    if p.kind == Kind::Bool {
        let mut on = t.trim() == "true";
        let changed = ui.checkbox(&mut on, text(&p.help)).changed();
        if changed {
            *t = on.to_string();
        }
        return changed;
    }
    ui.horizontal(|ui| {
        ui.label(super::ribbon_ui::humanize(&p.name)).on_hover_text(text(&p.help));
        ui.add(egui::TextEdit::singleline(t).hint_text(text(&p.help)).desired_width(320.0)).lost_focus()
    })
    .inner
}

/// Runs the command `name` of `plugins` as one undo step of the editor (an edit still open is
/// committed first, see `Session::run_command`); a command that is not there, as when its
/// plugin is switched off, is an error.
pub fn run_named(session: &mut crate::session::Session, plugins: &openecraft_api::Plugins, name: &str, args: Value) -> Result<Value, String> {
    let command = plugins.command(name).ok_or_else(|| tr_fmt!("Unknown command: {}", name))?;
    session.run_command(plugins, command, openecraft_core::engine::Origin::Editor, &args.as_object().cloned().unwrap_or_default())
}

/// The arguments `args` of a move command with the item to put it before; without one: the end.
pub fn move_args(mut args: Value, before: Option<String>) -> Value {
    if let Some(b) = before {
        args["before"] = b.into();
    }
    args
}
