//! The title bar of the main window drawn by the app (`openecraft_ui::io::OWN_TITLE_BAR`):
//! the main window has no frame of the system, the windows of panes keep theirs. The
//! quick access row is the title bar: dragging it moves the window, a double click
//! maximizes it, its right end has minimize, maximize and close; the edges of the
//! window resize it.

use super::*;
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
    /// Whether the main window has the title bar of the app.
    pub(super) fn own_title_bar(&self) -> bool {
        openecraft_ui::io::OWN_TITLE_BAR && self.own_windows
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

#[cfg(test)]
mod tests;
