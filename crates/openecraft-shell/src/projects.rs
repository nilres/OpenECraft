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
}

impl Default for Projects {
    fn default() -> Projects {
        Projects { open: vec![MAIN], front: MAIN, raised: Vec::new() }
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
        if self.front == id {
            self.front = MAIN;
        }
    }

    /// The project a pane shows. The page and its second pages are the main project's, the page of a project
    /// window that project's; the project server and the vault belong to the main
    /// project; a pane in a window of a project shows it, any other pane the project in
    /// front.
    pub fn shown(&self, windows: &PaneWindows, pane: Pane) -> u32 {
        match pane {
            Pane::Project(n) => n,
            Pane::Page | Pane::PageView(_) | Pane::Tool(ToolPane::ProjectServer | ToolPane::Vault) => MAIN,
            _ => windows.find(pane).and_then(|id| windows.get(id)).and_then(|w| w.project()).unwrap_or(self.front),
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

    /// Where a page dragged from the window `from` (`None`: the main window) and released
    /// at `at` is dropped: into the project of the top window under it, by the order the
    /// windows last had the focus. `rects` are the windows' content rectangles on the
    /// screen; `at` and `rects` in physical pixels, as windows on screens of different
    /// scales share no point space.
    pub fn drop_target(&self, windows: &PaneWindows, rects: &[(Option<u32>, egui::Rect)], from: Option<u32>, at: egui::Pos2) -> PageDrop {
        let under: Vec<Option<u32>> = rects.iter().filter(|(_, r)| r.contains(at)).map(|(w, _)| *w).collect();
        let rank = |w: &Option<u32>| self.raised.iter().position(|r| r == w);
        let top = match under.as_slice() {
            [] => return PageDrop::Here,
            [one] => *one,
            _ => {
                let mut ranked: Vec<(Option<usize>, Option<u32>)> = under.iter().map(|w| (rank(w), *w)).collect();
                ranked.sort_by_key(|(r, _)| std::cmp::Reverse(*r));
                match ranked[0].0 {
                    Some(r) if ranked[1].0 != Some(r) => ranked[0].1,
                    _ => return PageDrop::Unclear,
                }
            }
        };
        if top == from {
            return PageDrop::Here;
        }
        let project = match top {
            None => Some(MAIN),
            Some(id) => windows.get(id).and_then(|w| w.project()),
        };
        project.filter(|p| self.open.contains(p)).map_or(PageDrop::Here, PageDrop::Into)
    }

    /// A point or rectangle of a window in physical pixels: egui gives them in the points of
    /// the window, its screen's scale (`native_pixels_per_point`) times the zoom.
    pub fn in_pixels(rect: egui::Rect, native_pixels_per_point: f32, zoom: f32) -> egui::Rect {
        rect * (native_pixels_per_point * zoom)
    }

    /// Projects whose window is gone (closed): to close.
    pub fn orphans(&self, windows: &PaneWindows) -> Vec<u32> {
        self.open.iter().copied().filter(|p| *p != MAIN && windows.of_project(*p).is_none()).collect()
    }
}

#[cfg(test)]
mod tests;
