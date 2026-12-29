//! Another structure identifier for the pages below a node of the page tree (roadmap F03.4): what the
//! dialog of the Pages pane asks and shows, and its step.

use super::*;
use openecraft_core::page_rename::{self, PageRename, Plan};
use openecraft_core::page_tree::{self, Level};
use std::collections::BTreeSet;

/// The rename a node of the page tree asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub pages: BTreeSet<u64>,
    /// The identifiers of the node: one, or those of the whole designation where the tree has no levels.
    pub levels: Vec<(Level, String)>,
    /// The one of `levels` that gets the new text.
    pub at: usize,
    pub text: String,
    pub whole: bool,
    pub merge: bool,
    focus: bool,
    /// What the entries change, made for them and the revision of the project.
    shown: Option<(Key, Result<Plan, Refused>)>,
}

/// Why the entries are refused, and whether only for released pages that the next revision can unlock.
type Refused = (String, bool);

/// The entries and the revision a plan was made for.
type Key = (u64, usize, String, bool);

/// What the dialog asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Rename,
    Cancel,
}

impl Draft {
    /// The rename of the node of the designation `node` with the pages `pages`; none for the pages without structure.
    pub fn of_node(prj: &Project, node: &str, pages: Vec<usize>) -> Option<Draft> {
        let first = prj.pages.get(*pages.iter().min()?)?;
        let mut levels = page_tree::levels(&prj.structures);
        let levels = if levels.is_empty() {
            Level::all().into_iter().map(|l| (l, l.of(first))).filter(|(l, id)| !id.is_empty() && !node.is_empty() && !prj.structures.describes(l.key())).collect()
        } else {
            // The designation of a node has the identifiers of the levels above it in front.
            let mut above = String::new();
            levels.retain(|l| !l.of(first).is_empty());
            let own = levels.into_iter().find(|l| {
                above.push_str(&l.format(&l.of(first)));
                above == node
            });
            own.map(|l| (l, l.of(first))).into_iter().collect::<Vec<_>>()
        };
        let text = levels.first()?.1.clone();
        let pages = pages.into_iter().filter_map(|i| prj.pages.get(i)).map(|p| p.id).collect();
        Some(Draft { pages, levels, at: 0, text, whole: false, merge: false, focus: true, shown: None })
    }

    fn level(&self) -> (Level, &str) {
        let (level, old) = &self.levels[self.at];
        (*level, old)
    }

    /// The change of the entries on `prj`; `merge` lets devices of one tag become one.
    pub fn apply(&self, prj: &mut Project) -> Result<usize, String> {
        match self.level() {
            (Level::Page(kind), old) => page_rename::rename_code(prj, &self.pages, kind, old, &self.text),
            (Level::Aspect(aspect), old) => page_rename::apply(prj, &self.rename(aspect, old), self.merge).map(|plan| plan.count()),
        }
    }

    fn rename(&self, aspect: structure::Aspect, old: &str) -> PageRename {
        PageRename { pages: self.pages.clone(), aspect, old: old.into(), new: self.text.clone(), whole: self.whole }
    }

    /// What the entries change; of a page aspect only the pages.
    fn plan(&mut self, prj: &Project, rev: u64) -> Result<Plan, Refused> {
        let key = (rev, self.at, self.text.clone(), self.whole);
        if let Some((_, plan)) = self.shown.as_ref().filter(|(k, _)| *k == key) {
            return plan.clone();
        }
        openecraft_core::model::released::clear();
        let plan = match self.level() {
            (Level::Aspect(aspect), old) => page_rename::plan(prj, &self.rename(aspect, old)),
            (Level::Page(kind), old) if self.text != old => {
                let mut copy = prj.clone();
                page_rename::rename_code(&mut copy, &self.pages, kind, old, &self.text)
                    .map(|_| Plan { pages: prj.pages.iter().filter(|p| self.pages.contains(&p.id) && kind.of(p) == old).map(|p| p.id).collect(), ..Default::default() })
            }
            _ => Ok(Plan::default()),
        };
        let plan = plan.map_err(|e| {
            let released = openecraft_core::model::released::take(&e).is_some_and(|r| r.can_start_revision());
            (e, released)
        });
        self.shown = Some((key, plan.clone()));
        plan
    }
}

/// The first of `tags`, for a line of the dialog.
fn some<'a>(tags: impl ExactSizeIterator<Item = &'a String>) -> String {
    const SHOWN: usize = 8;
    let more = tags.len() > SHOWN;
    let mut text = tags.take(SHOWN).map(String::as_str).collect::<Vec<_>>().join(", ");
    if more {
        text.push_str(", …");
    }
    text
}

/// The entries of the dialog and what they change.
pub fn dialog(ui: &mut egui::Ui, draft: &mut Draft, prj: &Project, rev: u64) -> Option<Answer> {
    let mut answer = None;
    if draft.levels.len() > 1 {
        let before = draft.at;
        ui.horizontal(|ui| {
            ui.label(tr("Aspect"));
            for (i, (level, id)) in draft.levels.iter().enumerate() {
                ui.selectable_value(&mut draft.at, i, level.format(id)).on_hover_text(level.title());
            }
        });
        if draft.at != before {
            draft.text = draft.levels[draft.at].1.clone();
        }
    }
    let (level, old) = draft.level();
    ui.label(tr_fmt!("New identifier in place of {}", level.format(old)));
    let entry = ui.add(egui::TextEdit::singleline(&mut draft.text).desired_width(f32::INFINITY));
    if std::mem::take(&mut draft.focus) {
        entry.request_focus();
    }
    let devices = matches!(level, Level::Aspect(_));
    if devices {
        ui.checkbox(&mut draft.whole, tr("Functions on other pages too")).on_hover_text(tr("On: a device or cable that also lies on other pages is renamed as a whole. Off: its functions on other pages keep their tag, which separates the device, and such a cable stays"));
    }
    let plan = draft.plan(prj, rev);
    let ready = match &plan {
        Ok(plan) => {
            ui.label(tr_fmt!("Pages: {}, devices and cables renamed: {}", plan.pages.len(), plan.devices.len() + plan.cables.len()));
            if !plan.separated.is_empty() {
                ui.label(tr_fmt!("Separated from their functions on other pages: {}", some(plan.separated.iter().map(|(from, _)| from))));
            }
            if !plan.kept.is_empty() {
                ui.label(tr_fmt!("Cables that also lie on other pages and stay: {}", some(plan.kept.iter())));
            }
            if !plan.joins.is_empty() {
                ui.colored_label(crate::style::warning(), tr_fmt!("Devices with these tags exist already: {}", some(plan.joins.iter())));
                ui.checkbox(&mut draft.merge, tr("Join the devices"));
            }
            !plan.pages.is_empty() && (plan.joins.is_empty() || draft.merge)
        }
        // Released pages: the window offers the next revision.
        Err((e, released)) => {
            ui.colored_label(crate::style::error(), e);
            *released
        }
    };
    let enter = entry.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.horizontal(|ui| {
        if ui.add_enabled(ready, egui::Button::new(tr("Rename"))).clicked() || (enter && ready) {
            answer = Some(Answer::Rename);
        }
        if ui.button(tr("Cancel")).clicked() {
            answer = Some(Answer::Cancel);
        }
    });
    answer
}

/// Renames as one undo step; gives the message to show. Refused, nothing changes.
pub fn rename_step(session: &mut Session, draft: &Draft) -> Result<String, String> {
    let n = edit_step(session, "rename_page_structure", |prj| draft.apply(prj))?;
    let (level, old) = draft.level();
    Ok(tr_fmt!("{} renamed: {} pages and devices", level.format(old), n))
}

#[cfg(test)]
mod tests;
