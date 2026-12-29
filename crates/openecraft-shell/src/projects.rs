//! Several projects open at once, each in a window of its own: which project a pane
//! shows and which one is in front. The first project belongs to the main window; the
//! others have a window with a `Pane::Project` (`crate::pane_windows`). The panes
//! without a project of their own (navigator, properties, tools) show the project of
//! the window in front, so they follow it. No UI code: `app/project_windows_ui.rs`
//! keeps the state of each project.

use crate::dock::{Pane, ToolPane};
use crate::pane_windows::PaneWindows;

/// The project of the main window.
pub const MAIN: u32 = 0;

/// The open projects and the one in front.
#[derive(Clone, Debug, PartialEq)]
pub struct Projects {
    open: Vec<u32>,
    /// The project of the window in front.
    pub front: u32,
    /// The windows in the order they last had the focus, the latest last (`None`: the
    /// main window): their stacking order.
    raised: Vec<Option<u32>>,
    /// The project the pane of the replay conflicts was opened for: it asks which values win, so it
    /// keeps its project whichever window is in front.
    conflicts: Option<u32>,
}

impl Default for Projects {
    fn default() -> Projects {
        Projects { open: vec![MAIN], front: MAIN, raised: Vec::new(), conflicts: None }
    }
}

/// Where a page dragged from a window is dropped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageDrop {
    /// Into the window it comes from, or onto no window of a project.
    Here,
    /// Into the window of this other project, the top one under the pointer.
    Into(u32),
    /// Several windows lie under the pointer and which of them is on top is not known.
    Unclear,
}

impl Projects {
    /// The open projects, the main window's first.
    pub fn ids(&self) -> &[u32] {
        &self.open
    }

    /// A project more is open: its number.
    pub fn add(&mut self) -> u32 {
        let id = self.open.iter().max().copied().unwrap_or(MAIN) + 1;
        self.open.push(id);
        id
    }

    /// Closes a project (not the main window's); the front goes back to the main window
    /// when it was this one.
    pub fn close(&mut self, id: u32) {
        if id == MAIN {
            return;
        }
        self.open.retain(|p| *p != id);
        self.replaced(id);
        if self.front == id {
            self.front = MAIN;
        }
    }

    /// The user, or what a project brings, opens `pane` for `project`: the pane of the replay
    /// conflicts keeps it ([`Projects::shown`]).
    pub fn open_for(&mut self, pane: Pane, project: u32) {
        if pane == Pane::Tool(ToolPane::ReplayConflicts) {
            self.conflicts = Some(project);
        }
    }

    /// The project `id` is gone, closed or another one in its place: no pane was opened for that one.
    pub fn replaced(&mut self, id: u32) {
        self.conflicts = self.conflicts.filter(|p| *p != id);
    }

    /// The project a pane shows. The page and its second pages are the main project's, the page of a project
    /// window that project's; the project server and the vault belong to the main
    /// project, the pane of the replay conflicts to the one it was opened for; a pane in a
    /// window of a project shows it, any other pane the project in front.
    pub fn shown(&self, windows: &PaneWindows, pane: Pane) -> u32 {
        match pane {
            Pane::Project(n) => n,
            Pane::Page | Pane::PageView(_) | Pane::Tool(ToolPane::ProjectServer | ToolPane::Vault) => MAIN,
            _ => {
                let kept = self.conflicts.filter(|_| pane == Pane::Tool(ToolPane::ReplayConflicts));
                kept.or_else(|| windows.find(pane).and_then(|id| windows.get(id)).and_then(|w| w.project())).unwrap_or(self.front)
            }
        }
    }

    /// A window got the focus (`None`: the main window): its project is in front. A window
    /// of panes without a project leaves the front as it is.
    pub fn focus(&mut self, windows: &PaneWindows, window: Option<u32>) {
        let project = match window {
            None => Some(MAIN),
            Some(id) => windows.get(id).and_then(|w| w.project()),
        };
        if let Some(p) = project.filter(|p| self.open.contains(p)) {
            self.front = p;
        }
    }

    /// A window got the focus (`None`: the main window): it now lies over the others.
    pub fn raise(&mut self, window: Option<u32>) {
        if self.raised.last() != Some(&window) {
            self.raised.retain(|w| *w != window);
            self.raised.push(window);
        }
    }

    /// Forgets the stacking order of the windows that are gone: a new window may get the
    /// id of a closed one.
    pub fn keep_raised(&mut self, windows: &PaneWindows) {
        self.raised.retain(|w| w.is_none_or(|id| windows.get(id).is_some()));
    }

    /// Forgets the whole stacking order: the windows got new ids (a workspace was
    /// switched), the focus builds it again.
    pub fn forget_raised(&mut self) {
        self.raised.clear();
    }

    /// The project a page dropped onto a window goes into: the main window's, that of a
    /// project's window, and the main project for a window of panes that shows its page
    /// (`shown`); none for a window of panes that follow the project in front.
    fn project_of_window(windows: &PaneWindows, window: Option<u32>) -> Option<u32> {
        let Some(id) = window else { return Some(MAIN) };
        let w = windows.get(id)?;
        w.project().or_else(|| w.panes().iter().any(|p| matches!(p, Pane::Page | Pane::PageView(_))).then_some(MAIN))
    }

    /// The window on top at `at`, by the order the windows last had the focus, for a drag
    /// from the window `from` (`None`: the main window). A window that never had the focus
    /// counts as below the window the drag comes from (which has the focus); without that
    /// window under the pointer, which is on top is not known where one that never had the
    /// focus lies under it with others: all that may be on top. `rects` are the windows'
    /// content rectangles on the screen; `at` and `rects` in the space the screens share
    /// ([`Projects::on_screen`]).
    pub fn on_top(&self, rects: &[(Option<u32>, egui::Rect)], from: Option<u32>, at: egui::Pos2) -> Vec<Option<u32>> {
        let under: Vec<Option<u32>> = rects.iter().filter(|(_, r)| r.contains(at)).map(|(w, _)| *w).collect();
        let rank = |w: &Option<u32>| self.raised.iter().position(|r| r == w);
        // Each window is once in the order: the highest rank is on top.
        let top = under.iter().filter_map(|w| rank(w).map(|r| (r, *w))).max_by_key(|(r, _)| *r).map(|(_, w)| w);
        if top.is_some() && under.contains(&from) && rank(&from).is_some() {
            return top.into_iter().collect();
        }
        under.iter().copied().filter(|w| rank(w).is_none()).chain(top).collect()
    }

    /// Where a page dragged from the window `from` and released at `at` is dropped: into
    /// the project of the window on top there ([`Projects::on_top`]); not known where
    /// windows that may be on top would take the page differently.
    pub fn drop_target(&self, windows: &PaneWindows, rects: &[(Option<u32>, egui::Rect)], from: Option<u32>, at: egui::Pos2) -> PageDrop {
        let outcome = |w: Option<u32>| {
            if w == from {
                return PageDrop::Here;
            }
            Self::project_of_window(windows, w).filter(|p| self.open.contains(p)).map_or(PageDrop::Here, PageDrop::Into)
        };
        let mut outcomes = self.on_top(rects, from, at).into_iter().map(outcome);
        let first = outcomes.next().unwrap_or(PageDrop::Here);
        if outcomes.all(|o| o == first) { first } else { PageDrop::Unclear }
    }

    /// What a point of a window on a screen of `native_pixels_per_point` covers in the
    /// space the screens share, where the windows of the app are compared with each other:
    /// a point on macOS, which lays its screens out in points (`in_points`,
    /// `openecraft_ui::io::screens_in_points`), the screen's pixels per point on Windows
    /// and X11, which lay them out in physical pixels.
    pub fn screen_scale(native_pixels_per_point: f32, in_points: bool) -> f32 {
        if in_points {
            1.0
        } else {
            native_pixels_per_point
        }
    }

    /// A point or rectangle of a window in the space the screens share: egui gives them in
    /// the points of the window, times the zoom; `scale` is what a point of the window
    /// covers in that space ([`Projects::screen_scale`]).
    pub fn on_screen(rect: egui::Rect, scale: f32, zoom: f32) -> egui::Rect {
        rect * (scale * zoom)
    }

    /// Projects whose window is gone (closed): to close.
    pub fn orphans(&self, windows: &PaneWindows) -> Vec<u32> {
        self.open.iter().copied().filter(|p| *p != MAIN && windows.of_project(*p).is_none()).collect()
    }
}

#[cfg(test)]
mod tests;
