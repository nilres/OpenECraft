//! The Messages pane (the messages of the project check as a sortable table with
//! filters, accepting, levels) and the check settings (checks switched off, changed
//! levels, accepted messages).

use openecraft_i18n::tr;
use openecraft_core::issue::Issue;
use openecraft_core::model::checks::Level;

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
    Accept(Issue, bool),
    Level(String, Option<Level>),
    Disable(String),
    /// The AI assistant explains the message.
    Ask(Issue),
}
