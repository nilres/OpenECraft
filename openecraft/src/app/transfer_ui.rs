use super::*;
use std::collections::BTreeSet;
use super::pane_windows_ui::viewport_id;
use openecraft_core::transfer::{self, Copied};
use crate::projects::{PageDrop, Projects};

impl App {
    /// The other open projects a page or the selection can be copied into, with their names.
    pub(super) fn copy_targets(&self) -> Vec<(u32, String)> {
        self.projects.ids().iter().copied().filter(|n| *n != self.current && self.parked.iter().any(|p| p.project == *n)).map(|n| (n, self.project_label(n))).collect()
    }

    /// The menu of Copy to project: the selection, or the current page without one, into
    /// another open project.
    pub(super) fn copy_to_project_menu(&mut self, ui: &mut egui::Ui) {
        let page = self.session.page;
        let items = if self.session.prj.pages.is_empty() { BTreeSet::new() } else { self.editor.items(&self.session.prj, page) };
        for (n, label) in self.copy_targets() {
            if ui.button(label).clicked() {
                let ctx = ui.ctx().clone();
                match (items.is_empty(), self.session.prj.pages.get(page).map(|p| p.id)) {
                    (true, Some(id)) => self.copy_pages_to(&ctx, &[id], n),
                    (false, Some(id)) => self.copy_objects_to(&ctx, id, &items, n),
                    (_, None) => {}
                }
                ui.close();
            }
        }
    }

    /// Why nothing may be copied into the open project `to`, or onto its page `page`: the
    /// rights of the main project on the project server (`to` is the main project), a
    /// page locked by another user.
    fn copy_refused(&self, to: u32, page: Option<usize>) -> Option<String> {
        if to != crate::projects::MAIN {
            return None;
        }
        let name = self.plain_name(to);
        if self.remote.viewer() {
            return Some(tr_fmt!("You may only view {}: nothing can be copied into it.", name));
        }
        let sh = self.remote.shared.as_ref()?;
        let pg = self.session_of(to)?.prj.pages.get(page?)?;
        let holder = sh.holder(openecraft_core::collab::Target::Page(pg.id))?;
        Some(tr_fmt!("Page {} is locked by {}: nothing can be copied onto it.", pg.name, holder.user))
    }

    /// The name of the open project `to`, without the mark of unsaved changes.
    fn plain_name(&self, to: u32) -> String {
        self.session_of(to).map(|s| s.prj.info.name.clone()).unwrap_or_default()
    }

    /// Copies pages of the project in front into the open project `to`, after its pages,
    /// and shows the first of them there.
    pub(super) fn copy_pages_to(&mut self, ctx: &egui::Context, pages: &[u64], to: u32) {
        if let Some(e) = self.copy_refused(to, None) {
            return self.notify_error(ctx, e);
        }
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let at = target.session.prj.pages.len();
        let result = target.session.edit(openecraft_core::engine::Origin::Editor, "copy_pages_to_project", |prj| transfer::copy_pages(from, pages, prj, at));
        if let Ok(r) = &result {
            if let Some(i) = r.pages.first().and_then(|id| target.session.prj.pages.iter().position(|p| p.id == *id)) {
                // As a change of the page: the tool and the selection belong to the page shown.
                target.editor.leave_page();
                target.session.page = i;
                target.editor.fit_pending = true;
            }
        }
        self.copied_note(ctx, to, result);
    }

    /// Copies objects of page `page` of the project in front onto the current page of the
    /// open project `to`, where they were, and selects them there.
    pub(super) fn copy_objects_to(&mut self, ctx: &egui::Context, page: u64, items: &BTreeSet<u64>, to: u32) {
        let Some(onto) = self.session_of(to).filter(|s| s.page < s.prj.pages.len()).map(|s| s.page) else {
            return self.notify_error(ctx, tr_fmt!("{} has no page to copy the objects onto.", self.plain_name(to)));
        };
        if let Some(e) = self.copy_refused(to, Some(onto)) {
            return self.notify_error(ctx, e);
        }
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let onto = target.session.prj.pages[onto].id;
        let result = target.session.edit(openecraft_core::engine::Origin::Editor, "copy_objects_to_project", |prj| transfer::copy_objects(from, page, items, prj, onto, None));
        if let Ok(r) = &result {
            target.editor.cancel();
            target.editor.selection = r.objects.clone();
        }
        self.copied_note(ctx, to, result);
    }

    /// The note of a copy into the project `to`.
    fn copied_note(&mut self, ctx: &egui::Context, to: u32, result: Result<Copied, String>) {
        let name = self.plain_name(to);
        let r = match result {
            Ok(r) => r,
            Err(e) => return self.notify_error(ctx, e),
        };
        let d = r.definitions();
        let text = match (r.pages.len(), r.objects.len(), d) {
            (0, 1, 0) => tr_fmt!("1 object copied to {}", name),
            (0, n, 0) => tr_fmt!("{} objects copied to {}", n, name),
            (0, 1, 1) => tr_fmt!("1 object copied to {}, with 1 definition it lacked", name),
            (0, 1, d) => tr_fmt!("1 object copied to {}, with {} definitions it lacked", name, d),
            (0, n, 1) => tr_fmt!("{} objects copied to {}, with 1 definition it lacked", n, name),
            (0, n, d) => tr_fmt!("{} objects copied to {}, with {} definitions it lacked", n, name, d),
            (1, _, 0) => tr_fmt!("1 page copied to {}", name),
            (n, _, 0) => tr_fmt!("{} pages copied to {}", n, name),
            (1, _, 1) => tr_fmt!("1 page copied to {}, with 1 definition it lacked", name),
            (1, _, d) => tr_fmt!("1 page copied to {}, with {} definitions it lacked", name, d),
            (n, _, 1) => tr_fmt!("{} pages copied to {}, with 1 definition it lacked", n, name),
            (n, _, d) => tr_fmt!("{} pages copied to {}, with {} definitions it lacked", n, name, d),
        };
        self.notify(ctx, text);
    }

    /// Where a page dragged in this window and released at `at` (screen points of this
    /// window) is dropped: into the project of the window on top there, when it is
    /// another project's.
    pub(super) fn page_drop_project(&self, ctx: &egui::Context, at: egui::Pos2) -> PageDrop {
        let zoom = ctx.zoom_factor();
        let pixels = |r: egui::Rect, v: &egui::ViewportInfo| Projects::in_pixels(r, v.native_pixels_per_point.unwrap_or(1.0), zoom);
        let (here, at, rects) = ctx.input(|i| {
            let here = i.raw.viewport_id;
            let at = i.raw.viewports.get(&here).map(|v| pixels(egui::Rect::from_min_size(at, egui::Vec2::ZERO), v).min);
            let rects: Vec<(egui::ViewportId, egui::Rect)> = i.raw.viewports.iter().filter_map(|(id, v)| Some((*id, pixels(v.inner_rect?, v)))).collect();
            (here, at, rects)
        });
        let window = |id: egui::ViewportId| if id == egui::ViewportId::ROOT { Some(None) } else { self.shell.windows.ids().into_iter().find(|w| viewport_id(*w) == id).map(Some) };
        let rects: Vec<(Option<u32>, egui::Rect)> = rects.into_iter().filter_map(|(id, r)| window(id).map(|w| (w, r))).collect();
        let (Some(from), Some(at)) = (window(here), at) else { return PageDrop::Here };
        match self.projects.drop_target(&self.shell.windows, &rects, from, at) {
            PageDrop::Into(p) if p == self.current => PageDrop::Here,
            drop => drop,
        }
    }
}

#[cfg(test)]
mod tests;
