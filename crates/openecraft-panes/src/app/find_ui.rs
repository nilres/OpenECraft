//! Project-wide find and replace window (Edit › Find, Ctrl+F).

use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::row_menu::{self, Offered};
use crate::session::Session;
use super::edit_copy;
use crate::dock::{LeftTab, Pane, ToolPane};
use openecraft_core::search::{self, Hit, Kind, Mode, Query};
use egui::RichText;
use openecraft_ui::icons::{self, Icon};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Where the saved searches are kept among the settings of the user.
pub const STORAGE_KEY: &str = "saved_searches";

/// A search kept under a name, for every project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSearch {
    pub name: String,
    pub query: Query,
    /// Only the page shown when it is run.
    pub this_page: bool,
}

#[derive(Default)]
pub struct FindUi {
    pub open: bool,
    pub query: Query,
    pub with: String,
    pub hits: Vec<Hit>,
    /// Revision of the history the hits were found in.
    pub rev: u64,
    pub searched: bool,
    /// The hits chosen for the replacement ([`Hit::key`]).
    pub chosen: BTreeSet<String>,
    /// The hit shown last, for the next and the previous one.
    pub at: Option<usize>,
    /// The hit was changed by a command: the list scrolls to it.
    pub scroll: bool,
    /// Only the page shown when the search starts.
    pub this_page: bool,
    pub saved: Vec<SavedSearch>,
    /// The name being typed for the search to save.
    pub name: String,
}

impl FindUi {
    pub fn new(saved: Vec<SavedSearch>) -> FindUi {
        FindUi { saved, ..Default::default() }
    }

    /// Keeps the search as it is set now under `name`; one of that name is replaced.
    pub fn save(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let new = SavedSearch { name: name.into(), query: Query { pages: Vec::new(), ..self.query.clone() }, this_page: self.this_page };
        match self.saved.iter_mut().find(|s| s.name == name) {
            Some(s) => *s = new,
            None => self.saved.push(new),
        }
        self.saved.sort_by(|a, b| openecraft_core::model::natural_cmp(&a.name, &b.name));
    }

    /// Sets the search as it was saved; the results of the one before go.
    pub fn load(&mut self, at: usize) {
        if let Some(s) = self.saved.get(at).cloned() {
            (self.query, self.this_page) = (s.query, s.this_page);
            self.clear_results();
        }
    }
    pub fn clear_results(&mut self) {
        self.hits.clear();
        self.rev = 0;
        self.searched = false;
        self.chosen.clear();
        self.at = None;
    }

    /// The place of the next (or the previous) hit that is on a page of the `pages` of the project, round
    /// after the last one; none without such a hit.
    pub fn step(&mut self, forward: bool, pages: usize) -> Option<(usize, u64)> {
        let n = self.hits.len();
        let from = self.at.filter(|at| *at < n).unwrap_or(if forward { n.wrapping_sub(1) } else { 0 });
        let found = (1..=n).map(|k| if forward { (from + k) % n } else { (from + n - k) % n }).find(|&i| self.hits[i].page.is_some_and(|p| p < pages))?;
        self.at = Some(found);
        self.scroll = true;
        self.hits[found].page.map(|p| (p, self.hits[found].item))
    }
}

pub fn kind_title(k: Kind) -> &'static str {
    match k {
        Kind::Page => tr("Pages"),
        Kind::Device => tr("Devices"),
        Kind::FunctionText => tr("Function texts"),
        Kind::Text => tr("Texts"),
        Kind::WireNumber => tr("Wire numbers"),
        Kind::Terminal => tr("Terminals and pins"),
        Kind::Cable => tr("Cables"),
        Kind::Part => tr("Parts"),
        Kind::Description => tr("Descriptions"),
        Kind::Property => tr("Properties"),
        Kind::Potential => tr("Potentials"),
        Kind::Macro => tr("Macros"),
    }
}

fn mode_title(m: Mode) -> (&'static str, &'static str) {
    match m {
        Mode::Text => (tr("Text"), tr("The text as it is written")),
        Mode::Wildcard => (tr("Wildcards"), tr("* stands for any characters but blanks, ? for one: M1* finds -M1 and -M12, not -KM1")),
        Mode::Regex => (tr("Regular expression"), tr("In the replacement $1 is the first group of the match")),
    }
}

/// The pane that shows a hit without a page: parts in the parts management, cables
/// in the cables, devices and descriptions in the device navigator.
pub fn pane_of(kind: Kind) -> Option<Pane> {
    match kind {
        Kind::Part => Some(Pane::Tool(ToolPane::Parts)),
        Kind::Cable => Some(Pane::Tool(ToolPane::Cables)),
        Kind::Device | Kind::Description => Some(Pane::Navigator(LeftTab::Devices)),
        _ => None,
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct FindOut {
    /// Message about a replacement.
    pub notice: Option<String>,
    /// Select the item (page, id).
    pub jump: Option<(usize, u64)>,
    /// Show the pane of a hit without a page.
    pub show: Option<Pane>,
}

/// A click of the pane that writes: one undo step.
pub enum Step {
    /// Replaces the text of the query by the second text in the project.
    ReplaceAll(Query, String),
    /// The same only in these hits.
    ReplaceChosen(Query, String, BTreeSet<String>),
}

/// Runs the click `step` as one undo step (an edit still open is committed first); gives how many texts changed. A
/// replacement that finds nothing writes nothing.
pub fn find_step(session: &mut Session, step: Step) -> Result<usize, String> {
    match step {
        Step::ReplaceAll(query, with) => {
            let mut n = 0;
            edit_copy(session, "replace_all", |prj| {
                n = search::replace(prj, &query, &with)?;
                Ok(())
            })?;
            Ok(n)
        }
        Step::ReplaceChosen(query, with, chosen) => {
            let mut n = 0;
            edit_copy(session, "replace_all", |prj| {
                n = search::replace_chosen(prj, &query, &with, &chosen)?;
                Ok(())
            })?;
            Ok(n)
        }
    }
}

/// The menu of the saved searches; whether one was chosen, to be run at once.
fn saved_menu(st: &mut FindUi, ui: &mut egui::Ui) -> bool {
    let (mut load, mut delete) = (None, None);
    for (i, s) in st.saved.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.button(&s.name).on_hover_text(&s.query.text).clicked() {
                load = Some(i);
            }
            if icons::button(ui, Icon::Delete, tr("Delete the saved search")).clicked() {
                delete = Some(i);
            }
        });
    }
    if st.saved.is_empty() {
        ui.weak(tr("No search is saved yet"));
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.name).hint_text(tr("Name")).desired_width(140.0));
        if ui.add_enabled(!st.name.trim().is_empty(), egui::Button::new(tr("Save this search"))).clicked() {
            let name = std::mem::take(&mut st.name);
            st.save(&name);
        }
    });
    if let Some(i) = delete {
        st.saved.remove(i);
    }
    if let Some(i) = load {
        st.load(i);
        ui.close();
    }
    load.is_some()
}

/// The hits of the last search with their ticks; gives the item to show and the pane of a hit without a page.
fn hits_ui(ui: &mut egui::Ui, session: &Session, st: &mut FindUi) -> (Option<(usize, u64)>, Option<Pane>) {
    let mut jump = None;
    let mut show = None;
    if st.searched && st.rev != session.history.rev {
        ui.weak(tr("The project changed since the search."));
    }
    if st.searched {
        ui.horizontal_wrapped(|ui| {
            ui.label(if st.hits.len() == 1 { tr("1 found").to_string() } else { tr_fmt!("{} found", st.hits.len()) });
            for (icon, tip, forward) in [(Icon::Previous, tr("Previous hit"), false), (Icon::Next, tr("Next hit"), true)] {
                if ui.add_enabled_ui(!st.hits.is_empty(), |ui| icons::button(ui, icon, tip)).inner.clicked() {
                    jump = st.step(forward, session.prj.pages.len());
                }
            }
            let keys: BTreeSet<String> = st.hits.iter().map(|h| &h.key).filter(|k| !k.is_empty()).cloned().collect();
            if !keys.is_empty() {
                let mut all = st.chosen.len() == keys.len();
                if ui.checkbox(&mut all, tr("Choose all")).on_hover_text(tr("Every hit whose text can be replaced")).changed() {
                    st.chosen = if all { keys } else { BTreeSet::new() };
                }
            }
        });
    }
    egui::ScrollArea::both().id_salt("find_hits").auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("hits").striped(true).num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
            if !st.hits.is_empty() {
                ui.label("");
                ui.label(RichText::new(tr("Type")).strong());
                ui.label(RichText::new(tr("Page")).strong());
                ui.label(RichText::new(tr("Text")).strong());
                ui.end_row();
            }
            let mut clicked = None;
            for (i, h) in st.hits.iter().enumerate() {
                let menu = row_menu::begin(ui, (h.page, h.item, &h.text));
                if h.key.is_empty() {
                    ui.label("");
                } else {
                    let mut on = st.chosen.contains(&h.key);
                    if ui.checkbox(&mut on, "").on_hover_text(tr("Choose for the replacement")).changed() {
                        if on {
                            st.chosen.insert(h.key.clone());
                        } else {
                            st.chosen.remove(&h.key);
                        }
                    }
                }
                ui.weak(kind_title(h.kind));
                // A page may be gone since the search.
                let page = h.page.and_then(|p| Some((p, session.prj.pages.get(p)?)));
                ui.label(RichText::new(page.map(|(_, pg)| session.prj.page_full_name(pg)).unwrap_or_default()).monospace());
                let shown = st.at == Some(i);
                let text = if shown { RichText::new(&h.text).strong() } else { RichText::new(&h.text) };
                let row = match (page, h.page, pane_of(h.kind)) {
                    (Some((p, _)), ..) => {
                        let link = ui.link(text).offered(tr("Show"));
                        if link.clicked() {
                            jump = Some((p, h.item));
                            clicked = Some(i);
                        }
                        link
                    }
                    (None, None, Some(pane)) => {
                        let link = ui.link(text).on_hover_text(tr("Not on a page: shows it in its pane")).offered(tr("Show"));
                        if link.clicked() {
                            show = Some(pane);
                        }
                        link
                    }
                    _ => ui.label(text).on_hover_text(tr("Not on a page")),
                };
                if shown && st.scroll {
                    row.scroll_to_me(Some(egui::Align::Center));
                }
                ui.end_row();
                menu.end(ui);
            }
            st.scroll = false;
            if clicked.is_some() {
                st.at = clicked;
            }
        });
    });
    (jump, show)
}

pub fn find_pane(session: &mut Session, st: &mut FindUi, ui: &mut egui::Ui) -> FindOut {
    let mut search_now = false;
    let mut replace = None;
    let mut notice = None;
    let (jump, show) = ui.scope(|ui| {
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::row_from_right(ui, |ui| {
                search_now |= ui.button(tr("Find")).clicked();
                let w = ui.available_width().max(100.0);
                let r = ui.add(egui::TextEdit::singleline(&mut st.query.text).hint_text(tr("Text to find")).desired_width(w));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    search_now = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                for m in Mode::ALL {
                    let (title, tip) = mode_title(m);
                    ui.radio_value(&mut st.query.mode, m, title).on_hover_text(tip);
                }
                let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                egui::containers::menu::MenuButton::new(tr("Saved searches")).config(config).ui(ui, |ui| search_now |= saved_menu(st, ui));
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut st.query.case_sensitive, tr("Match case"));
                ui.add_enabled(st.query.mode != Mode::Wildcard, egui::Checkbox::new(&mut st.query.whole_word, tr("Whole words")));
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut st.this_page, tr("Only the current page"));
                ui.label(tr("In the structure"));
                ui.add(egui::TextEdit::singleline(&mut st.query.structure).hint_text("=A1+L1").desired_width(90.0))
                    .on_hover_text(tr("Only below these identifiers: devices, terminals and cables by their tag, the rest by its page"));
            });
            ui.horizontal_wrapped(|ui| {
                for k in Kind::ALL {
                    let mut on = st.query.kinds.is_empty() || st.query.kinds.contains(&k);
                    if ui.checkbox(&mut on, kind_title(k)).changed() {
                        if st.query.kinds.is_empty() {
                            st.query.kinds = Kind::ALL.to_vec();
                        }
                        st.query.kinds.retain(|x| *x != k);
                        if on {
                            st.query.kinds.push(k);
                        }
                        if st.query.kinds.len() == Kind::ALL.len() {
                            st.query.kinds.clear();
                        }
                    }
                }
            });
            openecraft_ui::ui_kit::hairline(ui);
            openecraft_ui::ui_kit::row_from_right(ui, |ui| {
                let all = ui
                    .add_enabled(!st.query.text.is_empty(), egui::Button::new(tr("Replace all")))
                    .on_hover_text(tr("Replaces in free texts, function texts, page, device and cable descriptions; released pages stay"));
                if all.clicked() {
                    replace = Some(false);
                }
                let some = ui.add_enabled(!st.query.text.is_empty() && !st.chosen.is_empty(), egui::Button::new(tr_fmt!("Replace chosen ({})", st.chosen.len())));
                if some.on_hover_text(tr("Replaces only in the hits ticked in the list")).clicked() {
                    replace = Some(true);
                }
                let w = ui.available_width().max(100.0);
                ui.add(egui::TextEdit::singleline(&mut st.with).hint_text(tr("Replace with")).desired_width(w));
            });
        });
        ui.add_space(6.0);
        hits_ui(ui, session, st)
    }).inner;
    if replace.is_some() || search_now {
        st.query.pages = if st.this_page { session.prj.pages.get(session.page).map(|p| p.id).into_iter().collect() } else { Vec::new() };
    }
    if let Some(some) = replace {
        let (query, with) = (st.query.clone(), st.with.clone());
        let step = if some { Step::ReplaceChosen(query, with, st.chosen.clone()) } else { Step::ReplaceAll(query, with) };
        notice = Some(match find_step(session, step) {
            Ok(1) => tr("1 text changed").to_string(),
            Ok(n) => tr_fmt!("{} texts changed", n),
            Err(error) => error,
        });
        search_now = true;
    }
    if search_now {
        st.hits = search::find(&session.prj, &st.query).unwrap_or_else(|error| {
            notice = Some(error);
            Vec::new()
        });
        st.rev = session.history.rev;
        st.searched = true;
        st.chosen.clear();
        st.at = None;
    }
    FindOut { notice, jump, show }
}

#[cfg(test)]
mod tests;
