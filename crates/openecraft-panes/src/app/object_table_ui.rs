//! Table of objects (F11.3): functions, devices and cables collected from the selections of several pages, a row
//! each, with the properties the user picks as columns. A cell writes one object, a column is filled in one step.

use super::properties_ui::{key_picker, shared_field, SharedRow};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::model::properties::ObjectClass;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, Object, TableCell};
use openecraft_core::tables::scheme;
use openecraft_core::tag_form::{self, Part};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// An object of the table by its hidden id, which a rename keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowOf {
    Device(u64),
    Function(u64),
    Cable(u64),
}

impl RowOf {
    /// The object as it is named now; none when it is gone.
    fn object(self, prj: &Project) -> Option<Object> {
        let object = match self {
            RowOf::Device(id) => Object::Device(prj.names.tag_of(id)?.to_string()),
            RowOf::Function(id) => Object::Function(id),
            RowOf::Cable(id) => Object::Cable(prj.cables.iter().find(|c| c.id == id)?.tag.clone()),
        };
        object.exists(prj).then_some(object)
    }
}

/// The name of an object in the commands.
fn key_of(object: &Object) -> String {
    match object {
        Object::Device(tag) => format!("device:{tag}"),
        Object::Cable(tag) => format!("cable:{tag}"),
        Object::Function(id) => format!("function:{id}"),
        _ => String::new(),
    }
}

/// The table as it was made: the state of the project, the objects, the columns and their cells.
type Made = (u64, Vec<(RowOf, Object)>, Vec<String>, Vec<Vec<Option<TableCell>>>);

pub struct ObjectTableUi {
    pub rows: Vec<RowOf>,
    pub columns: Vec<String>,
    /// The names the user gave columns, by their keys.
    names: BTreeMap<String, String>,
    /// The column being named and the text typed.
    naming: Option<(String, String)>,
    /// The scheme chosen or saved last.
    scheme: String,
    made: Option<Made>,
    /// The cell being typed in: its row, and its key and text.
    editing: Option<(RowOf, (String, String))>,
}

impl Default for ObjectTableUi {
    fn default() -> Self {
        ObjectTableUi { rows: Vec::new(), columns: vec!["function.function_text".into(), "device.description".into()], names: BTreeMap::new(), naming: None, scheme: String::new(), made: None, editing: None }
    }
}

impl ObjectTableUi {
    /// Empties the table; the columns stay.
    pub fn clear(&mut self) {
        (self.rows, self.made, self.editing) = (Vec::new(), None, None);
    }

    /// Takes the columns and their names from the scheme `name`; an empty name leaves them.
    fn take_scheme(&mut self, prj: &Project, name: &str) -> Result<(), String> {
        self.scheme = name.to_string();
        let Some(p) = scheme::object_schemes(prj).into_iter().find(|p| p.name == name) else { return Ok(()) };
        let columns = scheme::object_columns(prj, p)?;
        self.columns = columns.iter().map(|c| c.0.clone()).collect();
        self.names = columns.into_iter().filter(|c| !c.1.is_empty()).collect();
        (self.naming, self.editing) = (None, None);
        Ok(())
    }

    /// Adds what is selected on the page `page`: the functions with their devices, and the cables of the wires. What is
    /// in the table already stays where it is.
    pub fn add_selection(&mut self, prj: &Project, page: usize, selection: &BTreeSet<u64>) {
        let Some(pg) = prj.pages.get(page) else { return };
        let mut new = Vec::new();
        for s in pg.symbols.iter().filter(|s| selection.contains(&s.id)) {
            new.extend(prj.function_id(s.id).ok().map(RowOf::Function));
            new.extend(prj.names.get(s.tag.as_str()).map(|id| RowOf::Device(*id)));
        }
        for w in pg.wires.iter().filter(|w| selection.contains(&w.id) && !w.cable.is_empty()) {
            new.extend(prj.cable(&w.cable).map(|c| RowOf::Cable(c.id)));
        }
        for row in new {
            if !self.rows.contains(&row) {
                self.rows.push(row);
            }
        }
    }

    /// Makes the table anew when the project, the rows or the columns changed; objects that are gone leave it.
    fn refresh(&mut self, session: &Session) {
        let prj: &Project = &session.prj;
        let now = session.prj.generation();
        let same = |m: &Made| m.0 == now && m.1.len() == self.rows.len() && m.1.iter().zip(&self.rows).all(|(a, b)| a.0 == *b) && m.2 == self.columns;
        if self.made.as_ref().is_some_and(same) {
            return;
        }
        let objects: Vec<(RowOf, Object)> = self.rows.iter().filter_map(|r| Some((*r, r.object(prj)?))).collect();
        self.rows = objects.iter().map(|o| o.0).collect();
        let cells = tag_form::table(prj, &objects.iter().map(|o| o.1.clone()).collect::<Vec<_>>(), &self.columns);
        self.made = Some((now, objects, self.columns.clone(), cells));
    }
}

/// Writes `value` to the property `key` of `objects` by the command `set_properties`, to a part of their tags by
/// `set_tag_part`: one undo step, or nothing when one of them refuses it.
pub fn set_cells(session: &mut Session, plugins: &Plugins, objects: &[Object], key: &str, value: &str) -> Result<(), String> {
    let objects: Vec<String> = objects.iter().map(key_of).collect();
    if let Some(part) = Part::of_column(key) {
        return super::plugins_ui::run_named(session, plugins, "set_tag_part", json!({ "objects": objects.join(","), "part": part.key(), "value": value })).map(|_| ());
    }
    super::plugins_ui::run_named(session, plugins, "set_properties", json!({ "objects": objects.join(","), "values": { key: value } })).map(|_| ())
}

/// Saves the columns as the scheme `st.scheme` (an export profile, as those of *Edit in table*), or deletes it.
fn scheme_step(session: &mut Session, plugins: &Plugins, st: &ObjectTableUi, delete: bool) -> Result<(), String> {
    let (command, args) = if delete {
        ("remove_export_profile", json!({ "name": st.scheme }))
    } else {
        let columns: Vec<(String, String)> = st.columns.iter().map(|k| (k.clone(), st.names.get(k).cloned().unwrap_or_default())).collect();
        ("set_export_profile", json!({ "profile": scheme::object_profile(&session.prj, &st.scheme, &columns)? }))
    };
    super::plugins_ui::run_named(session, plugins, command, args).map(|_| ())
}

/// The schemes of the table: choose, save under a name, delete. Gives the reason of a refusal.
fn schemes_bar(session: &mut Session, plugins: &Plugins, st: &mut ObjectTableUi, ui: &mut egui::Ui) -> Option<String> {
    let known: Vec<String> = scheme::object_schemes(&session.prj).into_iter().map(|p| p.name.clone()).collect();
    let (mut chosen, mut step) = (None, None);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Scheme"));
        let shown = known.iter().find(|n| **n == st.scheme).map_or(tr("(none)"), String::as_str);
        egui::ComboBox::from_id_salt("object_table_scheme").selected_text(shown).show_ui(ui, |ui| {
            for name in &known {
                if ui.selectable_label(*name == st.scheme, name).clicked() {
                    chosen = Some(name.clone());
                }
            }
        }).response.on_hover_text(tr("Shows the columns of the scheme under their names"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.scheme, 140.0).hint_text(tr("Name")));
        let named = !st.scheme.trim().is_empty() && !st.columns.is_empty();
        if ui.add_enabled(named, egui::Button::new(tr("Save scheme"))).on_hover_text(tr("Keeps the columns and their names in the project; the scheme is an export profile that other projects can take over")).clicked() {
            step = Some(false);
        }
        if ui.add_enabled(known.contains(&st.scheme), egui::Button::new(tr("Delete scheme"))).clicked() {
            step = Some(true);
        }
    });
    if let Some(name) = chosen {
        return st.take_scheme(&session.prj, &name).err();
    }
    let delete = step?;
    st.scheme = st.scheme.trim().to_string();
    let refused = scheme_step(session, plugins, st, delete).err();
    if delete && refused.is_none() {
        st.scheme.clear();
    }
    refused
}

/// The value a column is filled with and the objects it goes to: the first value of the column, and the objects that
/// have the property with another one.
fn filling(objects: &[(RowOf, Object)], cells: &[Vec<Option<TableCell>>], column: usize) -> Option<(String, Vec<Object>)> {
    let of = |row: &Vec<Option<TableCell>>| row.get(column).cloned().flatten().filter(|c| c.editable);
    let value = cells.iter().filter_map(of).map(|c| c.value).find(|v| !v.is_empty())?;
    let to: Vec<Object> = objects.iter().zip(cells).filter(|(_, row)| of(row).is_some_and(|c| c.value != value)).map(|(o, _)| o.1.clone()).collect();
    (!to.is_empty()).then_some((value, to))
}

/// Draws the pane; `selection`: what is selected on the page shown. Gives the reason of a refused change.
pub fn object_table_pane(session: &mut Session, plugins: &Plugins, st: &mut ObjectTableUi, selection: &BTreeSet<u64>, ui: &mut egui::Ui) -> Option<String> {
    let mut write: Option<(Vec<Object>, String, String)> = None;
    let refused = schemes_bar(session, plugins, st, ui);
    if refused.is_some() {
        return refused;
    }
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!selection.is_empty(), egui::Button::new(tr("Add the selection"))).on_hover_text(tr("The selected functions with their devices, and the cables of the selected wires; selections of further pages are added to them")).clicked() {
                st.add_selection(&session.prj, session.page, selection);
            }
            if let Some(key) = key_picker(ui, &session.prj, &[ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint, ObjectClass::Device, ObjectClass::Cable], true, tr("Add column")) {
                if !st.columns.contains(&key) {
                    st.columns.push(key);
                }
            }
            ui.menu_button(tr("Add tag column"), |ui| {
                for part in Part::ALL {
                    if !st.columns.contains(&part.column()) && ui.button(part.title()).clicked() {
                        st.columns.push(part.column());
                    }
                }
            });
            if ui.add_enabled(!st.rows.is_empty(), egui::Button::new(tr("Empty the table"))).clicked() {
                st.clear();
            }
        });
    });
    st.refresh(session);
    let Some((_, objects, columns, cells)) = &st.made else { return None };
    if objects.is_empty() {
        ui.weak(tr("Select functions or wires on a page and add them; then go to the next page and add more."));
        return None;
    }
    let (mut gone, mut dropped, mut moved) = (None, None, None);
    let editing = &mut st.editing;
    let (names, naming) = (&mut st.names, &mut st.naming);
    let prj = &session.prj;
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("object_table").striped(true).num_columns(columns.len() + 2).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label("");
            ui.label(RichText::new(tr_fmt!("Objects ({})", objects.len())).strong());
            for (c, key) in columns.iter().enumerate() {
                ui.push_id(c, |ui| {
                    ui.horizontal(|ui| {
                        heading(ui, prj, key, names, naming);
                        let fill = filling(objects, cells, c);
                        let b = ui.add_enabled_ui(fill.is_some(), |ui| icons::button(ui, Icon::ChevronDown, tr("Write the first value of the column to all rows that have the property"))).inner;
                        if let (true, Some((value, to))) = (b.clicked(), fill) {
                            write = Some((to, key.clone(), value));
                        }
                        if ui.add_enabled_ui(c > 0, |ui| icons::button(ui, Icon::ChevronLeft, tr("Move left"))).inner.clicked() {
                            moved = Some((c, c - 1));
                        }
                        if ui.add_enabled_ui(c + 1 < columns.len(), |ui| icons::button(ui, Icon::ChevronRight, tr("Move right"))).inner.clicked() {
                            moved = Some((c, c + 1));
                        }
                        if icons::button(ui, Icon::Delete, tr("Remove the column")).clicked() {
                            dropped = Some(c);
                        }
                    });
                });
            }
            ui.end_row();
            for ((row, object), values) in objects.iter().zip(cells) {
                let menu = row_menu::begin(ui, ("object", row_salt(*row)));
                if icons::button(ui, Icon::Delete, tr("Take the row out of the table")).clicked() {
                    gone = Some(*row);
                }
                ui.label(object.title(prj));
                for (key, cell) in columns.iter().zip(values) {
                    let Some(cell) = cell else {
                        ui.weak("–");
                        continue;
                    };
                    if Part::of_column(key).is_some() {
                        let mut typed = editing.take_if(|e| e.0 == *row && e.1 .0 == *key).map(|e| e.1);
                        ui.push_id((row_salt(*row), key), |ui| {
                            if let Some(value) = tag_field(ui, key, &cell.value, &mut typed) {
                                write = Some((vec![object.clone()], key.clone(), value));
                            }
                        });
                        if let Some(typed) = typed {
                            *editing = Some((*row, typed));
                        }
                        continue;
                    }
                    let Some(def) = properties::valid_key(prj, key).filter(|_| cell.editable) else {
                        ui.label(&cell.value);
                        continue;
                    };
                    let r = SharedRow { key: key.clone(), def: def.clone(), value: Some(cell.value.clone()) };
                    let mut typed = editing.take_if(|e| e.0 == *row && e.1 .0 == *key).map(|e| e.1);
                    ui.push_id((row_salt(*row), key), |ui| {
                        if let Some(value) = shared_field(ui, &r, &mut typed) {
                            write = Some((vec![object.clone()], key.clone(), value));
                        }
                    });
                    if let Some(typed) = typed {
                        *editing = Some((*row, typed));
                    }
                }
                ui.end_row();
                menu.end(ui);
            }
        });
    });
    if let Some(row) = gone {
        st.rows.retain(|r| *r != row);
    }
    if let Some((a, b)) = moved {
        st.columns.swap(a, b);
    }
    if let Some(c) = dropped {
        st.columns.remove(c);
    }
    write.and_then(|(objects, key, value)| set_cells(session, plugins, &objects, &key, &value).err())
}

/// The heading of a column; a double click names it, an empty name gives its title back.
fn heading(ui: &mut egui::Ui, prj: &Project, key: &str, names: &mut BTreeMap<String, String>, naming: &mut Option<(String, String)>) {
    let title = scheme::object_title(prj, key);
    if let Some((_, text)) = naming.as_mut().filter(|n| n.0 == key) {
        let r = ui.add(egui::TextEdit::singleline(text).hint_text(title).desired_width(100.0));
        if !r.lost_focus() {
            r.request_focus();
            return;
        }
        let name = text.trim().to_string();
        *naming = None;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if name.is_empty() {
            names.remove(key);
        } else {
            names.insert(key.to_string(), name);
        }
        return;
    }
    let shown = names.get(key).unwrap_or(&title);
    let r = ui.add(egui::Label::new(RichText::new(shown).strong()).sense(egui::Sense::click())).on_hover_text(format!("{title}\n{key}\n{}", tr("Double-click to name the column")));
    if r.double_clicked() {
        *naming = Some((key.to_string(), names.get(key).cloned().unwrap_or_default()));
    }
}

/// The field of a part of a tag; gives the value typed when the field is left.
fn tag_field(ui: &mut egui::Ui, key: &str, value: &str, typed: &mut Option<(String, String)>) -> Option<String> {
    let mut text = typed.take().map_or_else(|| value.to_string(), |t| t.1);
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(60.0));
    if r.has_focus() {
        *typed = Some((key.to_string(), text));
        return None;
    }
    (r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && text.trim() != value).then(|| text.trim().to_string())
}

fn row_salt(row: RowOf) -> (u8, u64) {
    match row {
        RowOf::Device(id) => (0, id),
        RowOf::Function(id) => (1, id),
        RowOf::Cable(id) => (2, id),
    }
}

#[cfg(test)]
mod tests;
