//! Data of `crate::revision` that the project file holds (see `docs/architecture.md`).


use super::compare::Stored;
use super::PageList;
use super::is_zero;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Who approves revisions before they are released.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workflow {
    /// User names of the approvers; empty = revisions are released directly.
    pub approvers: Vec<String>,
    /// Approvals needed; 0 = all approvers.
    pub required: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Revision {
    /// Revision index, e.g. "A", "B" or "01".
    pub name: String,
    pub date: String,
    pub author: String,
    pub description: String,
    /// Left out when empty: the record of a revision in a project folder names its snapshot instead.
    #[serde(skip_serializing_if = "Snapshot::is_empty")]
    pub pages: Snapshot,
    #[serde(skip_serializing_if = "is_released")]
    pub state: State,
    /// Review round: counts the submissions; approvals of earlier rounds are void.
    #[serde(skip_serializing_if = "is_zero")]
    pub round: u32,
    /// The connection points of each net without drawn targets and without an order of its own in the order the release wired
    /// them (decision D-H8): it counts while the pages of the net are released. None in a revision released before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wiring: Vec<Vec<super::connection::PinKey>>,
    /// The snapshot of a project folder that holds the pages (`revisions/<snapshot>.json`, plan 3.19):
    /// its record on disk has no pages then. Empty until a save of a folder takes it, and while
    /// the pages are those of [`Revision::project`] (#1178).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub snapshot: String,
    /// The whole project as it was at the release or the checkpoint, without revisions and review
    /// (#1178); the default project for a revision released before, a draft and one in review.
    #[serde(skip_serializing_if = "Stored::is_default")]
    pub project: Stored,
    /// The snapshot of a project folder that holds [`Revision::project`]; its record on disk has no
    /// project then.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project_snapshot: String,
    /// What a rescue copy put in place of numbers the revision lost: it is no longer what was released.
    #[serde(skip_serializing_if = "Repaired::is_empty")]
    pub repaired: Repaired,
}

/// Numbers of a revision replaced in a rescue copy (`crate::model::unreadable::copy`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Repaired {
    /// The ids of the pages concerned, which count as changed since the revision.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<u64>,
    /// The places and what stands there now, a line each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
}

impl Repaired {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.lines.is_empty()
    }
}

/// A page completed for a revision (roadmap F19.3): what the title block shows of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageRevision {
    /// The index of the revision the page is completed for.
    pub index: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Why the page was changed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Who completed the page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    /// The fingerprint of the page as it was completed: with another content it is a draft again.
    #[serde(skip_serializing_if = "is_zero")]
    pub content: u64,
    #[serde(flatten, skip_serializing_if = "super::extra::Extra::is_empty")]
    pub extra: super::extra::Extra,
}

/// A page deleted since the revision before `index` (roadmap F19.3): what stays of it in the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeletedPage {
    /// The hidden ID the page had.
    pub page: u64,
    /// Its full name and its description.
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The index of the revision without the page.
    pub index: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(flatten, skip_serializing_if = "super::extra::Extra::is_empty")]
    pub extra: super::extra::Extra,
}

pub(crate) fn is_released(s: &State) -> bool {
    *s == State::Released
}

impl Revision {
    /// Whether it is a revision of the release workflow, not a [`State::Checkpoint`].
    pub fn is_revision(&self) -> bool {
        self.state != State::Checkpoint
    }
}

/// Pages of a revision. Shared, so that undo snapshots of the project stay cheap.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Snapshot(pub Arc<PageList>);

/// Stored state of a revision; approved / rejected follow from the approvals
/// ([`status`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Draft,
    InReview,
    #[default]
    Released,
    /// A state of the project kept by hand (#1178): listed and compared with the revisions, it
    /// locks no pages and takes no revision index.
    Checkpoint,
}

impl Workflow {
    pub fn is_default(&self) -> bool {
        *self == Workflow::default()
    }

    pub fn active(&self) -> bool {
        self.approvers.iter().any(|a| !a.trim().is_empty())
    }

    pub fn needed(&self) -> usize {
        let n = self.approvers.iter().filter(|a| !a.trim().is_empty()).count();
        if self.required == 0 {
            n
        } else {
            self.required.min(n)
        }
    }

    pub fn is_approver(&self, user: &str) -> bool {
        let user = user.trim();
        !user.is_empty() && self.approvers.iter().any(|a| a.trim().eq_ignore_ascii_case(user))
    }
}

impl Snapshot {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}
