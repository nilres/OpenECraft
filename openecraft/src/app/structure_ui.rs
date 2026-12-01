//! Structure management window (IEC 81346): aspects of the pages, templates, the
//! letter codes of the device tags, the document kinds of the pages, the defined and
//! used identifiers as a tree with project-wide renaming, and the work areas.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::io::Purpose;
use openecraft_core::letter_codes::{self, LetterScheme};
use openecraft_core::structure::{self, Aspect, Dt, WorkArea, TEMPLATES};
use egui::RichText;
use std::collections::BTreeSet;

pub struct StructureUi {
    pub open: bool,
    template: usize,
    filter: String,
    new_aspect: Aspect,
    new_id: String,
    new_description: String,
    /// Identifier being renamed and the new name.
    renaming: Option<(Aspect, String, String)>,
    /// Identifiers whose levels below are hidden.
    collapsed: BTreeSet<(Aspect, String)>,
}

impl Default for StructureUi {
    fn default() -> Self {
        StructureUi {
            open: false,
            template: 0,
            filter: String::new(),
            new_aspect: Aspect::Function,
            new_id: String::new(),
            new_description: String::new(),
            renaming: None,
            collapsed: BTreeSet::new(),
        }
    }
}

enum Action {
    Template,
    LoadTemplate,
    SaveTemplate,
    DefineUsed,
    RemoveUnused,
    Rename(Aspect, String, String),
    /// Chooses the letter codes (none: the letters of the symbols); `true` renames the devices.
    Letters(Option<LetterScheme>, bool),
    DocumentKinds(bool),
}

impl App {
    #[allow(clippy::too_many_lines)]
    pub(super) fn structure_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let mut action = None;
        let rows = structure::overview(&self.session.prj);
        let schemes: Vec<LetterScheme> = self.plugins.letter_schemes().cloned().collect();
        // From the analysis, which the check keeps up to date (not recomputed every frame).
        let not_fitting = self.session.analysis.issues.iter().filter(|i| i.check == "letter_codes").count();
        let st = &mut self.structure_ui;
        let structures = &mut self.session.prj.structures;
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Template"));
                egui::ComboBox::from_id_salt("structure_template").selected_text(tr(TEMPLATES[st.template].name)).show_ui(ui, |ui| {
                    for (i, t) in TEMPLATES.iter().enumerate() {
                        ui.selectable_value(&mut st.template, i, tr(t.name));
                    }
                });
                if ui.button(tr("Apply template")).on_hover_text(tr("Sets the aspects of the pages and adds the template's identifiers")).clicked() {
                    action = Some(Action::Template);
                }
                ui.separator();
                if ui.button(tr("Load template…")).clicked() {
                    action = Some(Action::LoadTemplate);
                }
                if ui.button(tr("Save as template…")).on_hover_text(tr("Aspects, identifiers and work areas as a file for other projects")).clicked() {
                    action = Some(Action::SaveTemplate);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Aspects of the pages"));
                let mut aspects = structures.page_aspects();
                let mut changed = false;
                for a in Aspect::ALL {
                    let mut on = aspects.contains(&a);
                    if ui.checkbox(&mut on, format!("{} {}", a.title(), a.prefix())).changed() {
                        changed = true;
                        if on {
                            aspects.push(a);
                        } else {
                            aspects.retain(|x| *x != a);
                        }
                    }
                }
                if changed {
                    aspects.sort();
                    structures.aspects = aspects;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Letter codes"));
                let current = structures.letters.as_ref().map(letter_codes::resolve);
                let shown = current.as_ref().map_or_else(|| tr("Letters of the symbols (not checked)").to_string(), letter_codes::title);
                egui::ComboBox::from_id_salt("letter_scheme").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), tr("Letters of the symbols (not checked)")).clicked() && current.is_some() {
                        action = Some(Action::Letters(None, false));
                    }
                    for s in &schemes {
                        let on = current.as_ref().is_some_and(|c| c.name == s.name);
                        if ui.selectable_label(on, letter_codes::title(s)).on_hover_text(letter_codes::description(s)).clicked() && !on {
                            action = Some(Action::Letters(Some(s.clone()), false));
                        }
                    }
                })
                .response
                .on_hover_text(tr("New devices get the letters of the scheme; the check compares the tags with it"));
                if let Some(c) = &current {
                    if not_fitting > 0 {
                        ui.colored_label(crate::style::lock(), tr_fmt!("{} devices do not fit", not_fitting));
                        if icons::text_button(ui, Icon::Renumber, tr("Rename devices")).on_hover_text(tr("Gives the devices whose letters do not fit the code of their class (all their functions); a tag that is taken gets the next number")).clicked() {
                            action = Some(Action::Letters(Some(c.clone()), true));
                        }
                    } else {
                        ui.weak(tr("All devices fit"));
                    }
                }
            });
            let mut kinds = structures.document_kinds;
            if ui.checkbox(&mut kinds, tr("Document kinds of the pages (IEC 61355)")).on_hover_text(tr("Every page gets the document kind of its kind in its full name: =A1+CAB1&EFS/3 for a circuit diagram")).changed() {
                action = Some(Action::DocumentKinds(kinds));
            }
            ui.separator();

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Identifiers")).strong());
                ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter…")).desired_width(120.0));
                if ui.button(tr("Define all used")).on_hover_text(tr("Adds the identifiers used on pages and in device tags")).clicked() {
                    action = Some(Action::DefineUsed);
                }
                if ui.button(tr("Remove unused")).on_hover_text(tr("Removes the definitions no page or device uses")).clicked() {
                    action = Some(Action::RemoveUnused);
                }
            });
            let f = st.filter.to_lowercase();
            egui::ScrollArea::vertical().id_salt("structure_ids").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("structure_grid").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    ui.strong(tr("Identifier"));
                    ui.strong(tr("Description"));
                    ui.strong(tr("Pages"));
                    ui.strong(tr("Devices"));
                    ui.label("");
                    ui.end_row();
                    // The identifiers as a tree of their levels (A1 › .P2); a filter lists the matches flat.
                    let tree = structure::tree_rows(&rows);
                    let mut hidden: Option<(Aspect, usize)> = None;
                    for (i, (depth, aspect, id, own)) in tree.iter().enumerate() {
                        let (aspect, depth) = (*aspect, *depth);
                        let r = own.map(|k| &rows[k]);
                        let ident = aspect.format(id);
                        if !f.is_empty() {
                            let desc = r.map_or("", |r| r.description.as_str());
                            if !ident.to_lowercase().contains(&f) && !desc.to_lowercase().contains(&f) {
                                continue;
                            }
                        } else {
                            if let Some((a, d)) = hidden {
                                if a == aspect && depth > d {
                                    continue;
                                }
                                hidden = None;
                            }
                            if st.collapsed.contains(&(aspect, id.clone())) {
                                hidden = Some((aspect, depth));
                            }
                        }
                        let children = f.is_empty() && tree.get(i + 1).is_some_and(|n| n.1 == aspect && n.0 > depth);
                        let depth = if f.is_empty() { depth } else { 0 };
                        match &mut st.renaming {
                            Some((a, old, new)) if *a == aspect && old == id => {
                                ui.horizontal(|ui| {
                                    ui.label(aspect.prefix());
                                    ui.add(egui::TextEdit::singleline(new).desired_width(90.0));
                                });
                            }
                            _ => {
                                ui.horizontal(|ui| {
                                    ui.add_space(depth as f32 * 14.0);
                                    let key = (aspect, id.clone());
                                    let closed = st.collapsed.contains(&key);
                                    if children {
                                        let (icon, tip) = if closed { (Icon::ChevronRight, tr("Show the levels below")) } else { (Icon::ChevronDown, tr("Hide the levels below")) };
                                        if icons::button(ui, icon, tip).clicked() {
                                            if closed {
                                                st.collapsed.remove(&key);
                                            } else {
                                                st.collapsed.insert(key);
                                            }
                                        }
                                    } else if f.is_empty() {
                                        // In line with the identifiers that have a chevron.
                                        ui.add_space(ui.spacing().interact_size.y + ui.spacing().item_spacing.x);
                                    }
                                    let levels = structure::levels(aspect, id);
                                    let text = match levels.iter().rev().nth(1).filter(|_| depth > 0) {
                                        Some(above) => id[above.len()..].to_string(),
                                        None => ident.clone(),
                                    };
                                    ui.label(RichText::new(text).monospace().strong()).on_hover_text(format!("{ident}  {}", aspect.title()));
                                });
                            }
                        }
                        match structures.entries.iter_mut().find(|e| e.aspect == aspect && e.id == *id) {
                            Some(e) => {
                                ui.add(egui::TextEdit::singleline(&mut e.description).min_size(egui::vec2(220.0, 0.0)));
                            }
                            None => {
                                ui.colored_label(crate::style::lock(), tr("not defined"));
                            }
                        }
                        ui.label(r.map(|r| r.pages.to_string()).unwrap_or_default());
                        ui.label(r.map(|r| r.devices.to_string()).unwrap_or_default());
                        ui.horizontal(|ui| {
                            let renaming = st.renaming.as_ref().is_some_and(|(a, old, _)| *a == aspect && old == id);
                            if renaming {
                                if ui.button(tr("Rename")).on_hover_text(tr("Renames the identifier and the levels below it on all pages and in all device tags")).clicked() {
                                    if let Some((a, old, new)) = st.renaming.take() {
                                        action = Some(Action::Rename(a, old, new));
                                    }
                                }
                                if icons::button(ui, Icon::Close, tr("Cancel")).clicked() {
                                    st.renaming = None;
                                }
                            } else {
                                if icons::button(ui, Icon::Markup, tr("Rename in the whole project")).clicked() {
                                    st.renaming = Some((aspect, id.clone(), id.clone()));
                                }
                                if structures.entry(aspect, id).is_none() {
                                    if icons::button(ui, Icon::Plus, tr("Define")).clicked() {
                                        structures.define(aspect, id, "");
                                    }
                                } else if icons::button(ui, Icon::Delete, tr("Remove the definition (pages and devices keep the identifier)")).clicked() {
                                    structures.remove(aspect, id);
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("structure_new_aspect").selected_text(st.new_aspect.title()).show_ui(ui, |ui| {
                    for a in Aspect::ALL {
                        ui.selectable_value(&mut st.new_aspect, a, format!("{} {}", a.prefix(), a.title()));
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut st.new_id).hint_text(tr("Identifier")).desired_width(90.0));
                ui.add(egui::TextEdit::singleline(&mut st.new_description).hint_text(tr("Description")).desired_width(200.0));
                let checked = structure::check_identifier(st.new_aspect, &st.new_id);
                let id = checked.clone().unwrap_or_default();
                let free = !id.is_empty() && structures.entry(st.new_aspect, &id).is_none();
                if let Err(e) = &checked {
                    ui.colored_label(crate::style::error(), e);
                }
                if ui.add_enabled_ui(free, |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.clicked() {
                    structures.define(st.new_aspect, &id, &st.new_description);
                    st.new_id.clear();
                    st.new_description.clear();
                }
            });
            if !structures.entries.is_empty() {
                ui.weak(tr("Identifiers in use that are not defined are reported by the check."));
            }
            ui.separator();

            ui.label(RichText::new(tr("Work areas")).strong());
            ui.weak(tr("A work area limits the pages and devices in the navigator to a part of the project. Filters: empty = any, * = any characters; A1 also covers A1.2."));
            let mut delete = None;
            egui::Grid::new("work_areas").num_columns(Aspect::ALL.len() + 2).striped(true).show(ui, |ui| {
                ui.strong(tr("Name"));
                for a in Aspect::ALL {
                    ui.strong(format!("{} {}", a.title(), a.prefix()));
                }
                ui.label("");
                ui.end_row();
                for (i, w) in structures.work_areas.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(120.0));
                    for a in Aspect::ALL {
                        ui.add(egui::TextEdit::singleline(w.filter.get_mut(a)).desired_width(80.0));
                    }
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        delete = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = delete {
                structures.work_areas.remove(i);
            }
            if icons::text_button(ui, Icon::Plus, tr("Work area")).clicked() {
                let n = (1..).map(|n| tr_fmt!("Work area {}", n)).find(|n| structures.work_area(n).is_none()).unwrap_or_default();
                structures.work_areas.push(WorkArea { name: n, filter: Dt::default() });
            }
        });
        match action {
            Some(Action::Template) => {
                let n = structure::apply_template(&mut self.session.prj.structures, &TEMPLATES[self.structure_ui.template]);
                self.notify(ctx, tr_fmt!("{} structure identifiers added", n));
            }
            Some(Action::LoadTemplate) => self.io.open(ctx, Purpose::StructureTemplate),
            Some(Action::SaveTemplate) => {
                let json = self.session.prj.structures.to_json();
                self.export(ctx, "structure.json".into(), (tr("OpenECraft structure template"), "json"), json);
            }
            Some(Action::DefineUsed) => {
                let n = structure::define_used(&mut self.session.prj);
                self.notify(ctx, tr_fmt!("{} structure identifiers added", n));
            }
            Some(Action::RemoveUnused) => {
                let n = structure::remove_unused(&mut self.session.prj);
                self.notify(ctx, tr_fmt!("{} unused structure identifiers removed", n));
            }
            Some(Action::Rename(a, old, new)) => match structure::rename(&mut self.session.prj, a, &old, &new) {
                Ok(n) => self.notify(ctx, tr_fmt!("{} renamed: {} pages and devices", a.format(&old), n)),
                Err(e) => self.notify_error(ctx, e),
            },
            Some(Action::Letters(None, _)) => self.session.prj.structures.letters = None,
            Some(Action::Letters(Some(s), false)) => self.session.prj.structures.letters = Some(letter_codes::stored(&s)),
            Some(Action::Letters(Some(s), true)) => match letter_codes::convert(&mut self.session.prj, &s) {
                Ok(renamed) => self.notify(ctx, tr_fmt!("{} devices renamed", renamed.len())),
                Err(e) => self.notify_error(ctx, e),
            },
            Some(Action::DocumentKinds(on)) => {
                structure::set_document_kinds(&mut self.session.prj, on);
            }
            None => {}
        }
    }
}
