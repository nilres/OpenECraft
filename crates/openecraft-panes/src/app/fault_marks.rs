//! Marks of the pages and devices with errors or warnings of the project check in the Pages and
//! Devices panes (roadmap F15.4). Notes and accepted messages give no mark.

use super::errors_warnings;
use crate::session::Session;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The open errors and warnings of an object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    pub errors: usize,
    pub warnings: usize,
}

impl Faults {
    /// The mark behind the title of the object, in the colour of its worst message.
    pub fn mark(self, style: egui::TextFormat) -> (&'static str, egui::TextFormat) {
        ("!", egui::TextFormat { color: if self.errors > 0 { crate::style::error() } else { crate::style::warning() }, ..style })
    }

    pub fn text(self) -> String {
        errors_warnings(self.errors, self.warnings)
    }
}

/// The faults of the pages by their id and of the devices by their tag.
#[derive(Clone, Debug, Default)]
pub struct FaultMarks {
    /// What they were made of.
    of: u64,
    pages: HashMap<u64, Faults>,
    devices: HashMap<String, Faults>,
}

impl FaultMarks {
    /// Follows the messages of the session. While they are of an earlier state of the project the marks stay as
    /// they are: the places of those messages may be other pages now.
    pub fn follow(&mut self, session: &Session) {
        if !session.issues_current() {
            return;
        }
        let of = stamp(session.prj.generation(), &session.analysis.issues);
        if self.of != of {
            *self = FaultMarks { of, ..FaultMarks::of(&session.prj, &session.analysis.issues) };
        }
    }

    fn of(prj: &Project, issues: &[Issue]) -> FaultMarks {
        let mut marks = FaultMarks::default();
        for issue in issues.iter().filter(|i| counts(i)) {
            let Some((page, item)) = issue.target else { continue };
            let Some(page) = prj.pages.get(page) else { continue };
            let count = |f: &mut Faults| if issue.severity == Severity::Error { f.errors += 1 } else { f.warnings += 1 };
            count(marks.pages.entry(page.id).or_default());
            if let Some(s) = page.symbols.iter().find(|s| s.id == item && !s.tag.is_empty()) {
                count(marks.devices.entry(s.tag.clone()).or_default());
            }
        }
        marks
    }

    pub fn page(&self, id: u64) -> Option<Faults> {
        self.pages.get(&id).copied()
    }

    pub fn device(&self, tag: &str) -> Option<Faults> {
        self.devices.get(tag).copied()
    }
}

/// Whether a message gives a mark.
fn counts(issue: &Issue) -> bool {
    !issue.accepted && issue.severity != Severity::Info
}

/// What the marks depend on: compared in every frame, so it is made without a copy.
fn stamp(generation: u64, issues: &[Issue]) -> u64 {
    let mut h = DefaultHasher::new();
    generation.hash(&mut h);
    issues.iter().filter(|i| counts(i)).for_each(|i| (i.target, i.severity == Severity::Error).hash(&mut h));
    h.finish()
}

#[cfg(test)]
mod tests;
