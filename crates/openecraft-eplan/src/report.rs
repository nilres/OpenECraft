//! What an import has to report, in the order it was found.

use openecraft_import::model::{Loss, LossKind};

/// Places a report names.
const PLACES: usize = 30;

#[derive(Default)]
pub(crate) struct Report(Vec<(LossKind, String, usize, Vec<String>)>);

impl Report {
    pub(crate) fn find(&mut self, kind: LossKind, text: &str, place: impl Into<String>) {
        self.find_some(kind, text, 1, place);
    }

    pub(crate) fn find_some(&mut self, kind: LossKind, text: &str, count: usize, place: impl Into<String>) {
        if count == 0 {
            return;
        }
        let i = self.0.iter().position(|r| r.0 == kind && r.1 == text).unwrap_or_else(|| {
            self.0.push((kind, text.to_string(), 0, Vec::new()));
            self.0.len() - 1
        });
        let (r, place) = (&mut self.0[i], place.into());
        r.2 += count;
        if !place.is_empty() && r.3.len() < PLACES && !r.3.contains(&place) {
            r.3.push(place);
        }
    }

    pub(crate) fn losses(self) -> Vec<Loss> {
        self.0.into_iter().map(|(kind, text, count, places)| Loss { kind, text, count, place: places.join("; ") }).collect()
    }
}
