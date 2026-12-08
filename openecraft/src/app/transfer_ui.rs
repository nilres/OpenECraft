use super::*;
use std::collections::BTreeSet;
use super::pane_windows_ui::viewport_id;
use openecraft_core::transfer::{self, Copied};

impl App {
    /// The other open projects a page or the selection can be copied into, with their names.
    pub(super) fn copy_targets(&self) -> Vec<(u32, String)> {
        self.projects.ids().iter().copied().filter(|n| *n != self.current && self.parked.iter().any(|p| p.project == *n)).map(|n| (n, self.project_label(n))).collect()
    }

    /// The menu of Copy to project: the selection, or the current page without one, into
    /// another open project.
    pub(super) fn copy_to_project_menu(&mut self, ui: &mut egui::Ui) {
        let targets = self.copy_targets();
        if targets.is_empty() {
            ui.weak(tr("Open another project in a window of its own first."));
            return;
        }
        let page = self.session.page;
        let items = if self.session.prj.pages.is_empty() { BTreeSet::new() } else { self.editor.items(&self.session.prj, page) };
        for (n, label) in targets {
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

    /// Copies pages of the project in front into the open project `to`, after its pages,
    /// and shows the first of them there.
    pub(super) fn copy_pages_to(&mut self, ctx: &egui::Context, pages: &[u64], to: u32) {
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let at = target.session.prj.pages.len();
        let result = target.session.edit(openecraft_core::engine::Origin::Editor, "copy_pages_to_project", |prj| transfer::copy_pages(from, pages, prj, at));
        if let Ok(r) = &result {
            if let Some(i) = r.pages.first().and_then(|id| target.session.prj.pages.iter().position(|p| p.id == *id)) {
                target.session.page = i;
                target.editor.fit_pending = true;
            }
        }
        self.copied_note(ctx, to, result);
    }

    /// Copies objects of page `page` of the project in front onto the current page of the
    /// open project `to`, where they were, and selects them there.
    pub(super) fn copy_objects_to(&mut self, ctx: &egui::Context, page: u64, items: &BTreeSet<u64>, to: u32) {
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let Some(onto) = target.session.prj.pages.get(target.session.page).map(|p| p.id) else { return };
        let result = target.session.edit(openecraft_core::engine::Origin::Editor, "copy_objects_to_project", |prj| transfer::copy_objects(from, page, items, prj, onto, None));
        if let Ok(r) = &result {
            target.editor.selection = r.objects.clone();
        }
        self.copied_note(ctx, to, result);
    }

    /// The note of a copy into the project `to`.
    fn copied_note(&mut self, ctx: &egui::Context, to: u32, result: Result<Copied, String>) {
        let name = self.project_label(to);
        match result {
            Ok(r) => {
                let what = if r.pages.is_empty() {
                    super::counted(r.objects.len(), &tr_fmt!("1 object copied to {}", name), tr_fmt!("{} objects copied to {}", r.objects.len(), name))
                } else {
                    super::counted(r.pages.len(), &tr_fmt!("1 page copied to {}", name), tr_fmt!("{} pages copied to {}", r.pages.len(), name))
                };
                let n = r.definitions();
                if n == 0 {
                    self.notify(ctx, what);
                } else {
                    let more = super::counted(n, tr("1 definition it lacked came along"), tr_fmt!("{} definitions it lacked came along", n));
                    self.notify(ctx, format!("{what}. {more}"));
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// The project a page dragged out of this window and released at `at` (screen points)
    /// is dropped into.
    pub(super) fn page_drop_project(&self, ctx: &egui::Context, at: egui::Pos2) -> Option<u32> {
        let (here, rects) = ctx.input(|i| (i.raw.viewport_id, i.raw.viewports.iter().filter_map(|(id, v)| Some((*id, v.inner_rect?))).collect::<Vec<_>>()));
        let window = |id: egui::ViewportId| if id == egui::ViewportId::ROOT { Some(None) } else { self.shell.windows.ids().into_iter().find(|w| viewport_id(*w) == id).map(Some) };
        let rects: Vec<(Option<u32>, egui::Rect)> = rects.into_iter().filter_map(|(id, r)| window(id).map(|w| (w, r))).collect();
        let from = window(here)?;
        self.projects.drop_target(&self.shell.windows, &rects, from, at).filter(|p| *p != self.current)
    }
}

#[cfg(test)]
mod tests;
