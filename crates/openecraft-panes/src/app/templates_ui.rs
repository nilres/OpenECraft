//! Project templates in the editor: the templates of the backstage (the bundled ones
//! and those of the user: the templates folder the command line shares, in the
//! browser the storage of the editor), the values asked for by a parametric template,
//! saving the project as a template and the Template pane (name, parameters, formulas
//! and the conditions of the pages).

use crate::session::Session;
use egui::RichText;
use openecraft_core::model::Project;
use openecraft_core::project_templates::{self as templates, TemplateFormula, TemplateParameter};
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Storage key of the templates of the user where there is no templates folder.
pub const STORAGE_KEY: &str = "project_templates";

#[derive(Default)]
pub struct TemplatesUi {
    pub open: bool,
    /// Templates of the user kept by the editor (browser).
    pub stored: Vec<Project>,
    /// The templates to choose from; read again after a change.
    pub library: Option<Vec<(Project, bool)>>,
    pub errors: Vec<String>,
    pub start: Option<Start>,
    pub save: Option<Save>,
    /// The names of the templates used lately, last first (`crate::recent`).
    pub recent: Vec<String>,
}

/// A template a project is started from: the name, creator and date of the project and
/// the values of the parameters of a parametric template.
pub struct Start {
    pub template: Project,
    pub values: BTreeMap<String, String>,
    pub name: String,
    /// Created by and the date of the new project.
    pub creator: String,
    pub date: String,
}

/// The project to save as a template.
pub struct Save {
    pub name: String,
    pub description: String,
}

impl TemplatesUi {
    /// With the templates of the user kept by the editor.
    pub fn new(stored: Vec<Project>) -> TemplatesUi {
        TemplatesUi { stored, ..Default::default() }
    }

    /// Reads the templates again when they are shown next.
    pub fn reload(&mut self) {
        self.library = None;
    }
}

/// Folder of the templates of the user; `None` in the browser.
pub fn folder() -> Option<PathBuf> {
    openecraft_client::places::templates_dir()
}

/// The Template pane: the project as a template; true when the user asks to save it as a template.
pub fn template_pane(session: &mut Session, ui: &mut egui::Ui) -> bool {
    let defaults: BTreeMap<String, String> = templates::values(&session.prj.template, &BTreeMap::new()).unwrap_or_default().into_iter().collect();
    let problems = templates::problems(&session.prj);
    let prj = session.prj.legacy_mut();
    ui.weak(tr("Parameters are asked for when a project is started from the template; formulas work out further values. Both fill {NAME} in the texts of the project. A page with a condition (REPORTS=yes) is left out when it does not hold."));
    ui.separator();
    egui::Grid::new("template_info").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.add_sized([260.0, 20.0], egui::TextEdit::singleline(&mut prj.template.name).hint_text(prj.info.name.clone()));
        ui.end_row();
        ui.label(tr("Description"));
        ui.add_sized([420.0, 20.0], egui::TextEdit::singleline(&mut prj.template.description));
        ui.end_row();
    });
    ui.separator();
    ui.label(RichText::new(tr("Parameters")).strong());
    let mut remove = None;
    egui::ScrollArea::horizontal().id_salt("template_parameters_scroll").show(ui, |ui| {
        egui::Grid::new("template_parameters").striped(true).num_columns(7).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Name"), tr("Label"), tr("Unit"), tr("Default"), tr("Choices (separated by commas)"), tr("Numeric"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, p) in prj.template.parameters.iter_mut().enumerate() {
                ui.add_sized([100.0, 20.0], egui::TextEdit::singleline(&mut p.name));
                ui.add_sized([160.0, 20.0], egui::TextEdit::singleline(&mut p.label));
                ui.add_sized([40.0, 20.0], egui::TextEdit::singleline(&mut p.unit));
                ui.add_sized([90.0, 20.0], egui::TextEdit::singleline(&mut p.default));
                let mut choices = p.choices.join(", ");
                if ui.add_sized([140.0, 20.0], egui::TextEdit::singleline(&mut choices)).changed() {
                    p.choices = choices.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                }
                ui.checkbox(&mut p.number, "");
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    });
    if let Some(i) = remove {
        prj.template.parameters.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Parameter")).clicked() {
        let n = prj.template.parameters.len() + 1;
        prj.template.parameters.push(TemplateParameter { name: format!("PARAMETER{n}"), ..Default::default() });
    }
    ui.separator();
    ui.label(RichText::new(tr("Formulas")).strong());
    let mut remove = None;
    egui::ScrollArea::horizontal().id_salt("template_formulas_scroll").show(ui, |ui| {
        egui::Grid::new("template_formulas").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
            for h in [tr("Name"), tr("Label"), tr("Unit"), tr("Formula"), tr("Value"), ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for (i, f) in prj.template.formulas.iter_mut().enumerate() {
                ui.add_sized([100.0, 20.0], egui::TextEdit::singleline(&mut f.name));
                ui.add_sized([160.0, 20.0], egui::TextEdit::singleline(&mut f.label));
                ui.add_sized([40.0, 20.0], egui::TextEdit::singleline(&mut f.unit));
                ui.add_sized([320.0, 20.0], egui::TextEdit::singleline(&mut f.formula).hint_text(tr("e.g. round(POWER_KW * 2, 1)")));
                ui.label(defaults.get(&f.name).cloned().unwrap_or_default());
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    });
    if let Some(i) = remove {
        prj.template.formulas.remove(i);
    }
    if icons::text_button(ui, Icon::Plus, tr("Formula")).on_hover_text(tr("sqrt, abs, round(x, digits), ceil, floor, min, max, if(condition, then, else), step(x, limit, value, …, otherwise); & joins texts")).clicked() {
        let n = prj.template.formulas.len() + 1;
        prj.template.formulas.push(TemplateFormula { name: format!("VALUE{n}"), formula: "0".into(), ..Default::default() });
    }
    ui.separator();
    ui.label(RichText::new(tr("Page conditions")).strong());
    egui::Grid::new("template_pages").striped(true).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for pg in &mut prj.pages {
            ui.label(&pg.name);
            ui.label(&pg.description);
            ui.add_sized([200.0, 20.0], egui::TextEdit::singleline(&mut pg.condition).hint_text(tr("always")));
            ui.end_row();
        }
    });
    ui.separator();
    for p in &problems {
        ui.colored_label(crate::style::lock(), p);
    }
    icons::text_button(ui, Icon::Template, tr("Save as project template…")).clicked()
}

/// The label of a parameter or formula in the current language, else its name.
pub fn label(label: &str, name: &str) -> String {
    if label.is_empty() { name.to_string() } else { templates::shown(label) }
}
