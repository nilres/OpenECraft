//! The windows of panes (see `crate::pane_windows`): each one a window of the system
//! (an egui viewport) that the user moves to another monitor, maximizes or shows full
//! screen; in the browser egui draws them as windows inside the page. Gather windows
//! and full screen.

use crate::pane_windows::{Geometry, PaneWindow};

/// Frames a window that opens again has to get to its place (`Placed::settle`).
pub const SETTLE_FRAMES: u8 = 30;
/// Frames after it was maximized or made full screen again before its state is read.
pub const HOLD_FRAMES: u8 = 10;

/// Where a window of panes was put when it opened. Its viewport is given the same
/// place every frame, so that egui does not move it back while the user moves it.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// Outer position and inner size in points given to its viewport.
    pub at: [f32; 4],
    /// Frames left to move the window to its geometry: the system opens a window with
    /// the scale of the monitor it opens on, the geometry may be on a monitor with
    /// another one. Then it is maximized or full screen as it was.
    pub settle: u8,
    /// Frames left before the state of the window is read again (the system takes a
    /// moment to maximize it).
    pub hold: u8,
    /// The frame it was last shown in: a window not shown for a frame was closed by
    /// egui and opens again where it was last.
    pub frame: u64,
}

/// What a window of the system reports of itself.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub outer: Option<egui::Rect>,
    pub inner: Option<egui::Rect>,
    pub maximized: Option<bool>,
    pub fullscreen: Option<bool>,
    pub minimized: Option<bool>,
    pub pixels_per_point: f32,
}

/// eframe notes where the main window is before `App::save`, also while it is
/// minimized: Windows has it at -32000 then, without a size, and it would open there
/// (or tiny). What eframe noted before it was minimized is kept instead.
#[derive(Debug, Default)]
pub struct MainWindow {
    pub minimized: bool,
    pub noted: Option<String>,
}

impl MainWindow {
    /// The key of eframe for the main window.
    pub const KEY: &str = "window";

    pub fn new(storage: Option<&dyn eframe::Storage>) -> MainWindow {
        MainWindow { minimized: false, noted: storage.and_then(|s| s.get_string(Self::KEY)) }
    }

    /// Every frame of the main window.
    pub fn watch(&mut self, ctx: &egui::Context) {
        self.minimized = ctx.input(|i| i.viewport().minimized == Some(true));
    }

    /// In `App::save`, after eframe noted the main window.
    pub fn keep(&mut self, storage: &mut dyn eframe::Storage) {
        match (&self.noted, self.minimized) {
            (Some(noted), true) => storage.set_string(Self::KEY, noted.clone()),
            (_, false) => self.noted = storage.get_string(Self::KEY),
            (None, true) => {}
        }
    }
}

pub fn viewport_id(id: u32) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("pane_window", id))
}

/// After a frame of a window of the system: moves a window that opened again to its
/// place, then maximizes it or makes it full screen as it was; afterwards notes where
/// the user put it, so that it opens there when the app starts again. The commands for
/// the window.
pub fn follow_window(w: &mut PaneWindow, placed: &mut Placed, s: Shown) -> Vec<egui::ViewportCommand> {
    let mut sent = Vec::new();
    // A minimized window has no place and does not tell whether it was maximized.
    if s.minimized == Some(true) {
        return sent;
    }
    if placed.settle > 0 {
        placed.settle -= 1;
        let there = match (w.geometry, s.outer, s.inner) {
            (Some(g), Some(o), Some(i)) => {
                let there = g.holds([o.min.x, o.min.y], [i.width(), i.height()], s.pixels_per_point);
                if !there {
                    let [x, y] = g.position(s.pixels_per_point);
                    sent.push(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
                    sent.push(egui::ViewportCommand::InnerSize(egui::vec2(g.size[0], g.size[1])));
                }
                there
            }
            // The system does not tell where its windows are (Wayland).
            _ => true,
        };
        if there || placed.settle == 0 {
            placed.settle = 0;
            if w.fullscreen {
                sent.push(egui::ViewportCommand::Fullscreen(true));
            } else if w.maximized {
                sent.push(egui::ViewportCommand::Maximized(true));
            }
            placed.hold = if w.fullscreen || w.maximized { HOLD_FRAMES } else { 0 };
        }
        return sent;
    }
    if placed.hold > 0 {
        placed.hold -= 1;
        return sent;
    }
    w.maximized = s.maximized.unwrap_or(w.maximized);
    w.fullscreen = s.fullscreen.unwrap_or(w.fullscreen);
    // The place to come back to: the one before it was maximized.
    if let (Some(o), Some(i), false, false) = (s.outer, s.inner, w.maximized, w.fullscreen) {
        w.geometry = Some(Geometry::of([o.min.x, o.min.y], [i.width(), i.height()], s.pixels_per_point));
    }
    sent
}
