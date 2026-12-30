//! The dialog that adapts pages while they are pasted (roadmap F02.4): structure, names,
//! descriptions and device tags of the copies beside those of the source.

use egui::{Color32, RichText};
use openecraft_core::model::Project;
use openecraft_core::numbering::{self, PageNumbering};
use openecraft_core::structure::{self, Aspect, Dt, PAGE_ASPECTS};
use openecraft_core::transfer::{self, Adapt, Folders, PageAdapt, Preview};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What the dialog changes of one page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub structure: Dt,
    pub codes: BTreeMap<String, String>,
    /// Empty: the name the copy gets by itself.
    pub name: String,
    pub description: String,
}

/// The open dialog: the pages to paste as they were copied and the changes so far.
pub struct AdaptPages {
    pub source: Project,
    pub chosen: Vec<usize>,
    /// Folders of the source and the target for the links of reference drawings; none within a project.
    pub folders: Option<(Option<PathBuf>, Option<PathBuf>)>,
    pub rows: Vec<Row>,
    /// Tags given by hand: source tag and tag of the copy.
    pub tags: BTreeMap<String, String>,
    pub overwrite: bool,
    pub automatic_names: bool,
    /// How the copies are numbered; none while its fields are closed.
    pub numbering: Option<PageNumbering>,
    start: Vec<Row>,
    /// Aspects shown: those of the target and those a page of the source has.
    aspects: Vec<Aspect>,
    preview: Option<(u64, usize, Adapt, Result<Preview, String>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Insert,
    Cancel,
}

impl AdaptPages {
    pub fn new(source: Project, chosen: Vec<usize>, folders: Option<(Option<PathBuf>, Option<PathBuf>)>, target: &Project) -> AdaptPages {
        let fitting = Adapt::fitting(&source, &chosen, target);
        let rows: Vec<Row> = chosen.iter().zip(&fitting.pages).map(|(&i, fit)| {
            let page = &source.pages[i];
            let structure = fit.structure.clone().unwrap_or_else(|| Dt::of_page(page));
            Row { structure, codes: fit.designation.clone().unwrap_or_else(|| page.designation.clone()), name: String::new(), description: page.description.clone() }
        }).collect();
        let used = target.structures.page_aspects();
        let aspects = Aspect::ALL.into_iter().filter(|a| used.contains(a) || rows.iter().any(|r| !r.structure.get(*a).is_empty())).collect();
        AdaptPages { source, chosen, folders, start: rows.clone(), rows, tags: BTreeMap::new(), overwrite: false, automatic_names: false, numbering: None, aspects, preview: None }
    }

    /// The structures of the source again, also the aspects the target does not use.
    pub fn reset(&mut self) {
        self.rows = self.start.clone();
        for (row, &i) in self.rows.iter_mut().zip(&self.chosen) {
            row.structure = Dt::of_page(&self.source.pages[i]);
            row.codes = self.source.pages[i].designation.clone();
        }
        self.aspects = Aspect::ALL.into_iter().filter(|a| self.aspects.contains(a) || self.rows.iter().any(|r| !r.structure.get(*a).is_empty())).collect();
        self.tags.clear();
        (self.overwrite, self.automatic_names) = (false, false);
    }

    /// The settings of a numbering that goes on after the pages of the target, or none again.
    pub fn toggle_numbering(&mut self, target: &Project, at: usize) {
        self.numbering = match self.numbering {
            Some(_) => None,
            None => Some(PageNumbering { start: self.adapt().next_number(&self.source, &self.chosen, target, at), ..Default::default() }),
        };
    }

    /// Writes the names the numbering gives into the rows, where they can be changed.
    pub fn number(&mut self, target: &Project, at: usize) {
        let Some(opts) = &self.numbering else { return };
        let names = numbering::page_names(&self.adapt().copies_alone(&self.source, &self.chosen, target, at), opts);
        self.rows.iter_mut().zip(names).for_each(|(row, name)| row.name = name);
    }

    /// The changes against the source.
    pub fn adapt(&self) -> Adapt {
        let page = |(row, &i): (&Row, &usize)| {
            let page = &self.source.pages[i];
            let name = row.name.trim();
            PageAdapt {
                structure: (row.structure != Dt::of_page(page)).then(|| row.structure.clone()),
                designation: (row.codes != page.designation).then(|| row.codes.clone()),
                name: (!name.is_empty()).then(|| name.to_string()),
                description: (row.description != page.description).then(|| row.description.clone()),
            }
        };
        let tags = self.tags.iter().filter(|(_, new)| !new.trim().is_empty()).map(|(old, new)| (old.clone(), new.trim().to_string())).collect();
        Adapt { pages: self.rows.iter().zip(&self.chosen).map(page).collect(), tags, overwrite: self.overwrite, automatic_names: self.automatic_names }
    }

    /// The folders as [`transfer::copy_pages_adapted`] takes them.
    pub fn transfer_folders(&self) -> Option<Folders<'_>> {
        self.folders.as_ref().map(|(from, to)| Folders { from: from.as_deref(), to: to.as_deref() })
    }

    /// What the changes would give in `target` at page `at`; made again when they or the project
    /// (`rev`) changed.
    pub fn preview(&mut self, target: &Project, rev: u64, at: usize) -> &Result<Preview, String> {
        let adapt = self.adapt();
        let known = self.preview.as_ref().is_some_and(|(r, a, of, _)| (*r, *a) == (rev, at) && *of == adapt);
        if !known {
            let made = transfer::preview(&self.source, &self.chosen, target, at, self.transfer_folders(), &adapt);
            self.preview = Some((rev, at, adapt, made));
        }
        &self.preview.as_ref().expect("made above").3
    }
}

/// The content of the dialog; `at` is the place of the copies in `target`.
pub fn adapt_pages(ui: &mut egui::Ui, state: &mut AdaptPages, target: &Project, rev: u64, at: usize) -> Option<Action> {
    let preview = state.preview(target, rev, at).clone();
    let shown = preview.as_ref().ok();
    ui.label(RichText::new(tr("The devices of a page move along with its structure. An empty name takes the free name shown.")).weak());
    ui.add_space(4.0);
    let aspects = state.aspects.clone();
    egui::ScrollArea::both().id_salt("adapt_pages").max_height(260.0).show(ui, |ui| {
        egui::Grid::new("adapt_pages").striped(true).show(ui, |ui| {
            ui.strong(tr("Source"));
            for a in &aspects {
                ui.strong(a.prefix()).on_hover_text(a.title());
            }
            for k in PAGE_ASPECTS {
                ui.strong(k.prefix).on_hover_text(k.title());
            }
            ui.strong(tr("Page name"));
            ui.strong(tr("Description"));
            ui.strong(tr("Inserted as"));
            ui.end_row();
            if state.rows.len() > 1 {
                ui.label(tr("All pages"));
                for a in &aspects {
                    let same = state.rows.iter().all(|r| r.structure.get(*a) == state.rows[0].structure.get(*a));
                    let mut text = if same { state.rows[0].structure.get(*a).to_string() } else { String::new() };
                    if cell(ui, &mut text, 90.0, if same { "" } else { tr("different") }) {
                        state.rows.iter_mut().for_each(|r| *r.structure.get_mut(*a) = text.clone());
                    }
                }
                for k in PAGE_ASPECTS {
                    let code = |r: &Row| r.codes.get(k.key).cloned().unwrap_or_default();
                    let same = state.rows.iter().all(|r| code(r) == code(&state.rows[0]));
                    let mut text = if same { code(&state.rows[0]) } else { String::new() };
                    if cell(ui, &mut text, 60.0, if same { "" } else { tr("different") }) {
                        state.rows.iter_mut().for_each(|r| set_code(r, k.key, &text));
                    }
                }
                ui.end_row();
            }
            for (n, row) in state.rows.iter_mut().enumerate() {
                let page = &state.source.pages[state.chosen[n]];
                ui.monospace(structure::page_full_name(page));
                for a in &aspects {
                    cell(ui, row.structure.get_mut(*a), 90.0, "");
                }
                for k in PAGE_ASPECTS {
                    let mut code = row.codes.get(k.key).cloned().unwrap_or_default();
                    if cell(ui, &mut code, 60.0, "") {
                        set_code(row, k.key, &code);
                    }
                }
                let made = shown.and_then(|p| p.pages.get(n));
                cell(ui, &mut row.name, 60.0, made.map_or("", |p| p.name.as_str()));
                cell(ui, &mut row.description, 180.0, "");
                if let Some(p) = made {
                    ui.monospace(&p.to);
                    if p.replaces {
                        ui.colored_label(ui.visuals().warn_fg_color, tr("replaces the page"));
                    }
                }
                ui.end_row();
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut state.automatic_names, tr("Automatic page names")).on_hover_text(tr("The copies get the next number after the highest one of their structure or section"));
        ui.checkbox(&mut state.overwrite, tr("Replace pages of the same name")).on_hover_text(tr("A copy replaces the page of the same name in its place; the devices drawn on that page keep their tags"));
    });
    number_copies(ui, state, target, at);
    if let Some(preview) = shown.filter(|p| !p.tags.is_empty()) {
        let changed = preview.tags.iter().filter(|(a, b)| a != b).count();
        egui::CollapsingHeader::new(tr_fmt!("Device tags ({} of {} change)", changed, preview.tags.len())).id_salt("adapt_tags").show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("adapt_tags").max_height(200.0).show(ui, |ui| {
                egui::Grid::new("adapt_tags").striped(true).num_columns(2).show(ui, |ui| {
                    for (old, new) in &preview.tags {
                        ui.monospace(old);
                        let mut text = state.tags.get(old).cloned().unwrap_or_default();
                        if cell(ui, &mut text, 220.0, new) {
                            if text.is_empty() { state.tags.remove(old); } else { state.tags.insert(old.clone(), text); }
                        }
                        ui.end_row();
                    }
                });
            });
        });
    } else if !state.tags.is_empty() && ui.small_button(tr("Drop the device tags given by hand")).clicked() {
        state.tags.clear();
    }
    if let Err(e) = &preview {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    let mut action = None;
    ui.horizontal(|ui| {
        let n = state.rows.len();
        let title = if n == 1 { tr("Insert 1 page").to_string() } else { tr_fmt!("Insert {} pages", n) };
        if ui.add_enabled(preview.is_ok(), egui::Button::new(title)).clicked() {
            action = Some(Action::Insert);
        }
        if ui.button(tr("Structure of the source")).on_hover_text(tr("Structures, names, descriptions and tags as in the source again")).clicked() {
            state.reset();
        }
        if ui.button(tr("Cancel")).clicked() {
            action = Some(Action::Cancel);
        }
    });
    action
}

/// The numbering of the copies: its settings, and the button that takes its names into the table.
fn number_copies(ui: &mut egui::Ui, state: &mut AdaptPages, target: &Project, at: usize) {
    if ui.add(egui::Button::new(tr("Number the copies…")).selected(state.numbering.is_some())).clicked() {
        state.toggle_numbering(target, at);
    }
    let Some(opts) = &mut state.numbering else { return };
    let mut take = false;
    ui.indent("adapt_numbering", |ui| {
        super::numbering_ui::count_fields(ui, opts);
        ui.checkbox(&mut opts.per_structure, tr("Start again when the page structure changes"));
        take = ui.button(tr("Fill in the page names")).on_hover_text(tr("Writes the names of the numbering into the table, where each can still be changed")).clicked();
    });
    if take {
        state.number(target, at);
    }
}

/// A text of the table; true when it was changed.
fn cell(ui: &mut egui::Ui, text: &mut String, width: f32, hint: &str) -> bool {
    ui.add(egui::TextEdit::singleline(text).desired_width(width).min_size(egui::vec2(width, 0.0)).hint_text(RichText::new(hint).color(Color32::GRAY))).changed()
}

fn set_code(row: &mut Row, key: &str, code: &str) {
    match code.is_empty() {
        true => row.codes.remove(key),
        false => row.codes.insert(key.into(), code.into()),
    };
}

#[cfg(test)]
mod tests;
