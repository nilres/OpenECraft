//! Workspaces per monitor setup (see `crate::monitors`): the arrangement of the editor is
//! kept in one JSON file per setup of the monitors, and the file of a setup comes back
//! when a monitor is unplugged or plugged in again. The logic is in the library; this
//! feeds it the monitors of the system and the files of the data folder.

use crate::monitors::{Files, Follower};
use crate::pane_windows::Geometry;

/// The files of the setups in a folder of the data of the app.
pub struct Folder(pub String);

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
pub struct MonitorSetups {
    pub follower: Follower,
    /// Frames until the monitors are asked again.
    pub wait: u8,
    /// Where the main window was last when it was neither maximized nor full screen.
    pub normal: Option<Geometry>,
}

/// Frames between two questions to the system for its monitors.
pub const EVERY: u8 = 15;

/// Frames to leave the main window alone after it was put in its place.
pub const AFTER_RESTORE: u8 = 60;
