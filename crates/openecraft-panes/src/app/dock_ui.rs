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


