//! The prompt of an edit that would change released pages: the next revision keeps what they look like,
//! unlocks them and takes the change, all as one undo step (`docs/features/revisions-and-review.md`).

use openecraft_core::model::{released::Refusal, Project};

pub type Retry = Box<dyn Fn(&mut Project) -> Result<(), String>>;

/// The edit that waits for the answer: what it is called in the history, the pages it would change and how to make it again
/// once they are unlocked.
pub struct Prompt {
    pub command: &'static str,
    pub refusal: Refusal,
    pub retry: Retry,
    pub error: Option<String>,
}
