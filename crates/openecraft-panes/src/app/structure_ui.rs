//! Structure management window (IEC 81346): aspects of the pages, templates, the
//! letter codes of the device tags, the defined and used identifiers as a tree with
//! project-wide renaming, the codes of the page aspects (document kinds) in their
//! order, the page tree and the work areas.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::tr;
use openecraft_core::letter_codes::{self, LetterScheme};
use openecraft_core::page_tree::{self, Level};
use openecraft_core::structure::{self, Aspect, PageAspectKind, PageNumbers};
use egui::RichText;
use std::collections::BTreeSet;

pub struct StructureUi {
    pub open: bool,
    pub template: usize,
    pub filter: String,
    pub new_aspect: Aspect,
    pub new_id: String,
    pub new_description: String,
    /// Identifier being renamed and the new name.
    pub renaming: Option<(Aspect, String, String)>,
    /// Identifiers whose levels below are hidden.
    pub collapsed: BTreeSet<(Aspect, String)>,
    /// Code of a page aspect being renamed and the new name.
    pub renaming_code: Option<(&'static PageAspectKind, String, String)>,
    pub new_code: String,
    pub new_code_description: String,
    /// Letter-code class whose code is being typed and the text so far.
    pub letter_code: Option<(String, String)>,
    pub letter_filter: String,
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
            renaming_code: None,
            new_code: String::new(),
            new_code_description: String::new(),
            letter_code: None,
            letter_filter: String::new(),
        }
    }
}

pub enum Action {
    Template,
    LoadTemplate,
    SaveTemplate,
    DefineUsed,
    RemoveUnused,
    Rename(Aspect, String, String),
    /// Moves an identifier before another one of its level (None: to its end).
    Move(Aspect, String, Option<String>),
    /// Chooses the letter codes (none: the letters of the symbols); `true` renames the devices.
    Letters(Option<LetterScheme>, bool),
    /// Sets the code of a letter-code class (empty: none).
    LetterCode(String, String),
    RenameCode(&'static PageAspectKind, String, String),
    SortPages,
}

/// The code of every letter-code class in the project's scheme, editable: a changed code
/// makes the scheme the project's own.
pub fn letter_code_table(ui: &mut egui::Ui, st: &mut StructureUi, rows: &[letter_codes::CodeRow], action: &mut Option<Action>) {
    egui::CollapsingHeader::new(tr("Codes of the classes")).id_salt("letter_code_table").show(ui, |ui| {
        ui.weak(tr("A changed code makes the scheme the project's own; a project template passes it on. Devices keep their tags until they are renamed."));
        ui.add(egui::TextEdit::singleline(&mut st.letter_filter).hint_text(tr("Filter…")).desired_width(160.0));
        let f = st.letter_filter.to_lowercase();
        egui::ScrollArea::vertical().id_salt("letter_codes").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("letter_code_grid").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.strong(tr("Class"));
                ui.strong(tr("Letters of the symbols"));
                ui.strong(tr("Code"));
                ui.end_row();
                for r in rows.iter().filter(|r| f.is_empty() || r.title.to_lowercase().contains(&f) || r.class.contains(&f)) {
                    ui.label(&r.title).on_hover_text(&r.class);
                    ui.label(RichText::new(&r.symbols).monospace());
                    let typing = st.letter_code.as_ref().filter(|(c, _)| *c == r.class).map(|(_, t)| t.clone());
                    let mut text = typing.clone().unwrap_or_else(|| r.code.clone().unwrap_or_default());
                    let resp = ui.add(egui::TextEdit::singleline(&mut text).font(egui::TextStyle::Monospace).desired_width(110.0).hint_text(tr("none")));
                    let resp = resp.on_hover_text(tr("Letters A to Z, further accepted codes after | (QA|FC); empty: the letters of the symbols"));
                    if resp.changed() {
                        st.letter_code = Some((r.class.clone(), text.clone()));
                    }
                    if resp.lost_focus() && typing.is_some() {
                        st.letter_code = None;
                        *action = Some(Action::LetterCode(r.class.clone(), text));
                    }
                    ui.end_row();
                }
            });
        });
    });
}

/// The codes of a page aspect: defined ones in their order (the order of the pages),
/// then the undefined ones in use.
pub fn code_list(ui: &mut egui::Ui, st: &mut StructureUi, structures: &mut structure::Structures, kind: &'static PageAspectKind, codes: &[structure::CodeUsage], action: &mut Option<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} {}", kind.title(), kind.prefix)).strong());
        ui.label(tr("Classification"));
        let scheme = &mut structures.page_aspect_mut(kind.key).scheme;
        ui.add(egui::TextEdit::singleline(scheme).hint_text(tr("e.g. IEC 61355-1 (DCC)")).desired_width(160.0));
    });
    let rows: Vec<&structure::CodeUsage> = codes.iter().filter(|u| u.kind == kind).collect();
    let defined: Vec<String> = rows.iter().filter(|u| u.defined).map(|u| u.id.clone()).collect();
    let mut moved = None;
    egui::Grid::new(("structure_codes", kind.key)).num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.strong(tr("Code"));
        ui.strong(tr("Description"));
        ui.strong(tr("Pages"));
        ui.label("");
        ui.end_row();
        for r in rows {
            match &mut st.renaming_code {
                Some((k, old, new)) if *k == kind && *old == r.id => {
                    ui.horizontal(|ui| {
                        ui.label(kind.prefix);
                        ui.add(egui::TextEdit::singleline(new).desired_width(70.0));
                    });
                }
                _ => {
                    ui.label(RichText::new(kind.format(&r.id)).monospace().strong());
                }
            }
            match structures.page_aspect_mut(kind.key).entries.iter_mut().find(|c| c.id == r.id) {
                Some(c) => {
                    ui.add(egui::TextEdit::singleline(&mut c.description).min_size(egui::vec2(220.0, 0.0)));
                }
                None => {
                    ui.colored_label(crate::style::lock(), tr("not defined"));
                }
            }
            ui.label(r.pages.to_string());
            ui.horizontal(|ui| {
                if st.renaming_code.as_ref().is_some_and(|(k, old, _)| *k == kind && *old == r.id) {
                    if ui.button(tr("Rename")).on_hover_text(tr("Renames the code on all pages")).clicked() {
                        if let Some((k, old, new)) = st.renaming_code.take() {
                            *action = Some(Action::RenameCode(k, old, new));
                        }
                    }
                    if icons::button(ui, Icon::Close, tr("Cancel")).clicked() {
                        st.renaming_code = None;
                    }
                    return;
                }
                if icons::button(ui, Icon::Markup, tr("Rename in the whole project")).clicked() {
                    st.renaming_code = Some((kind, r.id.clone(), r.id.clone()));
                }
                if !r.defined {
                    if icons::button(ui, Icon::Plus, tr("Define")).clicked() {
                        structures.define_code(kind.key, &r.id, "", None);
                    }
                    return;
                }
                let at = defined.iter().position(|d| *d == r.id).unwrap_or(0);
                if ui.add_enabled_ui(at > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Earlier in the order of the pages"))).inner.clicked() {
                    moved = Some((r.id.clone(), Some(defined[at - 1].clone())));
                }
                if ui.add_enabled_ui(at + 1 < defined.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Later in the order of the pages"))).inner.clicked() {
                    moved = Some((r.id.clone(), defined.get(at + 2).cloned()));
                }
                if icons::button(ui, Icon::Delete, tr("Remove the definition (pages and devices keep the identifier)")).clicked() {
                    structures.remove_code(kind.key, &r.id);
                }
            });
            ui.end_row();
        }
    });
    if let Some((id, before)) = moved {
        structures.move_code(kind.key, &id, before.as_deref());
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.new_code).hint_text(tr("Code")).desired_width(70.0));
        ui.add(egui::TextEdit::singleline(&mut st.new_code_description).hint_text(tr("Description")).desired_width(200.0));
        let checked = structure::check_code(kind, &st.new_code);
        let id = checked.clone().unwrap_or_default();
        let free = !id.is_empty() && structures.code(kind.key, &id).is_none();
        if let Err(e) = &checked {
            ui.colored_label(crate::style::error(), e);
        }
        if ui.add_enabled_ui(free, |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.clicked() {
            structures.define_code(kind.key, &id, &st.new_code_description, None);
            st.new_code.clear();
            st.new_code_description.clear();
        }
    });
}

/// The levels of the page tree, what page numbers count in and the sorting.
pub fn page_tree_settings(ui: &mut egui::Ui, structures: &mut structure::Structures, action: &mut Option<Action>) {
    ui.label(RichText::new(tr("Page tree")).strong());
    ui.weak(tr("The levels of the pages grouped by structure: navigator, PDF bookmarks, table of contents and sorting. Without levels the pages are grouped by their whole designation."));
    let mut levels = page_tree::levels(structures);
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let n = levels.len();
        let mut swap = None;
        let mut remove = None;
        for (i, l) in levels.iter().enumerate() {
            ui.group(|ui| {
                ui.label(format!("{} {}", l.prefix(), l.title()));
                if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::Previous, tr("One level up"))).inner.clicked() {
                    swap = Some(i - 1);
                }
                if ui.add_enabled_ui(i + 1 < n, |ui| icons::button(ui, Icon::Next, tr("One level down"))).inner.clicked() {
                    swap = Some(i);
                }
                if icons::button(ui, Icon::Close, tr("Remove the level")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = swap {
            levels.swap(i, i + 1);
            changed = true;
        }
        if let Some(i) = remove {
            levels.remove(i);
            changed = true;
        }
        let free: Vec<Level> = Level::all().into_iter().filter(|l| !levels.contains(l)).collect();
        ui.add_enabled_ui(!free.is_empty(), |ui| {
            let r = icons::text_button(ui, Icon::Plus, tr("Add a level"));
            egui::Popup::menu(&r).show(|ui| {
                for l in free {
                    if ui.button(format!("{} {}", l.prefix(), l.title())).clicked() {
                        levels.push(l);
                        changed = true;
                        ui.close();
                    }
                }
            });
        });
    });
    if changed {
        structures.page_tree = levels.into_iter().map(|l| l.key().to_string()).collect();
    }
    ui.horizontal(|ui| {
        ui.label(tr("Page numbers count"));
        ui.radio_value(&mut structures.page_numbers, PageNumbers::PerSection, tr("per section"));
        ui.radio_value(&mut structures.page_numbers, PageNumbers::PerDesignation, tr("per designation (&EFS/1 and &EMA/1)"));
        if icons::text_button(ui, Icon::Structure, tr("Sort pages by designation")).clicked() {
            *action = Some(Action::SortPages);
        }
    });
}
