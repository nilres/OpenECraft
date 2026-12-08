//! Project management window: project database (folders, search, batch changes of
//! project properties, verification of many projects), subprojects, options that
//! show or hide model content, archives and the verification of the open project.

use openecraft_i18n::tr;
use openecraft_core::projects::{self, Database, Entry};
use openecraft_core::issue::Severity;
use openecraft_core::verify;
use egui::{Color32, RichText};
use openecraft_ui::io as fs;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Database,
    Subprojects,
    Options,
    Archive,
    Verification,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BatchOp {
    #[default]
    Set,
    Remove,
    Replace,
    Rename,
}

impl BatchOp {
    pub fn title(self) -> &'static str {
        match self {
            BatchOp::Set => tr("Set value"),
            BatchOp::Remove => tr("Remove property"),
            BatchOp::Replace => tr("Replace text"),
            BatchOp::Rename => tr("Rename property"),
        }
    }
}

#[derive(Default)]
pub struct ProjectsUi {
    pub open: bool,
    pub tab: Tab,
    /// Stored by the app.
    pub db: Database,
    pub query: String,
    /// Files of the selected entries.
    pub selected: BTreeSet<String>,
    pub verify_scan: bool,
    pub op: BatchOp,
    pub key: String,
    /// Value to set, text to find or new property name.
    pub value: String,
    pub with: String,
    pub log: Vec<String>,
    pub sub_name: String,
    pub sub_description: String,
    pub sub_structure: String,
    pub sub_pages: BTreeSet<u64>,
    pub new_option: String,
    pub comment: String,
    pub pdf: bool,
    pub compact: bool,
    pub result: Option<verify::Verification>,
    pub repaired: Vec<String>,
    /// What the copies of the selected projects hold.
    pub copy_scope: openecraft_core::project_copy::Scope,
}

pub enum Action {
    Open(String),
    Goto(usize, u64),
    Notify(String),
    Extract,
    Insert,
    OpenArchive,
    Archive,
    Batch(Vec<String>),
    /// Copies the selected projects into a folder.
    Copy(Vec<String>),
}

pub fn scan(folder: &str, verify: bool) -> Vec<Entry> {
    fs::files_in(folder, projects::is_project_file).into_iter().map(|p| Entry::load(&p, verify.then_some(openecraft_analysis::checked_analysis as verify::Analyse))).collect()
}

pub fn severity_icon(ui: &egui::Ui, s: Severity) -> RichText {
    match s {
        Severity::Error => RichText::new("⛔").color(crate::style::error()),
        Severity::Warning => RichText::new("⚠").color(Color32::from_rgb(220, 160, 0)),
        Severity::Info => RichText::new("ℹ").color(ui.visuals().weak_text_color()),
    }
}
