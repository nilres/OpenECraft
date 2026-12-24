//! The docked panes (see `crate::dock`): every pane drawn by the app, its tab title,
//! the pane menu (split, float, windows, close, help), the page tabs above the page and
//! the panes floating as windows.

use super::*;
use crate::dock::Pane;

/// What the pane menu of a tab bar asked for.
pub enum PaneRequest {
    Show(Pane),
    Float(Pane),
    Close(Pane),
    Help(Pane),
    /// A closed pane (the second) as a tab beside the pane.
    AddNew(Pane, Pane),
    /// Beside its tabs: on the right (`Horizontal`) or below.
    Split(Pane, egui_tiles::LinearDir),
    /// Into a window of its own.
    NewWindow(Pane),
    /// Dragged with Ctrl and let go: into a window of its own there (its place on the
    /// monitors), else floating in the editor.
    Undock(Pane, crate::pane_windows::Geometry),
    /// Into the window of panes with this id.
    MoveTo(Pane, u32),
    /// Out of its window into the main window.
    Back(Pane),
    /// To a tab on its edge of the dock.
    Hide(Pane),
}


/// Draws a tab the way egui_tiles does (the title, the close button, dragging) with
/// the given margin beside the title.
pub struct PlainTab(pub egui::WidgetText, pub f32);

impl egui_tiles::Behavior<Pane> for PlainTab {
    fn pane_ui(&mut self, _ui: &mut egui::Ui, _tile: egui_tiles::TileId, _pane: &mut Pane) -> egui_tiles::UiResponse {
        egui_tiles::UiResponse::None
    }

    fn tab_title_for_pane(&mut self, _pane: &Pane) -> egui::WidgetText {
        self.0.clone()
    }

    fn tab_title_for_tile(&mut self, _tiles: &egui_tiles::Tiles<Pane>, _tile: egui_tiles::TileId) -> egui::WidgetText {
        self.0.clone()
    }

    fn tab_title_spacing(&self, _visuals: &egui::Visuals) -> f32 {
        self.1
    }
}

/// The icon of a pane (of the command that shows it).
pub fn pane_icon(pane: Pane) -> Icon {
    crate::commands::for_pane(pane).map(|c| crate::commands::def(c).icon).unwrap_or(Icon::File)
}



/// Changes the project by `f` on a copy of it as written so far and applies what changed as open ops
/// (`engine::diff`): they join the edit still open, the symbol the page editor has just placed, in its undo
/// step at the next commit. When the ops do not fit nothing changes and the error is given.
fn follow_placing(session: &mut Session, f: impl FnOnce(&mut Project)) -> Result<(), String> {
    let mut next = (*session.prj).clone();
    f(&mut next);
    next.follow_library_ids(&session.prj);
    let ops = openecraft_core::engine::diff(&session.prj, &next);
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(openecraft_core::engine::Op::Typed).collect()).map_err(|e| e.to_string())
}

/// A symbol was placed with a part chosen in the Insert center: the part goes to its device, in the undo
/// step of the placing.
pub fn assign_placed_part(session: &mut Session, db: &openecraft_core::parts::PartsDb, page: usize, id: u64, number: &str) -> Result<(), String> {
    follow_placing(session, |prj| _ = openecraft_core::parts::assign_placed_function_part(prj, db, page, id, number))
}

/// A PLC channel was placed from the symbol library: its card gets the one catalog part that owns its
/// channels, in the undo step of the placing.
pub fn link_placed_channel(session: &mut Session, db: &openecraft_core::parts::PartsDb, page: usize, id: u64) -> Result<(), String> {
    let Some(tag) = session.prj.pages.get(page).and_then(|p| p.symbols.iter().find(|s| s.id == id && s.sym.starts_with("user:ema:"))).map(|s| s.tag.clone()) else { return Ok(()) };
    follow_placing(session, |prj| openecraft_core::parts::link_unassigned_plc_parts(prj, db, Some(&tag)))
}
