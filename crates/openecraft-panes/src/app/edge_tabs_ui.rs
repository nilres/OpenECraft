//! Panes hidden to an edge of the dock (auto hide, see `crate::dock::Hidden`): a strip of
//! tabs on each edge with hidden panes, and the hidden pane shown over the dock while
//! the pointer is over its tab or over it (`crate::dock::Peek`).


/// Width of the strip of edge tabs.
pub const STRIP: f32 = 22.0;

/// The layer of the hidden pane shown over the dock.
pub fn peek_id() -> egui::Id {
    egui::Id::unique("edge_peek")
}
