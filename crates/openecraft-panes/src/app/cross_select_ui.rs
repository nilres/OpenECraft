//! Cross selection between the page and the panel layout (`openecraft_core::cross_select`):
//! Cross-select mode keeps the selections of the schematic, the panel layout and its
//! 3D view in step, in both directions and across the windows of panes; Show in
//! schematic, Show in panel layout and Show in 3D view go to the counterpart, and a
//! double-click does where the user chose it. What one view deletes is taken out of the
//! selection of the others at once.

use openecraft_core::cross_select::LayoutPick;

/// The page shown (its id) and what is selected on it.
pub type PageSelection = (u64, Vec<u64>);

/// The selections of the page and of the panel layout.
pub type Selections = (PageSelection, LayoutPick);

/// The selections of the views when they were last compared.
#[derive(Default)]
pub struct CrossState {
    /// What the selection of the page is in the panel layout, with what it was worked
    /// out for: the page, the selection, the analysis.
    pub page_pick: Option<((PageSelection, u64), LayoutPick)>,
    /// The selections as last kept in step: the page (its id, the selection) and the
    /// panel layout.
    pub last: Option<Selections>,
    /// The selections the probe was last taken from, kept in every mode.
    pub probe_seen: Option<Selections>,
    /// The device probed when the frame before ended (`probe_repaint`).
    pub probe_drawn: Option<String>,
    /// The project revision the selections were last checked against.
    pub rev: u64,
}

/// Which of the two views changed its selection since they were last in step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    Nothing,
    Page,
    Layout,
}

/// What changed between `last` and now: a selection of the page (another page shown with
/// nothing selected is no change), otherwise the one of the panel layout; with nothing
/// compared yet the page's selection, if any.
pub fn changed(last: Option<&Selections>, page: &PageSelection, layout: &LayoutPick) -> Changed {
    match last {
        None if page.1.is_empty() => Changed::Nothing,
        None => Changed::Page,
        Some((p, _)) if p != page && (p.0 == page.0 || !page.1.is_empty()) => Changed::Page,
        Some((_, l)) if l != layout => Changed::Layout,
        _ => Changed::Nothing,
    }
}
