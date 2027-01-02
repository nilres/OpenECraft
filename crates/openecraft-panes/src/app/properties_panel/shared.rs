//! The properties the devices and the functions of several selected symbols have in common: one entry is written to
//! all of them in one undo step, or to none when one refuses it.

use super::*;
use super::super::property_editors_ui::{self, EditorState, Field};
use crate::jobs::Job;
use openecraft_core::letter_codes;
use openecraft_core::properties::{DataType, Group, Object, PropDef};
use openecraft_i18n::Lang;
use std::collections::BTreeSet;

/// What the lists of the two cards hold.
#[derive(Default)]
pub struct SharedGrids {
    devices: SharedGrid,
    functions: SharedGrid,
    /// The text typed in a field of either card that is not written yet.
    typed: Option<Typed>,
    /// The property editor of a plugin that is open.
    editor: EditorState,
}

#[derive(Default)]
struct SharedGrid {
    filter: String,
    filled: bool,
    rows: Option<(MadeOf, Vec<Row>)>,
    job: Option<(MadeOf, Job<Vec<Row>>)>,
}

/// The symbols a card is of, by their ids: all project windows share the cards.
#[derive(Clone, Debug, PartialEq)]
struct At {
    project: u32,
    page: u64,
    symbols: Vec<u64>,
}

/// What rows are made of: the symbols, the generation of the project and the language.
type MadeOf = (At, u64, Lang);

/// A property with all its row shows, worked out beside the window.
struct Row {
    key: String,
    def: PropDef,
    title: String,
    own: Option<String>,
    any: bool,
    /// The value in effect as shown; `None` where it differs.
    shown: Option<String>,
    /// The values to choose from with their titles; empty for a text field.
    options: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Devices,
    Functions,
}

/// A text typed for the symbols of `at`, whatever is selected when it is written.
struct Typed {
    at: At,
    of: Of,
    key: String,
    text: String,
    /// What it writes; `None`: nothing.
    value: Option<String>,
    /// The pass its field was drawn in last.
    pass: u64,
}

impl Typed {
    fn is(&self, at: &At, of: Of, key: &str) -> bool {
        self.of == of && self.key == key && self.at == *at
    }
}

impl Of {
    /// The objects of `symbols` whose properties the card shows. A further placement is named by its own id: what
    /// belongs to its function goes there, what it has of its own stays with it.
    fn objects(self, symbols: &[&SymbolInst]) -> Vec<Object> {
        match self {
            Of::Devices => {
                let tags: BTreeSet<&str> = symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect();
                tags.into_iter().map(|t| Object::Device(t.to_string())).collect()
            }
            Of::Functions => symbols.iter().map(|s| Object::Function(s.id)).collect(),
        }
    }

    /// How many devices or functions `symbols` are.
    fn count(self, prj: &Project, symbols: &[&SymbolInst]) -> usize {
        match self {
            Of::Devices => symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect::<BTreeSet<_>>().len(),
            Of::Functions => symbols.iter().map(|s| prj.function_of(s).id).collect::<BTreeSet<_>>().len(),
        }
    }
}

impl Row {
    /// What typing `text` into the field that showed `before` writes. An empty field of values that differ says nothing
    /// about them: only the button removes those.
    fn entry(&self, text: &str, before: &str) -> Option<String> {
        if text == before || (self.own.is_none() && text.trim().is_empty()) {
            return None;
        }
        Some(self.def.entry_text(text, ""))
    }

    /// What stands in a field without a value of its own all have: the one in effect they share, or that they differ.
    fn hint(&self) -> String {
        self.shown.clone().unwrap_or_else(|| tr("(several)").to_string())
    }
}

/// The rows of `objects`.
fn rows(prj: &Project, objects: &[Object]) -> Vec<Row> {
    let shared = properties::shared(prj, objects);
    // Without a class of its own a device has the one of its symbol or part.
    let class = shared.iter().any(|s| s.key == letter_codes::DEVICE_CLASS).then(|| {
        let classes = letter_codes::device_classes(prj);
        let titles: BTreeSet<String> = objects
            .iter()
            .map(|o| match o {
                Object::Device(tag) => classes.get(tag).map(|c| letter_codes::class_title_in(prj, &c.class)).unwrap_or_default(),
                _ => String::new(),
            })
            .collect();
        titles.first().filter(|_| titles.len() == 1).cloned()
    });
    shared
        .into_iter()
        .map(|s| {
            let d = s.def;
            let classes = s.key == letter_codes::DEVICE_CLASS;
            let options = match d.ty {
                _ if classes => letter_codes::classes(prj),
                DataType::Bool => vec![("true".into(), tr("Yes").into()), ("false".into(), tr("No").into())],
                DataType::Choice => d.choices.iter().map(|c| (c.clone(), d.choice_title(c))).collect(),
                _ => Vec::new(),
            };
            let shown = match d.ty {
                _ if classes => class.clone().flatten(),
                DataType::Choice => s.shown.map(|v| d.choice_title(&v)),
                _ => s.shown,
            };
            Row { title: d.title_of(&s.key), def: d.clone(), own: s.own, any: s.any, shown, options, key: s.key }
        })
        .collect()
}

impl SharedGrid {
    /// Has the rows of `made_of` worked out beside the window, one job at a time and none while the mouse is down.
    fn refresh(&mut self, ctx: &egui::Context, prj: &Project, made_of: &MadeOf, objects: Vec<Object>) {
        if let Some(done) = self.job.as_ref().and_then(|(_, job)| job.take()) {
            let rows = done.unwrap_or_else(|e| {
                log::warn!("shared properties: {e}");
                Vec::new()
            });
            self.rows = self.job.take().map(|(of, _)| (of, rows));
        }
        let current = self.rows.as_ref().is_some_and(|(of, _)| of == made_of);
        if current || self.job.is_some() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let (prj, lang) = (prj.clone(), made_of.2);
        let work = move || openecraft_i18n::with_lang(lang, || rows(&prj, &objects));
        self.job = Some((made_of.clone(), Job::start(tr("Properties").to_string(), ctx, work)));
    }

    /// The rows to show for the symbols of `made_of`: those of an earlier state of the project until the new ones are there.
    fn rows_of(&self, made_of: &MadeOf) -> Option<&[Row]> {
        self.rows.as_ref().filter(|(of, _)| of.0 == made_of.0 && of.2 == made_of.2).map(|(_, rows)| rows.as_slice())
    }
}

/// The property editors of the plugins for the objects of a card.
struct Editors<'a> {
    plugins: &'a Plugins,
    prj: &'a Project,
    objects: &'a [Object],
    state: &'a mut EditorState,
}

/// The list of the card `of` with its filter; the key and the value of an entry made.
fn grid(ui: &mut egui::Ui, grid: &mut SharedGrid, typed: &mut Option<Typed>, made_of: &MadeOf, of: Of, held: bool, editors: &mut Editors) -> Option<(String, String)> {
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut grid.filter).hint_text(tr("Filter")).desired_width(110.0));
        ui.checkbox(&mut grid.filled, tr("With values only"));
    });
    let Some(rows) = grid.rows_of(made_of) else {
        ui.spinner();
        return None;
    };
    let f = grid.filter.to_lowercase();
    let all_open = !f.is_empty() || grid.filled;
    let listed = |r: &&Row| (f.is_empty() || r.title.to_lowercase().contains(&f) || r.key.contains(&f)) && (!grid.filled || r.any || r.shown.as_deref() != Some(""));
    let mut made = None;
    let mut none = true;
    for g in Group::ALL {
        let rows: Vec<&Row> = rows.iter().filter(|r| r.def.group == g).filter(listed).collect();
        if rows.is_empty() {
            continue;
        }
        none = false;
        let header = egui::CollapsingHeader::new(format!("{} ({})", g.title(), rows.len())).id_salt(("shared", g));
        header.open(all_open.then_some(true)).default_open(matches!(g, Group::General)).show(ui, |ui| {
            ui.add_enabled_ui(!held, |ui| {
                for row in rows {
                    if let Some(value) = row_ui(ui, row, &made_of.0, of, typed, editors) {
                        made = Some((row.key.clone(), value));
                    }
                }
            });
        });
    }
    if none {
        ui.weak(tr("The selected objects have no such property in common."));
    }
    made
}

/// The name of a property above its field, so that neither is cut off in a narrow pane; the value entered.
fn row_ui(ui: &mut egui::Ui, row: &Row, at: &At, of: Of, typed: &mut Option<Typed>, editors: &mut Editors) -> Option<String> {
    let d = &row.def;
    let mut made = None;
    ui.add(egui::Label::new(&row.title).wrap()).on_hover_text(format!("{}\n{}", row.key, d.ty.title()));
    // Other symbols have other fields: the cursor and the undo of a field do not go on in theirs.
    ui.push_id((&row.key, &at.symbols), |ui| {
        ui_kit::row_from_right(ui, |ui| {
            if row.any && icons::button(ui, Icon::Delete, tr("Remove the value")).clicked() {
                made = Some(String::new());
            }
            let field = Field { plugins: editors.plugins, prj: editors.prj, objects: editors.objects, key: &row.key, def: d, value: row.own.as_deref().unwrap_or_default() };
            made = made.take().or(property_editors_ui::buttons(ui, editors.state, &field));
            if !row.options.is_empty() {
                made = made.take().or_else(|| choice(ui, row));
                return;
            }
            let unit = d.view_unit("").filter(|_| d.ty == DataType::Quantity).map_or(d.unit.as_str(), |u| u.symbol);
            if !unit.is_empty() {
                ui.weak(unit);
            }
            if let Some(value) = text_entry(ui, row, at, of, typed) {
                made = made.take().or(Some(value));
            }
        });
    });
    ui.add_space(2.0);
    made
}

/// The values of a property to choose from; the one chosen.
fn choice(ui: &mut egui::Ui, row: &Row) -> Option<String> {
    let mut value = row.own.clone();
    let own = row.own.as_deref().filter(|v| !v.is_empty());
    let shown = match own {
        Some(v) => RichText::new(row.options.iter().find(|o| o.0 == v).map_or_else(|| row.def.format(v), |o| o.1.clone())),
        None => RichText::new(row.hint()).weak(),
    };
    egui::ComboBox::from_id_salt("value").selected_text(shown).width(ui.available_width()).truncate().show_ui(ui, |ui| {
        ui.selectable_value(&mut value, Some(String::new()), "–");
        for (v, title) in &row.options {
            ui.selectable_value(&mut value, Some(v.clone()), title);
        }
    });
    value.filter(|v| row.own.as_ref() != Some(v))
}

/// The text field of a property; what was typed once the field is left. Esc drops it.
fn text_entry(ui: &mut egui::Ui, row: &Row, at: &At, of: Of, typed: &mut Option<Typed>) -> Option<String> {
    let before = row.def.edit_text(row.own.as_deref().unwrap_or_default(), "");
    let pass = ui.ctx().cumulative_pass_nr();
    let mine = typed.as_mut().filter(|t| t.is(at, of, &row.key));
    let mut text = match mine {
        Some(t) => {
            t.pass = pass;
            t.text.clone()
        }
        None => before.clone(),
    };
    let edit = if row.def.ty == DataType::MultiLine { egui::TextEdit::multiline(&mut text).desired_rows(2) } else { egui::TextEdit::singleline(&mut text) };
    let r = ui.add(edit.id_salt("value").hint_text(row.hint()).desired_width(ui.available_width()));
    if r.changed() {
        *typed = Some(Typed { at: at.clone(), of, key: row.key.clone(), value: row.entry(&text, &before), text, pass });
    }
    if !r.lost_focus() {
        return None;
    }
    let left = typed.take_if(|t| t.is(at, of, &row.key))?;
    left.value.filter(|_| !ui.input(|i| i.key_pressed(egui::Key::Escape)))
}

/// The step that gives the property `key` of `objects` the value.
fn step(objects: &[Object], key: String, value: String) -> Step {
    let named = |o: &Object| match o {
        Object::Device(tag) => Some(format!("device:{tag}")),
        Object::Function(id) => Some(format!("function:{id}")),
        _ => None,
    };
    let objects: Vec<String> = objects.iter().filter_map(named).collect();
    Step::Command { name: "set_properties", args: serde_json::json!({ "objects": objects, "values": { key: value } }) }
}

impl PropertiesState<'_> {
    /// Why the card `of` of `symbols` on the page `page` takes no entry.
    fn shared_held(&self, page: usize, symbols: &[&SymbolInst], of: Of) -> Option<String> {
        let prj = &self.session.prj;
        if self.view_only {
            return Some(tr("Read only").to_string());
        }
        let Some(command) = self.plugins.command("set_properties") else {
            return Some(tr("The plugin of properties is switched off").to_string());
        };
        if let Some(right) = self.plugins.missing_right(command) {
            return Some(openecraft_core::collab::needs(right));
        }
        if prj.pages[page].locked {
            return Some(tr("Released page – read only").to_string());
        }
        if let Some(user) = super::super::remote_ui::page_holder(prj, self.limits.shared, page) {
            return Some(tr_fmt!("Locked by {} – read only", user));
        }
        match of {
            Of::Devices => symbols.iter().find_map(|s| super::super::remote_ui::kept(&self.limits.sections, |l| l.device(&s.tag))).map(str::to_string),
            Of::Functions => symbols.iter().find_map(|s| function_held(prj, &self.limits, page, s)),
        }
    }

    /// A card with what the devices of the symbols among `shown` have in common and one for their functions, each where
    /// there are several.
    pub(super) fn shared_cards(&mut self, ui: &mut egui::Ui, pi: usize, shown: &BTreeSet<u64>, out: &mut Edits) {
        let prj: &Project = &self.session.prj;
        let page = &prj.pages[pi];
        let symbols: Vec<&SymbolInst> = page.symbols.iter().filter(|s| shown.contains(&s.id)).collect();
        let at = At { project: self.project, page: page.id, symbols: symbols.iter().map(|s| s.id).collect() };
        let made_of = (at, self.session.prj.generation(), openecraft_i18n::lang());
        for of in [Of::Devices, Of::Functions] {
            let count = of.count(prj, &symbols);
            if count < 2 {
                continue;
            }
            let held = self.shared_held(pi, &symbols, of);
            let SharedGrids { devices, functions, typed, editor } = &mut self.grids.shared;
            let (state, title, id) = match of {
                Of::Devices => (devices, tr_fmt!("Properties of {} devices", count), "shared_devices"),
                Of::Functions => (functions, tr_fmt!("Properties of {} functions", count), "shared_functions"),
            };
            let objects = of.objects(&symbols);
            state.refresh(ui.ctx(), prj, &made_of, objects.clone());
            ui.add_space(6.0);
            let mut editors = Editors { plugins: self.plugins, prj, objects: &objects, state: editor };
            let made = ui.push_id(id, |ui| {
                ui_kit::card(ui, |ui| {
                    ui_kit::card_header(ui, &title);
                    // A page that is read only as a whole says so at the top of the pane.
                    if let Some(why) = held.as_deref().filter(|_| ui.is_enabled()) {
                        lock_note(ui, why);
                    }
                    grid(ui, state, typed, &made_of, of, held.is_some(), &mut editors)
                })
            });
            if let Some((key, value)) = made.inner.filter(|_| held.is_none() && ui.is_enabled()) {
                out.steps.push(step(&objects, key, value));
            }
        }
    }

    /// Writes the text typed in a field that is gone, as after a click that selected something else, to the symbols it
    /// was typed for. After a time without the pane or in another project it is dropped.
    pub(super) fn take_left_entry(&mut self, ui: &egui::Ui, out: &mut Edits) {
        let pass = ui.ctx().cumulative_pass_nr();
        let Some(left) = self.grids.shared.typed.take_if(|t| t.pass != pass) else { return };
        let Some(value) = left.value.filter(|_| left.at.project == self.project && pass == left.pass + 1) else { return };
        let prj: &Project = &self.session.prj;
        let Some(pi) = prj.pages.iter().position(|p| p.id == left.at.page) else { return };
        let symbols: Vec<&SymbolInst> = prj.pages[pi].symbols.iter().filter(|s| left.at.symbols.contains(&s.id)).collect();
        if symbols.is_empty() {
            return;
        }
        match self.shared_held(pi, &symbols, left.of) {
            Some(why) => self.asked.error(why),
            None => out.steps.push(step(&left.of.objects(&symbols), left.key, value)),
        }
    }
}

#[cfg(test)]
mod tests;
