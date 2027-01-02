//! The pane *Monitored parts* (roadmap F04.13): the parts the project is meant to use, with how many are allowed, used
//! and left, and the parts used that are not on the list.

use crate::session::Session;
use openecraft_analysis::monitored::{self, amount, compare, part_groups, Monitor, PartGroup, MAX_ALLOWED};
use openecraft_api::Plugins;
use openecraft_core::parts::PartsDb;
use openecraft_i18n::{lang, tr, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::part_editor::drag_row;
use openecraft_ui::portal::group_text;
use openecraft_ui::row_menu::{self, Offered};
use serde_json::{json, Value};

/// A field of an entry that is typed into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Part,
    Section,
    Description,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Field::Part => "part",
            Field::Section => "section",
            Field::Description => "description",
        }
    }
}

/// What the groups were made of: the state of the project, its counts, the number of parts in the database and the language.
type Of = (u64, u64, usize, Lang);

/// The entries of the list and the parts that are not on it by product group, with the titles of the groups.
#[derive(Default)]
struct Groups {
    of: Option<Of>,
    entries: Vec<(String, Vec<usize>)>,
    unlisted: Vec<(String, Vec<usize>)>,
}

pub struct MonitoredUi {
    /// The parts are listed by product group, not in the order they were entered.
    pub by_group: bool,
    groups: Groups,
    /// The counts and the analysis they were made of.
    made: Option<(u64, Monitor)>,
    /// The part number typed for a new entry.
    pub new_part: String,
    /// The text being typed: place in the list, field and text.
    typed: Option<(usize, Field, String)>,
    /// The number being typed or dragged.
    allowed: Option<(usize, u32)>,
}

impl Default for MonitoredUi {
    fn default() -> MonitoredUi {
        MonitoredUi { by_group: true, groups: Groups::default(), made: None, new_part: String::new(), typed: None, allowed: None }
    }
}

fn titled(groups: Vec<PartGroup>) -> Vec<(String, Vec<usize>)> {
    let title = |g: &PartGroup| match &g.group {
        None => tr("Parts without data").to_string(),
        Some((top, name)) => format!("{} › {}", tr(top.title()), if name.is_empty() { tr("Without a product group").to_string() } else { group_text(name) }),
    };
    groups.into_iter().map(|g| (title(&g), g.places)).collect()
}

/// A change asked for: the command and its arguments.
type Asked = Option<(&'static str, Value)>;

/// What the pane asks of the window.
#[derive(Default, Debug, PartialEq)]
pub struct MonitoredOut {
    pub error: Option<String>,
    /// The part to be placed as a device by the next click on a page.
    pub place: Option<String>,
    /// Ask for a file with entries, which are added to the list or (`true`) take its place.
    pub import: Option<bool>,
    /// File name, filter and content to save.
    pub export: Option<(String, (&'static str, &'static str), Vec<u8>)>,
}

/// Reads a CSV or Excel file into the list as one undo step: the number of its entries.
pub fn import(session: &mut Session, bytes: &[u8], replace: bool) -> Result<usize, String> {
    let entries = monitored::read(bytes)?;
    let read = entries.len();
    super::edit_copy(session, "import_monitored_parts", |prj| {
        if replace {
            prj.monitored_parts.clear();
        }
        prj.monitored_parts.extend(entries);
        Ok(())
    })?;
    Ok(read)
}

/// The pane.
pub fn monitored_pane(session: &mut Session, plugins: &Plugins, db: &PartsDb, st: &mut MonitoredUi, ui: &mut egui::Ui) -> MonitoredOut {
    let mut out = MonitoredOut::default();
    let mut asked: Asked = None;
    let mut export = None;
    let listed = !session.prj.monitored_parts.is_empty();
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut st.new_part).hint_text(tr("Part number")).desired_width(200.0));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !st.new_part.trim().is_empty();
            if ui.add_enabled(ready, egui::Button::new(tr("Monitor this part"))).clicked() || (enter && ready) {
                asked = Some(("set_monitored_part", json!({ "part": st.new_part.trim() })));
            }
            ui.separator();
            if !listed {
                out.import = ui.button(tr("Import CSV / Excel…")).clicked().then_some(false);
            } else {
                ui.menu_button(tr("Import CSV / Excel"), |ui| {
                    for (text, replace) in [(tr("Add to the list…"), false), (tr("Replace the list…"), true)] {
                        if ui.button(text).clicked() {
                            out.import = Some(replace);
                        }
                    }
                });
            }
            // The quantities of the file are those of the project as it is.
            for (text, workbook) in [(tr("Export CSV…"), false), (tr("Export Excel…"), true)] {
                if ui.add_enabled(listed && !session.analysis.behind, egui::Button::new(text)).clicked() {
                    export = Some(workbook);
                }
            }
            ui.separator();
            ui.checkbox(&mut st.by_group, tr("By product group")).on_hover_text(tr("Lists the parts by product group instead of in the order they were entered"));
        });
    });
    // While the project is ahead of its analysis the counts stay as they were.
    if st.made.as_ref().is_none_or(|m| m.0 != session.analysis.id) && !session.analysis.behind {
        let an = &session.analysis;
        st.made = Some((an.id, compare(&session.prj, &an.index, an, &an.ends)));
    }
    let found = st.made.as_ref().map(|m| m.1.clone()).unwrap_or_default();
    let of = (session.prj.generation(), st.made.as_ref().map_or(0, |m| m.0), db.len(), lang());
    if st.by_group && st.groups.of != Some(of) {
        let by_group = |numbers: Vec<&str>| titled(part_groups(&session.prj, Some(db), &numbers));
        let entries = by_group(session.prj.monitored_parts.iter().map(|e| e.part.as_str()).collect());
        st.groups = Groups { of: Some(of), entries, unlisted: by_group(found.unlisted.iter().map(|u| u.0.as_str()).collect()) };
    }
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        if session.prj.monitored_parts.is_empty() {
            ui.weak(tr("Enter the parts the project is meant to use. The list then shows how many of each are used and how many are left."));
        } else if let Some(edit) = entries(ui, session, st, &found, &mut out.place) {
            asked = Some(edit);
        }
        if !session.prj.monitored_parts.is_empty() && !found.unlisted.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(tr("Used, but not on the list")).id_salt("unlisted").default_open(true).show(ui, |ui| {
                egui::Grid::new("unlisted_parts").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    for row in rows(st.by_group, &st.groups.unlisted, found.unlisted.len()) {
                        let (part, used) = match row {
                            Row::Title(title) => {
                                title_row(ui, title);
                                continue;
                            }
                            Row::Part(i) => &found.unlisted[i],
                        };
                        let menu = row_menu::begin(ui, ("unlisted", part));
                        drag_row(ui, true, part, |ui| ui.selectable_label(false, egui::RichText::new(part).monospace()));
                        ui.label(amount(*used));
                        if ui.small_button(tr("Monitor")).on_hover_text(tr("Puts the part on the list with the number used")).offered(tr("Monitor")).clicked() {
                            asked = Some(("set_monitored_part", json!({ "part": part, "allowed": used.ceil().max(0.0) as u32 })));
                        }
                        ui.end_row();
                        menu.end(ui);
                    }
                });
            });
        }
    });
    out.export = export.map(|workbook| {
        let rows = monitored::sheet(&session.prj, &found);
        if workbook {
            ("monitored_parts.xlsx".into(), ("Excel", "xlsx"), openecraft_core::xlsx::write(&[("Monitored parts".into(), rows)]))
        } else {
            ("monitored_parts.csv".into(), ("CSV", "csv"), openecraft_core::tables::csv(&rows).into_bytes())
        }
    });
    let Some((name, args)) = asked else { return out };
    match super::plugins_ui::run_named(session, plugins, name, args) {
        Ok(_) => {
            // The part typed is on the list now; another button leaves it.
            if session.prj.monitored_parts.last().is_some_and(|e| e.part == st.new_part.trim()) {
                st.new_part.clear();
            }
        }
        Err(e) => out.error = Some(e),
    }
    out
}

/// A line of a list: the title of a product group or the part at a place.
enum Row<'a> {
    Title(&'a str),
    Part(usize),
}

/// The lines of a list of `len` parts, by group or as they are.
fn rows(by_group: bool, groups: &[(String, Vec<usize>)], len: usize) -> Vec<Row<'_>> {
    if !by_group {
        return (0..len).map(Row::Part).collect();
    }
    groups.iter().flat_map(|(title, places)| std::iter::once(Row::Title(title)).chain(places.iter().copied().map(Row::Part))).collect()
}

/// The title of a product group over the columns of a grid, without making the first one as wide as it.
fn title_row(ui: &mut egui::Ui, title: &str) {
    let text = egui::WidgetText::from(egui::RichText::new(title).strong());
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(0.0, galley.size().y), egui::Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
    ui.painter().galley(rect.min, galley, ui.visuals().strong_text_color());
    ui.end_row();
}

fn entries(ui: &mut egui::Ui, session: &Session, st: &mut MonitoredUi, found: &Monitor, place: &mut Option<String>) -> Asked {
    let mut asked = None;
    egui::Grid::new("monitored_parts").num_columns(8).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        for title in [tr("Part number"), tr("Allowed"), tr("Used"), tr("Remaining"), tr("Part of the plant"), tr("Description"), "", ""] {
            ui.strong(title);
        }
        ui.end_row();
        let listed = &session.prj.monitored_parts;
        for row in rows(st.by_group, &st.groups.entries, listed.len()) {
            let (i, e) = match row {
                Row::Title(title) => {
                    title_row(ui, title);
                    continue;
                }
                Row::Part(i) => (i, &listed[i]),
            };
            let menu = row_menu::begin(ui, ("monitored", i, &e.part));
            let sum = found.of(&e.part);
            text_field(ui, &mut st.typed, i, Field::Part, &e.part, 170.0, &mut asked);
            let mut allowed = st.allowed.filter(|a| a.0 == i).map_or(e.allowed, |a| a.1);
            let r = ui.add(egui::DragValue::new(&mut allowed).range(0..=MAX_ALLOWED).clamp_existing_to_range(false));
            if r.changed() {
                st.allowed = Some((i, allowed));
            }
            if !r.dragged() && !r.has_focus() {
                if let Some((_, n)) = st.allowed.take_if(|a| a.0 == i).filter(|a| a.1 != e.allowed) {
                    asked = Some(("set_monitored_part", json!({ "index": i + 1, "allowed": n })));
                }
            }
            match sum {
                Some(b) => {
                    let all = tr("All entries of the part together");
                    ui.label(amount(b.used)).on_hover_text(all);
                    let left = egui::RichText::new(amount(b.spare()));
                    ui.label(if b.spare() < -1e-3 { left.color(crate::style::warning()).strong() } else { left }).on_hover_text(all);
                }
                None => {
                    ui.weak("…");
                    ui.weak("…");
                }
            }
            text_field(ui, &mut st.typed, i, Field::Section, &e.section, 130.0, &mut asked);
            text_field(ui, &mut st.typed, i, Field::Description, &e.description, 180.0, &mut asked);
            if ui.small_button(tr("Place device")).on_hover_text(tr("The next click on a page places a device with the part")).offered(tr("Place device")).clicked() {
                *place = Some(e.part.clone());
            }
            if icons::button(ui, Icon::Delete, tr("Take the part off the list")).clicked() {
                asked = Some(("remove_monitored_part", json!({ "index": i + 1 })));
            }
            ui.end_row();
            menu.end(ui);
        }
    });
    // The places after a removed entry have moved up.
    if asked.as_ref().is_some_and(|(name, _): &(&str, Value)| *name == "remove_monitored_part") {
        st.typed = None;
        st.allowed = None;
    }
    asked
}

fn text_field(ui: &mut egui::Ui, typed: &mut Option<(usize, Field, String)>, i: usize, field: Field, now: &str, width: f32, asked: &mut Asked) {
    let mut text = typed.as_ref().filter(|t| (t.0, t.1) == (i, field)).map_or_else(|| now.to_string(), |t| t.2.clone());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(ui.scope_id().with((i, field.key()))).desired_width(width).min_size(egui::vec2(width, 0.0)));
    if r.changed() {
        *typed = Some((i, field, text));
    }
    if r.lost_focus() {
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some((_, _, text)) = typed.take_if(|t| (t.0, t.1) == (i, field)).filter(|t| !esc && t.2.trim() != now) {
            *asked = Some(("set_monitored_part", json!({ "index": i + 1, (field.key()): text.trim() })));
        }
    }
}

#[cfg(test)]
mod tests;
