//! Scripts pane (roadmap 4.14): JavaScript programs of the user that call the commands of the project
//! (`oec.<command>(args)`), previewed as a list of changes, run as one undo step and stopped. They run
//! as those of agents do (`assistant::programs`) and are kept in the user's settings.

use egui::RichText;
use openecraft_api::Plugins;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the programs are kept among the settings.
pub const STORAGE_KEY: &str = "programs";

/// What a new program starts with: it reads, so that running it changes nothing.
const EXAMPLE: &str = "const devices = oec.list_devices({});\nconsole.log(devices.length);\n";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub name: String,
    pub code: String,
}

/// How the last run ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Running,
    /// The answer of the program (`openecraft_codemode::ProgramResult`), or why it failed.
    Ended(Result<Value, String>),
}

#[derive(Default)]
pub struct ProgramsUi {
    pub list: Vec<Saved>,
    pub at: usize,
    pub outcome: Option<Outcome>,
    /// Text the list of commands is searched for, and the commands with their signatures.
    help: String,
    commands: Vec<(String, String)>,
    /// The program to delete, until it is confirmed.
    deleting: bool,
}

/// What the pane asks of the app after drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Run { code: String, dry_run: bool },
    Stop,
}

/// The lines of a finished run: what it printed and returned, and the changes of a preview.
pub fn report(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = value["logs"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    if !value["result"].is_null() {
        out.push(value["result"].as_str().map_or_else(|| serde_json::to_string_pretty(&value["result"]).unwrap_or_default(), String::from));
    }
    for c in value["changes"].as_array().into_iter().flatten() {
        let text = |k: &str| c[k].as_str().unwrap_or_default();
        let mut line = format!("{} {} {}", text("kind"), text("object"), text("name"));
        if !text("property").is_empty() {
            line += &format!(": {} {} › {}", text("property"), text("old"), text("new"));
        }
        out.push(line);
    }
    out
}

impl ProgramsUi {
    /// The programs kept in the settings.
    pub fn new(list: Vec<Saved>) -> ProgramsUi {
        ProgramsUi { list, ..Default::default() }
    }

    /// A new program with a name of its own, shown next.
    pub fn add(&mut self) {
        let name = (1..).map(|n| tr_fmt!("Script {}", n)).find(|n| !self.list.iter().any(|p| p.name == *n)).unwrap_or_default();
        self.list.push(Saved { name, code: EXAMPLE.into() });
        self.at = self.list.len() - 1;
    }

    fn delete(&mut self) {
        if self.at < self.list.len() {
            self.list.remove(self.at);
        }
        self.at = self.at.min(self.list.len().saturating_sub(1));
        self.outcome = None;
        self.deleting = false;
    }
}

/// Draws the pane. `running`: a program of the user waits or runs.
pub fn programs_pane(plugins: &Plugins, st: &mut ProgramsUi, running: bool, ui: &mut egui::Ui) -> Option<Ask> {
    let mut ask = None;
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("New script")).clicked() {
                st.add();
            }
            if !st.list.is_empty() {
                let shown = st.list.get(st.at).map(|p| p.name.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("programs").selected_text(shown).show_ui(ui, |ui| {
                    for (i, p) in st.list.iter().enumerate() {
                        if ui.selectable_label(i == st.at, &p.name).clicked() {
                            (st.at, st.outcome, st.deleting) = (i, None, false);
                        }
                    }
                });
                if icons::button(ui, Icon::Delete, tr("Delete the script")).clicked() {
                    st.deleting = true;
                }
            }
        });
    });
    if st.list.get(st.at).is_none() {
        ui.weak(tr("A script is a JavaScript program that calls the commands of the project, e.g. to rename devices by a rule. It has no access to files or the network, and what it changes is one undo step."));
        return None;
    }
    if st.deleting {
        ui.horizontal(|ui| {
            ui.label(tr_fmt!("Delete {}?", st.list[st.at].name));
            if ui.button(tr("Delete")).clicked() {
                st.delete();
            } else if ui.button(tr("Cancel")).clicked() {
                st.deleting = false;
            }
        });
    }
    let program = st.list.get_mut(st.at)?;
    ui.add(egui::TextEdit::singleline(&mut program.name).hint_text(tr("Name")).desired_width(200.0));
    egui::ScrollArea::vertical().id_salt("program_code").max_height((ui.available_height() * 0.5).max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
        ui.add(egui::TextEdit::multiline(&mut program.code).code_editor().desired_rows(12).desired_width(f32::INFINITY));
    });
    ui.horizontal(|ui| {
        let ready = !running && !program.code.trim().is_empty();
        if ui.add_enabled(ready, egui::Button::new(tr("Preview"))).on_hover_text(tr("Runs the script on a copy of the project and lists what it would change")).clicked() {
            ask = Some(Ask::Run { code: program.code.clone(), dry_run: true });
        }
        if ui.add_enabled(ready, egui::Button::new(tr("Run"))).on_hover_text(tr("Runs the script; what it changes is one undo step, and an error changes nothing")).clicked() {
            ask = Some(Ask::Run { code: program.code.clone(), dry_run: false });
        }
        if ui.add_enabled(running, egui::Button::new(tr("Stop"))).clicked() {
            ask = Some(Ask::Stop);
        }
        if running {
            ui.spinner();
        }
    });
    egui::ScrollArea::both().id_salt("program_output").auto_shrink([false, false]).show(ui, |ui| {
        outcome_ui(ui, st.outcome.as_ref());
        ui.collapsing(tr("Commands"), |ui| {
            if st.commands.is_empty() {
                st.commands = openecraft_assistant::codemode::command_help(plugins);
            }
            ui.add(egui::TextEdit::singleline(&mut st.help).hint_text(tr("Filter")).desired_width(160.0));
            let words = st.help.to_lowercase();
            let found: Vec<&(String, String)> = st.commands.iter().filter(|(name, text)| words.is_empty() || name.contains(&words) || text.to_lowercase().contains(&words)).collect();
            for (name, text) in found.iter().take(60) {
                ui.collapsing(name, |ui| ui.monospace(text));
            }
            if found.len() > 60 {
                ui.weak(tr_fmt!("{} more: narrow the filter", found.len() - 60));
            }
        });
    });
    ask
}

fn outcome_ui(ui: &mut egui::Ui, outcome: Option<&Outcome>) {
    let Some(Outcome::Ended(end)) = outcome else { return };
    match end {
        Err(e) => {
            ui.colored_label(crate::style::error(), tr("The script failed; nothing was changed."));
            ui.monospace(e);
        }
        Ok(value) => {
            let n = value["changes_count"].as_u64().unwrap_or(0);
            ui.label(RichText::new(if value["dry_run"] == true { tr_fmt!("Preview: {} changes", n) } else { tr_fmt!("Done: {} changes", n) }).strong());
            for line in report(value) {
                ui.monospace(line);
            }
        }
    }
}

#[cfg(test)]
mod tests;
