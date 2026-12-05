//! Workspaces per monitor setup (see `crate::monitors`): the arrangement of the editor is
//! kept in one JSON file per setup of the monitors, and the file of a setup comes back
//! when a monitor is unplugged or plugged in again. The logic is in the library; this
//! feeds it the monitors of the system and the files of the data folder.

use super::*;
use crate::monitors::{Files, Follower, Monitor};
use crate::pane_windows::{Geometry, WindowPlace};

/// The files of the setups in a folder of the data of the app.
struct Folder(String);

impl Files for Folder {
    fn read(&self, name: &str) -> Option<String> {
        let bytes = openecraft_ui::io::read_file(&format!("{}/{name}", self.0)).ok()?;
        String::from_utf8(bytes).ok()
    }

    fn write(&mut self, name: &str, text: &str) {
        let _ = openecraft_ui::io::write_file(&format!("{}/{name}", self.0), text.as_bytes());
    }
}

/// Follows the monitors of the system (desktop; the browser has one setup).
#[derive(Debug, Default)]
pub(super) struct MonitorSetups {
    follower: Follower,
    /// Frames until the monitors are asked again.
    wait: u8,
    /// Where the main window was last when it was neither maximized nor full screen.
    normal: Option<Geometry>,
}

/// Frames between two questions to the system for its monitors.
const EVERY: u8 = 15;

/// Frames to leave the main window alone after it was put in its place.
const AFTER_RESTORE: u8 = 60;

impl App {
    /// Every frame: keeps the places of the windows in the file of the setup and
    /// restores the file of a setup that comes back.
    pub(super) fn follow_monitors(&mut self, ctx: &egui::Context) {
        if !self.own_windows {
            return;
        }
        if self.monitor_setups.wait > 0 {
            self.monitor_setups.wait -= 1;
            return;
        }
        self.monitor_setups.wait = EVERY;
        // Only where the system lists its monitors: the size of one monitor beside the
        // window changes with the zoom of the UI and would tell setups apart wrongly.
        let monitors: Vec<Monitor> = openecraft_ui::io::monitors().into_iter().map(|[x, y, w, h]| Monitor { x, y, w: w.max(0) as u32, h: h.max(0) as u32 }).collect();
        let Some(folder) = openecraft_ui::io::data_folder("workspaces").filter(|_| !monitors.is_empty()) else { return };
        let (outer, inner, maximized, fullscreen, minimized, ppp) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized == Some(true), v.fullscreen == Some(true), v.minimized == Some(true), i.pixels_per_point)
        });
        if let (Some(o), Some(i), false, false, false) = (outer, inner, maximized, fullscreen, minimized) {
            self.monitor_setups.normal = Some(Geometry::of([o.min.x, o.min.y], [i.width(), i.height()], ppp));
        }
        let main = WindowPlace { geometry: self.monitor_setups.normal, maximized, fullscreen };
        let mut files = Folder(folder);
        let mut follower = std::mem::take(&mut self.monitor_setups.follower);
        let restored = follower.update(&monitors, &mut files, &mut || {
            let mut layout = self.current_layout("");
            layout.main_window = Some(main);
            layout
        });
        self.monitor_setups.follower = follower;
        if let Some(layout) = restored {
            for c in self.restore_setup(&layout, &monitors, ppp) {
                ctx.send_viewport_cmd(c);
            }
        }
    }

    /// Puts the places of a setup back: only the windows, the workspace, ribbon and
    /// navigator tab stay as they are. Returns the commands for the main window.
    pub(super) fn restore_setup(&mut self, layout: &openecraft_shell::workspaces::Layout, monitors: &[Monitor], ppp: f32) -> Vec<egui::ViewportCommand> {
        if layout.workspace == self.workspace.key() {
            self.apply_windows(layout);
        } else {
            // Written in another workspace: its arrangement goes to that workspace, and
            // only the windows of the projects, open in every workspace, are placed here.
            if let (Some(w), Some(tree)) = (Workspace::from_key(&layout.workspace), crate::dock::from_json(&layout.dock)) {
                self.docks.insert(w, tree);
            }
            let mut projects = self.shell.windows.take_projects();
            crate::pane_windows::PaneWindows::place_projects(&mut projects, &layout.project_windows);
            self.shell.windows.adopt(projects);
        }
        self.shell.windows.clamp(monitors);
        let Some(place) = layout.main_window else { return Vec::new() };
        self.monitor_setups.normal = place.geometry;
        self.monitor_setups.wait = AFTER_RESTORE;
        crate::monitors::main_window_commands(&place, monitors, ppp)
    }
}

#[cfg(test)]
mod tests;
