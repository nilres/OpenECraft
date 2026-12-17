//! Integration window: exchange with ERP, PDM, PLM, ECAD, MCAD, procurement and
//! wiring machines through the connectors of the integration layer. Imports are shown
//! as a list of changes (conflicts unchecked) and the checked ones are taken over.

use super::{edit_copy, plugins_ui};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::Project;
use openecraft_i18n::tr;
use openecraft_integration::integration::{self, Change, Connector, Preview, Profile};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Exchange,
    Profiles,
    Linked,
    Log,
}

/// A file of another system that was read.
pub struct Import {
    pub connector: usize,
    pub name: String,
    pub text: String,
    pub mapping: BTreeMap<String, String>,
    pub preview: Result<Preview, String>,
    /// History revision the preview was computed for.
    pub rev: u64,
    pub checked: BTreeSet<usize>,
}

#[derive(Default)]
pub struct IntegrationUi {
    pub open: bool,
    pub tab: Tab,
    pub connector: usize,
    /// Profile whose column mapping imports use, empty for none.
    pub profile: String,
    pub import: Option<Import>,
    pub new_profile: String,
}

pub enum Action {
    Export,
    ExportExchange,
    Import,
    Apply,
    Discard,
    AddProfile,
    RemoveProfile(usize, String),
}

/// A click of the Integration pane that changes the project.
pub enum Step {
    /// Writes the file for the connector: the values of the export become the baseline of later imports and the
    /// exchange is logged.
    Export(&'static Connector, String),
    /// Takes the changes of an import over (checked conflicts overwrite) on the date.
    Apply(&'static Connector, Vec<Change>, String),
    /// A profile of the name for the connector, without a mapping.
    AddProfile(String, &'static str),
    /// Removes the profile in the row, if it still has the name.
    RemoveProfile(usize, String),
}

/// What a [`Step`] gives back.
#[derive(Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// The text of the file an export wrote.
    Text(String),
    /// The number of values an import took over.
    Count(usize),
}

/// Runs `f` on a copy of the project with the analysis the connectors read, as one undo step named `command` (an edit
/// still open is committed first). The analysis is made from the project as the step finds it; it is moved out of the
/// session while the step runs, so the copy `edit_copy` makes is the only one.
fn edit_with_analysis<R>(session: &mut Session, plugins: &Plugins, command: &str, f: impl FnOnce(&mut Project, &Analysis) -> R) -> Result<R, String> {
    if session.has_open_ops() {
        session.commit(true);
    }
    session.analysis_now(plugins);
    let analysis = std::mem::take(&mut session.analysis);
    let mut done = None;
    let result = edit_copy(session, command, |prj| {
        done = Some(f(prj, &analysis));
        Ok(())
    });
    session.analysis = analysis;
    result?;
    done.ok_or_else(|| "the step did not run".to_string())
}

/// Runs the click `step` as one undo step. Adding a profile runs the command `set_integration_profile` of the integration
/// plugin, which gives an error, and changes nothing, when the plugin is switched off; the others have no command that
/// does exactly this (the command trims names and removes by name) and are steps of the pane, addressing the row.
pub fn integration_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Done, String> {
    match step {
        Step::Export(c, date) => edit_with_analysis(session, plugins, "export_integration", |prj, an| integration::export(prj, an, c, &date)).map(Done::Text),
        Step::Apply(c, changes, date) => edit_with_analysis(session, plugins, "import_integration", |prj, an| integration::apply(prj, an, c, &changes, true, &date)).map(Done::Count),
        Step::AddProfile(name, connector) => {
            let name = name.trim();
            if name.is_empty() || session.prj.integration.profile(name).is_some() {
                return Err(tr("A profile needs a name that no other profile has").to_string());
            }
            plugins_ui::run_named(session, plugins, "set_integration_profile", json!({ "name": name, "connector": connector })).map(|_| Done::Nothing)
        }
        Step::RemoveProfile(row, name) => edit_copy(session, "remove_integration_profile", |prj| {
            if prj.integration.profiles.get(row).is_none_or(|p| p.name != name) {
                return Err(tr("The profile is not there any more").to_string());
            }
            prj.integration.profiles.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
    }
}

/// The profile in `row` as `edited` (its mapping typed), as an edit that stays open while the user types: one undo step
/// at the commit after the gesture. The row must still hold the profile of that name and connector.
pub fn open_profile(session: &mut Session, row: usize, edited: Profile) -> Result<(), String> {
    let before = session.prj.integration.clone();
    let Some(old) = before.profiles.get(row) else { return Err(tr("The profile is not there any more").to_string()) };
    if old == &edited {
        return Ok(());
    }
    if (&old.name, &old.connector) != (&edited.name, &edited.connector) {
        return Err(tr("The profile is not there any more").to_string());
    }
    let mut after = before.clone();
    after.profiles[row] = edited;
    let op = TypedOp::set_field(FieldValue::integration(before), FieldValue::integration(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}
