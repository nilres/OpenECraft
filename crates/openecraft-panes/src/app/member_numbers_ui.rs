//! The numbering of the terminals of a strip or the pins of a plug in the panes of both (roadmap
//! F08.13): the marked rows and the card with the rule and what it would change. The number
//! commands (`number_terminals`, `number_plug_pins`) do it.

use egui::RichText;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::Project;
use openecraft_core::member_numbers::{Change, Conductor, Letters, Levels, Numbering, Sequence, MAX_NUMBER};
use openecraft_core::member_order::{Move, SortBy};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The most changes the preview lists.
const SHOWN: usize = 40;

/// The card of a pane: open or not, its rule and the marked rows.
#[derive(Default)]
pub struct NumberingUi {
    pub open: bool,
    pub rule: Numbering,
    /// Ids of the symbols of the marked rows; none: all are numbered.
    pub marked: BTreeSet<u64>,
    /// The row marked last, from which a click with Shift marks.
    last: Option<u64>,
}

impl NumberingUi {
    /// Forgets the marks of rows that are gone (`rows`: the ids of all rows, one each).
    pub fn keep(&mut self, rows: &[u64]) {
        self.marked.retain(|id| rows.contains(id));
        self.last = self.last.filter(|id| rows.contains(id));
    }

    /// The box that marks row `id` among `rows`; with Shift all rows from the one marked last.
    pub fn mark(&mut self, ui: &mut egui::Ui, rows: &[u64], id: u64) {
        let mut on = self.marked.contains(&id);
        if !ui.checkbox(&mut on, "").on_hover_text(tr("Mark the row; with Shift all rows from the one marked last")).changed() {
            return;
        }
        let at = |id: u64| rows.iter().position(|r| *r == id);
        let from = self.last.filter(|_| ui.input(|i| i.modifiers.shift)).and_then(at);
        if let (Some(a), Some(b)) = (from, at(id)) {
            for id in &rows[a.min(b)..=a.max(b)] {
                if on { self.marked.insert(*id) } else { self.marked.remove(id) };
            }
        } else if on {
            self.marked.insert(id);
        } else {
            self.marked.remove(&id);
        }
        self.last = Some(id);
    }

    pub fn ids(&self) -> Vec<u64> {
        self.marked.iter().copied().collect()
    }
}

/// The parameters of the number commands for `rule` on `tag`, given as the parameter `of`
/// (`strip`, `plug`), and the marked symbols.
pub fn args(of: &str, tag: &str, ids: &[u64], rule: &Numbering) -> Value {
    let mut args = json!({
        "start": rule.start, "step": rule.step, "prefix": rule.prefix, "suffix": rule.suffix, "sequence": rule.sequence.key(), "letters": rule.letters.key(),
        "n": rule.n.key(), "pe": rule.pe.key(), "open_only": rule.open_only, "fill_gaps": rule.fill_gaps, "sort": rule.sort
    });
    args[of] = json!(tag);
    if of == "strip" {
        args["levels"] = json!(rule.levels.key());
    }
    if !ids.is_empty() {
        args["ids"] = json!(ids);
    }
    args
}

/// The parameters of the commands that move the marked symbols `ids` of `tag`, given as the
/// parameter `of` (`strip`, `plug`).
pub fn move_marked_args(of: &str, tag: &str, ids: &[u64], to: Move) -> Value {
    let mut args = json!({ "ids": ids });
    args[of] = json!(tag);
    match to {
        Move::Before(Some(id)) => args["before"] = json!(id),
        Move::Before(None) => {}
        Move::Steps(steps) => args["steps"] = json!(steps),
    }
    args
}

/// The menu of the criteria to sort by; the one chosen. `kept`: why the order by one of them may not be made.
pub fn sort_menu<'a>(ui: &mut egui::Ui, all: &[SortBy], enabled: bool, kept: impl Fn(SortBy) -> Option<&'a str>) -> Option<SortBy> {
    let mut by = None;
    openecraft_ui::ui_kit::menu_button_if(ui, enabled, tr("Sort"), |ui| {
        for b in all {
            let why = kept(*b);
            if ui.add_enabled(why.is_none(), egui::Button::new(b.title())).on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                by = Some(*b);
                ui.close();
            }
        }
    });
    by
}

/// The buttons that put the marked rows at the start or the end of `rows`; `off`: why they may not go there.
pub fn ends_buttons(ui: &mut egui::Ui, st: &NumberingUi, rows: &[u64], off: Option<&str>) -> Option<Move> {
    if st.marked.is_empty() {
        return None;
    }
    let mut to = None;
    let button = |ui: &mut egui::Ui, text: &str| ui.add_enabled(off.is_none(), egui::Button::new(text)).on_disabled_hover_text(off.unwrap_or_default()).clicked();
    if button(ui, tr("Marked rows to the start")) {
        to = rows.first().map(|id| Move::Before(Some(*id)));
    }
    if button(ui, tr("Marked rows to the end")) {
        to = Some(Move::Before(None));
    }
    to
}

/// The `changes` of a rule, or why working sections keep one of the designations.
pub fn open_changes(prj: &Project, changes: Vec<Change>, sections: &[Arc<ReadOnly>]) -> Result<Vec<Change>, String> {
    let texts = |l: &'_ ReadOnly, (page, sym, _): &(usize, usize, u64)| l.texts_at(prj, (*page, *sym)).map(str::to_string);
    match changes.iter().flat_map(|c| &c.symbols).find_map(|s| sections.iter().find_map(|l| texts(l, s))) {
        Some(why) => Err(why),
        None => Ok(changes),
    }
}

/// A choice between `all` by title.
fn choice<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, value: &mut T, all: &[T], title: fn(T) -> &'static str) {
    egui::ComboBox::from_id_salt(id).selected_text(title(*value)).show_ui(ui, |ui| {
        for v in all {
            ui.selectable_value(value, *v, title(*v));
        }
    });
}

/// The card with the rule and the changes `plan` finds for it; whether it is to be done.
/// `terminals`: of a strip, which has levels; `off`: why the command is unavailable.
pub fn numbering_card(ui: &mut egui::Ui, st: &mut NumberingUi, terminals: bool, off: Option<&str>, plan: impl FnOnce(&[u64], &Numbering) -> Result<Vec<Change>, String>) -> bool {
    let mut run = false;
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, if terminals { tr("Number terminals") } else { tr("Number pins") });
        let rule = &mut st.rule;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Start value"));
            ui.add(egui::DragValue::new(&mut rule.start).range(0..=MAX_NUMBER).clamp_existing_to_range(true));
            ui.label(tr("Step"));
            ui.add(egui::DragValue::new(&mut rule.step).range(1..=MAX_NUMBER).clamp_existing_to_range(true));
            ui.label(tr("Prefix"));
            ui.add(egui::TextEdit::singleline(&mut rule.prefix).desired_width(50.0));
            ui.label(tr("Suffix"));
            ui.add(egui::TextEdit::singleline(&mut rule.suffix).desired_width(50.0));
        });
        egui::Grid::new("numbering_rule").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Sequence"));
            let all: Vec<Sequence> = Sequence::ALL.into_iter().filter(|s| terminals || *s != Sequence::Level).collect();
            choice(ui, "numbering_sequence", &mut rule.sequence, &all, Sequence::title);
            ui.label(tr("Designations with letters"));
            choice(ui, "numbering_letters", &mut rule.letters, &Letters::ALL, Letters::title);
            ui.end_row();
            ui.label(tr("Neutral conductor (N)"));
            choice(ui, "numbering_n", &mut rule.n, &Conductor::ALL, Conductor::title);
            ui.label(tr("Protective conductor (PE)"));
            choice(ui, "numbering_pe", &mut rule.pe, &Conductor::ALL, Conductor::title);
            ui.end_row();
            if terminals {
                ui.label(tr("Levels of a block"));
                choice(ui, "numbering_levels", &mut rule.levels, &Levels::ALL, Levels::title);
                ui.end_row();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut rule.open_only, tr("Only designations with ?")).on_hover_text(tr("A ? is the place of a number not given yet"));
            ui.checkbox(&mut rule.fill_gaps, tr("Fill gaps")).on_hover_text(tr("Take free numbers from the start value on; otherwise go on after the highest number of what is not numbered"));
            ui.checkbox(&mut rule.sort, tr("Sort by the new designations")).on_hover_text(tr("Otherwise everything keeps its place"));
        });
        let ids = st.ids();
        ui.label(if ids.is_empty() { tr("All rows are numbered; mark rows to number only these.").to_string() } else { tr_fmt!("Marked rows: {}", ids.len()) });
        let changes = plan(&ids, &st.rule);
        match &changes {
            Err(e) => {
                ui.colored_label(crate::style::error(), e);
            }
            Ok(list) if list.is_empty() => {
                ui.weak(tr("No designation changes."));
            }
            Ok(list) => {
                ui.horizontal_wrapped(|ui| {
                    for c in list.iter().take(SHOWN) {
                        ui.label(RichText::new(format!("{} » {}", c.old, c.new)).monospace());
                    }
                    if list.len() > SHOWN {
                        ui.weak(tr_fmt!("and {} more", list.len() - SHOWN));
                    }
                });
            }
        }
        ui.horizontal(|ui| {
            // Sorting alone is something to do too.
            let ready = off.is_none() && changes.as_ref().is_ok_and(|c| !c.is_empty() || st.rule.sort);
            run = ui.add_enabled(ready, egui::Button::new(tr("Assign numbers"))).on_disabled_hover_text(off.unwrap_or(tr("No designation changes."))).clicked();
            if ui.button(tr("Close")).clicked() {
                st.open = false;
            }
        });
    });
    run
}

#[cfg(test)]
mod tests;
