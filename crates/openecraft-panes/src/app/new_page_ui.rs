//! The window of a new page with its properties (roadmap F02.3): filled in like the current page, cleared by a button,
//! one page or several in a row.

use super::{edit_step, sections_ui, windows};
use crate::session::Session;
use egui::RichText;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::new_page::NewPage;
use openecraft_core::structure::PAGE_ASPECTS;
use openecraft_i18n::{tr, tr_fmt};

pub struct NewPageForm {
    pub page: NewPage,
    /// The page the next one comes after (its id): the current one, then the one created last.
    pub after: Option<u64>,
    /// How many pages this window created.
    pub created: usize,
}

/// What the window was asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Create the page and keep the window for the next one.
    Apply,
    /// Create the page and close the window.
    Create,
    Close,
}

impl NewPageForm {
    pub fn like(prj: &Project, page: usize) -> NewPageForm {
        NewPageForm { page: NewPage::like(prj, page), after: prj.pages.get(page).map(|p| p.id), created: 0 }
    }

    /// Creates the page as one undo step, after the one before; the next is offered the next free name. Refused with the
    /// reason, the form stays as it is. Gives the row of the new page.
    pub fn create(&mut self, session: &mut Session) -> Result<usize, String> {
        let after = self.after;
        let page = &self.page;
        let i = edit_step(session, "add_page", |prj| {
            let at = after.and_then(|id| prj.pages.iter().position(|p| p.id == id)).map_or(prj.pages.len(), |i| i + 1);
            page.create(prj, at)
        })?;
        self.after = session.prj.pages.get(i).map(|p| p.id);
        self.page.name = None;
        self.created += 1;
        Ok(i)
    }
}

/// The fields and buttons of the window.
pub fn new_page(ui: &mut egui::Ui, form: &mut NewPageForm, session: &Session) -> Option<Action> {
    let prj = &session.prj;
    let new = &mut form.page;
    egui::Grid::new("new_page").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Page name / number"));
        let mut name = new.name.clone().unwrap_or_else(|| new.next_name(prj));
        ui.horizontal(|ui| {
            if ui.add(egui::TextEdit::singleline(&mut name).id_salt("new_page_name").desired_width(120.0)).changed() {
                new.name = Some(name);
            }
            if new.name.is_some() && ui.button(tr("Next free name")).clicked() {
                new.name = None;
            }
        });
        ui.end_row();
        if !prj.sections.is_empty() {
            if let Some(id) = sections_ui::section_row(ui, &sections_ui::section_choices(prj), new.section, true) {
                new.section = id;
                new.name = None;
            }
        }
        ui.label(tr("Description"));
        ui.add(egui::TextEdit::singleline(&mut new.description).desired_width(280.0));
        ui.end_row();
        ui.label(tr("Page type"));
        windows::page_kind_choice(ui, prj, &windows::report_list(session, ""), &mut new.kind, |ui, kind| {
            for l in prj.layout.buildings.iter().flat_map(|b| b.levels.iter().map(move |l| (l.id, format!("{} {}", b.name, l.name)))) {
                ui.selectable_value(kind, PageKind::InstallationPlan(l.0), tr_fmt!("Installation plan {}", l.1));
            }
        });
        ui.end_row();
        ui.label(tr("Title block"));
        windows::title_block_choice(ui, prj, &openecraft_core::forms::names(prj), &mut new.title_block);
        ui.end_row();
        ui.label(tr("Plot frame"));
        windows::frame_choice(ui, prj, &openecraft_core::frame::names(prj), &mut new.frame);
        ui.end_row();
        if new.kind.is_drawing() {
            ui.label(tr("Scale"));
            ui.add(egui::DragValue::new(&mut new.scale).range(0.001..=100_000.0).clamp_existing_to_range(false).speed(0.5).prefix("1 : "));
            ui.end_row();
        }
    });
    ui.separator();
    ui.label(RichText::new(tr("Structure (IEC 81346)")).strong());
    egui::Grid::new("new_page_structure").num_columns(3).show(ui, |ui| {
        let entries: Vec<_> = prj.structures.entries().cloned().collect();
        let current = new.structure.clone();
        windows::structure_fields(ui, &current, &mut new.structure, &prj.structures.page_aspects(), &entries);
        for kind in PAGE_ASPECTS {
            if prj.structures.page_aspect(kind.key).is_none() && !new.codes.contains_key(kind.key) {
                continue;
            }
            ui.label(format!("{}  {}", kind.title(), kind.prefix));
            let code = new.codes.entry(kind.key.to_string()).or_default();
            let size = [140.0, ui.spacing().interact_size.y];
            ui.add_sized(size, egui::TextEdit::singleline(code).hint_text(tr("e.g. EFS")));
            ui.end_row();
        }
    });
    let problem = form.page.checked(prj).err();
    if let Some(e) = &problem {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if form.created > 0 {
        ui.weak(if form.created == 1 { tr("1 page created").to_string() } else { tr_fmt!("{} pages created", form.created) });
    }
    ui.separator();
    let mut action = None;
    ui.horizontal(|ui| {
        let ready = problem.is_none();
        if ui.add_enabled(ready, egui::Button::new(tr("Create page"))).clicked() {
            action = Some(Action::Create);
        }
        if ui.add_enabled(ready, egui::Button::new(tr("Create and continue"))).on_hover_text(tr("Creates the page and keeps the window open for the next one")).clicked() {
            action = Some(Action::Apply);
        }
        if ui.button(tr("Clear fields")).on_hover_text(tr("Empties the fields; page type, name, section and scale stay")).clicked() {
            form.page.clear();
        }
        // What was created stays.
        if ui.button(if form.created > 0 { tr("Close") } else { tr("Cancel") }).clicked() {
            action = Some(Action::Close);
        }
    });
    action
}

#[cfg(test)]
mod tests;
