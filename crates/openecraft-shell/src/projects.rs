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
}

impl Default for Projects {
    fn default() -> Projects {
        Projects { open: vec![MAIN], front: MAIN }
    }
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

    /// The project a page dragged out of the window `from` (`None`: the main window) is
    /// dropped into at `at` (screen points): that of the window under it, other than
    /// `from`, a window of panes first (it lies over the main window); `rects` are the
    /// windows' content rectangles on the screen.
    pub fn drop_target(&self, windows: &PaneWindows, rects: &[(Option<u32>, egui::Rect)], from: Option<u32>, at: egui::Pos2) -> Option<u32> {
        let under = |w: &Option<u32>, r: &egui::Rect| *w != from && r.contains(at);
        let window = rects.iter().filter(|(w, _)| w.is_some()).find(|(w, r)| under(w, r)).or_else(|| rects.iter().find(|(w, r)| w.is_none() && under(w, r)))?.0;
        let project = match window {
            None => Some(MAIN),
            Some(id) => windows.get(id).and_then(|w| w.project()),
        };
        project.filter(|p| self.open.contains(p))
    }

    /// Projects whose window is gone (closed): to close.
    pub fn orphans(&self, windows: &PaneWindows) -> Vec<u32> {
        self.open.iter().copied().filter(|p| *p != MAIN && windows.of_project(*p).is_none()).collect()
    }
}

#[cfg(test)]
mod tests;
