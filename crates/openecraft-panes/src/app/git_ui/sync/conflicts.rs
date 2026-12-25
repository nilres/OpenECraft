//! The conflicts of a merge that waits, in the part of the Git pane for pulls: each value both sides
//! changed, with the side to take. `openecraft_git::conflicts` reads them and finishes the merge.

use super::{said, two, Act, Found};
use egui::RichText;
use openecraft_core::storage::merge::{Change, Choices, Side, WHOLE_FILE};
use openecraft_git::conflicts::{Conflicts, Item, Number};
use openecraft_i18n::{tr, tr_fmt};

/// The characters of a value shown beside its button.
const SHOWN: usize = 80;

#[derive(Default)]
pub(super) struct ConflictsUi {
    /// The conflicts the choices are of: another merge starts without any.
    of: Conflicts,
    choices: Choices,
    /// The numbers both sides gave, which the merge changes or leaves: shown before it is finished.
    pub(super) numbers: Option<Vec<Number>>,
}

impl ConflictsUi {
    /// What the job that finishes the merge takes: the conflicts seen, the sides taken and the numbers agreed to.
    pub(super) fn order(&self) -> (Conflicts, Choices, Vec<Number>) {
        (self.of.clone(), self.choices.clone(), self.numbers.clone().unwrap_or_default())
    }
}

/// The conflicts and the button that finishes the merge.
pub(super) fn part(found: &Found, st: &mut ConflictsUi, idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    let seen = match found.conflicts.as_ref()? {
        Ok(seen) => seen,
        Err(e) => {
            ui.push_id("git_conflicts_error", |ui| said(e, ui));
            return None;
        }
    };
    if st.of != *seen {
        *st = ConflictsUi { of: seen.clone(), ..Default::default() };
    }
    if let Some(numbers) = &st.numbers {
        return clashes(numbers, idle, ui);
    }
    egui::ScrollArea::vertical().id_salt("git_conflict_values").max_height(320.0).show(ui, |ui| {
        for (i, item) in seen.items.iter().enumerate() {
            ui.push_id(i, |ui| conflict(item, &mut st.choices, ui));
            ui.separator();
        }
    });
    if !seen.left.is_empty() {
        ui.colored_label(crate::style::warning(), tr("These files are not merged here. Resolve them with git (git add), then refresh the pane:"));
        seen.left.iter().for_each(|file| _ = ui.label(file));
    }
    let open = seen.undecided(&st.choices);
    let why = if seen.is_blocked() {
        Some(tr("Files are left that are not merged here: resolve them with git first").to_string())
    } else {
        (open > 0).then(|| tr_fmt!("Conflicts without a side: {}", open))
    };
    let button = ui.add_enabled(idle && why.is_none(), egui::Button::new(tr("Finish the merge")));
    let button = button.on_hover_text(tr("Writes the merged files, checks the project and commits the merge. Nothing is sent"));
    if let Some(why) = &why {
        ui.weak(why);
    }
    button.clicked().then_some(Act::Finish)
}

/// The numbers to agree to.
fn clashes(numbers: &[Number], idle: bool, ui: &mut egui::Ui) -> Option<Act> {
    ui.label(tr("Both sides gave these tags or numbers to different objects. Nothing was changed yet:"));
    egui::ScrollArea::vertical().id_salt("git_numbers").max_height(200.0).show(ui, |ui| {
        for number in numbers {
            ui.label(&number.text);
            if let Some(why) = &number.why {
                ui.weak(why);
            }
        }
    });
    two(tr("Finish the merge with these"), Act::Finish, idle, ui)
}

fn conflict(item: &Item, choices: &mut Choices, ui: &mut egui::Ui) {
    let conflict = &item.conflict;
    let place = if matches!(conflict.place.as_str(), "/" | WHOLE_FILE) { conflict.file.clone() } else { format!("{}: {}", conflict.file, conflict.place) };
    match &item.object {
        Some(object) => {
            ui.label(RichText::new(object).strong());
            ui.weak(place);
        }
        None => _ = ui.label(RichText::new(place).strong()),
    }
    if let Some(why) = item.refused() {
        ui.colored_label(crate::style::error(), why);
        return;
    }
    ui.label(match &conflict.change {
        Change::SameId => tr("Both sides added a different object under this ID"),
        Change::Deleted(Side::Ours) => tr("This branch deleted it, the other one changed it"),
        Change::Deleted(Side::Theirs) => tr("The other branch deleted it, this one changed it"),
        _ => tr("Both sides changed it differently"),
    });
    let chosen = choices.get(&item.key()).copied();
    if !conflict.free {
        // Nothing to take: what the merge made of it is to be seen.
        if ui.radio(chosen.is_some(), tr("No side can be taken here: it stays as merged")).clicked() {
            choices.insert(item.key(), Side::Ours);
        }
        return;
    }
    let [base, ours, theirs] = conflict.values.each_ref().map(|value| value.as_deref().map(short));
    if let Some(base) = base {
        ui.weak(tr_fmt!("Before: {}", base));
    }
    let gone = || tr("deleted").to_string();
    for (side, text) in [(Side::Ours, tr_fmt!("This branch: {}", ours.unwrap_or_else(gone))), (Side::Theirs, tr_fmt!("The other branch: {}", theirs.unwrap_or_else(gone)))] {
        if ui.radio(chosen == Some(side), text).clicked() {
            choices.insert(item.key(), side);
        }
    }
    if conflict.values.iter().flatten().any(|value| short(value) != *value) {
        ui.collapsing(tr("Show the values in full"), |ui| {
            egui::ScrollArea::both().max_height(240.0).show(ui, |ui| {
                for (title, value) in [tr("Before"), tr("This branch"), tr("The other branch")].into_iter().zip(&conflict.values) {
                    if let Some(value) = value {
                        ui.label(RichText::new(title).strong());
                        ui.monospace(value);
                    }
                }
            });
        });
    }
}

/// `value` on one line, cut.
fn short(value: &str) -> String {
    let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

#[cfg(test)]
mod tests;
