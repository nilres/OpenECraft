//! Second pages of the project (`Pane::PageView`): pages beside the page or on another
//! monitor, each with its own page, zoom, selection and page tabs. The page pane clicked
//! last is the one worked in: the ribbon, the keys and the properties act on it, the
//! others wait (`app/page_views_ui.rs` keeps their state). A frozen page pane stays
//! where it is: cross references and Go to open their target in another page pane, which
//! opens beside it when there is none. No UI code.

use crate::dock::Pane;
use crate::pane_windows::Geometry;

/// The page pane of a number: 0 is the page, the others are second pages.
pub fn pane(view: u32) -> Pane {
    if view == 0 { Pane::Page } else { Pane::PageView(view) }
}

/// The number of a page pane, `None` for any other pane.
pub fn view_of(pane: Pane) -> Option<u32> {
    match pane {
        Pane::Page => Some(0),
        Pane::PageView(n) => Some(n),
        _ => None,
    }
}

/// The number of a new second page: one more than every number `taken`.
pub fn next(taken: &[u32]) -> u32 {
    taken.iter().max().copied().unwrap_or(0) + 1
}

/// Where a second page opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On the right of the page pane worked in.
    Right,
    /// Below it.
    Below,
    /// In a window of its own (not in the browser).
    Window,
    /// In a window of its own where its page tab was let go.
    WindowAt(Geometry),
    /// Into the window with this number, where its page tab was let go (`PaneWindows::add_page`).
    Into(u32),
}

/// Where a reference jump (cross reference, Go to) leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The page pane worked in.
    Here,
    /// The second page (or the page) with this number.
    View(u32),
    /// A second page that opens for it.
    New,
}

/// Which page pane is worked in, which are frozen and the order they were worked in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageViews {
    /// The page pane worked in (0: the page).
    pub focus: u32,
    frozen: Vec<u32>,
    /// The page panes worked in, the last one first.
    recent: Vec<u32>,
}

impl PageViews {
    pub fn is_frozen(&self, view: u32) -> bool {
        self.frozen.contains(&view)
    }

    pub fn set_frozen(&mut self, view: u32, on: bool) {
        self.frozen.retain(|v| *v != view);
        if on {
            self.frozen.push(view);
        }
    }

    /// The page pane `view` is worked in from now on.
    pub fn focus(&mut self, view: u32) {
        self.focus = view;
        self.recent.retain(|v| *v != view);
        self.recent.insert(0, view);
    }

    /// Where a reference jump of the page pane worked in leads, `shown` being the page
    /// panes that are open: there, unless it is frozen; then to the open page pane that is
    /// not frozen and was worked in last; a new second page when there is none.
    pub fn jump_target(&self, shown: &[u32]) -> Target {
        if !self.is_frozen(self.focus) {
            return Target::Here;
        }
        let free = |v: &u32| *v != self.focus && shown.contains(v) && !self.is_frozen(*v);
        self.recent.iter().find(|v| free(v)).or_else(|| shown.iter().find(|v| free(v))).map_or(Target::New, |v| Target::View(*v))
    }

    /// A second page was closed for good (the project was replaced): it is forgotten.
    pub fn forget(&mut self, view: u32) {
        self.frozen.retain(|v| *v != view);
        self.recent.retain(|v| *v != view);
    }
}

#[cfg(test)]
mod tests;
