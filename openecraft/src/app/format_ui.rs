//! The format dialog: the format of a block property as text or as the list of its
//! elements (`format_lang::Elements`), checked with its estimated steps as it changes.

use super::App;
use egui::RichText;
use openecraft_core::block_format::{self, Checked, SetSizes};
use openecraft_core::engine;
use openecraft_core::format_lang::{functions, print, ElementKind, Elements, Form, Kind, List};
use openecraft_core::model::Project;
use openecraft_core::properties::{self, FormatDef, ObjectClass, PropDef};
use openecraft_i18n::{lang, tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};

/// What the dialog saves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// A definition of the project, by key.
    Definition(String),
    /// The definition being edited in the property database (saved with it), by the
    /// generation of that draft.
    PropertyDraft(u64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Text,
    Elements,
}

/// What a check depends on: the text, the committed state of the project, the class and
/// kinds of the definition and the language of its messages.
type CheckedFor = (String, u64, ObjectClass, Vec<ObjectClass>, Lang);

pub(super) struct Draft {
    target: Target,
    /// The project of the definition (`App::current` when the dialog was opened).
    project: u32,
    /// The text of the format when the dialog was opened.
    opened: String,
    text: String,
    tab: Tab,
    /// The check of a text, made again only when what it depends on changes.
    checked: Option<(CheckedFor, Checked)>,
    /// The sizes of the sets for the estimate, by the committed state they were taken at:
    /// they scan the whole project.
    sizes: Option<(u64, SetSizes)>,
    /// The element whose fields are being typed: list, place, name and text.
    editing: Option<(List, usize, String, String)>,
    error: Option<String>,
}

impl Draft {
    fn new(target: Target, project: u32, text: &str) -> Draft {
        Draft { target, project, opened: text.into(), text: text.into(), tab: Tab::default(), checked: None, sizes: None, editing: None, error: None }
    }

    fn checked(&mut self, prj: &Project, state: u64, def: &PropDef) -> &Checked {
        let key = (self.text.clone(), state, def.class, def.kinds.clone(), lang());
        if self.checked.as_ref().is_none_or(|(k, _)| *k != key) {
            if self.sizes.is_none_or(|(at, _)| at != state) {
                self.sizes = Some((state, SetSizes::of(prj)));
            }
            let sizes = self.sizes.map(|(_, s)| s).unwrap_or_default();
            self.checked = Some((key, block_format::check_def_with(prj, def, &self.text, &sizes)));
        }
        &self.checked.as_ref().expect("checked above").1
    }

    /// Whether closing the dialog would lose something typed.
    fn unsaved(&self) -> bool {
        self.text != self.opened || self.editing.is_some()
    }

    /// Takes the format as it is stored now (after an undo, a command, another user): with
    /// nothing typed the dialog follows it; else gives whether it is no longer the one the
    /// dialog was opened with, which a save refuses.
    fn follow(&mut self, stored: &str) -> bool {
        if stored == self.opened {
            return false;
        }
        if self.unsaved() {
            return true;
        }
        (self.opened, self.text) = (stored.into(), stored.into());
        false
    }
}

/// An edit of the Elements tab.
enum RowEdit {
    /// The typed name and text of a row.
    Set(List, usize, String, String),
    /// A property picked for a row.
    Pick(usize, String),
    Move(List, usize, usize),
    Remove(List, usize),
    /// A new row at the end: its list, name (of a variable) and text.
    Insert(List, String, String),
    /// A property picked as a new part at the end.
    AddProperty(String),
}

/// Applies the edits of a frame of the Elements tab in turn: a typed text first (it moves
/// no row), the rest only if it is taken.
fn apply_all(draft: &mut Draft, mut edits: Vec<RowEdit>) {
    edits.sort_by_key(|e| !matches!(e, RowEdit::Set(..)));
    for edit in edits {
        if !apply(draft, edit) {
            break;
        }
    }
}

/// Applies an edit of the Elements tab to the text of the draft, or gives its message;
/// whether it was taken. A typed row stays in its fields only until an edit succeeds: its
/// place may change.
fn apply(draft: &mut Draft, edit: RowEdit) -> bool {
    if let RowEdit::Pick(_, key) | RowEdit::AddProperty(key) = &edit {
        if !representable(key) {
            draft.error = Some(tr_fmt!("The key {} cannot be written in a format.", key));
            return false;
        }
    }
    let result = if draft.text.trim().is_empty() {
        match edit {
            RowEdit::Insert(List::Items, _, text) | RowEdit::AddProperty(text) => Ok(text),
            _ => return false,
        }
    } else {
        Elements::of(&draft.text).and_then(|mut els| {
            match edit {
                RowEdit::Set(List::Lets, i, name, text) => els.set_let(i, &name, &text),
                RowEdit::Set(List::Items, i, _, text) | RowEdit::Pick(i, text) => els.set(i, &text),
                RowEdit::Move(list, from, to) => els.move_to(list, from, to),
                RowEdit::Remove(list, i) => els.remove(list, i),
                RowEdit::Insert(List::Lets, name, text) => els.insert_let(els.lets().len(), &name, &text),
                RowEdit::Insert(List::Items, _, text) | RowEdit::AddProperty(text) => els.insert(els.items().len(), &text),
            }
            .map(|()| els.text())
        })
    };
    match result {
        Ok(text) => {
            (draft.text, draft.editing, draft.error) = (text, None, None);
            true
        }
        Err(e) => {
            draft.error = Some(e.message);
            false
        }
    }
}

/// Whether a picked key reads as itself in a format: a single path written as the key.
fn representable(key: &str) -> bool {
    block_format::parse(key).is_ok_and(|e| matches!(e.kind, Kind::Path(_)) && print(&e) == key)
}

/// The definitions a format can be given: the project's own with a single value.
pub(super) fn formattable(prj: &Project) -> impl Iterator<Item = &PropDef> {
    prj.property_db.properties.iter().filter(|d| !d.builtin && d.indices == 0)
}

impl App {
    /// Opens the dialog for the definition `key`: for the draft of the property database if
    /// that is the definition being edited there for this project.
    pub(super) fn open_format(&mut self, key: &str) {
        if self.properties_ui.draft_def(self.current).is_some_and(|d| d.key == key) {
            return self.open_format_of_draft();
        }
        let draft = formattable(&self.session.prj).find(|d| d.key == key).map(|d| Draft::new(Target::Definition(d.key.clone()), self.current, &d.format.text));
        self.show_format(draft);
    }

    /// Opens the dialog for the definition being edited in the property database.
    pub(super) fn open_format_of_draft(&mut self) {
        let generation = self.properties_ui.draft_gen();
        let draft = self.properties_ui.draft_def(self.current).map(|d| Draft::new(Target::PropertyDraft(generation), self.current, &d.format.text));
        self.show_format(draft);
    }

    /// Shows the dialog with `next`. An open dialog with something typed stays, with a note
    /// when another definition was asked for; one of the same definition stays as it is.
    fn show_format(&mut self, next: Option<Draft>) {
        let Some(next) = next else { return };
        if let Some(open) = &mut self.format {
            let same = open.target == next.target && open.project == next.project;
            if open.unsaved() && !same {
                open.error = Some(tr("Save or cancel the changes to edit another property.").into());
            }
            if open.unsaved() || same {
                return;
            }
        }
        self.format = Some(next);
    }

    /// Closes the dialog of `project`, which was replaced by another one.
    pub(super) fn close_format(&mut self, project: u32) {
        if self.format.as_ref().is_some_and(|d| d.project == project) {
            self.format = None;
        }
    }

    /// Opens the dialog for the command: the definition being edited, else the first with a
    /// format, else the first.
    pub(super) fn open_format_any(&mut self) {
        let prj = &self.session.prj;
        let editing = self.properties_ui.draft_def(self.current).map(|d| d.key.clone()).filter(|k| formattable(prj).any(|d| d.key == *k));
        let key = editing.or_else(|| formattable(prj).find(|d| !d.format.is_empty()).or_else(|| formattable(prj).next()).map(|d| d.key.clone()));
        if let Some(key) = key {
            self.open_format(&key);
        }
    }

    /// The definition the dialog edits as it is now, in the project in `session`.
    fn format_def(&self, draft: &Draft) -> Option<PropDef> {
        match &draft.target {
            Target::Definition(key) => formattable(&self.session.prj).find(|d| d.key == *key).cloned(),
            Target::PropertyDraft(generation) => self.properties_ui.draft_def(draft.project).filter(|_| *generation == self.properties_ui.draft_gen()).cloned(),
        }
    }

    /// Saves the text of the draft: a definition in one undo step (and into the draft of the
    /// property database of that key), a draft of the property database into that draft.
    /// Refused while an element is refused, when the format changed meanwhile and when the
    /// user may only view the project.
    fn save_format(&mut self, draft: &Draft) -> Result<(), String> {
        if draft.editing.is_some() {
            return Err(tr("Correct the element in its field, or switch to the Text tab to drop it.").into());
        }
        let key = match &draft.target {
            Target::PropertyDraft(generation) => return self.properties_ui.set_draft_format(*generation, &draft.opened, &draft.text),
            Target::Definition(key) => key,
        };
        if draft.project == crate::projects::MAIN && self.remote.viewer() {
            return Err(tr("You may only view this project.").into());
        }
        let Some(mut d) = formattable(&self.session.prj).find(|d| d.key == *key && d.format.text == draft.opened).cloned() else {
            return Err(tr("The format changed while this dialog was open. Reopen it to edit the format.").into());
        };
        // `define` keeps the bindings of an unchanged text; a changed one is bound anew.
        if d.format.text != draft.text {
            d.format = FormatDef { text: draft.text.clone(), ..Default::default() };
        }
        if self.session.has_open_ops() {
            self.session.commit(true);
        }
        let mut next = Project::clone(&self.session.prj);
        properties::define(&mut next, d)?;
        let ops = engine::diff(&self.session.prj, &next).into_iter().map(engine::Op::Typed).collect();
        self.session.edit_ops(engine::Origin::Editor, "define_property", ops).map_err(|e| e.to_string())?;
        // A draft of the same definition of this project in the property database must not save
        // the old text back.
        if self.properties_ui.draft_def(draft.project).is_some_and(|d| d.key == *key) {
            let _ = self.properties_ui.set_draft_format(self.properties_ui.draft_gen(), &draft.opened, &draft.text);
        }
        Ok(())
    }

    /// The dialog, drawn and saved with its own project in `session`; it closes with that
    /// project.
    pub(super) fn format_window(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.format.take() else { return };
        if self.session_of(draft.project).is_none() {
            return;
        }
        let before = self.current;
        self.activate(draft.project);
        self.format_window_of(ctx, draft);
        self.activate(before);
    }

    fn format_window_of(&mut self, ctx: &egui::Context, mut draft: Draft) {
        let (window, esc) = self.dialogs.window(ctx, tr("Format"), "format", None);
        if esc {
            return;
        }
        let (mut open, mut save, mut cancel, mut switch, mut edits) = (true, false, false, None, Vec::new());
        let def = self.format_def(&draft);
        // A format that changed meanwhile is followed, or said at once: not only at Save.
        let stale = def.as_ref().is_none_or(|d| draft.follow(&d.format.text));
        let classes = def.as_ref().map(block_format::classes_of).unwrap_or_default();
        let unsaved = draft.unsaved();
        let prj = &self.session.prj;
        let state = self.session.history.state();
        window.open(&mut open).default_width(640.0).show(ctx, |ui| {
            if let Target::Definition(key) = &draft.target {
                ui.horizontal(|ui| {
                    ui.label(tr("Property"));
                    let title = formattable(prj).find(|d| d.key == *key).map_or_else(|| key.clone(), |d| d.title());
                    ui.add_enabled_ui(!unsaved, |ui| {
                        egui::ComboBox::from_id_salt("format_definition").selected_text(title).show_ui(ui, |ui| {
                            for d in formattable(prj) {
                                if ui.selectable_label(d.key == *key, d.title()).on_hover_text(&d.key).clicked() && d.key != *key {
                                    switch = Some(d.key.clone());
                                }
                            }
                        })
                        .response
                        .on_disabled_hover_text(tr("Save or cancel the changes to edit another property."));
                    });
                });
            } else {
                if let Some(d) = &def {
                    ui.horizontal(|ui| {
                        ui.label(tr("Property"));
                        ui.strong(d.title());
                    });
                }
                ui.weak(tr("This format is saved when the property is saved in the property database."));
            }
            ui.horizontal(|ui| {
                let tab = draft.tab;
                ui.selectable_value(&mut draft.tab, Tab::Text, tr("Text"));
                ui.selectable_value(&mut draft.tab, Tab::Elements, tr("Elements"));
                // A row being typed on the Elements tab is dropped with the tab.
                if draft.tab != tab {
                    draft.editing = None;
                }
            });
            ui.separator();
            match draft.tab {
                Tab::Text => text_tab(ui, &mut draft),
                Tab::Elements => edits = elements_tab(ui, prj, &classes, &mut draft),
            }
            ui.separator();
            if stale {
                ui.colored_label(crate::style::error(), tr("The format changed while this dialog was open. Reopen it to edit the format."));
            }
            if let Some(def) = def.as_ref().filter(|_| !draft.text.trim().is_empty()) {
                let checked = draft.checked(prj, state, def);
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
        apply_all(&mut draft, edits);
        if !open || cancel {
            return;
        }
        if save {
            match self.save_format(&draft) {
                Ok(()) => return,
                Err(e) => draft.error = Some(e),
            }
        }
        self.format = Some(draft);
        // Another property is asked for like from any opener: a row still typed keeps the dialog.
        if let Some(key) = switch {
            self.open_format(&key);
        }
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

/// The elements as rows; gives the edits made, in order, applied by [`apply_all`]. The fields
/// of a row being typed are kept in the draft.
fn elements_tab(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], draft: &mut Draft) -> Vec<RowEdit> {
    if draft.text.trim().is_empty() {
        ui.weak(tr("The format is empty: add its first part."));
        return add_row(ui, prj, classes, None).into_iter().collect();
    }
    let Ok(els) = Elements::of(&draft.text) else {
        ui.weak(tr("The text has an error: correct it on the Text tab to edit its elements."));
        return Vec::new();
    };
    let mut edits = Vec::new();
    for list in [List::Lets, List::Items] {
        let rows = if list == List::Lets { els.lets() } else { els.items() };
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
                    // A refused text stays in its field with the message.
                    if done && draft.editing.as_ref().is_some_and(|(l, at, ..)| *l == list && *at == i) {
                        edits.push(RowEdit::Set(list, i, name, text));
                    }
                    if el.kind == ElementKind::Path {
                        if let Some(key) = super::properties_ui::key_picker(ui, prj, classes, false, tr("Property")) {
                            edits.push(RowEdit::Pick(i, key));
                        }
                    }
                    if ui.add_enabled_ui(i > first, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        edits.push(RowEdit::Move(list, i, i - 1));
                    }
                    if ui.add_enabled_ui(i >= first && i + 1 < rows.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        edits.push(RowEdit::Move(list, i, i + 1));
                    }
                    let removable = list == List::Lets || (i >= first && rows.len() > 1);
                    if ui.add_enabled_ui(removable, |ui| icons::button(ui, Icon::Delete, tr("Delete"))).inner.clicked() {
                        edits.push(RowEdit::Remove(list, i));
                    }
                });
            });
        }
    }
    ui.add_space(4.0);
    edits.extend(add_row(ui, prj, classes, Some(&els)));
    edits
}

/// The menus that add an element at the end.
fn add_row(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], els: Option<&Elements>) -> Option<RowEdit> {
    let mut added = None;
    let empty = "\"\"";
    ui.horizontal(|ui| {
        if let Some(key) = super::properties_ui::key_picker(ui, prj, classes, false, tr("Add property")) {
            added = Some(RowEdit::AddProperty(key));
        }
        ui.menu_button(tr("Add"), |ui| {
            let mut add = |list: List, name: String, text: String| added = Some(RowEdit::Insert(list, name, text));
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
