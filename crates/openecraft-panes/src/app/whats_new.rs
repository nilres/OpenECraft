//! What is new in OpenECraft: the version history of `CHANGELOG.md` up to this version
//! (Help › Version history: one page per version, grouped by series) and the window
//! that shows the new features once, at the first start after an update. The changes
//! are written in English, as the changelog is.

use super::*;
use openecraft_parts::changelog::{self, Release};
use std::sync::OnceLock;

pub const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The versions up to this one, newest first.
pub fn history() -> &'static [Release] {
    static HISTORY: OnceLock<Vec<Release>> = OnceLock::new();
    HISTORY.get_or_init(|| changelog::history(CHANGELOG, VERSION))
}

/// The versions (indices of [`history`]) the window shows at start: none at the first
/// start of all, else those since the version used last (`seen`; empty: a version
/// before the ones that remember it).
pub fn at_start(first_start: bool, seen: &str) -> Vec<usize> {
    if first_start {
        return Vec::new();
    }
    changelog::new_since(history(), (!seen.is_empty()).then_some(seen), VERSION)
}

/// The name of a version in the history: `0.1.3 – 2026-11-23`.
pub fn title(release: &Release) -> String {
    match &release.date {
        Some(date) => format!("{} – {date}", release.version),
        None => tr_fmt!("{} (in development)", release.version),
    }
}

/// The changes of a version, rendered.
pub fn changes(ui: &mut egui::Ui, release: &Release) {
    let lines: Vec<&str> = release.text.lines().collect();
    super::help_pane::markdown(ui, &lines);
}

/// Shown when the editor does not speak English: the changes are written in English.
pub fn english_note(ui: &mut egui::Ui) {
    if openecraft_i18n::lang() != openecraft_i18n::Lang::En {
        ui.weak(tr("The changes are written in English."));
    }
}
