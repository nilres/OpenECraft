//! Bill of materials pane (F13.13): every part of the project with its quantity, grouped, with the devices
//! that need it; quantities are changed and parts replaced from here.

use crate::session::Session;
use egui::RichText;
use openecraft_analysis::bill::{groups, restarts, without_device, Group, GroupBy, Line, Numbering, SortBy, Use, MAX_NUMBER, MAX_STEP};
use openecraft_api::Plugins;
use openecraft_i18n::{lang, tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::part_editor::drag_row;
use serde_json::json;

#[derive(Default)]
pub struct BillUi {
    pub by: GroupBy,
    pub filter: String,
    /// How the menu *Position numbers* gives them.
    pub numbering: Numbering,
    /// The groups and the analysis, the grouping and the language they were made of.
    made: Option<((u64, GroupBy, Lang), Vec<Group>)>,
    /// The parts of the project without a device, made with the groups.
    spare: Vec<Line>,
    /// The quantity being typed or dragged: device, place of the part reference and value.
    typed: Option<(String, usize, u32)>,
    /// The position number being typed or dragged: part and value.
    typed_item: Option<(String, u32)>,
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct BillOut {
    /// Show the device on its page or in the panel layout.
    pub jump: Option<String>,
    /// Open the part selection for the device, to replace the part.
    pub replace: Option<(String, String)>,
    pub error: Option<String>,
}

/// Sets the quantity of the part reference `index` (from 1) of the device `tag` by the command
/// `set_device_part_quantity`, as one undo step.
pub fn set_quantity(session: &mut Session, plugins: &Plugins, tag: &str, index: usize, count: u32) -> Result<(), String> {
    super::plugins_ui::run_named(session, plugins, "set_device_part_quantity", json!({ "tag": tag, "index": index, "count": count })).map(|_| ())
}

/// Numbers the parts by the command `number_bill_of_materials`, as one undo step.
pub fn number_parts(session: &mut Session, plugins: &Plugins, how: Numbering) -> Result<(), String> {
    let mut args = json!({ "start": how.start, "step": how.step, "sort_by": how.sort.key(), "only_missing": how.only_missing });
    if !how.only_missing {
        args["restart"] = restarts().into_iter().find(|r| r.0 == how.restart).map(|r| r.1).into();
    }
    super::plugins_ui::run_named(session, plugins, "number_bill_of_materials", args).map(|_| ())
}

/// The menu of the position numbers; what went wrong.
fn numbering_menu(session: &mut Session, plugins: &Plugins, how: &mut Numbering, ui: &mut egui::Ui) -> Option<String> {
    let given = !session.prj.bill_numbers.is_empty();
    let mut error = None;
    ui.add_enabled(given, egui::Checkbox::new(&mut how.only_missing, tr("Keep the numbers given")));
    how.only_missing &= given;
    egui::Grid::new("bill_numbering").num_columns(2).show(ui, |ui| {
        ui.label(tr("Start"));
        ui.add(egui::DragValue::new(&mut how.start).range(1..=MAX_NUMBER).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Step"));
        ui.add(egui::DragValue::new(&mut how.step).range(1..=MAX_STEP).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Sort by"));
        ui.horizontal(|ui| {
            for s in SortBy::ALL {
                ui.selectable_value(&mut how.sort, s, s.title());
            }
        });
        ui.end_row();
        ui.label(tr("Begin again"));
        ui.add_enabled_ui(!how.only_missing, |ui| {
            ui.horizontal(|ui| {
                for (r, _, title) in restarts() {
                    let mut shown = if how.only_missing { session.prj.bill_numbers.restart } else { how.restart };
                    if ui.selectable_value(&mut shown, r, title).clicked() {
                        how.restart = r;
                    }
                }
            });
        });
        ui.end_row();
    });
    ui.horizontal(|ui| {
        if ui.button(tr("Number the parts")).clicked() {
            error = number_parts(session, plugins, *how).err();
            ui.close();
        }
        if ui.add_enabled(given, egui::Button::new(tr("Remove the numbers"))).clicked() {
            error = super::plugins_ui::run_named(session, plugins, "remove_bill_positions", json!({})).err();
            ui.close();
        }
    });
    error
}

fn amount(n: f32) -> String {
    if n.fract().abs() < 1e-3 { format!("{n:.0}") } else { format!("{n:.2}") }
}

pub fn bill_pane(session: &mut Session, plugins: &Plugins, st: &mut BillUi, ui: &mut egui::Ui) -> BillOut {
    let mut out = BillOut::default();
    let mut done = None;
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Group by"));
            egui::ComboBox::from_id_salt("bill_by").selected_text(st.by.title()).show_ui(ui, |ui| {
                for by in GroupBy::ALL {
                    ui.selectable_value(&mut st.by, by, by.title());
                }
            });
            ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter parts")).desired_width(160.0));
            egui::containers::menu::MenuButton::new(tr("Position numbers")).config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)).ui(ui, |ui| {
                if let Some(e) = numbering_menu(session, plugins, &mut st.numbering, ui) {
                    out.error = Some(e);
                }
            });
        });
    });
    let key = (session.analysis.id, st.by, lang());
    // While the project is ahead of its analysis the list stays as it was: the places would not fit.
    if st.made.as_ref().is_none_or(|(k, _)| *k != key) && !session.analysis.behind {
        let made = groups(&session.prj, &session.analysis, st.by);
        st.spare = without_device(&session.prj, &made);
        st.made = Some((key, made));
    }
    let made = st.made.as_ref().map(|(_, g)| g.as_slice()).unwrap_or_default();
    let shown: Vec<(&Group, Vec<&Line>)> = made.iter().map(|g| (g, g.lines.iter().filter(|l| l.matches(&st.filter)).collect::<Vec<_>>())).filter(|(_, l)| !l.is_empty()).collect();
    let spare: Vec<&Line> = st.spare.iter().filter(|l| l.matches(&st.filter)).collect();
    if shown.is_empty() && spare.is_empty() {
        ui.weak(if made.is_empty() && st.spare.is_empty() { tr("No device has a part yet.") } else { tr("No part matches the filter.") });
        return out;
    }
    let typed = &mut st.typed;
    let typed_item = &mut st.typed_item;
    let mut numbered = None;
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        for (g, lines) in shown {
            if st.by == GroupBy::None {
                lines.into_iter().for_each(|l| numbered = numbered.take().or(line_ui(ui, l, &g.title, typed_item, typed, &mut done, &mut out)));
                continue;
            }
            let title = if g.title.is_empty() { tr("Without a value") } else { &g.title };
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("{} ({} parts)", title, lines.len())).strong()).id_salt(("bill", &g.title)).default_open(true).show(ui, |ui| {
                lines.into_iter().for_each(|l| numbered = numbered.take().or(line_ui(ui, l, &g.title, typed_item, typed, &mut done, &mut out)));
            });
        }
        if !spare.is_empty() {
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("Parts without a device ({})", spare.len())).strong()).id_salt("bill_spare").default_open(true).show(ui, |ui| {
                for l in spare {
                    drag_row(ui, true, &l.part, |ui| ui.selectable_label(false, format!("{}   {}", l.part, l.description).trim_end()));
                }
            });
        }
    });
    if let Some((tag, index, count)) = done {
        out.error = set_quantity(session, plugins, &tag, index, count).err();
    }
    if let Some((part, number)) = numbered {
        out.error = super::plugins_ui::run_named(session, plugins, "set_bill_position", json!({ "part": part, "number": number })).err();
    }
    out
}

/// The position number of the part to change; what was set.
fn item_ui(ui: &mut egui::Ui, l: &Line, given: u32, typed: &mut Option<(String, u32)>) -> Option<(String, u32)> {
    let mut done = None;
    ui.horizontal(|ui| {
        ui.label(tr("Position number"));
        let mut n = typed.as_ref().filter(|t| t.0 == l.part).map_or(given, |t| t.1);
        let r = ui.add(egui::DragValue::new(&mut n).range(1..=MAX_NUMBER).clamp_existing_to_range(false));
        if r.changed() {
            *typed = Some((l.part.clone(), n));
        }
        if !r.dragged() && !r.has_focus() {
            done = typed.take_if(|t| t.0 == l.part).filter(|t| t.1 != given);
        }
    });
    done
}

fn line_ui(ui: &mut egui::Ui, l: &Line, group: &str, typed_item: &mut Option<(String, u32)>, typed: &mut Option<(String, usize, u32)>, done: &mut Option<(String, usize, u32)>, out: &mut BillOut) -> Option<(String, u32)> {
    let item = l.item.map(|n| format!("{n}.   ")).unwrap_or_default();
    let head = format!("{item}{} {}   {}   {}", amount(l.quantity), l.unit, l.part, l.description);
    let mut numbered = None;
    let menu = row_menu::begin(ui, ("bill line", group, &l.part));
    let r = egui::CollapsingHeader::new(head.trim_end()).id_salt(("bill_line", group, &l.part)).show(ui, |ui| {
        let data = [&l.manufacturer, &l.type_number].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        if !data.is_empty() {
            ui.weak(data);
        }
        if let Some(n) = l.item {
            numbered = item_ui(ui, l, n, typed_item);
        }
        for (n, u) in l.uses.iter().enumerate() {
            ui.push_id(n, |ui| use_ui(ui, l, u, typed, done, out));
        }
        if !l.others.is_empty() {
            ui.weak(tr_fmt!("Also for: {}", l.others.join(", ")));
        }
        for (part, n) in &l.components {
            ui.weak(tr_fmt!("Contains {} × {}", amount(*n), part));
        }
    });
    // The entries of the first device, whose row is not drawn while the line is closed.
    if let (None, Some(u)) = (&r.body_returned, l.uses.first()) {
        if r.header_response.chosen(tr("Show")) {
            out.jump = Some(u.tag.clone());
        }
        if u.index > 0 && r.header_response.chosen(tr("Replace the part…")) {
            out.replace = Some((u.tag.clone(), l.part.clone()));
        }
    }
    menu.end(ui);
    if !l.known {
        r.header_response.on_hover_text(tr("The project has no data of this part"));
    }
    numbered
}

fn use_ui(ui: &mut egui::Ui, l: &Line, u: &Use, typed: &mut Option<(String, usize, u32)>, done: &mut Option<(String, usize, u32)>, out: &mut BillOut) {
    let menu = row_menu::begin(ui, ("use", &u.tag, u.index));
    ui.horizontal(|ui| {
        if u.index == 0 {
            ui.label(amount(u.quantity)).on_hover_text(tr("Counted from the terminal strip"));
        } else {
            let here = |t: &(String, usize, u32)| t.0 == u.tag && t.1 == u.index;
            let mut count = typed.as_ref().filter(|t| here(t)).map_or(u.count, |t| t.2);
            let r = ui.add(egui::DragValue::new(&mut count).range(1..=100_000).clamp_existing_to_range(false));
            if r.changed() {
                *typed = Some((u.tag.clone(), u.index, count));
            }
            if !r.dragged() && !r.has_focus() {
                if let Some(t) = typed.take_if(|t| here(t)) {
                    if t.2 != u.count {
                        *done = Some(t);
                    }
                }
            }
            if (u.quantity - u.count as f32).abs() > 1e-3 {
                ui.weak(format!("= {}", amount(u.quantity))).on_hover_text(tr("Counted once per terminal of the strip"));
            }
        }
        if ui.link(RichText::new(&u.tag).monospace()).on_hover_text(tr("Shows the device")).offered(tr("Show")).clicked() {
            out.jump = Some(u.tag.clone());
        }
        if u.index > 0 && icons::button(ui, Icon::ReplaceSymbol, tr("Replace the part…")).clicked() {
            out.replace = Some((u.tag.clone(), l.part.clone()));
        }
    });
    menu.end(ui);
}

#[cfg(test)]
mod tests;
