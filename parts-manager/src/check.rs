//! The check of all parts of the server (roadmap F15.6): the findings of the parts library's checks, by part, and which
//! of the checks are left out.

use openecraft_core::issue::Severity as Mark;
use openecraft_i18n::{tr, tr_args, tr_const, tr_fmt};
use openecraft_parts::quality::{library, Finding, Severity};
use openecraft_parts::{Manufacturers, Part};
use openecraft_ui::part_editor::PartMarks;
use openecraft_ui::style;
use std::collections::BTreeSet;

/// The checks by their names in `check_parts` of the command line, with what they look at.
const CHECKS: &[(&str, &str)] = &[
    ("part", tr_const!("Properties and part number")),
    ("duplicate", tr_const!("Part numbers given twice")),
    ("number_case", tr_const!("Part numbers that differ only in case")),
    ("file_clash", tr_const!("Part numbers that would share a file")),
    ("current_power", tr_const!("Current against power and voltage")),
    ("accessory", tr_const!("Accessories of accessories")),
    ("reference", tr_const!("Parts that are named but missing")),
    ("system_number", tr_const!("ERP and PDM numbers of several parts")),
    ("lifecycle", tr_const!("Replacements of discontinued parts")),
];

#[derive(Default)]
pub struct Check {
    /// The window is open; the parts are checked again after each change as long as it is.
    pub open: bool,
    /// The checks left out (stored).
    pub without: BTreeSet<String>,
    /// The number of the part and what was found, in the order of the parts.
    found: Vec<(String, Finding)>,
    marks: PartMarks,
}

/// The text of a finding in the language of the program.
fn text(finding: &Finding) -> String {
    let args: Vec<&dyn std::fmt::Display> = finding.args.iter().map(|a| a as &dyn std::fmt::Display).collect();
    tr_args(finding.template, &args)
}

impl Check {
    pub fn new(without: BTreeSet<String>) -> Check {
        Check { without, ..Default::default() }
    }

    /// Checks the parts, or forgets what was found once the window is closed.
    pub fn run(&mut self, parts: &[Part], makers: &Manufacturers) {
        self.found.clear();
        self.marks.clear();
        if !self.open {
            return;
        }
        self.found = library::check_library(parts, false, makers, &self.without).into_iter().map(|(i, f)| (parts[i].number.clone(), f)).collect();
        for (number, finding) in &self.found {
            let severity = match finding.severity {
                Severity::Error => Mark::Error,
                Severity::Warning => Mark::Warning,
            };
            let mark = self.marks.entry(number.clone()).or_insert((severity, Vec::new()));
            mark.0 = mark.0.min(severity);
            mark.1.push(text(finding));
        }
    }

    /// What the part tree shows at the parts.
    pub fn marks(&self) -> &PartMarks {
        &self.marks
    }

    /// The errors and the warnings.
    fn counts(&self) -> (usize, usize) {
        let errors = self.found.iter().filter(|(_, f)| f.severity == Severity::Error).count();
        (errors, self.found.len() - errors)
    }

    /// The window with the findings; gives the number of the part that was clicked and whether the parts are to be
    /// checked again.
    pub fn window(&mut self, ctx: &egui::Context, selected: Option<&str>) -> (Option<String>, bool) {
        let (mut clicked, mut again) = (None, false);
        if !self.open {
            return (clicked, again);
        }
        let mut open = true;
        egui::Window::new(tr("Check of the parts")).open(&mut open).default_width(620.0).default_height(420.0).show(ctx, |ui| {
            ui.collapsing(tr("Checks"), |ui| {
                for (name, title) in CHECKS {
                    let mut on = !self.without.contains(*name);
                    if ui.checkbox(&mut on, tr(title)).changed() {
                        if on { self.without.remove(*name); } else { self.without.insert(name.to_string()); }
                        again = true;
                    }
                }
            });
            let (errors, warnings) = self.counts();
            ui.label(if self.found.is_empty() { tr("The checks found nothing").to_string() } else { tr_fmt!("{} errors, {} warnings", errors, warnings) });
            ui.separator();
            let height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, height, self.found.len(), |ui, rows| {
                for (number, finding) in &self.found[rows] {
                    let colors = style::colors(ui.visuals().dark_mode);
                    let color = if finding.severity == Severity::Error { colors.error } else { colors.warning };
                    let line = format!("{number}: {}", text(finding));
                    let row = egui::Button::selectable(selected == Some(number), egui::RichText::new(&line).color(color)).truncate();
                    if ui.add_sized([ui.available_width(), height], row).on_hover_text(&line).clicked() {
                        clicked = Some(number.clone());
                    }
                }
            });
        });
        if !open {
            self.open = false;
            again = true;
        }
        (clicked, again)
    }
}

#[cfg(test)]
mod tests;
