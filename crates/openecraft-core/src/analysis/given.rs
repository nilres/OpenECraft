//! The weights of the enclosures an application has from its analysis, for a command that asks for them: with wires and
//! cables in them they need the 3D routing, which a build of its own works out again.

use super::Analysis;
use crate::model::Project;
use crate::panel::Weight;
use std::cell::RefCell;

thread_local! {
    static GIVEN: RefCell<Option<Vec<Weight>>> = const { RefCell::new(None) };
}

/// Gives the weights while it lives ([`give_weights`]).
#[must_use]
pub struct GivenWeights {
    before: Option<Vec<Weight>>,
}

impl Drop for GivenWeights {
    fn drop(&mut self) {
        let before = self.before.take();
        GIVEN.with(|g| *g.borrow_mut() = before);
    }
}

/// Until the result is dropped, [`weights`] gives these on this thread. For one run of a command that only reads the
/// project, or a copy of it, whose analysis they are of.
pub fn give_weights(weights: Vec<Weight>) -> GivenWeights {
    GivenWeights { before: GIVEN.with(|g| g.borrow_mut().replace(weights)) }
}

/// The weight of each enclosure of `prj` by index ([`Analysis::weights`]): the given ones, else those of an analysis built
/// for them.
pub fn weights(prj: &Project) -> Vec<Weight> {
    let given = GIVEN.with(|g| g.borrow().clone()).filter(|w| w.len() == prj.layout.enclosures.len());
    given.unwrap_or_else(|| Analysis::build(prj).weights)
}

#[cfg(test)]
mod tests;
