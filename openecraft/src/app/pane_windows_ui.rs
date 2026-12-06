//! The windows of panes (see `crate::pane_windows`): each one a window of the system
//! (an egui viewport) that the user moves to another monitor, maximizes or shows full
//! screen; in the browser egui draws them as windows inside the page. Gather windows
//! and full screen.

use super::*;
use super::dock_ui::PaneRequest;
use crate::dock::{self, Pane};
use crate::pane_windows::{Geometry, PaneWindow};

/// Frames a window that opens again has to get to its place (`Placed::settle`).
const SETTLE_FRAMES: u8 = 30;
/// Frames after it was maximized or made full screen again before its state is read.
const HOLD_FRAMES: u8 = 10;

/// Where a window of panes was put when it opened. Its viewport is given the same
/// place every frame, so that egui does not move it back while the user moves it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    /// Outer position and inner size in points given to its viewport.
    at: [f32; 4],
    /// Frames left to move the window to its geometry: the system opens a window with
    /// the scale of the monitor it opens on, the geometry may be on a monitor with
    /// another one. Then it is maximized or full screen as it was.
    settle: u8,
    /// Frames left before the state of the window is read again (the system takes a
    /// moment to maximize it).
    hold: u8,
    /// The frame it was last shown in: a window not shown for a frame was closed by
    /// egui and opens again where it was last.
    frame: u64,
}

/// What a window of the system reports of itself.
#[derive(Clone, Copy, Debug)]
struct Shown {
    outer: Option<egui::Rect>,
    inner: Option<egui::Rect>,
    maximized: Option<bool>,
    fullscreen: Option<bool>,
    minimized: Option<bool>,
    pixels_per_point: f32,
}

/// eframe notes where the main window is before `App::save`, also while it is
/// minimized: Windows has it at -32000 then, without a size, and it would open there
/// (or tiny). What eframe noted before it was minimized is kept instead.
#[derive(Debug, Default)]
pub(super) struct MainWindow {
    minimized: bool,
    noted: Option<String>,
}

impl MainWindow {
    /// The key of eframe for the main window.
    const KEY: &str = "window";

    pub(super) fn new(storage: Option<&dyn eframe::Storage>) -> MainWindow {
        MainWindow { minimized: false, noted: storage.and_then(|s| s.get_string(Self::KEY)) }
    }

    /// Every frame of the main window.
    pub(super) fn watch(&mut self, ctx: &egui::Context) {
        self.minimized = ctx.input(|i| i.viewport().minimized == Some(true));
    }

    /// In `App::save`, after eframe noted the main window.
    pub(super) fn keep(&mut self, storage: &mut dyn eframe::Storage) {
        match (&self.noted, self.minimized) {
            (Some(noted), true) => storage.set_string(Self::KEY, noted.clone()),
            (_, false) => self.noted = storage.get_string(Self::KEY),
            (None, true) => {}
        }
    }
}

pub(super) fn viewport_id(id: u32) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("pane_window", id))
}

impl App {
    /// Opens a pane in a window of its own.
    pub(super) fn open_in_window(&mut self, pane: Pane) {
        if self.in_dock {
            self.deferred.push(Deferred::Window(pane));
            return;
        }
        self.floating.retain(|p| *p != pane);
        // The page goes to the window marked as main working window, if there is one.
        let marked = (pane == Pane::Page).then(|| self.shell.windows.main_window()).flatten();
        let opened = match marked {
            Some(id) => (self.shell.windows.move_to(&mut self.dock, pane, id) || self.shell.windows.find(pane) == Some(id)).then_some(id),
            None => self.shell.windows.open(&mut self.dock, pane),
        };
        if let Some(id) = opened {
            self.raise_window = Some(id);
            if pane.is_document() {
                self.active_doc = pane;
            }
            self.active_pane = Some(pane);
        }
    }

    /// The window in use: the one whose ribbon or keys are being drawn and read, else the
    /// one with the focus (`MAIN_WINDOW` or a window of panes), else (no window of the
    /// system has it) the window of the pane in use.
    pub(super) fn window_in_use(&self) -> u32 {
        self.drawing_window.or(self.focused_window).or_else(|| self.active_pane.and_then(|p| self.shell.windows.find(p))).unwrap_or(crate::pane_windows::MAIN_WINDOW)
    }

    /// The window in use can be marked as main working window: the main window or a
    /// window of panes that is not the window of a project.
    pub(super) fn can_mark_window(&self) -> bool {
        let id = self.window_in_use();
        id == crate::pane_windows::MAIN_WINDOW || self.shell.windows.get(id).is_some_and(|w| w.project().is_none())
    }

    /// Notes the window that has the focus, for `window_in_use`.
    pub(super) fn follow_focused_window(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.raw.viewports.iter().find(|(_, v)| v.focused == Some(true)).map(|(id, _)| *id));
        self.focused_window = focused.and_then(|v| {
            if v == egui::ViewportId::ROOT {
                Some(crate::pane_windows::MAIN_WINDOW)
            } else {
                self.shell.windows.ids().into_iter().find(|w| viewport_id(*w) == v)
            }
        });
    }

    /// The title of a window of panes: the panes it shows.
    pub(super) fn pane_window_title(&self, id: u32) -> String {
        let Some(w) = self.shell.windows.get(id) else { return String::new() };
        let shown = dock::visible(&w.tree);
        let names: Vec<String> = shown.iter().map(|p| self.pane_title(*p).text().to_string()).collect();
        format!("{} – OpenECraft", names.join(" + "))
    }

    /// Draws the tree of a window. Only the tree is out of `windows` meanwhile: the
    /// ribbon above it asks `windows` and `pane_shown` for its commands and tabs.
    fn window_tree_ui(&mut self, ui: &mut egui::Ui, idx: &Index, id: u32) -> Option<PaneRequest> {
        let w = self.shell.windows.get_mut(id)?;
        let mut tree = std::mem::replace(&mut w.tree, egui_tiles::Tree::empty(egui::Id::unique("pane_window_swap")));
        let request = self.tree_ui(ui, idx, &mut tree, Some(id));
        if let Some(w) = self.shell.windows.get_mut(id) {
            w.tree = tree;
        }
        request
    }

    /// Draws the windows of panes of the workspace.
    pub(super) fn pane_windows(&mut self, ctx: &egui::Context, idx: &Index) {
        if std::mem::take(&mut self.raise_main) {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
        if self.shell.windows.is_empty() {
            return;
        }
        let frame = ctx.cumulative_frame_nr();
        let main = ctx.input(|i| i.viewport().outer_rect);
        let fill = ctx.global_style().visuals.panel_fill;
        self.window_placed.retain(|id, _| self.shell.windows.get(*id).is_some());
        for (n, id) in self.shell.windows.ids().into_iter().enumerate() {
            let title = self.pane_window_title(id);
            let Some(w) = self.shell.windows.get_mut(id) else { continue };
            let fresh = || match w.geometry {
                // Where it was last, maximized or full screen once it is there.
                Some(g) => {
                    let [x, y] = g.position(g.pixels_per_point);
                    Placed { at: [x, y, g.size[0], g.size[1]], settle: SETTLE_FRAMES, hold: 0, frame }
                }
                // A new window opens over the main window, a little offset per window.
                None => {
                    let at = main.map_or(egui::pos2(80.0, 80.0), |r| r.min) + egui::vec2(60.0, 60.0) * (n + 1) as f32;
                    let size = main.map_or(egui::vec2(1100.0, 760.0), |r| r.size() * 0.75);
                    Placed { at: [at.x, at.y, size.x, size.y], settle: 0, hold: 0, frame }
                }
            };
            let placed = self.window_placed.entry(id).or_insert_with(fresh);
            if placed.frame + 1 < frame {
                *placed = fresh();
            }
            placed.frame = frame;
            let [x, y, width, height] = placed.at;
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_position([x, y])
                .with_inner_size([width, height])
                .with_min_inner_size([320.0, 240.0])
                // Only the main window has the title bar of the app.
                .with_decorations(true);
            let mut request = None;
            let mut closed = false;
            let mut shown = None;
            // What the ribbon, the keys and the panes of the window ask for waits until
            // the frame is done (`deferred`).
            self.in_dock = true;
            ctx.show_viewport_immediate(viewport_id(id), builder, |ui, class| {
                if class == egui::ViewportClass::EmbeddedWindow {
                    ui.set_min_size(egui::vec2(480.0, 320.0));
                    request = self.window_tree_ui(ui, idx, id);
                    return;
                }
                let vctx = ui.ctx().clone();
                closed = vctx.input(|i| i.viewport().close_requested());
                shown = Some(vctx.input(|i| {
                    let v = i.viewport();
                    Shown { outer: v.outer_rect, inner: v.inner_rect, maximized: v.maximized, fullscreen: v.fullscreen, minimized: v.minimized, pixels_per_point: i.pixels_per_point }
                }));
                // The keys of the commands work in the window too.
                self.drawing_window = Some(id);
                self.window_keys(&vctx);
                // Every window has the ribbon: its commands act on the shared session.
                self.ribbon_window = true;
                egui::Panel::top(("pane_window_ribbon", id)).show(ui, |ui| self.ribbon_bar(ui));
                self.ribbon_window = false;
                self.drawing_window = None;
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(fill)).show(ui, |ui| request = self.window_tree_ui(ui, idx, id));
            });
            self.in_dock = false;
            let Some(w) = self.shell.windows.get_mut(id) else { continue };
            if let (Some(s), Some(placed)) = (shown, self.window_placed.get_mut(&id)) {
                for c in follow_window(w, placed, s) {
                    ctx.send_viewport_cmd_to(viewport_id(id), c);
                }
                if placed.settle > 0 || placed.hold > 0 {
                    ctx.request_repaint();
                }
            }
            // The close button of a tab closed its last pane, or the window's closed them all.
            if closed || w.tree.root().is_none() || w.panes().is_empty() {
                self.shell.windows.discard(&mut self.dock, id);
            }
            if let Some(r) = request {
                self.pane_request(r, Some(id));
            }
        }
        if let Some(id) = self.raise_window.take() {
            if self.shell.windows.get(id).is_some() {
                ctx.send_viewport_cmd_to(viewport_id(id), egui::ViewportCommand::Focus);
            }
        }
    }

    /// Gather windows: the windows of panes come onto the monitor of the main window,
    /// neither maximized nor full screen (a window may be on a monitor that is gone).
    pub(super) fn gather_windows(&mut self, ctx: &egui::Context) {
        let (main, pixels_per_point) = ctx.input(|i| (i.viewport().outer_rect, i.pixels_per_point));
        let at = main.map_or(egui::pos2(40.0, 40.0), |r| r.min);
        let size = main.map_or(egui::vec2(1100.0, 760.0), |r| r.size() * 0.75);
        for (n, w) in self.shell.windows.list.iter_mut().enumerate() {
            let vid = viewport_id(w.id);
            let pos = at + egui::vec2(48.0, 48.0) * (n + 1) as f32;
            ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Focus);
            // The pixels of the main window's monitor: the window moves there in the
            // next frames, whatever the scale of the monitor it is on now.
            w.geometry = Some(Geometry::of([pos.x, pos.y], [size.x, size.y], pixels_per_point));
            w.maximized = false;
            w.fullscreen = false;
            if let Some(placed) = self.window_placed.get_mut(&w.id) {
                placed.settle = SETTLE_FRAMES;
                placed.hold = 0;
            }
        }
        ctx.request_repaint();
    }

    /// Full screen for the window in use (the main window or a window of panes), or
    /// back.
    pub(super) fn toggle_full_screen(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.raw.viewports.iter().find(|(_, v)| v.focused == Some(true)).map(|(id, v)| (*id, v.fullscreen.unwrap_or(false))));
        let (id, full) = focused.unwrap_or_else(|| (egui::ViewportId::ROOT, ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Fullscreen(!full));
    }
}

/// After a frame of a window of the system: moves a window that opened again to its
/// place, then maximizes it or makes it full screen as it was; afterwards notes where
/// the user put it, so that it opens there when the app starts again. The commands for
/// the window.
fn follow_window(w: &mut PaneWindow, placed: &mut Placed, s: Shown) -> Vec<egui::ViewportCommand> {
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

#[cfg(test)]
mod tests;
