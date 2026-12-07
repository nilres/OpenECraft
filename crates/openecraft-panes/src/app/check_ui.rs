//! The Messages pane (the messages of the project check as a sortable table with
//! filters, accepting, levels) and the check settings (checks switched off, changed
//! levels, accepted messages).

use openecraft_i18n::tr;
use super::{edit_copy, plugins_ui};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::issue::Issue;
use openecraft_core::model::checks::{CheckSettings, Level};
use serde_json::json;

pub struct CheckUi {
    pub show_settings: bool,
    pub errors: bool,
    pub warnings: bool,
    pub notes: bool,
    pub accepted: bool,
    pub current_page: bool,
    pub filter: String,
    /// Column sorted by and descending.
    pub sort: (usize, bool),
}

impl Default for CheckUi {
    fn default() -> Self {
        CheckUi { show_settings: false, errors: true, warnings: true, notes: true, accepted: false, current_page: false, filter: String::new(), sort: (0, false) }
    }
}

pub fn level_title(l: Level) -> &'static str {
    match l {
        Level::Error => tr("Error"),
        Level::Warning => tr("Warning"),
        Level::Info => tr("Note"),
        Level::Off => tr("Off"),
    }
}

pub enum Action {
    Jump(usize, u64),
    /// A message of the panel layout checks: the layout view comes to the front.
    ShowLayout,
    /// A change of the check settings: one undo step ([`check_step`]).
    Edit(Step),
    /// The AI assistant explains the message.
    Ask(Issue),
}

/// A click of the Messages pane or the check settings that changes the project.
pub enum Step {
    /// Accepts the message (`true`) or takes the acceptance back, by the user on the date.
    Accept { issue: Issue, on: bool, user: String, date: String },
    /// Takes the acceptance of the message with the fingerprint back (the list of accepted messages).
    Unaccept(String),
    /// The level of a kind of message (its code); `None`: as the check defines it.
    Level(String, Option<Level>),
    /// Switches the check of the name on or off.
    Check(String, bool),
    /// Takes the acceptance of the messages (by fingerprint) back, as the check no longer reports them.
    RemoveStale(Vec<String>),
    /// Takes the checks switched off and the message levels of a check scheme file (its text).
    ApplyScheme(String),
}

/// The settings `after` (the project's, with a note typed) instead of the project's, as an edit that stays open while the
/// user types: one undo step at the commit after the gesture.
pub fn open_check_settings(session: &mut Session, after: CheckSettings) -> Result<(), String> {
    if after == session.prj.check_settings {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::check_settings(session.prj.check_settings.clone()), FieldValue::check_settings(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step (an edit still open, a note typed, is committed first). Accepting, the
/// message levels and switching a check on or off run the commands of the check settings plugin, which gives an
/// error, and changes nothing, when the plugin is switched off; taking back what no check reports any more and
/// importing a check scheme have no command and are steps of the pane.
pub fn check_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<(), String> {
    match step {
        Step::Accept { issue, on, user, date } => {
            let args = json!({ "fingerprint": issue.fingerprint(), "accept": on, "message": issue.message(), "user": user, "date": date });
            plugins_ui::run_named(session, plugins, "accept_message", args).map(|_| ())
        }
        Step::Unaccept(fingerprint) => plugins_ui::run_named(session, plugins, "accept_message", json!({ "fingerprint": fingerprint, "accept": false })).map(|_| ()),
        Step::Level(code, level) => {
            let level = match level {
                Some(Level::Error) => "error",
                Some(Level::Warning) => "warning",
                Some(Level::Info) => "info",
                Some(Level::Off) => "off",
                None => "default",
            };
            plugins_ui::run_named(session, plugins, "set_message_level", json!({ "code": code, "level": level })).map(|_| ())
        }
        Step::Check(name, enabled) => plugins_ui::run_named(session, plugins, "set_check", json!({ "name": name, "enabled": enabled })).map(|_| ()),
        Step::ApplyScheme(json) => edit_copy(session, "import_check_scheme", |prj| openecraft_core::checks::apply_scheme(prj, &json)),
        Step::RemoveStale(ids) => edit_copy(session, "remove_stale_accepted", |prj| {
            prj.check_settings.accepted.retain(|a| !ids.contains(&a.id));
            Ok(())
        }),
    }
}
