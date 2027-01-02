//! Table editing window: devices, connections and terminals in a table with a filter,
//! cells edited in place, fill / find and replace for the filtered rows and the CSV
//! round trip through a spreadsheet.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use super::property_editors_ui::{self, EditorState, Field};
use super::remote_ui::{kept, Answers};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::integration::ExportProfile;
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::properties::{self, PropDef};
use openecraft_core::tables::{self, Imported, TableKind};
use egui::RichText;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod scheme_ui;
pub use scheme_ui::*;

pub struct TablesUi {
    pub open: bool,
    pub kind: TableKind,
    pub filter: String,
    /// Cells being edited: (row key, column) → text.
    pub buffer: HashMap<(String, usize), String>,
    pub column: usize,
    pub find: String,
    pub replace: String,
    /// Unit of the quantity columns of defined properties, by property key.
    pub units: tables::ViewUnits,
    /// The scheme chosen (an export profile); empty: all columns.
    pub scheme: String,
    /// The scheme a file being chosen was written with.
    pub importing: String,
    pub edit: Option<SchemeEdit>,
    /// What working sections keep of the rows drawn.
    pub answers: Answers,
    /// The editor of a plugin opened at a cell.
    pub editor: EditorState,
}

impl Default for TablesUi {
    fn default() -> Self {
        TablesUi { open: false, kind: TableKind::Devices, filter: String::new(), buffer: HashMap::new(), column: 0, find: String::new(), replace: String::new(), units: tables::ViewUnits::new(), scheme: String::new(), importing: String::new(), edit: None, answers: Answers::default(), editor: EditorState::default() }
    }
}

pub enum Action {
    Export,
    ExportXlsx,
    Import,
    Scheme(SchemeAsk),
    Jump(usize, u64),
}

/// A change of the pane, collected while drawing and run by [`tables_step`] after it: one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The cell of the row with the key and of the column gets the text (a line break written as `\n`).
    Set(String, usize, String),
    /// Finds the text in the column of the rows and replaces it; with no text to find the column is filled.
    Replace { rows: Vec<tables::Row>, column: usize, find: String, replace: String },
}

impl TablesUi {
    /// Shows a kind of rows (from a navigator), filtered.
    pub fn show(&mut self, kind: TableKind, filter: &str) {
        if self.kind != kind {
            self.buffer.clear();
            self.edit = None;
        }
        // The rows asked for are not to be hidden by a scheme.
        self.scheme.clear();
        self.kind = kind;
        self.filter = filter.to_string();
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct TablesOut {
    /// Messages about changed cells and problems.
    pub notices: Vec<String>,
    /// The table as CSV to save (file name, text).
    pub csv: Option<(String, String)>,
    /// The table as a workbook to save (file name, bytes).
    pub xlsx: Option<(String, Vec<u8>)>,
    /// The scheme to export the table by.
    pub profile: Option<ExportProfile>,
    /// Ask for a file to import into this table.
    pub import: Option<TableKind>,
    /// Select the item (page, id).
    pub jump: Option<(usize, u64)>,
}

/// How many rows of the replacement `step` working sections keep, and why the first of them is read only: found by making it
/// on a copy, as a value may be refused in one row and not in another.
pub fn kept_rows(prj: &Project, open: &Netlist, kind: TableKind, units: &tables::ViewUnits, step: &Step, sections: &[Arc<ReadOnly>]) -> Option<String> {
    let Step::Replace { rows, column, find, replace } = step else { return None };
    let (done, _) = tables::replace(&mut prj.clone(), open, kind, rows, *column, find, replace, units, &|prj, row, column, value| entry(sections, prj, open, kind, row, column, value));
    done.kept.map(rows_stay)
}

/// [`kept_rows`] of the replacement of `find` that `st` has in the rows shown.
fn rows_told(session: &Session, st: &TablesUi, kind: TableKind, answers: &mut Answers, rows: &[&tables::Row], find: &str, sections: &[Arc<ReadOnly>]) -> Option<String> {
    if sections.is_empty() {
        return None;
    }
    let asked = format!("{:?}", (kind.key(), st.column, find, &st.replace, &st.filter, &st.units));
    let told = || vec![kept_rows(&session.prj, &session.analysis.open, kind, &st.units, &replacement(rows, st.column, find, &st.replace), sections)];
    answers.of(session, sections, &asked, told)[0].clone()
}

/// Why each cell of `row` is read only, by column; nothing without sections.
fn kept_cells<'a>(session: &Session, answers: &'a mut Answers, kind: TableKind, row: &tables::Row, editable: &[usize], sections: &[Arc<ReadOnly>]) -> &'a [Option<String>] {
    if sections.is_empty() {
        return &[];
    }
    let why = |c: usize| kept(sections, |l| l.cell(&session.prj, &session.analysis.open, kind, row, c)).filter(|_| editable.contains(&c));
    answers.of(session, sections, &format!("{} {}", kind.key(), row.key), || (0..row.cells.len()).map(|c| why(c).map(str::to_string)).collect())
}

fn rows_stay((n, why): (usize, String)) -> String {
    tr_fmt!("{} rows are read only and stay as they are: {}", n, why)
}

/// Before the cells of a row: the button that shows it in the schematic, and the lock with what keeps cells of it.
fn row_start(ui: &mut egui::Ui, r: &tables::Row, kept: Option<&str>, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if let Some((page, id)) = r.target {
            if icons::button(ui, Icon::SchematicPage, tr("Show in the schematic")).clicked() {
                actions.push(Action::Jump(page, id));
            }
        }
        if let Some(why) = kept {
            ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
        }
    });
}

/// The property of each column of the table that can be changed and that plugins have editors for, with their number.
fn edited_by_plugins<'a>(prj: &'a Project, plugins: &Plugins, kind: TableKind, prop_columns: &[tables::PropColumn], editable: &[usize]) -> Vec<Option<(&'a PropDef, usize)>> {
    let of = |c: usize| {
        let def = tables::column_property(prj, kind, prop_columns, c).filter(|_| editable.contains(&c))?;
        let n = plugins.property_editors().filter(|e| e.edits(def)).count();
        (n > 0).then_some((def, n))
    };
    (0..kind.columns().len() + prop_columns.len()).map(of).collect()
}

/// A value as `set_properties` takes it, as it is typed into a cell: a bare number there is one of the unit of its column.
fn as_typed(def: &PropDef, value: &str) -> String {
    def.entry_text(value, def.unit_group().map_or("", |g| g.base().symbol))
}

fn cell_id(kind: TableKind, row: &str, column: usize) -> egui::Id {
    egui::Id::unique(("edit_table_cell", kind.key(), row, column))
}

/// `sections`: what working sections keep off the project; their cells are shown read only and left out of a change of
/// many rows. `plugins`: their property editors are offered in the cells.
#[allow(clippy::too_many_lines)]
pub fn tables_pane(session: &mut Session, plugins: &Plugins, st: &mut TablesUi, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> TablesOut {
    let kind = st.kind;
    let all = {
        let values = session.values();
        tables::rows_with(&session.prj, &|o, k| values.get(o, k), &session.analysis.netlist, &session.analysis.open, &session.analysis.connections, kind, &st.units)
    };
    let profiles: Vec<ExportProfile> = tables::scheme::schemes(&session.prj, kind).into_iter().cloned().collect();
    let profile = profiles.iter().find(|p| p.name == st.scheme);
    let (scheme, scheme_error) = match profile.map(|p| tables::scheme::Scheme::of_profile(&session.prj, p)) {
        Some(Ok(s)) => (Some(s), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let (all, all_error) = match scheme.as_ref().filter(|s| !s.filter.is_empty()) {
        Some(s) => tables::filter_rows(&session.prj, kind, &all, &s.filter).map_or_else(|e| (Vec::new(), Some(e)), |rows| (rows.into_iter().cloned().collect(), None)),
        None => (all, None),
    };
    let (mut rows, filter_error) = tables::filter_rows(&session.prj, kind, &all, &st.filter).map_or_else(|e| (Vec::new(), Some(e)), |rows| (rows, None));
    let filter_error = scheme_error.or(all_error).or(filter_error);
    let columns = kind.columns();
    let prop_columns = tables::property_columns(&session.prj, kind, &st.units);
    let total = columns.len() + prop_columns.len();
    let name_of = |c: usize| -> String { columns.get(c).map_or_else(|| prop_columns[c - columns.len()].name.clone(), |col| tr(col.name).to_string()) };
    let column_editable = |c: usize| columns.get(c).map_or_else(|| prop_columns.get(c - columns.len()).is_some_and(|p| p.editable), |col| col.editable);
    let shown: Vec<usize> = scheme.as_ref().map_or_else(|| (0..total).collect(), |s| s.columns.iter().map(|c| c.index).collect());
    let informs = |c: usize| scheme.as_ref().is_some_and(|s| s.columns.iter().any(|x| x.index == c && x.information));
    let column_editable = |c: usize| column_editable(c) && !informs(c);
    let editable: Vec<usize> = shown.iter().copied().filter(|&c| column_editable(c)).collect();
    if !editable.contains(&st.column) {
        st.column = editable.first().copied().unwrap_or(shown[0]);
    }
    let offered = edited_by_plugins(&session.prj, plugins, kind, &prop_columns, &editable);
    let mut actions: Vec<Action> = Vec::new();
    let mut fill = None;
    let mut answers = std::mem::take(&mut st.answers);
    let mut steps: Vec<Step> = Vec::new();
    let mut table_columns = vec![Column::new("actions", "").fixed(48.0)];
    table_columns.extend(shown.iter().map(|&c| Column::new(c.checked_sub(columns.len()).map_or_else(|| format!("column:{c}"), |i| format!("property:{}", prop_columns[i].key)), name_of(c))));
    // The cell of a row in a column of the widget; its first one has the buttons.
    let cell_at = |row: &tables::Row, column: usize| shown.get(column - 1).and_then(|&c| row.cells.get(c)).cloned().unwrap_or_default();
    let mut table = Table::new(ui, ("edit_in_table", kind.key()), &table_columns);
    if table.fit_all_requested() {
        let sample: Vec<Vec<String>> = (0..table_columns.len()).map(|column| {
            if column == 0 {
                Vec::new()
            } else {
                rows.iter().take(500).map(|row| cell_at(row, column)).map(|cell| cell.replace('\n', "\\n")).collect()
            }
        }).collect();
        table.fit_all_content(ui, |column| sample[column].iter().map(String::as_str));
    } else if let Some(column) = table.auto_size_column().filter(|&column| column > 0) {
        let cells: Vec<_> = rows.iter().map(|row| cell_at(row, column)).map(|cell| cell.replace('\n', "\\n")).collect();
        table.fit_content(ui, column, cells.iter().map(String::as_str));
    }
    if let Some(sort) = table.sort() {
        rows.sort_by(|left, right| sort.compare(&cell_at(left, sort.column), &cell_at(right, sort.column)));
    }
    let wrap = table.wrap();
    let wrap_drafts = if wrap && !st.buffer.is_empty() { st.buffer.clone() } else { HashMap::new() };
    let mut visible_cells = HashSet::new();
    ui.scope(|ui| {
        let tabs: Vec<(TableKind, &str)> = TableKind::ALL.iter().map(|&k| (k, k.title())).collect();
        let prev = st.kind;
        openecraft_ui::ui_kit::segmented_tabs(ui, "tables_tabs", &tabs, &mut st.kind);
        if st.kind != prev {
            st.buffer.clear();
            st.edit = None;
        }
        ui.add_space(4.0);
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Filter"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.filter, 140.0));
                filter_error.iter().for_each(|e| drop(ui.colored_label(crate::style::error(), e)));
                ui.label(tr_fmt!("{} of {} rows", rows.len(), all.len()));
                ui.separator();
                if ui.button(tr("Export CSV…")).clicked() {
                    actions.push(Action::Export);
                }
                if ui.button(tr("Export Excel…")).clicked() {
                    actions.push(Action::ExportXlsx);
                }
                if ui.button(tr("Import CSV / Excel…")).on_hover_text(tr("Changed cells of a CSV or Excel file exported here (rows by their key)")).clicked() {
                    actions.push(Action::Import);
                }
                ui.separator();
                ui.label(tr("Scheme"));
                let none = tr("(none)");
                egui::ComboBox::from_id_salt("tbl_scheme_choice").selected_text(profile.map_or(none, |p| p.name.as_str())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.scheme, String::new(), none);
                    for p in &profiles {
                        ui.selectable_value(&mut st.scheme, p.name.clone(), &p.name);
                    }
                }).response.on_hover_text(tr("The columns shown and written to a file, their order and the language of the file; a file is read back with the scheme it was written with"));
                if ui.selectable_label(st.edit.is_some(), tr("Edit scheme…")).clicked() {
                    st.edit = if st.edit.is_some() { None } else { Some(SchemeEdit::new(&session.prj, kind, profile)) };
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Column"));
                egui::ComboBox::from_id_salt("tblcol").selected_text(name_of(st.column)).show_ui(ui, |ui| {
                    for &c in &editable {
                        ui.selectable_value(&mut st.column, c, name_of(c));
                    }
                });
                ui.label(tr("Find"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.find, 110.0));
                ui.label(tr("Replace with"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.replace, 110.0));
                // Told before the change; the rows are counted only while the text is shown.
                let mut tip = |ui: &mut egui::Ui, text: &str, find: &str| {
                    ui.label(text);
                    rows_told(session, st, kind, &mut answers, &rows, find, sections).iter().for_each(|t| drop(ui.label(t)));
                };
                if ui.add_enabled(!st.find.is_empty() && !editable.is_empty(), egui::Button::new(tr("Replace"))).on_hover_ui(|ui| tip(ui, tr("In the filtered rows"), &st.find)).clicked() {
                    fill = Some(false);
                }
                if ui.add_enabled(!editable.is_empty(), egui::Button::new(tr("Fill"))).on_hover_ui(|ui| tip(ui, tr("Sets the column of all filtered rows to the replacement"), "")).clicked() {
                    fill = Some(true);
                }
            });
            if let Some(ask) = st.edit.as_mut().and_then(|edit| scheme_editor(ui, &session.prj, kind, edit)) {
                actions.push(Action::Scheme(ask));
            }
        });
        ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let hint = tr("Rows on released pages cannot be changed. A line break in a text is written as \\n.");
            ui.add(egui::Label::new(RichText::new(hint).weak()).truncate()).on_hover_text(hint);
            ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::top_down(egui::Align::Min), |ui| {
                table.show_wrapped(ui, rows.len(), |ui, widths, base_height| {
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let pad_x = (ui.spacing().button_padding.x * 2.0 + 4.0).max(8.0);
                    let pad_y = (ui.spacing().button_padding.y * 2.0 + 4.0).max(6.0);
                    let button = ui.spacing().interact_size.y + ui.spacing().item_spacing.x;
                    rows.iter().map(|data| {
                        shown.iter().enumerate().fold(base_height, |max_h, (place, &column)| {
                            let (Some(&width), Some(cell)) = (widths.get(place + 1), data.cells.get(column)) else { return max_h };
                            let editable_cell = column_editable(column) && !data.locked;
                            let draft = if editable_cell && !wrap_drafts.is_empty() { wrap_drafts.get(&(data.key.clone(), column)).map(|s| s.replace("\\n", "\n")) } else { None };
                            let text = draft.as_deref().unwrap_or(cell.as_str());
                            let wrap_width = if editable_cell { (width - pad_x - offered[column].map_or(0.0, |(_, n)| n as f32 * button)).max(16.0) } else { width.max(16.0) };
                            let measured = wrapped_cell_height(ui, text, &font, wrap_width) + if editable_cell { pad_y } else { 0.0 };
                            max_h.max(measured)
                        })
                    }).collect()
                }, |ui, column| {
                    if let Some(column) = column.checked_sub(1).and_then(|place| shown.get(place)?.checked_sub(columns.len())).and_then(|index| prop_columns.get(index)).filter(|column| column.units.len() > 1) {
                        egui::ComboBox::from_id_salt(("tbl_unit", &column.key)).selected_text(&column.unit).width(60.0).show_ui(ui, |ui| {
                            for unit in &column.units {
                                if ui.selectable_label(column.unit == *unit, *unit).clicked() {
                                    st.units.insert(column.key.clone(), unit.to_string());
                                }
                            }
                        });
                    }
                }, |row_ui, mut row| {
                    let data = rows[row.index()];
                    let menu = row_menu::begin(row_ui, (kind.key(), &data.key));
                    let whys = kept_cells(session, &mut answers, kind, data, &editable, sections);
                    let why = |column: usize| whys.get(column).and_then(Option::as_deref);
                    row.col(|ui| row_start(ui, data, editable.iter().find_map(|&column| why(column)), &mut actions));
                    for &column in &shown {
                        let cell = data.cells.get(column).map_or("", String::as_str);
                        row.col(|ui| {
                            if !column_editable(column) || data.locked || why(column).is_some() {
                                let label = if wrap {
                                    egui::Label::new(cell).wrap()
                                } else {
                                    egui::Label::new(cell.replace('\n', " ")).truncate()
                                };
                                let response = ui.add(label).on_hover_text(cell);
                                if let Some(why) = why(column) {
                                    response.on_hover_text(why);
                                }
                                return;
                            }
                            let id = (data.key.clone(), column);
                            visible_cells.insert(id.clone());
                            let raw = st.buffer.get(&id).cloned().unwrap_or_else(|| cell.replace('\n', "\\n"));
                            let field = |ui: &mut egui::Ui| {
                                if wrap {
                                    let mut shown = raw.replace("\\n", "\n");
                                    let response = ui.add(egui::TextEdit::multiline(&mut shown).id(cell_id(kind, &data.key, column)).desired_rows(1).desired_width(ui.available_width()));
                                    (shown.replace('\n', "\\n"), response)
                                } else {
                                    let mut shown = raw;
                                    let response = ui.add(egui::TextEdit::singleline(&mut shown).id(cell_id(kind, &data.key, column)).desired_width(ui.available_width()));
                                    (shown, response)
                                }
                            };
                            let edited = offered[column].and_then(|(def, _)| Some((def, tables::cell_object(&session.prj, kind, data, column)?)));
                            let mut given = None;
                            let (mut text, response) = match edited {
                                // By the row, so that a list does not stay open at a row that took the place of its own.
                                Some((def, object)) => ui.push_id(&id, |ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                    let own = if column < columns.len() { cell.to_string() } else { properties::stored(&session.prj, &object, &def.key).unwrap_or_default().into_owned() };
                                    let asked = Field { plugins, prj: &session.prj, objects: std::slice::from_ref(&object), key: &def.key, def, value: &own };
                                    given = property_editors_ui::buttons(ui, &mut st.editor, &asked).map(|value| as_typed(def, &value));
                                    field(ui)
                                }).inner).inner,
                                None => field(ui),
                            };
                            if response.changed() {
                                st.buffer.insert(id.clone(), std::mem::take(&mut text));
                            }
                            if response.lost_focus() {
                                if let Some(text) = st.buffer.remove(&id).filter(|text| text != &cell.replace('\n', "\\n")) {
                                    steps.push(Step::Set(data.key.clone(), column, text));
                                }
                            }
                            if let Some(value) = given {
                                st.buffer.remove(&id);
                                steps.push(Step::Set(data.key.clone(), column, value));
                            }
                        });
                    }
                    menu.end_at(row_ui, &[row.response().rect]);
                });
            });
        });
    });
    let hidden: Vec<_> = st.buffer.keys().filter(|id| !visible_cells.contains(*id)).cloned().collect();
    for (key, column) in hidden {
        ui.memory_mut(|memory| memory.surrender_focus(cell_id(kind, &key, column)));
        let Some(row) = all.iter().find(|row| row.key == key) else {
            st.buffer.remove(&(key, column));
            continue;
        };
        if row.locked || !column_editable(column) || kept_cells(session, &mut answers, kind, row, &editable, sections).get(column).is_some_and(Option::is_some) {
            continue;
        }
        let Some(cell) = row.cells.get(column) else { continue };
        if let Some(text) = st.buffer.remove(&(key.clone(), column)) {
            if text != cell.replace('\n', "\\n") {
                steps.push(Step::Set(key, column, text));
            }
        }
    }
    st.answers = answers;
    let mut out = TablesOut::default();
    let mut problems: Vec<String> = Vec::new();
    if let Some(fill) = fill {
        steps.push(replacement(&rows, st.column, if fill { "" } else { &st.find }, &st.replace));
    }
    run_steps(session, &st.units, kind, steps, sections, &mut out, &mut problems);
    for a in actions {
        match a {
            Action::Export | Action::ExportXlsx if profile.is_some() => {
                let exporter = if matches!(a, Action::Export) { tables::scheme::CSV } else { tables::scheme::XLSX };
                out.profile = profile.map(|p| ExportProfile { exporter: exporter.to_string(), ..p.clone() });
            }
            Action::Export => out.csv = Some((format!("{}.csv", kind.key()), tables::to_csv(&session.prj, kind, &all))),
            Action::ExportXlsx => out.xlsx = Some((format!("{}.xlsx", kind.key()), tables::to_xlsx(&session.prj, kind, &all))),
            Action::Import => {
                st.importing = profile.map(|p| p.name.clone()).unwrap_or_default();
                out.import = Some(kind);
            }
            Action::Scheme(ask) => problems.extend(scheme_step(session, st, kind, ask).err()),
            Action::Jump(page, id) => out.jump = Some((page, id)),
        }
    }
    if let Some(p) = problems.first() {
        out.notices.push(if problems.len() > 1 { tr_fmt!("{} (and {} more)", p, problems.len() - 1) } else { p.clone() });
    }
    out
}

/// Saves, deletes or closes the scheme being edited; a saved one is the one chosen.
pub fn scheme_step(session: &mut Session, st: &mut TablesUi, kind: TableKind, ask: SchemeAsk) -> Result<(), String> {
    let Some(edit) = &st.edit else { return Ok(()) };
    match ask {
        SchemeAsk::Save => {
            let p = edit.profile(&session.prj, kind)?;
            let name = p.name.clone();
            edit_copy(session, "set_export_profile", |prj| openecraft_core::interchange::put_profile(prj, p))?;
            st.scheme = name;
        }
        SchemeAsk::Delete => {
            let name = edit.saved.clone();
            if !name.is_empty() {
                edit_copy(session, "remove_export_profile", |prj| openecraft_core::interchange::remove_profile(prj, &name).map(|_| ()))?;
                if st.scheme == name {
                    st.scheme.clear();
                }
            }
        }
        SchemeAsk::Close => {}
    }
    st.edit = None;
    Ok(())
}

/// The replacement in the rows of `rows` that are on no released page.
fn replacement(rows: &[&tables::Row], column: usize, find: &str, replace: &str) -> Step {
    Step::Replace { rows: rows.iter().filter(|r| !r.locked).map(|r| (*r).clone()).collect(), column, find: find.into(), replace: replace.into() }
}

/// Runs the steps collected while drawing; a refused one is a problem to show.
fn run_steps(session: &mut Session, units: &tables::ViewUnits, kind: TableKind, steps: Vec<Step>, sections: &[Arc<ReadOnly>], out: &mut TablesOut, problems: &mut Vec<String>) {
    for step in steps {
        let replace = matches!(step, Step::Replace { .. });
        match tables_step(session, kind, units, step, sections) {
            Ok(done) => {
                problems.extend(done.problems);
                out.notices.extend(done.kept.map(rows_stay));
                if replace {
                    out.notices.push(tr_fmt!("{} cells changed", done.changed));
                }
            }
            Err(e) => problems.push(e),
        }
    }
}

/// Runs the change `step` of the table `kind` (quantities in `units`) as one undo step, an edit still open committed
/// first; a replacement leaves out what `sections` keep. Gives what changed and the problems of single rows. A cell refused, or of a row that is not
/// there any more, changes nothing and makes no step; so does a replace that changes no cell.
pub fn tables_step(session: &mut Session, kind: TableKind, units: &tables::ViewUnits, step: Step, sections: &[Arc<ReadOnly>]) -> Result<Imported, String> {
    let open = session.analysis.open.clone();
    let mut done = Imported::default();
    match step {
        Step::Set(key, column, value) => edit_copy(session, "set_table_cell", |prj| {
            done.changed = usize::from(tables::set_cell(prj, &open, kind, &key, column, &value, units)?);
            Ok(())
        })?,
        Step::Replace { rows, column, find, replace } => edit_copy(session, "replace_in_table", |prj| {
            done = tables::replace(prj, &open, kind, &rows, column, &find, &replace, units, &|prj, row, column, value| entry(sections, prj, &open, kind, row, column, value)).0;
            Ok(())
        })?,
    }
    Ok(done)
}

/// Applies the CSV or Excel file `file` to the table `kind` it was exported from (`tables::apply_file`) as one undo step named
/// `import_table`, from the analysis as it is now, without the cells `sections` keep. Gives the number of changed cells, the
/// new objects and the problems of single rows.
/// `scheme`: the name of the scheme the file was written with (empty: none).
/// A file that is refused as a whole (empty, no key column) changes nothing and makes no step.
pub fn import_csv(session: &mut Session, plugins: &Plugins, kind: TableKind, scheme: &str, file: impl AsRef<[u8]>, sections: &[Arc<ReadOnly>]) -> Result<Imported, String> {
    session.analysis_now(plugins);
    let (netlist, open) = (session.analysis.netlist.clone(), session.analysis.open.clone());
    let mut done = Imported::default();
    edit_copy(session, "import_table", |prj| {
        done = import(prj, &netlist, &open, kind, scheme, file.as_ref(), sections)?;
        Ok(())
    })?;
    Ok(done)
}

/// Reads `file` into the table `kind` of `prj`, by the scheme it was written with, without what `sections` keep.
fn import(prj: &mut Project, netlist: &Netlist, open: &Netlist, kind: TableKind, scheme: &str, file: &[u8], sections: &[Arc<ReadOnly>]) -> Result<Imported, String> {
    let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| entry(sections, prj, open, kind, row, column, value);
    if scheme.is_empty() {
        return tables::apply_file(prj, netlist, open, kind, file, &keeps);
    }
    let scheme = tables::scheme::Scheme::of_profile(prj, openecraft_core::interchange::profile(prj, scheme)?)?;
    tables::apply_scheme(prj, netlist, open, &scheme, file, &keeps)
}

fn entry(sections: &[Arc<ReadOnly>], prj: &Project, open: &Netlist, kind: TableKind, row: &tables::Row, column: usize, value: &str) -> Option<String> {
    kept(sections, |l| l.entry(prj, open, kind, row, column, value)).map(str::to_string)
}

/// What [`import_csv`] would leave out of `file`, to be told before it is applied: the number of cells and why. Nothing is
/// read without `sections`; a file that is refused tells nothing.
pub fn import_kept(session: &mut Session, plugins: &Plugins, kind: TableKind, scheme: &str, file: &[u8], sections: &[Arc<ReadOnly>]) -> Option<String> {
    if sections.is_empty() {
        return None;
    }
    session.analysis_now(plugins);
    let done = import(&mut Project::clone(&session.prj), &session.analysis.netlist, &session.analysis.open, kind, scheme, file, sections).ok()?;
    done.kept.map(|(n, why)| tr_fmt!("{} cells are read only and stay as they are: {}", n, why))
}

/// Asks whether a file is read into a table without the cells `kept` tells about; the answer.
pub fn import_question(ctx: &egui::Context, kept: &str) -> Option<bool> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("import_table_kept")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(kept);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Import the other cells")).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    });
    answer
}

#[cfg(test)]
mod tests;
