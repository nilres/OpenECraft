//! View › History › View back / View forward of the page editor: what [`Editor::ui`]
//! records of its view every frame and the view it is to go to ([`crate::view_history`]
//! keeps them).

use super::Editor;
use crate::view_history::{Change, View, ViewHistory};
use egui::{vec2, Vec2};
use openecraft_core::model::Project;

#[derive(Default)]
pub(super) struct Views {
    history: ViewHistory,
    /// The view drawn last, with the zoom and the offset it was drawn with (a change of
    /// the canvas size alone moves its middle, but is no change of the view).
    shown: Option<(View, f32, Vec2)>,
    /// The view of the history to show once its page is drawn.
    go: Option<View>,
    /// The view was changed on purpose (a fit, an item centred) since it was recorded.
    jump: bool,
    /// A view left was kept since [`Editor::take_view_moved`] asked last.
    moved: bool,
}

impl Editor {
    fn view(&self, page: u64) -> View {
        let c = (self.canvas_size / 2.0 - self.offset) / self.zoom;
        View { page, zoom: self.zoom, centre: [c.x, c.y] }
    }

    /// The view is changed on purpose (a fit, an item centred): kept apart from the
    /// zoom and pan around it.
    pub(super) fn view_jumped(&mut self) {
        self.views.jump = true;
    }

    /// The view of this frame is set: shows the view gone back or forward to once it is
    /// on its page, otherwise keeps the view left in the history. Nothing is kept while
    /// the page waits for a canvas large enough to be fitted.
    pub fn track_view(&mut self, prj: &Project, page_i: usize, now: f64) {
        let page = prj.pages[page_i].id;
        if self.views.go.is_some_and(|v| !prj.pages.iter().any(|p| p.id == v.page)) {
            self.views.go = None;
        }
        if let Some(v) = self.views.go.filter(|v| v.page == page) {
            self.views.go = None;
            self.zoom = v.zoom;
            self.offset = self.canvas_size / 2.0 - vec2(v.centre[0], v.centre[1]) * v.zoom;
            self.fit_pending = false;
        } else if self.fit_pending {
            return;
        } else if let Some((left, zoom, offset)) = self.views.shown {
            if left.page != page || zoom != self.zoom || offset != self.offset {
                let change = if self.views.jump || left.page != page { Change::Jump } else { Change::Continuous };
                self.views.history.record(left, change, now);
                self.views.moved = true;
            }
        }
        self.views.jump = false;
        self.views.shown = Some((self.view(page), self.zoom, self.offset));
    }

    /// The view changed by itself (zoom, pan, fit, another page) since the last call;
    /// a view gone back or forward to does not count.
    pub fn take_view_moved(&mut self) -> bool {
        std::mem::take(&mut self.views.moved)
    }

    /// Forgets the views (another project).
    pub(super) fn forget_views(&mut self) {
        self.views = Views::default();
    }

    /// View back (`forward`: View forward) can go somewhere.
    pub fn can_step_view(&self, prj: &Project, forward: bool) -> bool {
        let exists = |id: u64| prj.pages.iter().any(|p| p.id == id);
        self.views.shown.is_some() && if forward { self.views.history.can_forward(exists) } else { self.views.history.can_back(exists) }
    }

    /// View back (`forward`: View forward): the page of the view gone to, which the
    /// application shows; the view is set when that page is drawn. A view gone to that
    /// is not drawn yet counts as the one left.
    pub fn step_view(&mut self, prj: &Project, forward: bool) -> Option<usize> {
        let current = self.views.go.or(self.views.shown.map(|s| s.0))?;
        let exists = |id: u64| prj.pages.iter().any(|p| p.id == id);
        let v = if forward { self.views.history.forward(current, exists) } else { self.views.history.back(current, exists) }?;
        self.views.go = Some(v);
        prj.pages.iter().position(|p| p.id == v.page)
    }
}

#[cfg(test)]
mod tests;
