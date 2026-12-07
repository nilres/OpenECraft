//! Report a bug (Help, the quick access row): the form of `openecraft_ui::bug_report`
//! in a dialog, with the technical details of the editor: what is open, how much the
//! project holds and the last messages, but no names or contents of the project.

use openecraft_ui::bug_report::{self};
use std::fmt::Write as _;

/// The last messages of the session a report lists, each cut to `MESSAGE_CHARS`.
pub const REPORT_MESSAGES: usize = 8;
pub const MESSAGE_CHARS: usize = 300;

/// What the details say about the open project: counts only.
pub struct ProjectFacts {
    pub pages: usize,
    pub page: usize,
    pub page_kind: String,
    pub devices: usize,
    pub connections: usize,
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
    pub unsaved: bool,
    pub shared: bool,
}

/// The editor's part of the technical details (Markdown).
pub fn details(facts: &ProjectFacts, shell: &[(&str, String)], plugins: &[String], messages: &[(crate::style::Level, String)]) -> String {
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut out = String::new();
    for (name, value) in shell {
        let _ = writeln!(out, "- {name}: {value}");
    }
    let _ = writeln!(out, "- External plugins: {}", if plugins.is_empty() { "none".to_string() } else { plugins.join(", ") });
    let _ = write!(
        out,
        "\n### Project\n- Pages: {} (current: {} of {}, {})\n- Devices: {}\n- Connections: {}\n- Check: {} errors, {} warnings, {} notes\n- Unsaved changes: {}\n- Shared on a project server: {}\n",
        facts.pages,
        facts.page + 1,
        facts.pages,
        facts.page_kind,
        facts.devices,
        facts.connections,
        facts.errors,
        facts.warnings,
        facts.notes,
        yes(facts.unsaved),
        yes(facts.shared),
    );
    let shown = messages.len().min(REPORT_MESSAGES);
    if shown == 0 {
        out.push_str("\n### Messages\nnone\n");
    } else {
        let _ = writeln!(out, "\n### Messages (last {shown} of {})", messages.len());
        for (level, text) in &messages[messages.len() - shown..] {
            let mut text: String = bug_report::hide_home(text).replace('\n', " ");
            if text.chars().count() > MESSAGE_CHARS {
                text = format!("{}…", text.chars().take(MESSAGE_CHARS).collect::<String>());
            }
            let _ = writeln!(out, "- {level:?}: {text}");
        }
    }
    out
}
