//! The check of numbers that are not finite or were lost (`crate::signoff::NUMBERS`): a safety check, as every other one may
//! pass over them in silence.

use crate::issue::{Issue, Severity};
use crate::model::{unreadable, Project};

/// The numbers of `prj` that calculations take and that are not finite, and the values of a rescue copy nobody entered yet.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let odd = unreadable::calculated_with(prj).into_iter().map(|place| crate::issue!(Severity::Error, None, "{} is not a finite number: nothing calculated from it is verified", place));
    let unknown = unreadable::unknown::unknown(prj).map(|v| crate::issue!(Severity::Error, None, "{} was lost and is unknown: what needs it is not verified until it is entered", v.place));
    odd.chain(unknown).collect()
}
