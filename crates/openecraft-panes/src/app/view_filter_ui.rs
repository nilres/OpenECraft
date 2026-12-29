//! The filter of a navigator (F23.5): lines of property, operator and value with brackets, or an expression, stored with a
//! view of the project by the command `set_view_filter`.

use super::pane_views;
use super::properties_ui::key_picker;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::properties::ObjectClass;
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_view::criteria::{Criteria, Criterion, Line, Operator};
use serde_json::json;

/// The filter being edited, while its window is open.
#[derive(Clone, Debug)]
pub struct ViewFilter {
    /// The view it was opened for.
    pub def: ViewDef,
    pub lines: Criteria,
    /// The filter as an expression, when the lines cannot say it or the user wants it so.
    pub text: Option<String>,
    /// Title of the filtered view; a view of the project keeps its name.
    pub title: String,
    /// The view is the program's or a plugin's: it is stored as a copy.
    pub copy: bool,
    pub error: Option<String>,
}

/// The classes whose properties a view of `root` filters by.
fn classes(root: &ReportRoot) -> &'static [ObjectClass] {
    match root {
        ReportRoot::Page => &[ObjectClass::Page],
        ReportRoot::Device => &[ObjectClass::Device],
        ReportRoot::Cable => &[ObjectClass::Cable],
        _ => &[],
    }
}

impl ViewFilter {
    pub fn new(prj: &Project, def: &ViewDef) -> ViewFilter {
        let read = Criteria::read(&def.filter);
        let text = read.is_none().then(|| def.filter.clone());
        let mut lines = read.unwrap_or_default();
        if lines.lines.is_empty() {
            lines.lines.push(Line::One(Criterion::default()));
        }
        ViewFilter { def: def.clone(), lines, text, title: pane_views::title(def), copy: !prj.forms.view_defs.iter().any(|d| d.name == def.name), error: None }
    }

    fn filter(&self) -> String {
        self.text.clone().unwrap_or_else(|| self.lines.expression())
    }

    /// Stores the filter with its view as one undo step; gives the name of the view.
    pub fn save(&self, session: &mut Session, plugins: &Plugins) -> Result<String, String> {
        let mut args = json!({ "name": self.def.name, "filter": self.filter(), "title": self.title });
        let mut name = self.def.name.clone();
        if self.copy {
            let base = format!("{}_filtered", self.def.name);
            name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(|n| plugins.view_of(&session.prj, n).is_none()).unwrap_or(base);
            args["save_as"] = name.clone().into();
        }
        super::plugins_ui::run_named(session, plugins, "set_view_filter", args)?;
        Ok(name)
    }

    /// Draws the dialog; true when the filter is to be saved.
    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project) -> bool {
        if let Some(text) = &mut self.text {
            ui.label(tr("The filter as an expression: true for the objects listed"));
            ui.add(egui::TextEdit::multiline(text).code_editor().desired_rows(3).desired_width(420.0));
        } else {
            lines_ui(ui, prj, classes(&self.def.root), &mut self.lines);
        }
        ui.horizontal(|ui| {
            let mut raw = self.text.is_some();
            if ui.checkbox(&mut raw, tr("As an expression")).changed() {
                if raw {
                    self.text = Some(self.lines.expression());
                } else if let Some(lines) = self.text.as_deref().and_then(Criteria::read) {
                    (self.lines, self.text, self.error) = (lines, None, None);
                } else {
                    self.error = Some(tr("Lines cannot say this expression").into());
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Title"));
            ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(260.0));
        });
        if self.copy {
            ui.weak(tr("The filtered view is stored in the project; the view of the program stays as it is."));
        }
        if let Some(e) = &self.error {
            ui.colored_label(crate::style::error(), e);
        }
        ui.button(tr("Save")).clicked()
    }
}

/// The lines of a filter or a bracket, with the brackets in it.
fn lines_ui(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], of: &mut Criteria) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut of.any, false, tr("All lines hold"));
        ui.radio_value(&mut of.any, true, tr("One line is enough"));
    });
    let mut gone = None;
    for (i, l) in of.lines.iter_mut().enumerate() {
        let deleted = ui.push_id(i, |ui| match l {
            Line::One(c) => line_ui(ui, prj, classes, c),
            Line::Bracket(c) => ui.horizontal_top(|ui| {
                active(ui, &mut c.off);
                ui.group(|ui| ui.vertical(|ui| lines_ui(ui, prj, classes, c)));
                icons::button(ui, Icon::Delete, tr("Delete")).clicked()
            }).inner,
        });
        if deleted.inner {
            gone = Some(i);
        }
    }
    if let Some(i) = gone {
        of.lines.remove(i);
    }
    ui.horizontal(|ui| {
        if icons::text_button(ui, Icon::Plus, tr("Add line")).clicked() {
            of.lines.push(Line::One(Criterion::default()));
        }
        if icons::text_button(ui, Icon::Plus, tr("Add bracket")).on_hover_text(tr("Further lines that count as one line here")).clicked() {
            of.lines.push(Line::Bracket(Criteria { lines: vec![Line::One(Criterion::default())], any: !of.any, off: false }));
        }
    });
}

fn active(ui: &mut egui::Ui, off: &mut bool) {
    let mut on = !*off;
    ui.checkbox(&mut on, "").on_hover_text(tr("Switched off, the line stays in the filter without effect"));
    *off = !on;
}

/// One line; true when it is to be deleted.
fn line_ui(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], l: &mut Criterion) -> bool {
    ui.horizontal(|ui| {
        active(ui, &mut l.off);
        ui.add_enabled_ui(!l.off, |ui| {
            ui.add(egui::TextEdit::singleline(&mut l.property).hint_text(tr("Property")).desired_width(170.0));
            if !classes.is_empty() {
                if let Some(key) = key_picker(ui, prj, classes, false, "…") {
                    l.property = key;
                }
            }
            ui.checkbox(&mut l.not, tr("not"));
            egui::ComboBox::from_id_salt("filter_operator").width(110.0).selected_text(l.operator.title()).show_ui(ui, |ui| {
                for op in Operator::ALL {
                    ui.selectable_value(&mut l.operator, op, op.title());
                }
            });
            let hint = match l.operator {
                Operator::Is => "K*; Q?",
                // A quantity compares with one of its unit only.
                Operator::Less | Operator::Greater => "2 kW",
                _ => "",
            };
            ui.add_enabled(l.operator != Operator::Empty, egui::TextEdit::singleline(&mut l.value).hint_text(hint).desired_width(120.0));
        });
        icons::button(ui, Icon::Delete, tr("Delete")).clicked()
    }).inner
}

#[cfg(test)]
mod tests;
