//! The page filter: a working section (roadmap 2.39) that limits the page list and the commands
//! *Previous page* and *Next page* to its pages (roadmap F02.1). The page open is always listed. The choice is
//! kept for the user; in a project without a section of the name all pages are shown.

use super::working_sections_ui::Made;
use crate::session::Session;
use openecraft_core::model::Project;
use openecraft_core::working_sections::{all, find, members};
use openecraft_i18n::{lang, tr, tr_fmt};
use std::collections::BTreeSet;
use std::sync::Arc;

type Ids = Arc<BTreeSet<u64>>;

/// The pages the filter keeps, made by a job beside the window when the project or the filter changed.
#[derive(Default)]
pub struct PageFilter {
    made: Made<Ids>,
    /// The section the result is of; empty: no filter.
    name: String,
}

impl PageFilter {
    /// Has the pages of the section `name` made again when it or the project changed.
    pub fn follow(&mut self, session: &Session, name: &str, ctx: &egui::Context) {
        let Ok(def) = find(&session.prj, name) else {
            *self = PageFilter::default();
            return;
        };
        if self.name != name {
            *self = PageFilter { name: name.into(), ..Default::default() };
        }
        let of = (session.prj.generation(), lang(), def.clone());
        self.made.refresh(of, &session.prj, ctx, ctx.input(|i| i.time), |prj, def| Ok(Arc::new(members(prj, def)?.pages(prj).into_iter().map(|i| prj.pages[i].id).collect())));
    }

    /// The ids of the pages to list; none: all of them (no filter, not evaluated yet, or one that fails).
    pub fn kept(&self) -> Option<Ids> {
        self.made.result()?.as_ref().ok().cloned()
    }

    /// Why the filter cannot be evaluated.
    pub fn error(&self) -> Option<&str> {
        self.made.result()?.as_ref().err().map(String::as_str)
    }

    /// The page after (or before) `page` that the filter keeps.
    pub fn next(&self, prj: &Project, page: usize, forward: bool) -> Option<usize> {
        let kept = self.kept();
        let shown = |i: &usize| kept.as_ref().is_none_or(|k| k.contains(&prj.pages[*i].id));
        if forward { (page + 1..prj.pages.len()).find(shown) } else { (0..page.min(prj.pages.len())).rev().find(shown) }
    }
}

/// The choice of the filter in the toolbar of the page list; nothing in a project without working sections.
pub fn filter_choice(ui: &mut egui::Ui, prj: &Project, filter: &PageFilter, name: &mut String) {
    if all(prj).next().is_none() {
        return;
    }
    let title = |d: &openecraft_core::forms::ViewDef| if d.title.is_empty() { d.name.clone() } else { d.title.to_string() };
    let chosen = find(prj, name).ok();
    let shown = chosen.map_or_else(|| tr("All pages").to_string(), &title);
    let mut to = chosen.map(|d| d.name.clone()).unwrap_or_default();
    egui::ComboBox::from_id_salt("page_filter")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut to, String::new(), tr("All pages"));
            for d in all(prj) {
                ui.selectable_value(&mut to, d.name.clone(), title(d));
            }
        })
        .response
        .on_hover_text(tr("Lists and turns only the pages of a working section; the page open is always listed"));
    if let (Some(def), Some(e)) = (chosen, filter.error()) {
        ui.colored_label(crate::style::error(), tr("Filter fails")).on_hover_text(tr_fmt!("{}: {}", title(def), e));
    }
    // A choice of another project, whose section is not here, stays until another one is made.
    if to != chosen.map_or("", |d| d.name.as_str()) {
        *name = to;
    }
}

#[cfg(test)]
mod tests;
