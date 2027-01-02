//! What the parts management does with the checked parts beside deleting them (roadmap F13.5): the data of the selected
//! part put on them, and a comparison of them. Also the copy of a part with its variants. The part selection of a device compares its candidates the same way.

use super::{listed, PartsAction, PartsUi, Source};
use openecraft_core::model::Project;
use openecraft_core::parts::areas::{paste, Area};
use openecraft_core::parts::{self, Part, PartsDb};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::part_areas;
use openecraft_ui::ui_kit::card;
use std::collections::BTreeSet;

/// The most parts a comparison takes.
const MOST: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Copy,
    Paste,
    Compare,
}

/// The card of the checked parts under the toolbar.
#[derive(Default)]
pub(super) struct Bulk {
    shown: Option<Shown>,
    areas: BTreeSet<Area>,
    differences: bool,
    /// The part to copy, the number of the copy and the variants to copy along.
    copy: (String, String, BTreeSet<String>),
}

/// Part `number` of the list shown, with the fields of its bases.
fn whole(source: Source, db: &PartsDb, prj: &Project, number: &str) -> Option<Part> {
    match source {
        Source::Project => parts::project_part(prj, number).map(std::borrow::Cow::into_owned),
        Source::Database => db.get(number).map(|p| parts::variant::resolve(p, &|n| db.get(n)).into_owned()),
    }
}

/// The button that sets the `checked` parts side by side. Returns whether it was clicked.
fn compare_button(ui: &mut egui::Ui, checked: usize) -> bool {
    ui.add_enabled_ui((2..=MOST).contains(&checked), |ui| icons::text_button(ui, Icon::Compare, tr("Compare parts"))).inner
        .on_hover_text(tr("Sets the checked parts side by side"))
        .on_disabled_hover_text(tr("Check 2 to 10 parts"))
        .clicked()
}

/// The parts checked in the part selection of a device, side by side to choose one of them.
#[derive(Default)]
pub(super) struct Candidates {
    pub checked: BTreeSet<String>,
    pub shown: bool,
    differences: bool,
}

impl Candidates {
    pub fn button(&mut self, ui: &mut egui::Ui) {
        if compare_button(ui, self.checked.len()) {
            self.shown = !self.shown;
        }
        self.shown &= (2..=MOST).contains(&self.checked.len());
    }

    /// The comparison; a click on a part above it marks the part as `chosen`.
    pub fn show(&mut self, ui: &mut egui::Ui, db: &PartsDb, prj: &Project, chosen: &mut Option<String>) {
        let found: Vec<Part> = self.checked.iter().filter_map(|n| whole(Source::Database, db, prj, n).or_else(|| whole(Source::Project, db, prj, n))).collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Choose"));
            for p in &found {
                if ui.selectable_label(chosen.as_ref() == Some(&p.number), &p.number).on_hover_text(&p.description).clicked() {
                    *chosen = Some(p.number.clone());
                }
            }
        });
        let height = (ui.available_height() - 2.0 * ui.spacing().interact_size.y).max(80.0);
        part_areas::comparison(ui, "candidates_compared", &found.iter().collect::<Vec<_>>(), &mut self.differences, height);
        if ui.button(tr("Close")).clicked() {
            self.shown = false;
        }
    }
}

impl PartsUi {
    /// The part whose data can be put on the checked ones.
    fn paste_source<'a>(&'a self, db: &PartsDb, prj: &Project) -> Option<&'a str> {
        let number = self.selected.as_deref()?;
        let part = listed(self.source, db, prj).iter().find(|p| p.number == number)?;
        (!part.is_accessory_list() && self.checked_parts.iter().any(|n| n != number)).then_some(number)
    }

    /// The buttons of the toolbar; `open`: the parts of the list may change.
    pub(super) fn bulk_buttons(&mut self, ui: &mut egui::Ui, open: bool, db: &PartsDb, prj: &Project) {
        let can_paste = open && self.paste_source(db, prj).is_some();
        let can_compare = (2..=MOST).contains(&self.checked_parts.len());
        let mut toggled = None;
        if ui.add_enabled_ui(can_paste, |ui| icons::text_button(ui, Icon::Paste, tr("Paste data…"))).inner
            .on_hover_text(tr("Puts chosen data of the selected part on every checked part"))
            .on_disabled_hover_text(tr("Select the part to take the data from and check the parts that get them"))
            .clicked()
        {
            toggled = Some(Shown::Paste);
        }
        if compare_button(ui, self.checked_parts.len()) {
            toggled = Some(Shown::Compare);
        }
        if let Some(shown) = toggled {
            self.bulk.shown = (self.bulk.shown != Some(shown)).then_some(shown);
        }
        // What the card works on is gone.
        let can_copy = open && self.selected.as_ref() == Some(&self.bulk.copy.0);
        if matches!(self.bulk.shown, Some(Shown::Copy) if !can_copy) || matches!(self.bulk.shown, Some(Shown::Paste) if !can_paste) || matches!(self.bulk.shown, Some(Shown::Compare) if !can_compare) {
            self.bulk.shown = None;
        }
    }

    /// The card under the toolbar, in the pane for the same reason as [`PartsUi::confirm_bar`].
    pub(super) fn bulk_card(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project, actions: &mut Vec<PartsAction>) {
        match self.bulk.shown {
            Some(Shown::Copy) => self.copy_card(ui, db, prj),
            Some(Shown::Paste) => self.paste_card(ui, db, prj, actions),
            Some(Shown::Compare) => self.compare_card(ui, db, prj),
            None => return,
        }
        ui.add_space(6.0);
    }

    /// Copies part `number` of the list shown; of one with variants the card asks for those to copy along.
    pub(super) fn copy_part(&mut self, number: &str, db: &mut PartsDb, prj: &mut Project) {
        let list = listed(self.source, db, prj);
        let Some(part) = list.iter().find(|p| p.number == number) else { return };
        let to = match part.is_accessory_list() {
            true => parts::new_list_key(),
            false => parts::unique_number(list, &format!("{number}_COPY")),
        };
        let variants: BTreeSet<String> = list.iter().filter(|p| p.variant_of == number).map(|p| p.number.clone()).collect();
        if variants.is_empty() {
            self.copy_with(number, &to, &[], db, prj);
        } else {
            self.bulk.copy = (number.to_string(), to, variants);
            self.bulk.shown = Some(Shown::Copy);
        }
    }

    fn copy_with(&mut self, number: &str, to: &str, variants: &[String], db: &mut PartsDb, prj: &mut Project) {
        let made = match self.source {
            Source::Project => parts::copy_part(prj, number, to, variants).is_some(),
            Source::Database => {
                let made = parts::variant::copies(number, to, variants, &|n| db.get(n).cloned(), &|n| db.get(n).is_some());
                let any = made.is_some();
                made.into_iter().flatten().for_each(|p| db.push(p));
                any
            }
        };
        if made {
            self.selected = Some(to.to_string());
        }
    }

    fn copy_card(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project) {
        let (number, mut to, mut chosen) = std::mem::take(&mut self.bulk.copy);
        let variants: Vec<(String, String)> = listed(self.source, db, prj).iter().filter(|p| p.variant_of == number).map(|p| (p.number.clone(), p.description.clone())).collect();
        let (mut copy, mut close) = (false, false);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr_fmt!("Number of the copy of {}", number));
                ui.text_edit_singleline(&mut to);
            });
            ui.label(tr("Variants to copy along:"));
            egui::ScrollArea::vertical().id_salt("copied_variants").max_height(160.0).show(ui, |ui| {
                for (variant, description) in &variants {
                    let mut on = chosen.contains(variant);
                    if ui.checkbox(&mut on, format!("{variant}  {description}")).changed() {
                        if on { chosen.insert(variant.clone()); } else { chosen.remove(variant); }
                    }
                }
            });
            let wished = to.trim();
            let taken = listed(self.source, db, prj).iter().any(|p| p.number == wished);
            ui.horizontal(|ui| {
                copy = ui.add_enabled(!taken && !wished.is_empty(), egui::Button::new(tr("Copy"))).on_disabled_hover_text(tr("A part with this number exists already")).clicked();
                close = ui.button(tr("Cancel")).clicked();
            });
        });
        if copy {
            let along: Vec<String> = variants.into_iter().map(|(n, _)| n).filter(|n| chosen.contains(n)).collect();
            self.copy_with(&number, to.trim(), &along, db, prj);
        }
        if copy || close {
            self.bulk.shown = None;
        }
        self.bulk.copy = (number, to, chosen);
    }

    fn paste_card(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project, actions: &mut Vec<PartsAction>) {
        let Some(from) = self.paste_source(db, prj).map(str::to_string) else { return };
        let count = self.checked_parts.iter().filter(|n| **n != from).count();
        card(ui, |ui| {
            ui.label(tr_fmt!("Put these data of {} on the {} checked parts:", from, count));
            part_areas::area_boxes(ui, &mut self.bulk.areas);
            ui.weak(tr("Each area is taken as a whole: what is empty in the source is empty then. Numbers and manufacturer stay."));
            if self.source == Source::Database {
                ui.weak(tr("This cannot be undone."));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.bulk.areas.is_empty(), egui::Button::new(tr("Paste"))).clicked() {
                    let changed = self.paste_checked(&from, db, prj);
                    actions.push(PartsAction::Message(tr_fmt!("{} parts changed", changed)));
                    self.bulk.shown = None;
                }
                if ui.button(tr("Cancel")).clicked() {
                    self.bulk.shown = None;
                }
            });
        });
    }

    /// Puts the chosen areas of `from` on the checked parts. Returns how many changed.
    pub(super) fn paste_checked(&mut self, from: &str, db: &mut PartsDb, prj: &mut Project) -> usize {
        self.keep_checked_of_source();
        let Some(source) = whole(self.source, db, prj, from) else { return 0 };
        let areas: Vec<Area> = self.bulk.areas.iter().copied().collect();
        let lists: BTreeSet<&str> = listed(self.source, db, prj).iter().filter(|p| p.is_accessory_list()).map(|p| p.number.as_str()).collect();
        let targets: Vec<String> = self.checked_parts.iter().filter(|n| *n != from && !lists.contains(n.as_str())).cloned().collect();
        targets.iter().filter(|number| match self.source {
            Source::Database => db.change(number, |part| !paste(&source, part, &areas).is_empty()).unwrap_or(false),
            Source::Project => !parts::paste_areas(prj, &source, number, &areas).is_empty(),
        }).count()
    }

    fn compare_card(&mut self, ui: &mut egui::Ui, db: &PartsDb, prj: &Project) {
        let found: Vec<Part> = self.checked_parts.iter().take(MOST).filter_map(|n| whole(self.source, db, prj, n)).collect();
        card(ui, |ui| {
            let height = (ui.available_height() * 0.5).max(160.0);
            part_areas::comparison(ui, "parts_compared", &found.iter().collect::<Vec<_>>(), &mut self.bulk.differences, height);
            if ui.button(tr("Close")).clicked() {
                self.bulk.shown = None;
            }
        });
    }
}

#[cfg(test)]
mod tests;
