//! Numbering dialogs: device tags (format, start, scope, preview) and pages.

use openecraft_core::numbering::{DeviceNumbering, PageNumbering};

#[derive(Default)]
pub struct NumberingUi {
    pub show_devices: bool,
    pub show_pages: bool,
    pub devices: DeviceNumbering,
    pub pages: PageNumbering,
    /// Only the current page instead of the whole project.
    pub current_page: bool,
    /// Letters filter as typed (`K, Q`).
    pub letters: String,
}
