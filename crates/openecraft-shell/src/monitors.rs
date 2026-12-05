//! Workspaces per monitor setup: the places of the windows and panes are kept in one
//! JSON file per setup (the monitors that are connected), as the user moves them, and
//! the file of a setup comes back when the monitors change (a monitor is unplugged or
//! plugged in again). No UI code: the editor feeds in the monitors the system reports
//! and a place for the files (`Files`).

use crate::pane_windows::WindowPlace;
use crate::workspaces::Layout;

/// A monitor in pixels of the system (position of its top left corner and size).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Monitor {
    /// Whether the pixel is on the monitor.
    pub fn holds(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x as f32 && p[1] >= self.y as f32 && p[0] < (self.x + self.w as i32) as f32 && p[1] < (self.y + self.h as i32) as f32
    }
}

/// The key of a setup: size and place of every monitor, in the same order whatever
/// order the system lists them in. Empty for no monitors. Fit for a file name.
pub fn setup_key(monitors: &[Monitor]) -> String {
    let mut parts: Vec<String> = monitors.iter().map(|m| format!("{}x{}at{}_{}", m.w, m.h, m.x, m.y)).collect();
    parts.sort();
    parts.join("+")
}

/// The file of a setup.
pub fn file_name(key: &str) -> String {
    format!("workspace-{key}.json")
}

/// What to tell the main window to put it where a workspace file has it, within the
/// monitors that exist now (`ppp`: its pixels per point now); nothing for no place.
pub fn main_window_commands(place: &WindowPlace, monitors: &[Monitor], ppp: f32) -> Vec<egui::ViewportCommand> {
    let Some(mut g) = place.geometry else { return Vec::new() };
    let moved = g.clamp(monitors, 0);
    let [x, y] = g.position(ppp);
    let mut sent = vec![egui::ViewportCommand::Fullscreen(false), egui::ViewportCommand::Maximized(false)];
    sent.push(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
    sent.push(egui::ViewportCommand::InnerSize(egui::vec2(g.size[0], g.size[1])));
    if !moved && place.fullscreen {
        sent.push(egui::ViewportCommand::Fullscreen(true));
    } else if !moved && place.maximized {
        sent.push(egui::ViewportCommand::Maximized(true));
    }
    sent
}

/// Where the files of the setups are kept.
pub trait Files {
    fn read(&self, name: &str) -> Option<String>;
    fn write(&mut self, name: &str, text: &str);
}

/// Follows the monitors: keeps the arrangement of the editor in the file of the
/// setup and gives back the file of a setup that comes again.
#[derive(Debug, Default)]
pub struct Follower {
    key: Option<String>,
    /// What the file of the setup holds.
    saved: String,
}

impl Follower {
    /// Every frame or so, with the monitors now and the arrangement of the editor now.
    /// The arrangement is written when it changed, but not in the call that finds
    /// another setup: the file of a setup keeps the places from before a monitor went
    /// away, when the system moved the windows. Returns the layout of the file when
    /// the setup is another than the one before and its file exists; the first call
    /// sets the setup the editor started in.
    pub fn update(&mut self, monitors: &[Monitor], files: &mut dyn Files, current: &mut dyn FnMut() -> Layout) -> Option<Layout> {
        let key = setup_key(monitors);
        if key.is_empty() {
            return None;
        }
        if self.key.as_deref() == Some(&key) {
            let mut layout = current();
            layout.name = key.clone();
            let text = serde_json::to_string_pretty(&layout).unwrap_or_default();
            if text != self.saved {
                files.write(&file_name(&key), &text);
                self.saved = text;
            }
            return None;
        }
        self.key = Some(key.clone());
        self.saved.clear();
        let text = files.read(&file_name(&key))?;
        let layout = serde_json::from_str::<Layout>(&text).ok()?;
        self.saved = text;
        Some(layout)
    }
}

#[cfg(test)]
mod tests;
