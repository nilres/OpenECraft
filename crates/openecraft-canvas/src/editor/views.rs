//! View › Back and Forward of the page editor: what [`Editor::ui`] records of its view
//! every frame and the view it is to go to ([`crate::view_history`] keeps them).

use super::Editor;
use crate::view_history::{Change, View, ViewHistory};
use egui::vec2;
use openecraft_core::model::Project;

#[derive(Default)]
pub(super) struct Views {
    history: ViewHistory,
    /// The view drawn last.
    shown: Option<View>,
    /// The view of the history to show once its page is drawn.
    go: Option<View>,
    /// The view is changed on purpose before the next frame (a fit by its key).
    jump: bool,
}

impl Editor {
    fn view(&self, page: u64) -> View {
        View { page, zoom: self.zoom, offset: [self.offset.x, self.offset.y] }
    }

    /// Before the view of the frame is set: whether it is changed on purpose (fit, an
    /// item centred, a fit asked for by a key in the frame before).
    pub(super) fn view_jumps(&mut self) -> bool {
        std::mem::take(&mut self.views.jump) || self.fit_pending || self.center_on.is_some()
    }

    /// The view of this frame is set: shows the view gone back or forward to once it is
    /// on its page, otherwise keeps the view left in the history.
    pub(super) fn track_view(&mut self, prj: &Project, page_i: usize, jump: bool, now: f64) {
        let page = prj.pages[page_i].id;
        if self.views.go.is_some_and(|v| !prj.pages.iter().any(|p| p.id == v.page)) {
            self.views.go = None;
        }
        if let Some(v) = self.views.go.filter(|v| v.page == page) {
            self.views.go = None;
            self.zoom = v.zoom;
            self.offset = vec2(v.offset[0], v.offset[1]);
            self.fit_pending = false;
        } else if let Some(left) = self.views.shown.filter(|v| *v != self.view(page)) {
            let change = if jump || left.page != page { Change::Jump } else { Change::Continuous };
            self.views.history.record(left, change, now);
        }
        self.views.shown = Some(self.view(page));
    }

    /// A key fitted the page in this frame: the next one keeps the view before.
    pub(super) fn fitted_by_key(&mut self) {
        self.views.jump = true;
    }

    /// Forgets the views (another project).
    pub(super) fn forget_views(&mut self) {
        self.views = Views::default();
    }

    /// View › Back (`forward`: Forward) can go somewhere.
    pub fn can_step_view(&self, prj: &Project, forward: bool) -> bool {
        let exists = |id: u64| prj.pages.iter().any(|p| p.id == id);
        self.views.shown.is_some() && if forward { self.views.history.can_forward(exists) } else { self.views.history.can_back(exists) }
    }

    /// View › Back (`forward`: Forward): the page of the view gone to, which the
    /// application shows; the view is set when that page is drawn.
    pub fn step_view(&mut self, prj: &Project, forward: bool) -> Option<usize> {
        let current = self.views.shown?;
        let exists = |id: u64| prj.pages.iter().any(|p| p.id == id);
        let v = if forward { self.views.history.forward(current, exists) } else { self.views.history.back(current, exists) }?;
        self.views.go = Some(v);
        prj.pages.iter().position(|p| p.id == v.page)
    }
}

#[cfg(test)]
mod tests;
