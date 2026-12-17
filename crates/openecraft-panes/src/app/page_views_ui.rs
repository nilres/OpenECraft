//! Second pages (see `crate::page_views`): the page and its second pages are the page
//! panes of the main project. `App` holds the state of the one worked in (its page in
//! `session.page`, its view, selection and tool in `editor`, its tabs in `page_tabs`);
//! the others wait here and are swapped in while they are drawn. A press into one makes
//! it the one worked in: the ribbon, the keys and the properties follow it, and it takes
//! the tool along. The others mark the symbols of the devices selected in it. A frozen
//! page pane keeps its page: cross references and Go to open their target in another
//! one (`App::jump`).

use super::*;
use crate::page_views::{self};

/// A page pane that waits: not the one worked in.
pub struct Slot {
    pub view: u32,
    /// Its page (id): page numbers move when pages are added or deleted.
    pub page: u64,
    pub editor: Editor,
    pub tabs: Vec<u64>,
}

impl Slot {
    /// Turns to page `page` (id), with a page tab for it (ten at most).
    pub fn turn_to(&mut self, page: u64) {
        self.page = page;
        if !self.tabs.contains(&page) {
            self.tabs.push(page);
            if self.tabs.len() > 10 {
                self.tabs.remove(0);
            }
        }
    }
}

/// The page panes of the main project.
#[derive(Default)]
pub struct Views {
    pub state: page_views::PageViews,
    pub slots: Vec<Slot>,
    /// The pages of the second pages when the editor was closed last (number, page id).
    pub stored: Vec<(u32, u64)>,
    /// The page pane that took the last jump of the frozen one worked in: View back and
    /// View forward act on it until another page pane is worked in.
    pub jumped: Option<u32>,
}
