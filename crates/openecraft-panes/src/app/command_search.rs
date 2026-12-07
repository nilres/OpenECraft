//! The command search (Ctrl+Shift+P, the box in the quick access row): every command of
//! the editor and of the plugins by its title, tooltip, id and place in the ribbon;
//! arrows choose, Enter runs, Esc or a click outside closes. The entries of the fixed menus (Align left,
//! New cover sheet, …) are found as well; a menu command opens its menu in a small
//! window.

use super::*;
use openecraft_i18n::tr_const;

#[derive(Default)]
pub struct SearchUi {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub focus: bool,
    /// The menu command whose entries are shown in a window.
    pub menu: Option<Cmd>,
    /// The text of the command line in the status bar.
    pub line: String,
    /// The command line takes the keyboard focus with the next frame.
    pub line_focus: bool,
}

impl SearchUi {
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }

    /// The search or a menu opened from it is shown.
    pub fn is_open(&self) -> bool {
        self.open || self.menu.is_some()
    }
}

/// An entry of the search: a command of the editor or of a plugin.
#[derive(Clone)]
pub enum Entry {
    Cmd(Cmd),
    Plugin(openecraft_api::Command),
    /// An entry of the Align menu.
    Align(openecraft_core::arrange::Align),
    /// An entry of the Distribute menu (horizontally).
    Distribute(bool),
    /// An entry of the New page menu.
    NewPage(PageKind),
}

impl Entry {
    /// The command whose menu holds the entry.
    pub fn cmd(&self) -> Option<Cmd> {
        match self {
            Entry::Cmd(c) => Some(*c),
            Entry::Plugin(_) => None,
            Entry::Align(_) => Some(Cmd::Align),
            Entry::Distribute(_) => Some(Cmd::Distribute),
            Entry::NewPage(_) => Some(Cmd::NewPage),
        }
    }
}

/// The page kinds of the New page menu besides the schematic page (a command).
pub fn new_page_entries() -> [(PageKind, &'static str); 3] {
    [(PageKind::Cover, tr_const!("New cover sheet")), (PageKind::Overview, tr_const!("New overview page")), (PageKind::Graphic, tr_const!("New graphics page"))]
}
