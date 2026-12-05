//! The title bar of the main window drawn by the app (`openecraft_ui::io::OWN_TITLE_BAR`):
//! the main window has no frame of the system, the windows of panes keep theirs. The
//! quick access row is the title bar: dragging it moves the window, a double click
//! maximizes it, its right end has minimize, maximize and close; the edges of the
//! window resize it. Settings › Appearance gives the window the title bar of the system
//! back, for graphics drivers that draw a window without it shifted against the mouse
//! pointer (issue #339); the old Intel drivers known to do so get it without asking
//! ([`frame_needed_by_driver`]).

use super::*;
use eframe::glow::{self, HasContext};
use egui::{CursorIcon, Rect, ResizeDirection};

/// Width of the edges that resize the window, in points; corners are twice as long.
const EDGE: f32 = 5.0;

/// The edges and corners of a window of `rect` that resize it: direction, where and
/// the pointer shown there. Corners come first, they take the pointer where they
/// overlap the edges.
fn edges(rect: Rect, edge: f32) -> [(ResizeDirection, Rect, CursorIcon); 8] {
    let (min, max) = (rect.min, rect.max);
    let corner = edge * 2.0;
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1));
    [
        (ResizeDirection::NorthWest, at(min.x, min.y, min.x + corner, min.y + corner), CursorIcon::ResizeNorthWest),
        (ResizeDirection::NorthEast, at(max.x - corner, min.y, max.x, min.y + corner), CursorIcon::ResizeNorthEast),
        (ResizeDirection::SouthWest, at(min.x, max.y - corner, min.x + corner, max.y), CursorIcon::ResizeSouthWest),
        (ResizeDirection::SouthEast, at(max.x - corner, max.y - corner, max.x, max.y), CursorIcon::ResizeSouthEast),
        (ResizeDirection::North, at(min.x + corner, min.y, max.x - corner, min.y + edge), CursorIcon::ResizeNorth),
        (ResizeDirection::South, at(min.x + corner, max.y - edge, max.x - corner, max.y), CursorIcon::ResizeSouth),
        (ResizeDirection::West, at(min.x, min.y + corner, min.x + edge, max.y - corner), CursorIcon::ResizeWest),
        (ResizeDirection::East, at(max.x - edge, min.y + corner, max.x, max.y - corner), CursorIcon::ResizeEast),
    ]
}

impl App {
    /// `--system-title-bar`: the main window was opened with the frame of the system; it
    /// keeps it, and the setting is turned on (and stored) so that later starts do too.
    pub(super) fn keep_system_title_bar(&mut self) {
        self.shell.system_title_bar = true;
        self.decorated = true;
    }

    /// Whether the main window has the title bar of the app.
    pub(super) fn own_title_bar(&self) -> bool {
        self.title_bar_choice() && !self.shell.system_title_bar && !self.driver_frame && !self.ribbon_window
    }

    /// Reads the graphics card and driver once, on the first frame: for bug reports and
    /// to keep the frame of the system for a driver that draws the window shifted
    /// without it.
    pub(super) fn read_graphics(&mut self, gl: Option<&glow::Context>) {
        if self.graphics.is_some() {
            return;
        }
        let Some(gl) = gl else {
            self.graphics = Some("none".into());
            return;
        };
        // SAFETY: plain queries of strings on the context eframe made current for the frame.
        let [vendor, renderer, version] = [glow::VENDOR, glow::RENDERER, glow::VERSION].map(|name| unsafe { gl.get_parameter_string(name) });
        self.graphics = Some(graphics_text(&vendor, &renderer, &version));
        self.driver_frame = frame_needed_by_driver(&vendor, &renderer, &version);
        if self.driver_frame {
            log::info!("the main window keeps the frame of the system for this graphics driver: {vendor}, {renderer}, {version}");
        }
    }

    /// Whether the user can choose the title bar of the main window (Settings ›
    /// Appearance): where the app draws its own.
    pub(super) fn title_bar_choice(&self) -> bool {
        openecraft_ui::io::OWN_TITLE_BAR && self.own_windows
    }

    /// The frame of the system the main window is to get or lose: the setting changed or
    /// the window was opened without the frame the setting wants.
    pub(super) fn decorations_to_send(&mut self) -> Option<bool> {
        if !self.title_bar_choice() {
            return None;
        }
        let decorated = !self.own_title_bar();
        (decorated != self.decorated).then(|| {
            self.decorated = decorated;
            decorated
        })
    }

    /// Gives the main window the title bar the setting asks for.
    pub(super) fn follow_title_bar(&mut self, ctx: &egui::Context) {
        if let Some(decorated) = self.decorations_to_send() {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Decorations(decorated));
        }
    }

    /// The quick access row as title bar, called before its widgets (they take their
    /// clicks, the free room moves the window).
    pub(super) fn title_bar_drag(&self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        // From the top and the left edge of the window: its margin moves it too.
        let row = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), ui.spacing().interact_size.y));
        let bounds = ui.clip_rect();
        let rect = row.with_min_y(bounds.top()).with_min_x(bounds.left()).with_max_x(bounds.right());
        let r = ui.interact(rect, egui::Id::unique("title_bar"), egui::Sense::click_and_drag());
        let ctx = ui.ctx();
        if r.double_clicked() {
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        } else if r.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    /// Minimize, maximize or restore and close at the right end of the title bar (in a
    /// layout from right to left).
    pub(super) fn caption_buttons(&mut self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        let ctx = ui.ctx().clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        // Closing asks about unsaved changes, as the close button of the system did.
        if icons::caption_button(ui, Icon::Close, tr("Close"), true).clicked() {
            self.run(&ctx, Cmd::Quit);
        }
        let (icon, label) = if maximized { (Icon::WindowRestore, tr("Restore down")) } else { (Icon::WindowMaximize, tr("Maximize")) };
        if icons::caption_button(ui, icon, label, false).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if icons::caption_button(ui, Icon::WindowMinimize, tr("Minimize"), false).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        ui.separator();
    }

    /// The title bar alone, while the window shows no ribbon (a project opening).
    pub(super) fn bare_title_bar(&mut self, ui: &mut egui::Ui) {
        if !self.own_title_bar() {
            return;
        }
        egui::Panel::top("bare_title_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                self.title_bar_drag(ui);
                logos::show_openecraft(ui, ui.spacing().interact_size.y);
                ui.label(egui::RichText::new(tr("OpenECraft")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.caption_buttons(ui));
            });
        });
        self.resize_edges(&ui.ctx().clone());
    }

    /// The edges of the main window resize it: it has no frame of the system.
    pub(super) fn resize_edges(&self, ctx: &egui::Context) {
        let (maximized, fullscreen) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
        if !self.own_title_bar() || maximized || fullscreen {
            return;
        }
        for (n, (direction, rect, cursor)) in edges(ctx.content_rect(), EDGE).into_iter().enumerate() {
            egui::Area::new(egui::Id::unique(("resize_edge", n))).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
                let (_, r) = ui.allocate_exact_size(rect.size(), egui::Sense::drag());
                if r.hovered() || r.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                if r.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
            });
        }
    }
}

/// Whether the OpenGL driver draws a window without the frame of the system where the
/// inside of a standard frame would be, shifted against the mouse pointer (#339,
/// egui #2770): Intel's Windows drivers up to build 20.19 (HD Graphics 4400, 4600, 5500
/// and the other chips of 2013 to 2015). The later drivers, from build 21.20 on, and the
/// Mesa drivers of Linux draw it in its place.
fn frame_needed_by_driver(vendor: &str, renderer: &str, version: &str) -> bool {
    let intel = |s: &str| s.to_ascii_lowercase().contains("intel");
    if !intel(vendor) && !intel(renderer) {
        return false;
    }
    // "4.3.0 - Build 20.19.15.4835"
    let Some((_, build)) = version.split_once("Build") else { return false };
    let major = build.trim().split('.').next().and_then(|m| m.trim().parse::<u32>().ok());
    major.is_some_and(|m| m <= 20)
}

/// Vendor, graphics card and OpenGL version with the driver's version (as the driver
/// names them), for bug reports: a window drawn in the wrong place depends on them.
fn graphics_text(vendor: &str, renderer: &str, version: &str) -> String {
    let parts: Vec<&str> = [vendor, renderer].into_iter().map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut text = parts.join(", ");
    let version = version.trim();
    if !version.is_empty() {
        if !text.is_empty() {
            text.push_str(", ");
        }
        // Desktop drivers give the bare number, WebGL and OpenGL ES name themselves.
        if !version.contains("GL") {
            text.push_str("OpenGL ");
        }
        text.push_str(version);
    }
    let mut text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    if text.is_empty() {
        text = "unknown".into();
    }
    text
}

#[cfg(test)]
mod tests;
