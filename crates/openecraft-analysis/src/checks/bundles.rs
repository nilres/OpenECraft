//! The check of the bundle connection points (roadmap F06.10).

use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;
use std::collections::BTreeMap;

/// Bundle connection points in no bundle, and numbers more than two points of a bundle have: a number is there where its wire
/// goes into the bundle and where it leaves it.
pub(super) fn points(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let mut numbers: BTreeMap<(&str, &str), Vec<(usize, u64)>> = BTreeMap::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        for s in &page.symbols {
            match s.bundle() {
                Some("") => v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "Bundle connection point '{}' on page {} is in no bundle", s.label, page.name).discriminated("")),
                Some(bundle) if !s.label.trim().is_empty() => numbers.entry((bundle, &s.label)).or_default().push((pi, s.id)),
                _ => {}
            }
        }
    }
    for ((bundle, number), points) in numbers.iter().filter(|(_, p)| p.len() > 2) {
        v.push(openecraft_core::issue!(Severity::Warning, Some(points[0]), "Bundle {}: {} connection points have the number {}, their wires are all connected", bundle, points.len(), number).about(points[1..].iter().map(|p| p.1)).discriminated(""));
    }
    v
}
