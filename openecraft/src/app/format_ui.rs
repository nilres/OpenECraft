//! The format dialog: the format of a block property as text or as the list of its
//! elements (`format_lang::Elements`), checked with its estimated steps as it changes.

use super::App;
use egui::RichText;
use openecraft_core::block_format::{self, Checked};
use openecraft_core::format_lang::{functions, ElementKind, Elements, Form, FormatError, List};
use openecraft_core::model::Project;
use openecraft_core::properties::{self, FormatDef, ObjectClass, PropDef};
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};

/// What the dialog saves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// A definition of the project, by key.
    Definition(String),
    /// The definition being edited in the property database (saved with it).
    PropertyDraft,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Text,
    Elements,
}

pub(super) struct Draft {
    target: Target,
    class: ObjectClass,
    /// The text of the format when the dialog was opened.
    opened: String,
    text: String,
    tab: Tab,
    /// The check of a text, made again only when the text changes.
    checked: Option<(String, Checked)>,
    /// The element whose fields are being typed: list, place, name and text.
    editing: Option<(List, usize, String, String)>,
    error: Option<String>,
}

impl Draft {
    fn new(target: Target, class: ObjectClass, text: &str) -> Draft {
        Draft { target, class, opened: text.into(), text: text.into(), tab: Tab::default(), checked: None, editing: None, error: None }
    }

    fn checked(&mut self, prj: &Project) -> &Checked {
        if self.checked.as_ref().is_some_and(|(text, _)| *text != self.text) {
            self.checked = None;
        }
        &self.checked.get_or_insert_with(|| (self.text.clone(), block_format::check(prj, self.class, &self.text))).1
    }
}

/// The definitions a format can be given: the project's own with a single value.
pub(super) fn formattable(prj: &Project) -> impl Iterator<Item = &PropDef> {
    prj.property_db.properties.iter().filter(|d| !d.builtin && d.indices == 0)
}

impl App {
    /// Opens the dialog for the definition `key`.
    pub(super) fn open_format(&mut self, key: &str) {
        self.format = formattable(&self.session.prj).find(|d| d.key == key).map(|d| Draft::new(Target::Definition(d.key.clone()), d.class, &d.format.text));
    }

    /// Opens the dialog for the definition being edited in the property database.
    pub(super) fn open_format_of_draft(&mut self) {
        self.format = self.properties_ui.draft_def().map(|d| Draft::new(Target::PropertyDraft, d.class, &d.format.text));
    }

    /// Opens the dialog for the command: the definition being edited, else the first with a
    /// format, else the first.
    pub(super) fn open_format_any(&mut self) {
        let prj = &self.session.prj;
        let editing = self.properties_ui.draft_def().map(|d| d.key.clone()).filter(|k| formattable(prj).any(|d| d.key == *k));
        let key = editing.or_else(|| formattable(prj).find(|d| !d.format.is_empty()).or_else(|| formattable(prj).next()).map(|d| d.key.clone()));
        if let Some(key) = key {
            self.open_format(&key);
        }
    }

    /// Saves the text of the draft: a definition in one undo step, a draft of the property
    /// database into that draft. Refused when the format changed meanwhile.
    fn save_format(&mut self, draft: &Draft) -> Result<(), String> {
        let key = match &draft.target {
            Target::PropertyDraft => return self.properties_ui.set_draft_format(&draft.opened, &draft.text),
            Target::Definition(key) => key,
        };
        let Some(mut d) = formattable(&self.session.prj).find(|d| d.key == *key && d.format.text == draft.opened).cloned() else {
            return Err(tr("The format changed while this dialog was open. Reopen it to edit the format.").into());
        };
        // `define` keeps the bindings of an unchanged text; a changed one is bound anew.
        if d.format.text != draft.text {
            d.format = FormatDef { text: draft.text.clone(), ..Default::default() };
        }
        self.session.edit(openecraft_core::engine::Origin::Editor, "define_property", |prj| properties::define(prj, d))
    }

    pub(super) fn format_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.format.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Format"), "format", None);
        if esc {
            return;
        }
        let (mut open, mut save, mut cancel, mut switch) = (true, false, false, None);
        let prj = &self.session.prj;
        window.open(&mut open).default_width(640.0).show(ctx, |ui| {
            if let Target::Definition(key) = &draft.target {
                ui.horizontal(|ui| {
                    ui.label(tr("Property"));
                    let title = formattable(prj).find(|d| d.key == *key).map_or_else(|| key.clone(), |d| d.title());
                    egui::ComboBox::from_id_salt("format_definition").selected_text(title).show_ui(ui, |ui| {
                        for d in formattable(prj) {
                            if ui.selectable_label(d.key == *key, d.title()).on_hover_text(&d.key).clicked() && d.key != *key {
                                switch = Some(d.key.clone());
                            }
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut draft.tab, Tab::Text, tr("Text"));
                ui.selectable_value(&mut draft.tab, Tab::Elements, tr("Elements"));
            });
            ui.separator();
            match draft.tab {
                Tab::Text => text_tab(ui, &mut draft),
                Tab::Elements => elements_tab(ui, prj, &mut draft),
            }
            ui.separator();
            if !draft.text.trim().is_empty() {
                let checked = draft.checked(prj);
                for e in &checked.errors {
                    ui.colored_label(crate::style::error(), e);
                }
                if checked.cost > 0 {
                    let cost = checked.cost;
                    ui.horizontal(|ui| {
                        ui.label(tr("Estimated steps"));
                        super::properties_ui::steps_label(ui, cost);
                    });
                }
            }
            if let Some(e) = &draft.error {
                ui.colored_label(crate::style::error(), e);
            }
            ui.horizontal(|ui| {
                save = ui.button(tr("Save")).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if !open || cancel {
            return;
        }
        if let Some(key) = switch {
            self.open_format(&key);
            return;
        }
        if save {
            match self.save_format(&draft) {
                Ok(()) => return,
                Err(e) => draft.error = Some(e),
            }
        }
        self.format = Some(draft);
    }
}

fn text_tab(ui: &mut egui::Ui, draft: &mut Draft) {
    let edit = egui::TextEdit::multiline(&mut draft.text).code_editor().desired_width(f32::INFINITY).desired_rows(10);
    if ui.add(edit).changed() {
        draft.error = None;
        draft.editing = None;
    }
}

fn kind_title(kind: ElementKind) -> &'static str {
    match kind {
        ElementKind::Variable => tr("Variable"),
        ElementKind::Path => tr("Property"),
        ElementKind::Text => tr("Text"),
        ElementKind::Function => tr("Function"),
        ElementKind::Condition => tr("Condition"),
        ElementKind::Separator => tr("Separator text"),
        ElementKind::Expression => tr("Expression"),
    }
}

/// The elements as rows; every edit writes the text of the elements back to the draft.
fn elements_tab(ui: &mut egui::Ui, prj: &Project, draft: &mut Draft) {
    if draft.text.trim().is_empty() {
        ui.weak(tr("The format is empty: add its first part."));
        if let Some((List::Items, _, text)) = add_row(ui, prj, draft.class, None) {
            draft.text = text;
        }
        return;
    }
    let Ok(mut els) = Elements::of(&draft.text) else {
        ui.weak(tr("The text has an error: correct it on the Text tab to edit its elements."));
        return;
    };
    let mut result: Option<Result<(), FormatError>> = None;
    for list in [List::Lets, List::Items] {
        let rows = if list == List::Lets { els.lets() } else { els.items() }.to_vec();
        if rows.is_empty() {
            continue;
        }
        ui.label(RichText::new(if list == List::Lets { tr("Variables") } else { tr("Result") }).strong());
        // In `join` the separator stays first.
        let first = usize::from(list == List::Items && els.form() == Form::Join);
        for (i, el) in rows.iter().enumerate() {
            ui.push_id((list == List::Lets, i), |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([80.0, 18.0], egui::Label::new(kind_title(el.kind)).truncate());
                    let typed = draft.editing.as_ref().filter(|(l, at, ..)| *l == list && *at == i);
                    let (mut name, mut text) = typed.map_or_else(|| (el.name.clone(), el.text.clone()), |(_, _, n, t)| (n.clone(), t.clone()));
                    let (mut changed, mut done) = (false, false);
                    if list == List::Lets {
                        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(90.0).font(egui::TextStyle::Monospace));
                        (changed, done) = (r.changed(), r.lost_focus());
                        ui.label("=");
                    }
                    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(320.0).font(egui::TextStyle::Monospace));
                    changed |= r.changed();
                    done |= r.lost_focus();
                    if changed {
                        draft.editing = Some((list, i, name.clone(), text.clone()));
                    }
                    if done && draft.editing.as_ref().is_some_and(|(l, at, ..)| *l == list && *at == i) {
                        let set = if list == List::Lets { els.set_let(i, &name, &text) } else { els.set(i, &text) };
                        // A refused text stays in its field with the message.
                        if set.is_ok() {
                            draft.editing = None;
                        }
                        result = Some(set);
                    }
                    if el.kind == ElementKind::Path {
                        if let Some(key) = super::properties_ui::key_picker(ui, prj, &[draft.class], false, &tr("Property")) {
                            result = Some(els.set(i, &key));
                        }
                    }
                    if ui.add_enabled_ui(i > first, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        result = Some(els.move_to(list, i, i - 1));
                    }
                    if ui.add_enabled_ui(i >= first && i + 1 < rows.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        result = Some(els.move_to(list, i, i + 1));
                    }
                    let removable = list == List::Lets || (i >= first && rows.len() > 1);
                    if ui.add_enabled_ui(removable, |ui| icons::button(ui, Icon::Delete, tr("Delete"))).inner.clicked() {
                        result = Some(els.remove(list, i));
                    }
                });
            });
        }
    }
    ui.add_space(4.0);
    match add_row(ui, prj, draft.class, Some(&els)) {
        Some((List::Lets, name, text)) => result = Some(els.insert_let(els.lets().len(), &name, &text)),
        Some((List::Items, _, text)) => result = Some(els.insert(els.items().len(), &text)),
        None => {}
    }
    match result {
        Some(Ok(())) => {
            draft.text = els.text();
            draft.error = None;
        }
        Some(Err(e)) => draft.error = Some(e.message),
        None => {}
    }
}

/// The menus that add an element; gives its list, its name (of a variable) and its text.
fn add_row(ui: &mut egui::Ui, prj: &Project, class: ObjectClass, els: Option<&Elements>) -> Option<(List, String, String)> {
    let mut added = None;
    let empty = "\"\"";
    ui.horizontal(|ui| {
        if let Some(key) = super::properties_ui::key_picker(ui, prj, &[class], false, &tr("Add property")) {
            added = Some((List::Items, String::new(), key));
        }
        ui.menu_button(tr("Add"), |ui| {
            let mut add = |list: List, name: String, text: String| added = Some((list, name, text));
            if ui.button(tr("Text")).clicked() {
                add(List::Items, String::new(), empty.into());
            }
            ui.menu_button(tr("Function"), |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for f in functions() {
                        if ui.button(f.name).clicked() {
                            add(List::Items, String::new(), format!("{}({})", f.name, vec![empty; f.least].join(", ")));
                        }
                    }
                });
            });
            if ui.button(tr("Condition")).clicked() {
                add(List::Items, String::new(), format!("if true {{ {empty} }} else {{ {empty} }}"));
            }
            if ui.add_enabled(els.is_some_and(|e| e.form() == Form::Join), egui::Button::new(tr("Separator text"))).on_disabled_hover_text(tr("Only a join has separators")).clicked() {
                add(List::Items, String::new(), "sep(\" \")".into());
            }
            if let Some(els) = els {
                if ui.button(tr("Variable")).clicked() {
                    let name = (1..).map(|n| format!("v{n}")).find(|n| !els.lets().iter().any(|l| l.name == *n)).unwrap_or_default();
                    add(List::Lets, name, empty.into());
                }
            }
        });
    });
    added
}

#[cfg(test)]
mod tests;
