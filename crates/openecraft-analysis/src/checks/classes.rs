//! Checks of message classes that had none (roadmap F15.7): device boxes, symbols on each other, interruption points,
//! symbols beside the plot frame, forms and drilling patterns.

use openecraft_core::device_boxes;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::*;
use openecraft_core::symbols::Func;
use std::collections::BTreeMap;

/// A component in two device boxes of which neither lies in the other belongs to no box for certain, and a device box
/// without connection points and without anything in it shows nothing of its device.
pub(super) fn device_boxes(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        let boxes: Vec<_> = page.symbols.iter().filter(|s| device_boxes::is_box(s)).filter_map(|s| Some((s, device_boxes::rect(prj, s)?))).collect();
        if boxes.is_empty() {
            continue;
        }
        let within = |a: &openecraft_core::geom::R, b: &openecraft_core::geom::R| b.contains(a.min) && b.contains(a.max);
        let mut filled = vec![false; boxes.len()];
        for s in page.symbols.iter().filter(|s| !device_boxes::is_box(s)) {
            let around: Vec<usize> = (0..boxes.len()).filter(|&i| boxes[i].1.contains(s.pos)).collect();
            around.iter().for_each(|&i| filled[i] = true);
            // A connection point belongs to the box of its tag, whatever else is around it.
            if s.tag.is_empty() || device_boxes::is_point(prj, s) {
                continue;
            }
            let apart = around.iter().enumerate().flat_map(|(n, &a)| around[n + 1..].iter().map(move |&b| (a, b))).find(|&(a, b)| !within(&boxes[a].1, &boxes[b].1) && !within(&boxes[b].1, &boxes[a].1));
            if let Some((a, b)) = apart {
                let (a, b) = (boxes[a].0, boxes[b].0);
                v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "{} lies in the device boxes {} and {}, of which neither lies in the other", s.tag, a.tag, b.tag).about([a.id, b.id]).discriminated(""));
            }
        }
        for (i, (b, _)) in boxes.iter().enumerate() {
            if !filled[i] && b.box_role.is_device() && device_boxes::points_of(prj, page, b.id).is_empty() {
                v.push(openecraft_core::issue!(Severity::Info, Some((pi, b.id)), "Device box {} has no connection point", b.tag).discriminated(""));
            }
        }
    }
    v
}

/// Two functions with their insertion points at one place of a page: the lower one is hidden, and a wire reaches both.
pub(super) fn stacked_symbols(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        let mut at: BTreeMap<(i64, i64), &SymbolInst> = BTreeMap::new();
        for s in &page.symbols {
            if device_boxes::is_box(s) || device_boxes::is_point(prj, s) || !prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag()) {
                continue;
            }
            match at.get(&s.pos.key()) {
                Some(below) => v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "{} lies on {} at the same place of page {}", shown(s), shown(below), page.name).about([below.id]).discriminated("")),
                None => {
                    at.insert(s.pos.key(), s);
                }
            }
        }
    }
    v
}

fn shown(s: &SymbolInst) -> String {
    if s.tag.is_empty() { s.sym.to_string() } else { s.tag.to_string() }
}

/// Interruption points without a name join nothing; points of one name on one page only stand for a wire that could be
/// drawn there.
pub(super) fn interruption_points(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let mut named: BTreeMap<String, Vec<(usize, &SymbolInst)>> = BTreeMap::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        for s in &page.symbols {
            if !prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Interruption) {
                continue;
            }
            if s.label.trim().is_empty() {
                v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "Interruption point without a name on page {}: it joins no other", page.name).discriminated(""));
            } else {
                named.entry(s.interruption_key().to_string()).or_default().push((pi, s));
            }
        }
    }
    // The points of a bundle are meant to be on one page as well.
    for points in named.values().filter(|p| p.len() > 1 && p[0].1.bundle().is_none() && !p.iter().any(|(_, s)| openecraft_core::references::external::of(prj, s).is_some()) && p.iter().all(|(pi, _)| *pi == p[0].0)) {
        let (pi, first) = points[0];
        v.push(openecraft_core::issue!(Severity::Info, Some((pi, first.id)), "The interruption points '{}' are all on page {}", first.label, prj.pages[pi].name).about(points[1..].iter().map(|(_, s)| s.id)).discriminated(""));
    }
    v
}

/// Bundle connection points in no bundle, and numbers more than two points of a bundle have: a number is there where its wire
/// goes into the bundle and where it leaves it.
pub(super) fn bundle_points(prj: &Project) -> Vec<Issue> {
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

/// Functions on the sheet but outside the columns and rows of the plot frame: a cross reference to them names the page alone.
/// What lies outside the sheet is an issue of the check of the devices.
pub(super) fn beside_the_frame(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate().filter(|(_, p)| p.kind == PageKind::Schematic) {
        let frame = openecraft_core::frame::page_frame(prj, pi);
        if !frame.visible {
            continue;
        }
        let (w, h) = openecraft_core::frame::of_page(prj, pi).size();
        for s in page.symbols.iter().filter(|s| !s.tag.is_empty() && !frame.inside(s.pos)) {
            if (0.0..=w).contains(&s.pos.x) && (0.0..=h).contains(&s.pos.y) {
                v.push(openecraft_core::issue!(Severity::Info, Some((pi, s.id)), "{} lies outside the plot frame of page {}: cross references to it name no column", s.tag, page.name).discriminated(""));
            }
        }
    }
    v
}

/// The plot frames, title blocks, report schemes and label schemes pages name that neither the project nor its standards have: the
/// page is drawn with the one of the project instead.
pub(super) fn missing_forms(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let (frames, blocks) = (openecraft_core::frame::names(prj), openecraft_core::forms::names(prj));
    for (pi, page) in prj.pages.iter().enumerate() {
        let target = Some((pi, 0));
        if !page.frame.is_empty() && !frames.contains(&page.frame) {
            v.push(openecraft_core::issue!(Severity::Warning, target, "Page {}: the project has no plot frame {}", page.name, page.frame).about([page.id]).discriminated(page.frame.clone()));
        }
        if !page.title_block.is_empty() && !blocks.contains(&page.title_block) {
            v.push(openecraft_core::issue!(Severity::Warning, target, "Page {}: the project has no title block {}", page.name, page.title_block).about([page.id]).discriminated(page.title_block.clone()));
        }
        let labels = page.label_scheme.as_str();
        if matches!(page.kind, PageKind::Mounting(_)) && !labels.is_empty() && prj.library_panel_label_scheme(labels).is_none() {
            v.push(openecraft_core::issue!(Severity::Warning, target, "Page {}: the project has no label scheme {}", page.name, labels).about([page.id]).discriminated(labels.to_string()));
        }
        let scheme = page.report.as_ref().filter(|r| r.frozen.is_none()).map(|r| r.scheme.as_str()).unwrap_or_default();
        if let (PageKind::Report(kind), false) = (page.kind, scheme.is_empty()) {
            if prj.library_report_scheme(kind, scheme).is_none() {
                v.push(openecraft_core::issue!(Severity::Warning, target, "Page {}: the project has no report scheme {}", page.name, scheme).about([page.id]).discriminated(scheme.to_string()));
            }
        }
    }
    v
}

/// The names of the drilling patterns by part number: what [`drilling_patterns`] reads.
pub(super) fn pattern_names(prj: &Project) -> Vec<(String, Vec<String>)> {
    prj.parts.iter().filter(|p| !p.mounting_data.patterns.is_empty()).map(|p| (p.number.clone(), p.mounting_data.patterns.iter().map(|d| d.name.trim().to_string()).collect())).collect()
}

/// Drilling patterns of a part that have no name or share one: a mounted device names its pattern, and only the first
/// of a name is found.
pub(super) fn drilling_patterns(parts: &[(String, Vec<String>)]) -> Vec<Issue> {
    let mut v = Vec::new();
    for (number, names) in parts {
        if names.iter().any(|n| n.is_empty()) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Part {} has a drilling pattern without a name: no mounted device can choose it", number));
        }
        let mut reported: Vec<&str> = Vec::new();
        for (i, name) in names.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
            if names[..i].contains(name) && !reported.contains(&name.as_str()) {
                reported.push(name);
                v.push(openecraft_core::issue!(Severity::Warning, None, "Part {} has several drilling patterns named {}: only the first is used", number, name));
            }
        }
    }
    v
}

#[cfg(test)]
mod tests;
