//! Project server window and shared editing: opening and saving projects on the
//! project server, locks on pages and on the project data. Changes without a lock
//! request it; changes of what another user has locked are taken back. Local changes
//! replaced by the server's version are kept (`Remote::kept`) to be compared, exported
//! or taken over again.

use openecraft_core::collab::{CopySource, ProjectMeta};
use openecraft_parts::date_time_from_unix;
use openecraft_i18n::{tr, tr_fmt};

/// What the dialog of a server project's properties asks for.
#[derive(Clone, Copy)]
pub enum DraftAction {
    /// Create the copy, or save the changed properties.
    Confirm,
    Reload,
    Close,
}

/// Who created a project on the server and when, and what it was copied from; none
/// if the server has no record (projects of earlier servers).
pub fn created_text(meta: &ProjectMeta, from: Option<&CopySource>) -> Option<String> {
    if meta.created_by.is_empty() && meta.created_at == 0 {
        return None;
    }
    let by = if meta.created_by.is_empty() { tr("Unknown") } else { meta.created_by.as_str() };
    let when = if meta.created_at == 0 { tr("Unknown").to_string() } else { utc(meta.created_at) };
    Some(match from {
        Some(from) => tr_fmt!("{}, {} (copy of {}, revision {})", by, when, from.name, from.revision),
        None => format!("{by}, {when}"),
    })
}

/// What to do with a kept copy of local changes.
#[derive(Clone, Copy)]
pub enum KeptAction {
    Compare,
    TakeOver,
    Export,
    Discard,
}

/// Created by, last changed by and last changed at as the project list shows them:
/// what the server does not know (projects of earlier servers) is named so.
pub fn meta_texts(meta: &ProjectMeta) -> [String; 3] {
    let known = |name: &str| if name.is_empty() { tr("Unknown").to_string() } else { name.to_string() };
    [known(&meta.created_by), known(&meta.changed_by), if meta.changed_at == 0 { tr("Unknown").to_string() } else { utc(meta.changed_at) }]
}

pub fn utc(secs: u64) -> String {
    format!("{} UTC", date_time_from_unix(secs))
}
