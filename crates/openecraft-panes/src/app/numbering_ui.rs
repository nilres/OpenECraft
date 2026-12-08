//! Numbering dialogs: device tags (format, start, scope, preview) and pages.

use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::numbering::{DeviceNumbering, PageNumbering};
use openecraft_core::structure;
use openecraft_i18n::tr_fmt;
use serde_json::json;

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

/// The names of the pages `rows` (the full names, which the commands find a page by); a row the project no longer
/// has is an error.
fn page_names(session: &Session, rows: &[usize]) -> Result<Vec<String>, String> {
    rows.iter().map(|&i| session.prj.pages.get(i).map(structure::page_full_name).ok_or_else(|| tr_fmt!("No page {}", i + 1))).collect()
}

/// Numbers the device tags as `opts` says by the command `renumber_devices` of the devices plugin, as one undo step
/// after an edit still open; with the plugin switched off, or when the command refuses (a placeholder it does not
/// know), nothing changes. Gives how many tags changed.
pub fn number_devices(session: &mut Session, plugins: &Plugins, opts: &DeviceNumbering) -> Result<usize, String> {
    let pages = page_names(session, &opts.pages)?;
    let mut args = json!({ "format": opts.format, "start": opts.start, "step": opts.step, "letters": opts.letters.join(","), "terminals": !opts.skip_terminals });
    if !pages.is_empty() {
        args["pages"] = pages.join(",").into();
    }
    let answer = super::plugins_ui::run_named(session, plugins, "renumber_devices", args)?;
    Ok(answer["renamed"].as_array().map_or(0, Vec::len))
}

/// Numbers the pages as `opts` says by the command `renumber_pages` of the pages plugin, as one undo step after an
/// edit still open. Gives how many pages got a new name.
pub fn number_pages(session: &mut Session, plugins: &Plugins, opts: &PageNumbering) -> Result<usize, String> {
    let pages = page_names(session, &opts.pages)?;
    let mut args = json!({ "start": opts.start, "step": opts.step, "per_structure": opts.per_structure, "subpages": opts.subpages, "sections": opts.sections });
    if !pages.is_empty() {
        args["pages"] = pages.join(",").into();
    }
    let answer = super::plugins_ui::run_named(session, plugins, "renumber_pages", args)?;
    Ok(answer["renamed"].as_u64().unwrap_or(0) as usize)
}
