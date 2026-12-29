//! The filter of a navigator (F23.5): lines of property, operator and value with brackets, or an expression, stored with a
//! view of the project by the command `set_view_filter`.

use super::pane_views;
use super::properties_ui::key_picker;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_core::properties::ObjectClass;
use openecraft_core::translation::language_name;
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_view::criteria::{Criteria, Criterion, Line, Operator};
use openecraft_view::filter_schemes::{to_json, FilterScheme, FilterSchemes};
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
    /// The name of the scheme chosen or to be saved.
    pub scheme: String,
    values: Option<Values>,
}

/// What the dialog asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Store the filter with its view.
    Save,
    /// Write the file of the scheme `name`.
    Export { name: String, content: String },
    /// Take the schemes of a file.
    Import,
}

/// The values of a property in the project, kept while its menu is open.
#[derive(Clone, Debug)]
pub(super) struct Values {
    property: String,
    rev: u64,
    found: Result<Vec<(String, usize)>, String>,
}

/// What the lines are drawn with.
pub(super) struct Of<'a> {
    pub session: &'a Session,
    pub plugins: &'a Plugins,
    pub def: &'a ViewDef,
    pub values: &'a mut Option<Values>,
}

impl Of<'_> {
    /// The values of `property` at the objects of the view, evaluated once for a state of the project.
    fn values(&mut self, property: &str) -> &Result<Vec<(String, usize)>, String> {
        let (s, rev) = (self.session, self.session.history.rev);
        if self.values.as_ref().is_none_or(|v| v.property != property || v.rev != rev) {
            let checks = self.plugins.checks().map(|c| (c.name.clone(), openecraft_api::params::text(&c.title).to_string())).collect();
            let found = openecraft_view::values(&s.prj, &s.index, Some(&s.analysis), &checks, self.def, property);
            *self.values = Some(Values { property: property.into(), rev, found });
        }
        &self.values.as_ref().expect("set above").found
    }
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
        let (lines, text) = lines_of(&def.filter);
        ViewFilter { def: def.clone(), lines, text, scheme: String::new(), title: pane_views::title(def), copy: !prj.forms.view_defs.iter().any(|d| d.name == def.name), error: None, values: None }
    }

    /// The schemes of the user: choose, save, delete, pass on.
    fn schemes_ui(&mut self, ui: &mut egui::Ui, schemes: &mut FilterSchemes) -> Option<Ask> {
        let mut ask = None;
        ui.horizontal_wrapped(|ui| {
            let root = self.def.root.clone();
            ui.label(tr("Scheme"));
            let mut chosen = None;
            ui.add_enabled_ui(schemes.of(&root).next().is_some(), |ui| {
                let list = egui::ComboBox::from_id_salt("filter_scheme").width(150.0).selected_text(tr("Choose a scheme")).show_ui(ui, |ui| {
                    for s in schemes.of(&root) {
                        if ui.selectable_label(s.name == self.scheme, &s.name).clicked() {
                            chosen = Some(s.clone());
                        }
                    }
                });
                list.response.on_hover_text(tr("Your filter schemes, the same in every project"));
            });
            if let Some(s) = chosen {
                (self.lines, self.text) = lines_of(&s.filter);
                (self.scheme, self.error) = (s.name, None);
            }
            ui.add(egui::TextEdit::singleline(&mut self.scheme).hint_text(tr("Name of the scheme")).desired_width(150.0));
            if ui.add_enabled(!self.scheme.trim().is_empty(), egui::Button::new(tr("Save scheme"))).on_hover_text(tr("Keeps this filter for every project; a scheme of the same name is replaced")).clicked() {
                self.error = schemes.save(FilterScheme { name: self.scheme.clone(), root: root.clone(), filter: self.filter() }).err();
            }
            let kept = schemes.find(&root, &self.scheme).cloned();
            ui.add_enabled_ui(kept.is_some(), |ui| {
                if ui.button(tr("Delete scheme")).clicked() {
                    schemes.remove(&root, &self.scheme);
                    self.scheme.clear();
                }
                if ui.button(tr("Export…")).clicked() {
                    ask = kept.map(|s| Ask::Export { name: s.name.clone(), content: to_json(&[s]) });
                }
            });
            if ui.button(tr("Import…")).clicked() {
                ask = Some(Ask::Import);
            }
        });
        ask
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

    /// Draws the dialog.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, plugins: &Plugins, schemes: &mut FilterSchemes) -> Option<Ask> {
        let ask = self.schemes_ui(ui, schemes);
        ui.separator();
        if let Some(text) = &mut self.text {
            ui.label(tr("The filter as an expression: true for the objects listed"));
            ui.add(egui::TextEdit::multiline(text).code_editor().desired_rows(3).desired_width(420.0));
        } else {
            lines_ui(ui, &mut Of { session, plugins, def: &self.def, values: &mut self.values }, &mut self.lines);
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
        if ui.button(tr("Save")).clicked() { Some(Ask::Save) } else { ask }
    }
}

/// A filter as lines, one at least, or as an expression they cannot say.
fn lines_of(filter: &str) -> (Criteria, Option<String>) {
    let read = Criteria::read(filter);
    let text = read.is_none().then(|| filter.to_string());
    let mut lines = read.unwrap_or_default();
    if lines.lines.is_empty() {
        lines.lines.push(Line::One(Criterion::default()));
    }
    (lines, text)
}

/// The lines of a filter or a bracket, with the brackets in it.
fn lines_ui(ui: &mut egui::Ui, at: &mut Of, of: &mut Criteria) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut of.any, false, tr("All lines hold"));
        ui.radio_value(&mut of.any, true, tr("One line is enough"));
    });
    let mut gone = None;
    for (i, l) in of.lines.iter_mut().enumerate() {
        let deleted = ui.push_id(i, |ui| match l {
            Line::One(c) => line_ui(ui, at, c),
            Line::Bracket(c) => ui.horizontal_top(|ui| {
                active(ui, &mut c.off);
                ui.group(|ui| ui.vertical(|ui| lines_ui(ui, at, c)));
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
fn line_ui(ui: &mut egui::Ui, at: &mut Of, l: &mut Criterion) -> bool {
    let classes = classes(&at.def.root);
    ui.horizontal(|ui| {
        active(ui, &mut l.off);
        ui.add_enabled_ui(!l.off, |ui| {
            ui.add(egui::TextEdit::singleline(&mut l.property).hint_text(tr("Property")).desired_width(170.0));
            if !classes.is_empty() {
                if let Some(key) = key_picker(ui, &at.session.prj, classes, false, "…") {
                    l.property = key;
                }
            }
            language_ui(ui, &at.session.prj, l);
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
            ui.add_enabled_ui(l.operator != Operator::Empty && !l.property.trim().is_empty(), |ui| values_menu(ui, at, l));
            let quick = ui.add_enabled(l.operator != Operator::Empty, egui::Checkbox::new(&mut l.quick, tr("Quick input")));
            quick.on_hover_text(tr("The navigator shows a box for the value above its list; while it is empty, the line has no effect"));
        });
        icons::button(ui, Icon::Delete, tr("Delete")).clicked()
    }).inner
}

/// The language of a line, in a project with several.
fn language_ui(ui: &mut egui::Ui, prj: &Project, l: &mut Criterion) {
    if prj.languages.targets.is_empty() && l.language.is_empty() {
        return;
    }
    let shown = if l.language.is_empty() { tr("As entered").to_string() } else { language_name(&l.language) };
    let of = egui::ComboBox::from_id_salt("filter_language").width(100.0).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(&mut l.language, String::new(), tr("As entered"));
        for code in &prj.languages.targets {
            ui.selectable_value(&mut l.language, code.clone(), language_name(code));
        }
    });
    of.response.on_hover_text(tr("Language the text is asked for in; without a translation the line finds nothing"));
}

/// The menu of the values the property of a line has in the project.
pub(super) fn values_menu(ui: &mut egui::Ui, at: &mut Of, l: &mut Criterion) {
    // Stays open while the filter is typed and for further alternatives.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (button, _) = egui::containers::menu::MenuButton::new("…").config(config).ui(ui, |ui| values_ui(ui, at, l));
    button.on_hover_text(tr("Values of this property in the project"));
}

fn values_ui(ui: &mut egui::Ui, at: &mut Of, l: &mut Criterion) {
    let id = ui.scope_id().with("value_filter");
    let mut typed: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut typed).hint_text(tr("Filter")).desired_width(220.0));
    match at.values(&l.asked()) {
        Err(e) => {
            ui.colored_label(crate::style::error(), e);
        }
        Ok(found) => {
            let part = typed.to_lowercase();
            let shown: Vec<&(String, usize)> = found.iter().filter(|(v, _)| part.is_empty() || v.to_lowercase().contains(&part)).collect();
            if shown.is_empty() {
                ui.weak(tr("No object has such a value"));
            }
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().max_height(300.0).show_rows(ui, height, shown.len(), |ui, rows| {
                for (value, count) in &shown[rows] {
                    if ui.selectable_label(l.asks_for(value), format!("{} ({count})", value.replace('\n', " "))).clicked() {
                        l.take(value);
                    }
                }
            });
        }
    }
    ui.data_mut(|d| d.insert_temp(id, typed));
}

#[cfg(test)]
mod tests;
